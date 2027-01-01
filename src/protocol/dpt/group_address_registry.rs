//! Group address → DPT binding registry.
//!
//! Every group address that's registered here is bound to exactly one DPT,
//! shared by both directions: [`DptType::parse`] (typed writes) and
//! [`DptType::decode_ref`] (decoding incoming telegrams) both consult the
//! same binding, so the two directions can never silently disagree about
//! what a given address means.

use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};
use tokio::sync::watch;

use super::DptType;
use super::refresh::{
    DEFAULT_ANSWER_TIMEOUT, RefreshConfig, RefreshEvent, RefreshListener, RefreshOutcome,
};
use crate::error::{ProtocolError, Result};
use crate::protocol::address::RawGroupAddress;
#[cfg(test)]
use crate::protocol::address::{MainGroup, MiddleGroup};

fn read_lock<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().expect("group address registry lock poisoned")
}

fn write_lock<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().expect("group address registry lock poisoned")
}

/// Per-address state: the DPT binding plus everything needed to drive an
/// optional TTL-based refresh (see [`GroupAddressRegistry::next_stale`]).
#[derive(Debug)]
struct Binding {
    dpt: DptType,
    pending_writes: Arc<()>,
    /// Refresh interval; `None` means never auto-refreshed.
    ttl: Option<Duration>,
    /// When the last real `GroupValueWrite`/`GroupValueResponse` for this
    /// address was observed.
    last_seen: Option<Instant>,
    /// The payload of that last real telegram.
    last_seen_value: Option<Arc<[u8]>>,
    updates: Option<watch::Sender<GroupValueUpdate>>,
    /// When we last sent a refresh `GroupValueRead` for this address.
    /// Independent of `last_seen` — only a real answer bumps that.
    last_tried: Option<Instant>,
    /// How long a refresh read waits for a value.
    answer_timeout: Duration,
    /// Receives the refresh reports of this address.
    listener: Option<RefreshListener>,
    /// When the refresh read still waiting for a value was sent.
    awaiting_answer: Option<Instant>,
    /// Unanswered refresh reads in a row.
    unanswered_in_a_row: u64,
}

pub(crate) type GroupValueUpdate = Option<Arc<[u8]>>;

/// Keeps a group binding in place while a typed telegram can still be sent.
#[derive(Debug)]
pub(crate) struct GroupWritePermit {
    _binding: Arc<()>,
}

impl Binding {
    fn new(dpt: DptType) -> Self {
        Self {
            dpt,
            pending_writes: Arc::new(()),
            ttl: None,
            last_seen: None,
            last_seen_value: None,
            updates: None,
            last_tried: None,
            answer_timeout: DEFAULT_ANSWER_TIMEOUT,
            listener: None,
            awaiting_answer: None,
            unanswered_in_a_row: 0,
        }
    }
}

/// A group address and its registered datapoint type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GroupAddressBinding {
    /// Registered group address.
    pub address: RawGroupAddress,
    /// Datapoint type bound to the address.
    pub dpt: DptType,
}

/// Snapshot of a registered group address's DPT binding, refresh TTL, and
/// last known value.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GroupAddressState {
    /// Datapoint type bound to the address.
    pub dpt: DptType,
    /// Maximum age of a value before a refresh is due, if configured.
    pub ttl: Option<Duration>,
    /// Time of the most recently received value, if any.
    pub last_seen: Option<Instant>,
    /// Raw payload of the most recently received value, if any.
    pub last_seen_value: Option<Vec<u8>>,
    /// Time of the most recent refresh attempt, if any.
    pub last_tried: Option<Instant>,
}

impl GroupAddressState {
    fn from_binding(binding: &Binding) -> Self {
        Self {
            dpt: binding.dpt,
            ttl: binding.ttl,
            last_seen: binding.last_seen,
            last_seen_value: binding.last_seen_value.as_deref().map(<[u8]>::to_vec),
            last_tried: binding.last_tried,
        }
    }
}

/// Registry binding group addresses to their DPT.
///
/// Each binding lives behind its own inner lock, so a hot-path update to
/// one address (e.g. [`Self::record_seen`] on every incoming
/// `GroupValueWrite`) only ever takes the outer map lock for a read and
/// contends with other addresses' updates, not with lookups on them.
///
/// Operations that access the registry panic if a registry or binding lock
/// was poisoned by an earlier panic; they do not use potentially inconsistent
/// state.
#[derive(Default)]
pub struct GroupAddressRegistry {
    entries: RwLock<HashMap<RawGroupAddress, RwLock<Binding>>>,
}

