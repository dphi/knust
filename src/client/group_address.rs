//! Typed access to KNX group values and the bus's DPT bindings.

use super::Knx;
use crate::error::{ProtocolError, Result, TransportError};
use crate::log_application;
use crate::logging::LogLevel;
use crate::protocol::dpt::{
    DptType, DptValue, DptView, GroupAddressBinding, GroupAddressState, GroupValueUpdate,
    RefreshConfig, WriteValue,
};
use crate::protocol::{Address, RawGroupAddress, Telegram, TelegramType};
use crate::transport::telegram_queue::OutgoingTelegram;
use std::fmt::{Debug, Formatter};
use std::future::{Future, poll_fn};
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

/// A group address bound to DPT `T`, constructible only via
/// [`Knx::group_address`] — holding one is proof that this bus already
/// knows `T` is the DPT for this address.
///
/// [`Self::write`] and [`Self::read`]/[`Self::decode`] all go through `T`'s
/// own [`DptValue::encode`]/[`DptValue::decode`] — the single place that
/// knows how to turn this DPT's bytes into a value and back — so the two
/// directions can't drift apart.
///
/// ```compile_fail
/// use knust::GroupAddress;
/// use knust::protocol::dpt::DPTSwitch;
///
/// async fn write_number(light: &GroupAddress<DPTSwitch>) {
///     light.write(42_i32).await.unwrap();
/// }
/// ```
#[derive(Clone)]
pub struct GroupAddress<T: DptValue> {
    address: RawGroupAddress,
    dpt: DptType,
    knx: Knx,
    _dpt_value: PhantomData<T>,
}

/// A command address and its separately reported state address.
///
/// Writes go to `command`; reads and subscriptions use `state`. The two
/// addresses may be the same. A successful write does not imply the device
/// has reached the requested state.
///
/// ```
/// use knust::{GroupControl, Knx};
/// use knust::protocol::dpt::DPTSwitch;
///
/// fn light(knx: &Knx) -> knust::Result<GroupControl<DPTSwitch>> {
///     Ok(GroupControl::new(
///         knx.group_address("1/2/3".parse()?)?,
///         knx.group_address("1/2/4".parse()?)?,
///     ))
/// }
/// ```
#[derive(Clone, Debug)]
pub struct GroupControl<T: DptValue> {
    command: GroupAddress<T>,
    state: GroupAddress<T>,
}

/// The address that produced a control update.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlUpdateSource {
    /// The command address.
    Command,
    /// The state address, or a shared command and state address.
    State,
    /// A passive address, identified by its input index.
    Passive(usize),
}

type UpdateFuture<'a, T> = Pin<Box<dyn Future<Output = Option<Result<T>>> + Send + 'a>>;

/// Coalescing updates from a control's command, state, and passive addresses.
#[derive(Debug)]
pub struct ControlSubscription<T: DptValue> {
    command: Option<GroupSubscription<T>>,
    state: Option<GroupSubscription<T>>,
    passive: Vec<Option<GroupSubscription<T>>>,
    next_poll: usize,
}

/// Tracks distinct control values while updates are received.
///
/// This adapter has no background task. Its state changes only when
/// [`Self::recv`] is polled. Values are compared using `T`'s `PartialEq`.
#[derive(Debug)]
pub struct ControlChanges<T: DptValue> {
    updates: ControlSubscription<T>,
    current: Option<T>,
}

impl<T: DptValue> ControlChanges<T> {
    /// Return the last value accepted by this adapter.
    #[must_use]
    pub fn current(&self) -> Option<&T> {
        self.current.as_ref()
    }

    /// Wait for a value different from the current value.
    ///
    /// Decoding errors are returned without changing the current value.
    /// Returns `None` when all subscribed bindings close. Updates may be
    /// coalesced, so this is not suitable for counting events.
    pub async fn recv(&mut self) -> Option<(ControlUpdateSource, Result<&T>)> {
        loop {
            let (source, update) = self.updates.recv().await?;
            match update {
                Ok(value) if self.current.as_ref() == Some(&value) => {}
                Ok(value) => return Some((source, Ok(self.current.insert(value)))),
                Err(error) => return Some((source, Err(error))),
            }
        }
    }
}

impl<T: DptValue> ControlSubscription<T> {
    /// Track changes from an optional initial value.
    #[must_use]
    pub fn changes(self, initial: Option<T>) -> ControlChanges<T> {
        ControlChanges {
            updates: self,
            current: initial,
        }
    }

    /// Wait for an update from a subscribed address.
    ///
    /// Returns `None` when all bindings close. Updates from each address
    /// may be coalesced, and their relative order is not guaranteed.
    pub async fn recv(&mut self) -> Option<(ControlUpdateSource, Result<T>)> {
        loop {
            if self.passive.iter().any(Option::is_some) {
                let (source, update) = self.recv_with_passive().await?;
                if let Some(value) = update {
                    return Some((source, value));
                }
                self.close_source(source);
                continue;
            }
            let (source, update) = match (&mut self.command, &mut self.state) {
                (Some(command), Some(state)) => tokio::select! {
                    value = command.recv() => (ControlUpdateSource::Command, value),
                    value = state.recv() => (ControlUpdateSource::State, value),
                },
                (Some(command), None) => (ControlUpdateSource::Command, command.recv().await),
                (None, Some(state)) => (ControlUpdateSource::State, state.recv().await),
                (None, None) => return None,
            };
            if let Some(value) = update {
                return Some((source, value));
            }
            self.close_source(source);
        }
    }

    fn close_source(&mut self, source: ControlUpdateSource) {
        match source {
            ControlUpdateSource::Command => self.command = None,
            ControlUpdateSource::State => self.state = None,
            ControlUpdateSource::Passive(index) => self.passive[index] = None,
        }
    }

    async fn recv_with_passive(&mut self) -> Option<(ControlUpdateSource, Option<Result<T>>)> {
        let mut futures: Vec<(ControlUpdateSource, UpdateFuture<'_, T>)> = Vec::new();
        if let Some(command) = &mut self.command {
            futures.push((ControlUpdateSource::Command, Box::pin(command.recv())));
        }
        if let Some(state) = &mut self.state {
            futures.push((ControlUpdateSource::State, Box::pin(state.recv())));
        }
        for (index, passive) in self.passive.iter_mut().enumerate() {
            if let Some(passive) = passive {
                futures.push((
                    ControlUpdateSource::Passive(index),
                    Box::pin(passive.recv()),
                ));
            }
        }
        if futures.is_empty() {
            return None;
        }
        let start = self.next_poll % futures.len();
        let (index, update) = poll_fn(|cx| {
            for offset in 0..futures.len() {
                let index = (start + offset) % futures.len();
                if let Poll::Ready(value) = futures[index].1.as_mut().poll(cx) {
                    return Poll::Ready((index, value));
                }
            }
            Poll::Pending
        })
        .await;
        let source = futures[index].0;
        self.next_poll = index + 1;
        Some((source, update))
    }
}

impl<T: DptValue> GroupControl<T> {
    /// Pair typed addresses, which may refer to different KNX clients.
    #[must_use]
    pub fn new(command: GroupAddress<T>, state: GroupAddress<T>) -> Self {
        Self { command, state }
    }

    /// The address used for writes.
    #[must_use]
    pub fn command(&self) -> &GroupAddress<T> {
        &self.command
    }

    /// The address used for state reads and subscriptions.
    #[must_use]
    pub fn state(&self) -> &GroupAddress<T> {
        &self.state
    }

    /// Send a command and wait for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::write`].
    pub async fn write(&self, value: impl WriteValue<T>) -> Result<()> {
        self.command.write(value).await
    }

    /// Queue a command without waiting for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::enqueue_write`].
    pub async fn enqueue_write(&self, value: impl WriteValue<T>) -> Result<()> {
        self.command.enqueue_write(value).await
    }

    /// Read the state address from the bus.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::read`].
    pub async fn read(&self, timeout: Duration) -> Result<T> {
        self.state.read(timeout).await
    }

    /// Decode the latest state without sending a bus read.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::latest`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn latest(&self) -> Result<Option<T>> {
        self.state.latest()
    }