impl Debug for GroupAddressRegistry {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let entry_count = self.entries.try_read().ok().map(|entries| entries.len());
        f.debug_struct("GroupAddressRegistry")
            .field("entry_count", &entry_count)
            .finish_non_exhaustive()
    }
}

impl GroupAddressRegistry {
    /// Create an empty group address registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind `address` to `dpt`.
    ///
    /// Re-registering the same `(address, dpt)` pair is a no-op.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `address` is already bound to
    /// a *different* DPT.
    pub fn register(&self, address: RawGroupAddress, dpt: DptType) -> Result<()> {
        let mut entries = write_lock(&self.entries);
        Self::check_binding(&entries, address, dpt)?;
        entries
            .entry(address)
            .or_insert_with(|| RwLock::new(Binding::new(dpt)));
        Ok(())
    }

    #[cfg(feature = "ets")]
    pub(crate) fn register_batch(&self, bindings: HashMap<RawGroupAddress, DptType>) -> Result<()> {
        let mut entries = write_lock(&self.entries);
        for (&address, &dpt) in &bindings {
            Self::check_binding(&entries, address, dpt)?;
        }
        for (address, dpt) in bindings {
            entries
                .entry(address)
                .or_insert_with(|| RwLock::new(Binding::new(dpt)));
        }
        Ok(())
    }

    fn check_binding(
        entries: &HashMap<RawGroupAddress, RwLock<Binding>>,
        address: RawGroupAddress,
        dpt: DptType,
    ) -> Result<()> {
        if let Some(existing) = entries.get(&address).map(|entry| read_lock(entry).dpt)
            && existing != dpt
        {
            return Err(ProtocolError::DptError {
                dpt_type: dpt.number_str(),
                details: format!("group address {address} is already registered as DPT {existing} (cannot rebind to DPT {dpt})"),
            }.into());
        }
        Ok(())
    }

    /// Look up the DPT bound to `address`, if any.
    #[must_use]
    pub fn get(&self, address: RawGroupAddress) -> Option<DptType> {
        read_lock(&self.entries)
            .get(&address)
            .map(|b| read_lock(b).dpt)
    }

    /// Remove `address`'s binding, if any, returning the DPT it was bound
    /// to. The address is free to be registered under a different DPT
    /// afterward.
    ///
    /// # Errors
    /// Returns a DPT error while a typed write for the binding is pending.
    ///
    /// # Panics
    /// Panics if a registry or binding lock was poisoned by another panic.
    pub fn unregister(&self, address: RawGroupAddress) -> Result<Option<DptType>> {
        let mut entries = write_lock(&self.entries);
        if let Some(binding) = entries.get(&address) {
            let binding = read_lock(binding);
            if Arc::strong_count(&binding.pending_writes) > 1 {
                return Err(ProtocolError::DptError {
                    dpt_type: binding.dpt.number_str(),
                    details: format!(
                        "Group address {address} has a queued or in-flight typed write"
                    ),
                }
                .into());
            }
        }
        Ok(entries.remove(&address).map(|b| {
            b.into_inner()
                .expect("group address binding lock poisoned")
                .dpt
        }))
    }

    pub(crate) fn reserve_write(
        &self,
        address: RawGroupAddress,
        dpt: DptType,
    ) -> Result<GroupWritePermit> {
        let entries = read_lock(&self.entries);
        let binding = entries
            .get(&address)
            .map(read_lock)
            .filter(|binding| binding.dpt == dpt)
            .ok_or_else(|| ProtocolError::DptError {
                dpt_type: dpt.number_str(),
                details: format!("Group address {address} is no longer bound to this DPT"),
            })?;
        Ok(GroupWritePermit {
            _binding: binding.pending_writes.clone(),
        })
    }

    /// Snapshot of every registered address and DPT binding, for
    /// inspection. Order is unspecified.
    #[must_use]
    pub fn entries(&self) -> Vec<GroupAddressBinding> {
        read_lock(&self.entries)
            .iter()
            .map(|(address, binding)| GroupAddressBinding {
                address: *address,
                dpt: read_lock(binding).dpt,
            })
            .collect()
    }

    /// Number of registered addresses.
    #[must_use]
    pub fn len(&self) -> usize {
        read_lock(&self.entries).len()
    }