    /// Observe state address updates.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::subscribe`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn subscribe(&self) -> Result<GroupSubscription<T>> {
        self.state.subscribe()
    }

    /// Observe both command and state address updates.
    ///
    /// The subscription emits future updates, not existing cached values.
    /// A shared command and state address emits once as [`ControlUpdateSource::State`].
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::subscribe`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn subscribe_all(&self) -> Result<ControlSubscription<T>> {
        let same_binding = self.command.address == self.state.address
            && Arc::ptr_eq(
                &self.command.knx.group_registry,
                &self.state.knx.group_registry,
            );
        let command = if same_binding {
            None
        } else {
            Some(self.command.subscribe()?)
        };
        Ok(ControlSubscription {
            command,
            state: Some(self.state.subscribe()?),
            passive: Vec::new(),
            next_poll: 0,
        })
    }

    /// Observe command, state, and additional passive addresses.
    ///
    /// Passive updates are labeled with their index in `passive`. Repeated
    /// bindings emit once using their existing role or first passive index.
    /// The subscription emits future updates, not existing cached values.
    ///
    /// # Errors
    /// Returns the errors from [`GroupAddress::subscribe`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn subscribe_with(
        &self,
        passive: impl IntoIterator<Item = GroupAddress<T>>,
    ) -> Result<ControlSubscription<T>> {
        let mut subscription = self.subscribe_all()?;
        let mut seen = vec![self.command.clone(), self.state.clone()];
        for group in passive {
            let duplicate = seen.iter().any(|other| {
                other.address == group.address
                    && Arc::ptr_eq(&other.knx.group_registry, &group.knx.group_registry)
            });
            if duplicate {
                subscription.passive.push(None);
            } else {
                subscription.passive.push(Some(group.subscribe()?));
                seen.push(group);
            }
        }
        Ok(subscription)
    }
}

impl<T: DptValue> Debug for GroupAddress<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupAddress")
            .field("address", &self.address)
            .field("dpt", &self.dpt)
            .finish_non_exhaustive()
    }
}

/// Latest-value feed for one typed group address.
///
/// If several telegrams arrive between reads, only the newest value is
/// retained. Dropping the feed removes the subscription.
#[must_use = "dropping the subscription stops receiving updates"]
pub struct GroupSubscription<T: DptValue> {
    updates: tokio::sync::watch::Receiver<GroupValueUpdate>,
    value_type: PhantomData<T>,
}

impl<T: DptValue> Debug for GroupSubscription<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupSubscription")
            .field("value_type", &std::any::type_name::<T>())
            .finish_non_exhaustive()
    }
}

impl<T: DptValue> GroupSubscription<T> {
    /// Decode the latest cached value, if one has been observed.
    #[must_use]
    pub fn latest(&self) -> Option<Result<T>> {
        let value = self.updates.borrow().clone();
        value.as_deref().map(T::decode)
    }

    /// Wait for the next value update. Returns `None` when the binding closes.
    pub async fn recv(&mut self) -> Option<Result<T>> {
        self.updates.changed().await.ok()?;
        let value = self.updates.borrow_and_update().clone();
        value.as_deref().map(T::decode)
    }

    /// Wait until the cached value satisfies `predicate`.
    ///
    /// Checks the current value first, then observes updates. Updates may be
    /// coalesced, so this is suited to state rather than counting events.
    /// Returns `None` if the binding closes, or a decoding error for an
    /// invalid value.
    pub async fn wait_for(&mut self, mut predicate: impl FnMut(&T) -> bool) -> Option<Result<T>> {
        loop {
            let value = self.updates.borrow_and_update().clone();
            if let Some(value) = value.as_deref() {
                match T::decode(value) {
                    Ok(value) if predicate(&value) => return Some(Ok(value)),
                    Ok(_) => {}
                    Err(error) => return Some(Err(error)),
                }
            }
            self.updates.changed().await.ok()?;
        }
    }
}

impl<T: DptValue> GroupAddress<T> {
    /// Return the KNX group address bound to this handle.
    #[must_use]
    pub fn address(&self) -> RawGroupAddress {
        self.address
    }

    pub(super) fn client(&self) -> &Knx {
        &self.knx
    }

    /// Return the datapoint type used to encode and decode values.
    #[must_use]
    pub fn dpt(&self) -> DptType {
        self.dpt
    }

    /// Decode the most recently received value without sending a bus read.
    ///
    /// Returns `None` until a write or response has been received.
    ///
    /// # Errors
    ///
    /// Returns a DPT error if the value is invalid or this binding has changed.
    ///
    /// # Panics
    ///
    /// Panics if a group-address registry lock was poisoned.
    pub fn latest(&self) -> Result<Option<T>> {
        self.knx
            .group_registry
            .latest_value(self.address, self.dpt)?
            .as_deref()
            .map(T::decode)
            .transpose()
    }

    /// Observe incoming writes and responses for this group address.
    ///
    /// # Errors
    /// Returns a DPT error if this handle's binding was removed or changed.
    pub fn subscribe(&self) -> Result<GroupSubscription<T>> {
        Ok(GroupSubscription {
            updates: self.knx.group_registry.subscribe(self.address, self.dpt)?,
            value_type: PhantomData,
        })
    }

    /// Resolve `value` against the bound DPT and wait for transmission.
    ///
    /// On a tunnel this also waits for the cEMI confirmation. Read the value
    /// back when you need to verify a device's state.
    ///
    /// Accepts `T` itself, its plain inner value for DPTs generated by
    /// [`crate::dpt_alias`] (e.g. `bool` for `DPTSwitch`), or a human
    /// string parsed the same way [`DptType::parse`] would (`"on"`,
    /// `"23.5"`, ...). Strings can fail to parse, and plain inner values can
    /// fail validation when the DPT accepts only part of the underlying
    /// type's range. Typed values are also checked before transmission.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if `value` doesn't resolve to a valid `T` (e.g. an unparseable
    /// string), `T::validate` rejects it, the address was unregistered or
    /// rebound to a different DPT since this handle was created, or the
    /// transport/confirmation error if sending fails. Returns
    /// [`TransportError::ClientNotRunning`](crate::error::TransportError::ClientNotRunning)
    /// if the client has no sender task.
    pub async fn write(&self, value: impl WriteValue<T>) -> Result<()> {
        self.require_running()?;
        self.knx.send_tracked_job(self.write_job(value)?).await
    }

    /// Queue a typed write and return as soon as it is accepted into the queue.
    ///
    /// The DPT binding stays reserved until the queued write finishes or is discarded.
    ///
    /// # Errors
    /// Returns a DPT validation error or the queue errors from [`Knx::send_telegram`].
    pub async fn enqueue_write(&self, value: impl WriteValue<T>) -> Result<()> {
        self.knx
            .telegram_queue
            .enqueue_job(self.write_job(value)?)
            .await
    }

    /// Send a typed `GroupValueResponse` and wait for transmission.
    ///
    /// This is useful when answering a group read. The caller decides when
    /// a response is appropriate and supplies the current value.
    ///
    /// # Errors
    ///
    /// Returns the same validation, binding, and transport errors as
    /// [`Self::write`].
    pub async fn respond(&self, value: impl WriteValue<T>) -> Result<()> {
        self.require_running()?;
        self.knx.send_tracked_job(self.response_job(value)?).await
    }

    /// Queue a typed `GroupValueResponse` without waiting for transmission.
    ///
    /// The DPT binding remains reserved until the response is sent or dropped.
    ///
    /// # Errors
    ///
    /// Returns a DPT validation error or a queue error.
    pub async fn enqueue_response(&self, value: impl WriteValue<T>) -> Result<()> {
        self.knx
            .telegram_queue
            .enqueue_job(self.response_job(value)?)
            .await
    }

    fn write_job(&self, value: impl WriteValue<T>) -> Result<OutgoingTelegram> {
        let permit = self
            .knx
            .group_registry
            .reserve_write(self.address, self.dpt)?;
        let telegram = Telegram::group_write_value(self.address, value)?;
        Ok(OutgoingTelegram::typed(telegram, permit))
    }

    fn response_job(&self, value: impl WriteValue<T>) -> Result<OutgoingTelegram> {
        let permit = self
            .knx
            .group_registry
            .reserve_write(self.address, self.dpt)?;
        let telegram = Telegram::group_response_value(self.address, value)?;
        Ok(OutgoingTelegram::typed(telegram, permit))
    }

    fn require_running(&self) -> Result<()> {
        if self.knx.sending_task.is_running() {
            Ok(())
        } else {
            Err(TransportError::ClientNotRunning.into())
        }
    }

    /// Read the current value and decode it as `T`.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Knx::read_group_value`], or
    /// [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if the received payload doesn't decode as `T`, or if the address was
    /// unregistered or rebound to a different DPT since this handle was
    /// created.
    pub async fn read(&self, timeout_duration: Duration) -> Result<T> {
        self.require_running()?;
        self.check_dpt_current()?;
        let bytes = self
            .knx
            .read_group_value(self.address, timeout_duration)
            .await?;
        self.check_dpt_current()?;
        T::decode(&bytes)
    }

    /// Decode `telegram`'s payload as `T`, if `telegram` is addressed to
    /// this handle's group address.
    ///
    /// Returns `None` if `telegram` targets a different address, or carries
    /// no value (a `GroupValueRead`).
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if the payload doesn't decode as `T`, or if the address was
    /// unregistered or rebound to a different DPT since this handle was
    /// created.
    #[must_use]
    pub fn decode(&self, telegram: &Telegram) -> Option<Result<T>> {
        if telegram.destination != Address::Group(self.address) {
            return None;
        }
        if telegram.telegram_type == TelegramType::GroupValueRead {
            return None;
        }
        if let Err(e) = self.check_dpt_current() {
            return Some(Err(e));
        }
        Some(T::decode(&telegram.payload))
    }

    /// Re-check that `self.address` is still registered under `self.dpt`,
    /// so a handle whose address was unregistered and rebound to a
    /// different DPT after this handle was created stops reading/writing
    /// under the now-stale DPT.
    fn check_dpt_current(&self) -> Result<()> {
        match self.knx.group_registry.get(self.address) {
            Some(dpt) if dpt == self.dpt => Ok(()),
            Some(dpt) => Err(ProtocolError::DptError {
                dpt_type: self.dpt.number_str(),
                details: format!(
                    "group address {} was rebound to DPT {} after this handle was created for DPT {}",
                    self.address,
                    dpt.number_str(),
                    self.dpt.number_str()
                ),
            }
            .into()),
            None => Err(ProtocolError::DptError {
                dpt_type: self.dpt.number_str(),
                details: format!(
                    "group address {} is no longer registered (was DPT {})",
                    self.address,
                    self.dpt.number_str()
                ),
            }
            .into()),
        }
    }
}