    /// Return whether the registry has no group addresses.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Set (or clear, with `None`) how `address` is refreshed. Clearing also
    /// drops a read still waiting for its answer.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `address` isn't registered.
    ///
    /// # Panics
    ///
    /// Panics if the registry or binding lock was poisoned.
    pub fn set_refresh(
        &self,
        address: RawGroupAddress,
        config: Option<RefreshConfig>,
    ) -> Result<()> {
        let entries = read_lock(&self.entries);
        match entries.get(&address) {
            Some(binding) => {
                let mut binding = write_lock(binding);
                if let Some(config) = config {
                    binding.ttl = Some(config.ttl);
                    binding.answer_timeout = config.answer_timeout;
                    binding.listener = config.listener;
                } else {
                    binding.ttl = None;
                    binding.answer_timeout = DEFAULT_ANSWER_TIMEOUT;
                    binding.listener = None;
                    binding.awaiting_answer = None;
                    binding.unanswered_in_a_row = 0;
                }
                Ok(())
            }
            None => Err(ProtocolError::DptError {
                dpt_type: String::new(),
                details: format!(
                    "group address {address} is not registered; register it before configuring a refresh TTL"
                ),
            }
            .into()),
        }
    }

    /// Record that a real `GroupValueWrite`/`GroupValueResponse` for
    /// `address` was just observed, remembering its payload. No-op if
    /// `address` isn't registered.
    pub fn record_seen(&self, address: RawGroupAddress, value: &[u8]) {
        let mut answered = None;
        if let Some(binding) = read_lock(&self.entries).get(&address) {
            let mut binding = write_lock(binding);
            binding.last_seen = Some(Instant::now());
            if binding.awaiting_answer.take().is_some() {
                binding.unanswered_in_a_row = 0;
                answered.clone_from(&binding.listener);
            }
            Self::store_value(&mut binding, value);
        }
        if let Some(listener) = answered {
            listener.report(RefreshEvent::new(address, RefreshOutcome::Answered));
        }
    }

    fn store_value(binding: &mut Binding, value: &[u8]) {
        if binding
            .updates
            .as_ref()
            .is_some_and(|updates| updates.receiver_count() == 0)
        {
            binding.updates = None;
        }
        // Subscribers may retain the previous value. Only overwrite a unique buffer.
        if binding.updates.is_none()
            && let Some(previous) = binding.last_seen_value.as_mut().and_then(Arc::get_mut)
            && previous.len() == value.len()
        {
            previous.copy_from_slice(value);
            return;
        }
        let value: Arc<[u8]> = value.into();
        if let Some(updates) = &binding.updates {
            updates.send_replace(Some(Arc::clone(&value)));
        }
        binding.last_seen_value = Some(value);
    }

    pub(crate) fn subscribe(
        &self,
        address: RawGroupAddress,
        dpt: DptType,
    ) -> Result<watch::Receiver<GroupValueUpdate>> {
        let entries = read_lock(&self.entries);
        let mut binding = entries
            .get(&address)
            .map(write_lock)
            .filter(|binding| binding.dpt == dpt)
            .ok_or_else(|| ProtocolError::DptError {
                dpt_type: dpt.number_str(),
                details: format!("Group address {address} is no longer bound to this DPT"),
            })?;
        let latest = binding.last_seen_value.clone();
        Ok(binding
            .updates
            .get_or_insert_with(|| watch::Sender::new(latest))
            .subscribe())
    }

    pub(crate) fn latest_value(
        &self,
        address: RawGroupAddress,
        dpt: DptType,
    ) -> Result<GroupValueUpdate> {
        let entries = read_lock(&self.entries);
        let binding = entries
            .get(&address)
            .map(read_lock)
            .filter(|binding| binding.dpt == dpt)
            .ok_or_else(|| ProtocolError::DptError {
                dpt_type: dpt.number_str(),
                details: format!("Group address {address} is no longer bound to this DPT"),
            })?;
        Ok(binding.last_seen_value.clone())
    }