impl Knx {
    /// Bind `address` to DPT `T` and return a handle for typed reads/writes.
    ///
    /// The binding is shared by [`Self::decode_group_value`] and every
    /// [`GroupAddress`] handle for the same address.
    ///
    /// ```
    /// use knust::{Knx, GroupAddress};
    /// use knust::protocol::dpt::DPTSwitch;
    ///
    /// fn light(knx: &Knx) -> knust::Result<GroupAddress<DPTSwitch>> {
    ///     knx.group_address("1/2/3".parse()?)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if `address` is already bound to a different DPT.
    pub fn group_address<T: DptValue>(&self, address: RawGroupAddress) -> Result<GroupAddress<T>> {
        let dpt = T::dpt_type()?;
        self.register_group_address_dyn(address, dpt)?;
        Ok(GroupAddress {
            address,
            dpt,
            knx: self.clone(),
            _dpt_value: PhantomData,
        })
    }

    /// Bind `address` to `dpt` without a compile-time `T`.
    ///
    /// Prefer [`Self::group_address`] when the DPT is known in code; this
    /// is for callers where it's only known at runtime — bulk-loading
    /// bindings from an ETS export (using `parse_ets_csv` with the `ets` feature),
    /// or a bus monitor that wants [`Self::decode_group_value`] to work for
    /// addresses it discovers dynamically.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if `address` is already bound to a *different* DPT.
    ///
    /// # Panics
    ///
    /// Panics if a group-address registry or binding lock was poisoned.
    pub fn register_group_address_dyn(&self, address: RawGroupAddress, dpt: DptType) -> Result<()> {
        self.group_registry.register(address, dpt)
    }