    /// Record that a refresh `GroupValueRead` was just sent for `address`.
    /// Does not affect `last_seen`/staleness. No-op if `address` isn't
    /// registered. Its outcome is reported once a value arrives or the
    /// answer timeout passes; a read still waiting then counts as unanswered.
    ///
    /// # Panics
    ///
    /// Panics if the registry or binding lock was poisoned.
    pub fn record_tried(&self, address: RawGroupAddress) {
        let now = Instant::now();
        let mut report = None;
        if let Some(binding) = read_lock(&self.entries).get(&address) {
            let mut binding = write_lock(binding);
            if binding.awaiting_answer.is_some() {
                binding.unanswered_in_a_row += 1;
                let outcome = RefreshOutcome::Unanswered {
                    in_a_row: binding.unanswered_in_a_row,
                };
                report = binding.listener.clone().map(|listener| (listener, outcome));
            }
            binding.last_tried = Some(now);
            binding.awaiting_answer = Some(now);
        }
        if let Some((listener, outcome)) = report {
            listener.report(RefreshEvent::new(address, outcome));
        }
    }

    /// Report every refresh read whose answer timeout has passed at `now`
    /// as unanswered.
    ///
    /// # Panics
    ///
    /// Panics if the registry or binding lock was poisoned.
    pub fn expire_unanswered(&self, now: Instant) {
        let mut reports = Vec::new();
        for (address, binding) in read_lock(&self.entries).iter() {
            let mut binding = write_lock(binding);
            let Some(sent) = binding.awaiting_answer else {
                continue;
            };
            if now.saturating_duration_since(sent) < binding.answer_timeout {
                continue;
            }
            binding.awaiting_answer = None;
            binding.unanswered_in_a_row += 1;
            if let Some(listener) = binding.listener.clone() {
                let outcome = RefreshOutcome::Unanswered {
                    in_a_row: binding.unanswered_in_a_row,
                };
                reports.push((listener, RefreshEvent::new(*address, outcome)));
            }
        }
        for (listener, event) in reports {
            listener.report(event);
        }
    }

    /// The most overdue stale address, if any: among addresses with a TTL
    /// set whose value hasn't been seen within it, the one that was least
    /// recently (or never) refresh-attempted.
    ///
    /// Round-robining on `last_tried` — rather than just returning the
    /// first stale address found — matters because an address that never
    /// answers never gets `last_seen` bumped, so without this it would
    /// stay at the front forever and starve every other stale address
    /// behind it.
    #[must_use]
    pub fn next_stale(&self, now: Instant) -> Option<RawGroupAddress> {
        read_lock(&self.entries)
            .iter()
            .filter(|(_, binding)| {
                let binding = read_lock(binding);
                let Some(ttl) = binding.ttl else {
                    return false;
                };
                // A read without an answer also counts, so an address nobody
                // answers is tried once per TTL instead of on every pass.
                match binding.last_seen.max(binding.last_tried) {
                    Some(last) => now.saturating_duration_since(last) >= ttl,
                    None => true,
                }
            })
            .min_by(|(_, a), (_, b)| {
                let a = read_lock(a).last_tried;
                let b = read_lock(b).last_tried;
                match (a, b) {
                    (None, None) => std::cmp::Ordering::Equal,
                    (None, Some(_)) => std::cmp::Ordering::Less,
                    (Some(_), None) => std::cmp::Ordering::Greater,
                    (Some(x), Some(y)) => x.cmp(&y),
                }
            })
            .map(|(address, _)| *address)
    }

    /// Snapshot of `address`'s full state — DPT, TTL, and last-seen/last-tried
    /// bookkeeping — if it's registered.
    #[must_use]
    pub fn state(&self, address: RawGroupAddress) -> Option<GroupAddressState> {
        read_lock(&self.entries)
            .get(&address)
            .map(|b| GroupAddressState::from_binding(&read_lock(b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_lookup() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        assert_eq!(registry.get(ga), None);

        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        assert_eq!(registry.get(ga), Some(DptType::Switch));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    #[should_panic(expected = "group address registry lock poisoned")]
    fn poisoned_registry_lock_is_not_read() {
        let registry = GroupAddressRegistry::new();
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                let _guard = registry.entries.write().expect("lock starts unpoisoned");
                panic!("poison the lock");
            });
            assert!(handle.join().is_err());
        });
        let _ = registry.len();
    }