    /// Register every group address from a parsed ETS CSV export
    /// (`crate::config::parse_ets_csv`) into this bus's registry in one
    /// call.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// on the first address already bound to a *different* DPT (by an
    /// earlier import, or a [`Self::group_address`] call). The entire
    /// input is validated before any new binding is installed. Repeated
    /// addresses must have the same DPT.
    ///
    /// # Panics
    ///
    /// Panics if a group-address registry or binding lock was poisoned.
    #[cfg(feature = "ets")]
    pub fn register_group_addresses_from_ets<'config>(
        &self,
        configs: impl IntoIterator<
            Item = (
                &'config RawGroupAddress,
                &'config crate::config::GroupAddressConfig,
            ),
        >,
    ) -> Result<()> {
        let mut bindings = std::collections::HashMap::new();
        for (&address, config) in configs {
            if let Some(previous) = bindings.insert(address, config.dpt)
                && previous != config.dpt
            {
                return Err(ProtocolError::DptError {
                    dpt_type: config.dpt.number_str(),
                    details: format!("group address {address} appears with conflicting DPTs"),
                }
                .into());
            }
        }
        self.group_registry.register_batch(bindings)
    }

    /// The DPT `address` is bound to, if it was registered via
    /// [`Self::group_address`] or [`Self::register_group_address_dyn`].
    #[must_use]
    pub fn group_address_dpt(&self, address: RawGroupAddress) -> Option<DptType> {
        self.group_registry.get(address)
    }

    /// Snapshot every group address currently bound to a DPT. Order is
    /// unspecified.
    #[must_use]
    pub fn registered_group_addresses(&self) -> Vec<GroupAddressBinding> {
        self.group_registry.entries()
    }

    /// Configure the refresh of `address`: if no real value is observed for
    /// it within the TTL, the background refresh task sends a
    /// `GroupValueRead` for it, at most once per TTL.
    ///
    /// `config` sets the TTL and, optionally, the answer timeout and a
    /// listener. The listener gets one
    /// [`RefreshEvent`](crate::protocol::dpt::RefreshEvent) per refresh
    /// read: answered by a value in time, or not answered.
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use knust::protocol::dpt::{RefreshConfig, RefreshOutcome};
    /// # fn demo(knx: &knust::Knx, address: knust::protocol::address::RawGroupAddress) -> knust::Result<()> {
    /// knx.set_group_address_refresh(
    ///     address,
    ///     RefreshConfig::new(Duration::from_secs(900)).on_event(|event| {
    ///         if let RefreshOutcome::Unanswered { in_a_row } = event.outcome {
    ///             eprintln!("{} did not answer ({in_a_row} in a row)", event.address);
    ///         }
    ///     }),
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The refresh task only runs once [`Self::start`] has been called; if
    /// `start()` hasn't run yet, this still records the TTL (it'll take
    /// effect once `start()` runs) but logs a warning, since it's easy to
    /// otherwise assume the refresh is already active.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if `address` isn't registered — see [`Self::group_address`] or
    /// [`Self::register_group_address_dyn`].
    ///
    /// # Panics
    ///
    /// Panics if a group-address registry or binding lock was poisoned.
    pub fn set_group_address_refresh(
        &self,
        address: RawGroupAddress,
        config: RefreshConfig,
    ) -> Result<()> {
        self.group_registry.set_refresh(address, Some(config))?;
        if !self.refresh_task.is_running() {
            log_application!(
                LogLevel::Warn,
                "set_group_address_refresh({}) configured before Knx::start() — refresh won't run until start() is called",
                address
            );
        }
        Ok(())
    }

    /// Stop refreshing `address` — undoes [`Self::set_group_address_refresh`].
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
    /// if `address` isn't registered.
    pub fn clear_group_address_refresh(&self, address: RawGroupAddress) -> Result<()> {
        self.group_registry.set_refresh(address, None)
    }

    /// Snapshot of `address`'s DPT, refresh TTL, and last known value — the
    /// last real `GroupValueWrite`/`GroupValueResponse` observed for it, if
    /// any. This is a local, synchronous read; it never touches the bus.
    /// Compare [`Self::read_group_value`], which always round-trips.
    #[must_use]
    pub fn group_address_state(&self, address: RawGroupAddress) -> Option<GroupAddressState> {
        self.group_registry.state(address)
    }

    /// Remove `address`'s DPT binding, if any, returning the DPT it was
    /// bound to.
    ///
    /// `address` becomes free to register under a *different* DPT.
    /// [`Self::group_address_dpt`]/[`Self::decode_group_value`] stop
    /// resolving it until it's registered again, and existing
    /// [`GroupAddress`] handles for `address` re-check the registry on
    /// every use — they start erroring once unregistered, and error rather
    /// than silently using their original DPT if `address` is rebound to a
    /// different one.
    ///
    /// # Errors
    /// Returns a DPT error while a typed write is queued or in flight.
    pub fn unregister_group_address(&self, address: RawGroupAddress) -> Result<Option<DptType>> {
        self.group_registry.unregister(address)
    }

    /// Decode an incoming telegram's payload using the DPT bound to its
    /// destination address.
    ///
    /// Returns `None` if `telegram` isn't a group telegram, carries no value
    /// (a `GroupValueRead`), or its address hasn't been registered. This is
    /// the generic counterpart to [`GroupAddress::decode`]
    /// for callers (e.g. a bus monitor) that see telegrams for addresses
    /// they don't hold a specific handle for.
    #[must_use]
    pub fn decode_group_value<'telegram>(
        &self,
        telegram: &'telegram Telegram,
    ) -> Option<Result<DptView<'telegram>>> {
        let Address::Group(address) = telegram.destination else {
            return None;
        };
        if telegram.telegram_type == TelegramType::GroupValueRead {
            return None;
        }
        let dpt = self.group_registry.get(address)?;
        Some(dpt.decode_ref(&telegram.payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::dpt::{DPTScaling, DPTSwitch};
    use crate::transport::ConnectionType;

    #[tokio::test]
    async fn typed_latest_reads_the_shared_cache_and_rejects_stale_bindings() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/3".parse().expect("group address");
        let switch = knx
            .group_address::<DPTSwitch>(address)
            .expect("bind switch");
        assert!(switch.latest().expect("initial value").is_none());
        knx.group_registry.record_seen(address, &[1]);
        assert!(
            switch
                .latest()
                .expect("read cache")
                .expect("cached value")
                .value()
        );
        knx.group_registry.record_seen(address, &[2]);
        assert!(switch.latest().is_err());
        knx.unregister_group_address(address)
            .expect("remove switch");
        assert!(switch.latest().is_err());
        knx.group_address::<DPTScaling>(address)
            .expect("bind scaling");
        assert!(switch.latest().is_err());
        assert!(knx.telegram_queue.is_empty().await);
    }

    #[tokio::test]
    async fn typed_responses_preserve_encoding_and_binding_until_sent() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/3".parse().expect("group address");
        let switch = knx
            .group_address::<DPTSwitch>(address)
            .expect("bind switch");
        assert!(matches!(
            switch.respond(true).await,
            Err(crate::error::KnxError::Transport(
                TransportError::ClientNotRunning
            ))
        ));
        assert!(switch.enqueue_response("invalid").await.is_err());
        assert!(knx.telegram_queue.is_empty().await);

        switch.enqueue_response(true).await.expect("queue response");
        assert!(knx.unregister_group_address(address).is_err());
        let (job, _) = knx
            .telegram_queue
            .dequeue_outgoing_job()
            .await
            .expect("queued response");
        assert_eq!(job.telegram.destination, Address::Group(address));
        assert_eq!(job.telegram.telegram_type, TelegramType::GroupValueResponse);
        assert_eq!(job.telegram.encode_apdu(), [0x41]);
        assert!(knx.unregister_group_address(address).is_err());
        drop(job);
        assert_eq!(
            knx.unregister_group_address(address)
                .expect("remove switch"),
            Some(DptType::Switch)
        );

        let scaling = knx
            .group_address::<DPTScaling>(address)
            .expect("bind scaling");
        assert!(switch.enqueue_response(false).await.is_err());
        scaling
            .enqueue_response(50_u8)
            .await
            .expect("queue scaling response");
        let response = knx
            .telegram_queue
            .dequeue_outgoing()
            .await
            .expect("queued response");
        assert_eq!(response.encode_apdu(), [0x40, 50]);
        knx.stop().await;
    }

    #[tokio::test]
    async fn a_queued_typed_write_blocks_rebinding_until_discarded() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("Knx::builder() .connection_type(ConnectionType:... should succeed");
        let address = "1/2/3".parse().expect("\"1/2/3\".parse() should succeed");
        let switch = knx
            .group_address::<DPTSwitch>(address)
            .expect("knx.group_address::<DPTSwitch>(address) should succeed");
        switch
            .enqueue_write(true)
            .await
            .expect("switch.enqueue_write(true).await should succeed");
        assert!(knx.unregister_group_address(address).is_err());
        knx.stop().await;
        assert_eq!(
            knx.unregister_group_address(address)
                .expect("knx.unregister_group_address(address) should succeed"),
            Some(DptType::Switch)
        );
        knx.group_address::<DPTScaling>(address)
            .expect("knx.group_address::<DPTScaling>(address) should succeed");
        assert!(switch.enqueue_write(false).await.is_err());
    }

    #[tokio::test]
    async fn control_sends_commands_and_observes_state_separately() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/3".parse().expect("command address");
        let state = "1/2/4".parse().expect("state address");
        let control = GroupControl::new(
            knx.group_address::<DPTSwitch>(command).expect("command"),
            knx.group_address::<DPTSwitch>(state).expect("state"),
        );
        let mut updates = control.subscribe().expect("subscribe");
        control.enqueue_write(true).await.expect("queue command");
        let (job, _) = knx
            .telegram_queue
            .dequeue_outgoing_job()
            .await
            .expect("command");
        assert_eq!(job.telegram.destination, Address::Group(command));
        assert_eq!(job.telegram.encode_apdu(), [0x81]);
        assert!(control.latest().expect("state").is_none());
        knx.group_registry.record_seen(command, &[1]);
        assert!(control.latest().expect("state").is_none());
        knx.group_registry.record_seen(state, &[0]);
        assert!(!control.latest().expect("state").expect("value").value());
        assert!(
            !updates
                .recv()
                .await
                .expect("update")
                .expect("valid")
                .value()
        );
        drop(job);
        knx.unregister_group_address(state).expect("unbind state");
        assert!(control.latest().is_err());
        assert!(updates.recv().await.is_none());
        knx.stop().await;
    }

    #[tokio::test]
    async fn control_subscription_tracks_both_addresses_and_closes_independently() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/3".parse().expect("command address");
        let state = "1/2/4".parse().expect("state address");
        let control = GroupControl::new(
            knx.group_address::<DPTSwitch>(command).expect("command"),
            knx.group_address::<DPTSwitch>(state).expect("state"),
        );
        let mut updates = control.subscribe_all().expect("subscribe");
        knx.group_registry.record_seen(command, &[1]);
        let (source, value) = updates.recv().await.expect("command update");
        assert_eq!(source, ControlUpdateSource::Command);
        assert!(value.expect("valid").value());
        knx.unregister_group_address(command)
            .expect("unbind command");
        knx.group_registry.record_seen(state, &[0]);
        let (source, value) = updates.recv().await.expect("state update");
        assert_eq!(source, ControlUpdateSource::State);
        assert!(!value.expect("valid").value());
        knx.group_registry.record_seen(state, &[2]);
        assert!(updates.recv().await.expect("invalid update").1.is_err());
        knx.unregister_group_address(state).expect("unbind state");
        assert!(updates.recv().await.is_none());
    }

    #[tokio::test]
    async fn shared_control_address_produces_one_update() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/3".parse().expect("address");
        let group = knx.group_address::<DPTSwitch>(address).expect("bind");
        let mut updates = GroupControl::new(group.clone(), group)
            .subscribe_all()
            .expect("subscribe");
        knx.group_registry.record_seen(address, &[1]);
        let (source, value) = updates.recv().await.expect("update");
        assert_eq!(source, ControlUpdateSource::State);
        assert!(value.expect("valid").value());
        knx.unregister_group_address(address).expect("unbind");
        assert!(updates.recv().await.is_none());
    }

    #[tokio::test]
    async fn control_subscription_keeps_same_address_on_different_clients() {
        let first = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("first client");
        let second = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("second client");
        let address = "1/2/3".parse().expect("address");
        let control = GroupControl::new(
            first.group_address::<DPTSwitch>(address).expect("command"),
            second.group_address::<DPTSwitch>(address).expect("state"),
        );
        let mut updates = control.subscribe_all().expect("subscribe");
        first.group_registry.record_seen(address, &[1]);
        assert_eq!(
            updates.recv().await.expect("command update").0,
            ControlUpdateSource::Command
        );
        second.group_registry.record_seen(address, &[0]);
        assert_eq!(
            updates.recv().await.expect("state update").0,
            ControlUpdateSource::State
        );
    }

    #[tokio::test]
    async fn control_subscription_tracks_and_deduplicates_passive_addresses() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/1".parse().expect("command address");
        let state = "1/2/2".parse().expect("state address");
        let first = "1/2/3".parse().expect("first passive address");
        let second = "1/2/4".parse().expect("second passive address");
        let command_group = knx.group_address::<DPTSwitch>(command).expect("command");
        let state_group = knx.group_address::<DPTSwitch>(state).expect("state");
        let first_group = knx
            .group_address::<DPTSwitch>(first)
            .expect("first passive");
        let second_group = knx
            .group_address::<DPTSwitch>(second)
            .expect("second passive");
        let control = GroupControl::new(command_group.clone(), state_group);
        let mut updates = control
            .subscribe_with([
                command_group,
                first_group.clone(),
                first_group,
                second_group,
            ])
            .expect("subscribe");
        assert!(
            tokio::time::timeout(Duration::from_millis(5), updates.recv())
                .await
                .is_err()
        );
        knx.group_registry.record_seen(first, &[1]);
        assert_eq!(
            updates.recv().await.expect("first update").0,
            ControlUpdateSource::Passive(1)
        );
        knx.unregister_group_address(first).expect("unbind first");
        knx.group_registry.record_seen(second, &[0]);
        assert_eq!(
            updates.recv().await.expect("second update").0,
            ControlUpdateSource::Passive(3)
        );
        knx.group_registry.record_seen(command, &[1]);
        assert_eq!(
            updates.recv().await.expect("command update").0,
            ControlUpdateSource::Command
        );
        knx.group_registry.record_seen(state, &[1]);
        knx.group_registry.record_seen(second, &[1]);
        let first_source = updates.recv().await.expect("first ready update").0;
        let second_source = updates.recv().await.expect("second ready update").0;
        assert_ne!(first_source, second_source);
        assert!(matches!(
            first_source,
            ControlUpdateSource::State | ControlUpdateSource::Passive(3)
        ));
        assert!(matches!(
            second_source,
            ControlUpdateSource::State | ControlUpdateSource::Passive(3)
        ));
        for address in [command, state, second] {
            knx.unregister_group_address(address).expect("unbind");
        }
        assert!(updates.recv().await.is_none());
    }

    #[tokio::test]
    async fn control_changes_deduplicates_values_and_preserves_state_on_errors() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/1".parse().expect("command address");
        let state = "1/2/2".parse().expect("state address");
        let passive = "1/2/3".parse().expect("passive address");
        let control = GroupControl::new(
            knx.group_address::<DPTSwitch>(command).expect("command"),
            knx.group_address::<DPTSwitch>(state).expect("state"),
        );
        let passive_group = knx.group_address::<DPTSwitch>(passive).expect("passive");
        knx.group_registry.record_seen(state, &[1]);
        let mut changes = control
            .subscribe_with([passive_group])
            .expect("subscribe")
            .changes(control.latest().expect("initial"));
        assert!(changes.current().expect("initial value").value());
        knx.group_registry.record_seen(command, &[1]);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), changes.recv())
                .await
                .is_err()
        );
        knx.group_registry.record_seen(passive, &[0]);
        let (source, value) = changes.recv().await.expect("change");
        assert_eq!(source, ControlUpdateSource::Passive(0));
        assert!(!value.expect("valid").value());
        knx.group_registry.record_seen(state, &[2]);
        assert!(changes.recv().await.expect("invalid").1.is_err());
        assert!(!changes.current().expect("preserved value").value());
        for address in [command, state, passive] {
            knx.unregister_group_address(address).expect("unbind");
        }
        assert!(changes.recv().await.is_none());
    }

    #[tokio::test]
    async fn control_changes_initializes_from_first_update() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/1".parse().expect("address");
        let group = knx.group_address::<DPTSwitch>(address).expect("group");
        let mut changes = GroupControl::new(group.clone(), group)
            .subscribe_all()
            .expect("subscribe")
            .changes(None);
        assert!(changes.current().is_none());
        knx.group_registry.record_seen(address, &[0]);
        assert!(
            !changes
                .recv()
                .await
                .expect("change")
                .1
                .expect("valid")
                .value()
        );
        assert!(!changes.current().expect("current").value());
    }

    #[tokio::test]
    async fn subscription_wait_for_checks_state_and_handles_errors_and_closure() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/3".parse().expect("group address");
        let switch = knx
            .group_address::<DPTSwitch>(address)
            .expect("bind switch");
        let mut subscription = switch.subscribe().expect("subscribe");
        knx.group_registry.record_seen(address, &[1]);
        assert!(
            subscription
                .wait_for(DPTSwitch::value)
                .await
                .expect("value")
                .expect("valid")
                .value()
        );

        let waiting = tokio::spawn(async move {
            let result = subscription.wait_for(|value| !value.value()).await;
            (subscription, result)
        });
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished());
        knx.group_registry.record_seen(address, &[0]);
        let (mut subscription, result) = waiting.await.expect("wait task");
        assert!(!result.expect("value").expect("valid").value());

        knx.group_registry.record_seen(address, &[2]);
        assert!(
            subscription
                .wait_for(|_| true)
                .await
                .expect("value")
                .is_err()
        );
        knx.group_registry.record_seen(address, &[0]);
        knx.unregister_group_address(address).expect("unbind");
        assert!(subscription.wait_for(|_| false).await.is_none());
    }

    #[tokio::test]
    async fn typed_subscription_coalesces_values_and_closes_when_unregistered() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("Knx::builder() .connection_type(ConnectionType:... should succeed");
        let address = "1/2/3".parse().expect("\"1/2/3\".parse() should succeed");
        let switch = knx
            .group_address::<DPTSwitch>(address)
            .expect("knx.group_address::<DPTSwitch>(address) should succeed");
        let mut subscription = switch
            .subscribe()
            .expect("switch.subscribe() should succeed");
        assert!(subscription.latest().is_none());
        knx.group_registry.record_seen(address, &[0]);
        knx.group_registry.record_seen(address, &[1]);
        assert!(
            subscription
                .recv()
                .await
                .expect("test value should be available")
                .expect("awaited result should succeed")
                .value()
        );
        assert!(
            subscription
                .latest()
                .expect("subscription.latest() should succeed")
                .expect("test value should be available")
                .value()
        );

        knx.unregister_group_address(address)
            .expect("knx.unregister_group_address(address) should succeed");
        knx.group_address::<DPTScaling>(address)
            .expect("knx.group_address::<DPTScaling>(address) should succeed");
        assert!(subscription.recv().await.is_none());
        assert!(switch.subscribe().is_err());
    }
}