    #[test]
    #[should_panic(expected = "group address registry lock poisoned")]
    fn poisoned_registry_lock_is_not_written() {
        let registry = GroupAddressRegistry::new();
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                let _guard = registry.entries.write().expect("lock starts unpoisoned");
                panic!("poison the lock");
            });
            assert!(handle.join().is_err());
        });
        let address = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let _ = registry.register(address, DptType::Switch);
    }

    #[test]
    fn reregistering_same_dpt_is_a_noop() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn conflicting_dpt_is_rejected() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        let err = registry.register(ga, DptType::Temperature).unwrap_err();
        assert!(err.to_string().contains("already registered"));
        // The original binding is untouched.
        assert_eq!(registry.get(ga), Some(DptType::Switch));
    }

    #[test]
    fn unregister_removes_binding_and_frees_the_address() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");

        assert_eq!(
            registry
                .unregister(ga)
                .expect("registry.unregister(ga) should succeed"),
            Some(DptType::Switch)
        );
        assert_eq!(registry.get(ga), None);
        assert!(registry.is_empty());

        // Unregistering something not present is a harmless no-op.
        assert_eq!(
            registry
                .unregister(ga)
                .expect("registry.unregister(ga) should succeed"),
            None
        );

        // The address can now be rebound to a different DPT.
        registry
            .register(ga, DptType::Temperature)
            .expect("registry.register(ga, DptType::Temperature) should succeed");
        assert_eq!(registry.get(ga), Some(DptType::Temperature));
    }

    #[test]
    fn entries_snapshots_all_bindings() {
        let registry = GroupAddressRegistry::new();
        let switch = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let temp = RawGroupAddress::new(MainGroup::new(2), MiddleGroup::new(1), 1);
        registry
            .register(switch, DptType::Switch)
            .expect("registry.register(switch, DptType::Switch) should succeed");
        registry
            .register(temp, DptType::Temperature)
            .expect("registry.register(temp, DptType::Temperature) should succeed");

        let mut entries = registry.entries();
        entries.sort_by_key(|entry| entry.address.raw());
        assert_eq!(
            entries,
            vec![
                GroupAddressBinding {
                    address: switch,
                    dpt: DptType::Switch
                },
                GroupAddressBinding {
                    address: temp,
                    dpt: DptType::Temperature
                },
            ]
        );
    }

    #[test]
    fn set_refresh_requires_registration() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let err = registry
            .set_refresh(ga, Some(RefreshConfig::new(Duration::from_secs(60))))
            .unwrap_err();
        assert!(err.to_string().contains("not registered"));
    }

    #[test]
    fn record_seen_preserves_subscriber_snapshots_and_resizes_values() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("register switch");
        registry.record_seen(ga, &[0]);
        registry.record_seen(ga, &[1]);
        let updates = registry.subscribe(ga, DptType::Switch).expect("subscribe");
        let first = updates.borrow().clone().expect("initial value");
        assert_eq!(&*first, &[1]);
        registry.record_seen(ga, &[0]);
        assert_eq!(&*first, &[1]);
        assert_eq!(updates.borrow().as_deref(), Some([0].as_slice()));
        registry.record_seen(ga, &[1, 2]);
        assert_eq!(updates.borrow().as_deref(), Some([1, 2].as_slice()));
        let retained = updates.borrow().clone().expect("retained value");
        drop(updates);
        registry.record_seen(ga, &[3, 4]);
        assert_eq!(&*retained, &[1, 2]);
        drop(retained);
        registry.record_seen(ga, &[5, 6]);
        let updates = registry
            .subscribe(ga, DptType::Switch)
            .expect("resubscribe");
        assert_eq!(updates.borrow().as_deref(), Some([5, 6].as_slice()));
        registry.record_seen(ga, &[7, 8]);
        assert_eq!(updates.borrow().as_deref(), Some([7, 8].as_slice()));
    }

    #[test]
    fn record_seen_sets_value_without_touching_last_tried() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");

        registry.record_seen(ga, &[0x01]);
        let state = registry
            .state(ga)
            .expect("registry.state(ga) should succeed");
        assert_eq!(state.last_seen_value, Some(vec![0x01]));
        assert!(state.last_seen.is_some());
        assert!(state.last_tried.is_none());
    }

    #[test]
    fn record_tried_sets_last_tried_without_touching_last_seen() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");

        registry.record_tried(ga);
        let state = registry
            .state(ga)
            .expect("registry.state(ga) should succeed");
        assert!(state.last_tried.is_some());
        assert!(state.last_seen.is_none());
        assert!(state.last_seen_value.is_none());
    }

    #[test]
    fn next_stale_ignores_addresses_without_ttl() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");

        assert_eq!(registry.next_stale(Instant::now()), None);
    }

    #[test]
    fn next_stale_treats_never_seen_as_stale() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        registry
            .set_refresh(ga, Some(RefreshConfig::new(Duration::from_secs(60))))
            .expect("registry.set_refresh should succeed");

        assert_eq!(registry.next_stale(Instant::now()), Some(ga));
    }

    #[test]
    fn next_stale_respects_ttl_not_yet_elapsed() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        registry
            .set_refresh(ga, Some(RefreshConfig::new(Duration::from_secs(60))))
            .expect("registry.set_refresh should succeed");
        registry.record_seen(ga, &[0x01]);

        assert_eq!(registry.next_stale(Instant::now()), None);
    }

    #[test]
    fn next_stale_fires_once_ttl_elapses() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        registry
            .set_refresh(ga, Some(RefreshConfig::new(Duration::from_millis(10))))
            .expect("registry.set_refresh should succeed");
        registry.record_seen(ga, &[0x01]);

        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(registry.next_stale(Instant::now()), Some(ga));
    }

    #[test]
    fn next_stale_round_robins_by_last_tried() {
        let registry = GroupAddressRegistry::new();
        let first = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let second = RawGroupAddress::new(MainGroup::new(2), MiddleGroup::new(1), 1);
        registry
            .register(first, DptType::Switch)
            .expect("registry.register(first, DptType::Switch) should succeed");
        registry
            .register(second, DptType::Switch)
            .expect("registry.register(second, DptType::Switch) should succeed");
        registry
            .set_refresh(first, Some(RefreshConfig::new(Duration::from_secs(60))))
            .expect("registry.set_refresh should succeed");
        registry
            .set_refresh(second, Some(RefreshConfig::new(Duration::from_secs(60))))
            .expect("registry.set_refresh should succeed");

        // Both are never-seen and never-tried; either may come back first,
        // but trying it must hand priority to the other one next.
        let picked = registry
            .next_stale(Instant::now())
            .expect("registry.next_stale(Instant::now()) should succeed");
        registry.record_tried(picked);
        let other = if picked == first { second } else { first };

        assert_eq!(registry.next_stale(Instant::now()), Some(other));
    }

    fn recording_listener(
        registry: &GroupAddressRegistry,
        ga: RawGroupAddress,
        timeout: Duration,
    ) -> Arc<std::sync::Mutex<Vec<RefreshOutcome>>> {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register should succeed");
        registry
            .set_refresh(
                ga,
                Some(
                    RefreshConfig::new(Duration::from_secs(60))
                        .with_answer_timeout(timeout)
                        .on_event(move |event| {
                            assert_eq!(event.address, ga);
                            sink.lock().expect("test lock").push(event.outcome);
                        }),
                ),
            )
            .expect("registry.set_refresh should succeed");
        seen
    }

    #[test]
    fn refresh_read_answered_by_a_value_reports_answered_once() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let seen = recording_listener(&registry, ga, Duration::from_secs(5));

        registry.record_seen(ga, &[0x01]);
        registry.record_tried(ga);
        registry.record_seen(ga, &[0x01]);
        registry.record_seen(ga, &[0x00]);
        registry.expire_unanswered(Instant::now() + Duration::from_secs(10));

        assert_eq!(
            *seen.lock().expect("test lock"),
            vec![RefreshOutcome::Answered]
        );
    }

    #[test]
    fn refresh_read_without_value_reports_unanswered_in_a_row() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let seen = recording_listener(&registry, ga, Duration::from_millis(10));

        registry.record_tried(ga);
        registry.expire_unanswered(Instant::now());
        registry.expire_unanswered(Instant::now() + Duration::from_millis(20));
        registry.record_tried(ga);
        registry.record_tried(ga);
        registry.record_seen(ga, &[0x01]);

        assert_eq!(
            *seen.lock().expect("test lock"),
            vec![
                RefreshOutcome::Unanswered { in_a_row: 1 },
                RefreshOutcome::Unanswered { in_a_row: 2 },
                RefreshOutcome::Answered,
            ]
        );
    }

    #[test]
    fn next_stale_waits_a_ttl_after_an_unanswered_read() {
        let registry = GroupAddressRegistry::new();
        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        registry
            .register(ga, DptType::Switch)
            .expect("registry.register(ga, DptType::Switch) should succeed");
        registry
            .set_refresh(ga, Some(RefreshConfig::new(Duration::from_millis(20))))
            .expect("registry.set_refresh should succeed");

        registry.record_tried(ga);
        assert_eq!(registry.next_stale(Instant::now()), None);

        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(registry.next_stale(Instant::now()), Some(ga));
    }
}
