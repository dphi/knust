//! Typed switch control using separate command and feedback addresses.

use super::callbacks::{OutgoingTelegrams, TelegramCallbackFn, TelegramFilter};
use super::{
    ControlChanges, ControlUpdateSource, GroupAddress, GroupControl, Knx, ReadCallbackGuard,
};
use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::{DPTSwitch, DptValue};
use crate::protocol::{Address, RawGroupAddress, Telegram, TelegramType};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// A switch with optional inversion of its KNX value.
///
/// Commands use the control's command address. State reads use its feedback
/// address. Sending a command does not assume the device changed state.
///
/// ```
/// use knust::{GroupControl, Knx, Switch};
/// use knust::protocol::dpt::DPTSwitch;
///
/// fn light(knx: &Knx) -> knust::Result<Switch> {
///     let command = knx.group_address::<DPTSwitch>("1/2/1".parse()?)?;
///     let feedback = knx.group_address::<DPTSwitch>("1/2/2".parse()?)?;
///     Ok(Switch::new(GroupControl::new(command, feedback), false))
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Switch {
    control: GroupControl<DPTSwitch>,
    inverted: bool,
    activity: watch::Sender<Option<bool>>,
}

impl Switch {
    /// Create a switch from typed command and feedback addresses.
    #[must_use]
    pub fn new(control: GroupControl<DPTSwitch>, inverted: bool) -> Self {
        Self {
            control,
            inverted,
            activity: watch::channel(None).0,
        }
    }

    /// Send a command and wait for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::write`].
    pub async fn set(&self, on: bool) -> Result<()> {
        self.control.write(on ^ self.inverted).await?;
        self.activity.send_replace(Some(on));
        Ok(())
    }

    /// Queue a command without waiting for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::enqueue_write`].
    pub async fn enqueue(&self, on: bool) -> Result<()> {
        self.control.enqueue_write(on ^ self.inverted).await?;
        self.activity.send_replace(Some(on));
        Ok(())
    }

    /// Read the feedback address and return its logical state.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::read`].
    pub async fn read(&self, timeout: Duration) -> Result<bool> {
        Ok(self.control.read(timeout).await?.value() ^ self.inverted)
    }

    /// Return the most recently received feedback state, without a bus read.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::latest`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn state(&self) -> Result<Option<bool>> {
        Ok(self
            .control
            .latest()?
            .map(|value| value.value() ^ self.inverted))
    }

    /// Observe distinct values from command, feedback, and passive addresses.
    ///
    /// The initial value comes from cached feedback. Changes from passive and
    /// command addresses are tracked by the returned subscription, not by
    /// [`Self::state`]. Updates can be coalesced and are not globally ordered.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::subscribe_with`] or
    /// [`GroupControl::latest`].
    ///
    /// # Panics
    /// Panics if a group-address registry lock was poisoned.
    pub fn subscribe(
        &self,
        passive: impl IntoIterator<Item = GroupAddress<DPTSwitch>>,
    ) -> Result<SwitchChanges> {
        let updates = self.control.subscribe_with(passive)?;
        Ok(SwitchChanges {
            changes: updates.changes(self.control.latest()?),
            inverted: self.inverted,
        })
    }

    /// Answer incoming reads on the command address with the last known value.
    ///
    /// Command and feedback writes and responses update the value. No response
    /// is sent before a valid value is known. The returned guard controls the
    /// registration; a callback already in progress may still queue a response.
    /// Local writes are observed only if received back from the bus.
    ///
    /// # Panics
    /// Panics if a group-address registry or responder lock was poisoned.
    pub async fn enable_read_responses(&self) -> SwitchReadResponder {
        self.enable_read_responses_with_passive([]).await
    }

    /// Answer reads using command, feedback, and passive address updates.
    ///
    /// Passive addresses may use different clients. Invalid updates leave the
    /// last valid value unchanged. Repeated bindings are observed once.
    ///
    /// # Panics
    /// Panics if a group-address registry or responder lock was poisoned.
    pub async fn enable_read_responses_with_passive(
        &self,
        passive: impl IntoIterator<Item = GroupAddress<DPTSwitch>>,
    ) -> SwitchReadResponder {
        let groups = [self.control.command().clone(), self.control.state().clone()]
            .into_iter()
            .chain(passive)
            .collect::<Vec<_>>();
        let state = Arc::new(SwitchResponderState {
            switch: self.clone(),
            groups,
            current: Mutex::new(None),
        });
        let mut guards = Vec::new();
        for entry in group_clients(&state.groups) {
            let reads = entry.indices.contains(&0);
            let handle = entry
                .client
                .register_telegram_callback_filtered(
                    SwitchReadCallback {
                        state: Arc::downgrade(&state),
                        indices: entry.indices,
                        reads,
                    },
                    TelegramFilter::GroupAddresses(entry.addresses),
                    OutgoingTelegrams::Exclude,
                )
                .await;
            guards.push(ReadCallbackGuard {
                handler: entry.client.event_handler.clone(),
                handle: Some(handle),
            });
        }
        for group in &state.groups {
            if let Some(snapshot) = group.client().group_address_state(group.address())
                && snapshot.dpt == group.dpt()
                && let (Some(seen), Some(payload)) = (snapshot.last_seen, snapshot.last_seen_value)
                && let Ok(value) = DPTSwitch::decode(&payload)
            {
                state.record(seen, value);
            }
        }
        SwitchReadResponder { state, guards }
    }

    /// Turn the switch off after an on-write has remained active for `delay`.
    ///
    /// Incoming writes to the command or feedback address and writes through
    /// this switch are observed. A new on-write restarts the delay; an
    /// off-write cancels it. Passive addresses are not observed. Dropping the
    /// guard cancels the timer; an off-write already queued may still be sent.
    /// Writes sent through other local handles are only observed if received
    /// back from the bus. Failed automatic writes are logged.
    /// An [`Self::enqueue`] starts the timer when queued, before transmission.
    ///
    /// # Errors
    /// Returns an error if `delay` cannot be represented by the runtime clock.
    pub async fn enable_auto_off(&self, delay: Duration) -> Result<SwitchAutoOff> {
        self.enable_auto_off_with_passive(delay, []).await
    }

    /// Enable auto-off while also observing writes to passive addresses.
    ///
    /// The timer and write behavior match [`Self::enable_auto_off`]. Passive
    /// addresses may use different clients. Repeated bindings are observed once.
    ///
    /// # Errors
    /// Returns an error if `delay` cannot be represented by the runtime clock.
    pub async fn enable_auto_off_with_passive(
        &self,
        delay: Duration,
        passive: impl IntoIterator<Item = GroupAddress<DPTSwitch>>,
    ) -> Result<SwitchAutoOff> {
        if tokio::time::Instant::now().checked_add(delay).is_none() {
            return Err(ProtocolError::InvalidFrame {
                details: "Switch auto-off delay exceeds the runtime clock range".to_owned(),
            }
            .into());
        }
        let activity = self.activity.subscribe();
        let switch = Arc::new(self.clone());
        let groups = Arc::new(
            [self.control.command().clone(), self.control.state().clone()]
                .into_iter()
                .chain(passive)
                .collect::<Vec<_>>(),
        );
        let mut guards = Vec::new();
        for entry in group_clients(&groups) {
            guards.push(register_auto_off_callback(&switch, &groups, entry).await);
        }
        let task = tokio::spawn(run_auto_off(activity, Arc::downgrade(&switch), delay));
        Ok(SwitchAutoOff {
            switch,
            groups,
            guards,
            task,
        })
    }
}

struct SwitchAutoOffCallback {
    switch: Weak<Switch>,
    groups: Weak<Vec<GroupAddress<DPTSwitch>>>,
    indices: Vec<usize>,
}

struct SwitchClientGroups {
    client: Knx,
    addresses: Vec<RawGroupAddress>,
    indices: Vec<usize>,
}

fn group_clients(groups: &[GroupAddress<DPTSwitch>]) -> Vec<SwitchClientGroups> {
    let mut clients: Vec<SwitchClientGroups> = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let client = group.client();
        if let Some(entry) = clients
            .iter_mut()
            .find(|entry| Arc::ptr_eq(&entry.client.event_handler, &client.event_handler))
        {
            if !entry.addresses.contains(&group.address()) {
                entry.addresses.push(group.address());
                entry.indices.push(index);
            }
        } else {
            clients.push(SwitchClientGroups {
                client: client.clone(),
                addresses: vec![group.address()],
                indices: vec![index],
            });
        }
    }
    clients
}

#[async_trait::async_trait]
impl TelegramCallbackFn for SwitchAutoOffCallback {
    async fn call(&self, telegram: &Telegram) {
        if telegram.telegram_type != TelegramType::GroupValueWrite {
            return;
        }
        let Some(switch) = self.switch.upgrade() else {
            return;
        };
        let Some(groups) = self.groups.upgrade() else {
            return;
        };
        let value = self
            .indices
            .iter()
            .filter_map(|index| groups.get(*index))
            .find_map(|group| group.decode(telegram));
        match value {
            Some(Ok(value)) => {
                switch
                    .activity
                    .send_replace(Some(value.value() ^ switch.inverted));
            }
            Some(Err(error)) => log::warn!("Could not decode switch auto-off update: {error}"),
            None => {}
        }
    }
}

async fn register_auto_off_callback(
    switch: &Arc<Switch>,
    groups: &Arc<Vec<GroupAddress<DPTSwitch>>>,
    entry: SwitchClientGroups,
) -> ReadCallbackGuard {
    let handle = entry
        .client
        .register_telegram_callback_filtered(
            SwitchAutoOffCallback {
                switch: Arc::downgrade(switch),
                groups: Arc::downgrade(groups),
                indices: entry.indices,
            },
            TelegramFilter::GroupAddresses(entry.addresses),
            OutgoingTelegrams::Exclude,
        )
        .await;
    ReadCallbackGuard {
        handler: entry.client.event_handler.clone(),
        handle: Some(handle),
    }
}

async fn run_auto_off(
    mut activity: watch::Receiver<Option<bool>>,
    switch: Weak<Switch>,
    delay: Duration,
) {
    loop {
        if activity.changed().await.is_err() {
            return;
        }
        if *activity.borrow_and_update() != Some(true) {
            continue;
        }
        loop {
            let Some(deadline) = tokio::time::Instant::now().checked_add(delay) else {
                log::warn!("Switch auto-off delay exceeds the runtime clock range");
                break;
            };
            tokio::select! {
                biased;
                changed = activity.changed() => {
                    if changed.is_err() { return; }
                    if *activity.borrow_and_update() != Some(true) { break; }
                }
                () = tokio::time::sleep_until(deadline) => {
                    let Some(switch) = switch.upgrade() else { return; };
                    tokio::select! {
                        biased;
                        changed = activity.changed() => {
                            if changed.is_err() { return; }
                            if *activity.borrow_and_update() == Some(true) { continue; }
                        }
                        result = switch.enqueue(false) => {
                            if let Err(error) = result {
                                log::warn!("Could not queue switch auto-off: {error}");
                            }
                        }
                    }
                    break;
                }
            }
        }
    }
}

/// Keeps an automatic switch timer active while it is held.
#[must_use = "dropping the guard cancels the timer"]
pub struct SwitchAutoOff {
    switch: Arc<Switch>,
    groups: Arc<Vec<GroupAddress<DPTSwitch>>>,
    guards: Vec<ReadCallbackGuard>,
    task: JoinHandle<()>,
}

impl SwitchAutoOff {
    /// Cancel the timer and wait for callback removal.
    ///
    /// An off-write already queued may still be sent.
    pub async fn close(mut self) {
        self.task.abort();
        for guard in &mut self.guards {
            if let Some(handle) = guard.handle {
                guard.handler.unregister_callback(handle).await;
                guard.handle = None;
            }
        }
    }
}

impl Drop for SwitchAutoOff {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl std::fmt::Debug for SwitchAutoOff {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SwitchAutoOff")
            .field("switch", &self.switch)
            .field("groups", &self.groups)
            .finish_non_exhaustive()
    }
}

struct SwitchReadCallback {
    state: Weak<SwitchResponderState>,
    indices: Vec<usize>,
    reads: bool,
}

struct SwitchResponderState {
    switch: Switch,
    groups: Vec<GroupAddress<DPTSwitch>>,
    current: Mutex<Option<(Instant, DPTSwitch)>>,
}

impl SwitchResponderState {
    fn record(&self, seen: Instant, value: DPTSwitch) {
        let mut current = self.current.lock().expect("switch responder lock poisoned");
        if current
            .as_ref()
            .is_none_or(|(previous, _)| seen >= *previous)
        {
            *current = Some((seen, value));
        }
    }
}

#[async_trait::async_trait]
impl TelegramCallbackFn for SwitchReadCallback {
    async fn call(&self, telegram: &Telegram) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        if matches!(
            telegram.telegram_type,
            TelegramType::GroupValueWrite | TelegramType::GroupValueResponse
        ) {
            let value = self
                .indices
                .iter()
                .filter_map(|index| state.groups.get(*index))
                .find_map(|group| group.decode(telegram));
            match value {
                Some(Ok(value)) => state.record(Instant::now(), value),
                Some(Err(error)) => log::warn!("Could not decode switch update: {error}"),
                None => {}
            }
            return;
        }
        if !self.reads
            || telegram.telegram_type != TelegramType::GroupValueRead
            || telegram.destination != Address::Group(state.switch.control.command().address())
        {
            return;
        }
        let value = state
            .current
            .lock()
            .expect("switch responder lock poisoned")
            .as_ref()
            .map(|(_, value)| value.clone());
        if let Some(value) = value
            && let Err(error) = state.switch.control.command().enqueue_response(value).await
        {
            log::warn!("Could not queue switch read response: {error}");
        }
    }
}

/// Keeps a switch read responder registered while it is held.
#[must_use = "dropping the guard disables the responder"]
pub struct SwitchReadResponder {
    state: Arc<SwitchResponderState>,
    guards: Vec<ReadCallbackGuard>,
}

impl SwitchReadResponder {
    /// Unregister the responder and wait for removal from the callback list.
    ///
    /// A callback already in progress may still queue a response.
    pub async fn close(mut self) -> bool {
        let mut removed = true;
        for guard in &mut self.guards {
            if let Some(handle) = guard.handle {
                removed &= guard.handler.unregister_callback(handle).await;
                guard.handle = None;
            }
        }
        removed
    }
}

impl std::fmt::Debug for SwitchReadResponder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SwitchReadResponder")
            .field("switch", &self.state.switch)
            .finish_non_exhaustive()
    }
}

/// A switch subscription that yields logical changes as it is polled.
#[derive(Debug)]
pub struct SwitchChanges {
    changes: ControlChanges<DPTSwitch>,
    inverted: bool,
}

impl SwitchChanges {
    /// Return the last logical state observed by this subscription.
    #[must_use]
    pub fn current(&self) -> Option<bool> {
        self.changes
            .current()
            .map(|value| value.value() ^ self.inverted)
    }

    /// Wait for a distinct state or a decoding error.
    ///
    /// Returns `None` when all subscribed addresses have closed.
    pub async fn recv(&mut self) -> Option<(ControlUpdateSource, Result<bool>)> {
        let (source, result) = self.changes.recv().await?;
        Some((source, result.map(|value| value.value() ^ self.inverted)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConnectionType;
    use crate::client::Knx;
    use crate::protocol::{Address, IndividualAddress};

    #[tokio::test]
    async fn switch_inverts_commands_and_tracks_feedback_and_passive_changes() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/1".parse().expect("command address");
        let feedback = "1/2/2".parse().expect("feedback address");
        let passive = "1/2/3".parse().expect("passive address");
        let switch = Switch::new(
            GroupControl::new(
                knx.group_address::<DPTSwitch>(command).expect("command"),
                knx.group_address::<DPTSwitch>(feedback).expect("feedback"),
            ),
            true,
        );
        assert!(switch.state().expect("state").is_none());
        knx.group_registry.record_seen(feedback, &[0]);
        assert_eq!(switch.state().expect("state"), Some(true));
        let mut changes = switch
            .subscribe([knx.group_address::<DPTSwitch>(passive).expect("passive")])
            .expect("subscribe");
        assert_eq!(changes.current(), Some(true));

        switch.enqueue(true).await.expect("queue command");
        let (job, _) = knx
            .telegram_queue
            .dequeue_outgoing_job()
            .await
            .expect("command");
        assert_eq!(job.telegram.destination, Address::Group(command));
        assert_eq!(job.telegram.encode_apdu(), [0x80]);
        knx.group_registry.record_seen(passive, &[1]);
        let (source, value) = changes.recv().await.expect("change");
        assert_eq!(source, ControlUpdateSource::Passive(0));
        assert!(!value.expect("valid state"));
        assert_eq!(changes.current(), Some(false));
        assert_eq!(switch.state().expect("feedback unchanged"), Some(true));
        drop(job);
        for address in [command, feedback, passive] {
            knx.unregister_group_address(address).expect("unbind");
        }
        assert!(changes.recv().await.is_none());
    }

    #[tokio::test]
    async fn switch_propagates_invalid_feedback_without_losing_state() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/1".parse().expect("address");
        let group = knx.group_address::<DPTSwitch>(address).expect("group");
        let switch = Switch::new(GroupControl::new(group.clone(), group), false);
        knx.group_registry.record_seen(address, &[0]);
        let mut changes = switch.subscribe([]).expect("subscribe");
        assert_eq!(changes.current(), Some(false));
        switch.enqueue(true).await.expect("queue command");
        let (job, _) = knx
            .telegram_queue
            .dequeue_outgoing_job()
            .await
            .expect("command");
        assert_eq!(job.telegram.encode_apdu(), [0x81]);
        knx.group_registry.record_seen(address, &[2]);
        assert!(switch.state().is_err());
        assert!(changes.recv().await.expect("update").1.is_err());
        assert_eq!(changes.current(), Some(false));
        knx.group_registry.record_seen(address, &[1]);
        assert!(
            changes
                .recv()
                .await
                .expect("change")
                .1
                .expect("valid state")
        );
        assert_eq!(switch.state().expect("state"), Some(true));
    }

    #[tokio::test]
    async fn switch_read_responder_uses_feedback_and_stops_when_closed() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let command = "1/2/1".parse().expect("command address");
        let feedback = "1/2/2".parse().expect("feedback address");
        let switch = Switch::new(
            GroupControl::new(
                knx.group_address::<DPTSwitch>(command).expect("command"),
                knx.group_address::<DPTSwitch>(feedback).expect("feedback"),
            ),
            true,
        );
        let responder = switch.enable_read_responses().await;
        let source = IndividualAddress::new(1, 1, 1);
        let read = Telegram::received(source, command, TelegramType::GroupValueRead, Vec::new());
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);

        knx.group_registry.record_seen(feedback, &[1]);
        knx.test_notify_telegram_received(&Telegram::received(
            source,
            feedback,
            TelegramType::GroupValueWrite,
            vec![1],
        ))
        .await;
        knx.test_notify_telegram_received(&Telegram::received(
            source,
            feedback,
            TelegramType::GroupValueRead,
            Vec::new(),
        ))
        .await;
        knx.test_notify_telegram_received(&Telegram::received(
            source,
            command,
            TelegramType::GroupValueWrite,
            vec![1],
        ))
        .await;
        assert!(knx.telegram_queue.is_empty().await);
        knx.test_notify_telegram_received(&read).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(2),
            knx.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("response timeout")
        .expect("response");
        assert_eq!(job.telegram.destination, Address::Group(command));
        assert_eq!(job.telegram.telegram_type, TelegramType::GroupValueResponse);
        assert_eq!(job.telegram.encode_apdu(), [0x41]);
        drop(job);

        knx.test_notify_telegram_received(&Telegram::group_read(command))
            .await;
        assert!(knx.telegram_queue.is_empty().await);
        knx.group_registry.record_seen(feedback, &[2]);
        knx.test_notify_telegram_received(&Telegram::received(
            source,
            feedback,
            TelegramType::GroupValueWrite,
            vec![2],
        ))
        .await;
        knx.test_notify_telegram_received(&read).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(2),
            knx.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("response timeout")
        .expect("response");
        assert_eq!(job.telegram.encode_apdu(), [0x41]);
        drop(job);
        knx.group_registry.record_seen(feedback, &[1]);

        assert!(responder.close().await);
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);
        let responder = switch.enable_read_responses().await;
        drop(responder);
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);
    }

    #[tokio::test]
    async fn switch_read_responder_tracks_valid_passive_updates_across_clients() {
        let command_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("command client");
        let passive_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("passive client");
        let command = "1/2/1".parse().expect("command address");
        let feedback = "1/2/2".parse().expect("feedback address");
        let passive = "1/2/3".parse().expect("passive address");
        let switch = Switch::new(
            GroupControl::new(
                command_client
                    .group_address::<DPTSwitch>(command)
                    .expect("command"),
                command_client
                    .group_address::<DPTSwitch>(feedback)
                    .expect("feedback"),
            ),
            true,
        );
        let passive_group = passive_client
            .group_address::<DPTSwitch>(passive)
            .expect("passive");
        passive_client.group_registry.record_seen(passive, &[0]);
        let responder = switch
            .enable_read_responses_with_passive([passive_group.clone(), passive_group])
            .await;
        assert_eq!(command_client.total_callback_count().await, 1);
        assert_eq!(passive_client.total_callback_count().await, 1);
        let source = IndividualAddress::new(1, 1, 1);
        let read = Telegram::received(source, command, TelegramType::GroupValueRead, Vec::new());
        command_client.test_notify_telegram_received(&read).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(2),
            command_client.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("response timeout")
        .expect("response");
        assert_eq!(job.telegram.encode_apdu(), [0x40]);
        drop(job);

        let feedback_update =
            Telegram::received(source, feedback, TelegramType::GroupValueWrite, vec![1]);
        command_client
            .test_notify_telegram_received(&feedback_update)
            .await;
        command_client.test_notify_telegram_received(&read).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(2),
            command_client.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("response timeout")
        .expect("response");
        assert_eq!(job.telegram.encode_apdu(), [0x41]);
        drop(job);

        let passive_update =
            Telegram::received(source, passive, TelegramType::GroupValueResponse, vec![0]);
        passive_client
            .test_notify_telegram_received(&passive_update)
            .await;
        let invalid = Telegram::received(source, passive, TelegramType::GroupValueWrite, vec![2]);
        passive_client.test_notify_telegram_received(&invalid).await;
        command_client.test_notify_telegram_received(&read).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(2),
            command_client.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("response timeout")
        .expect("response");
        assert_eq!(job.telegram.encode_apdu(), [0x40]);
        drop(job);
        assert!(responder.close().await);
        assert_eq!(command_client.total_callback_count().await, 0);
        assert_eq!(passive_client.total_callback_count().await, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn switch_auto_off_restarts_cancels_and_stops() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/1".parse().expect("address");
        let group = knx.group_address::<DPTSwitch>(address).expect("group");
        let switch = Switch::new(GroupControl::new(group.clone(), group), false);
        let guard = switch
            .enable_auto_off(Duration::from_secs(10))
            .await
            .expect("enable");
        switch.enqueue(true).await.expect("queue on");
        let (job, _) = knx.telegram_queue.dequeue_outgoing_job().await.expect("on");
        assert_eq!(job.telegram.encode_apdu(), [0x81]);
        drop(job);
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(9)).await;
        switch.enqueue(true).await.expect("queue another on");
        let (job, _) = knx.telegram_queue.dequeue_outgoing_job().await.expect("on");
        drop(job);
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(9)).await;
        tokio::task::yield_now().await;
        assert!(knx.telegram_queue.is_empty().await);
        tokio::time::advance(Duration::from_secs(1)).await;
        tokio::task::yield_now().await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(1),
            knx.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("automatic off timeout")
        .expect("automatic off");
        assert_eq!(job.telegram.encode_apdu(), [0x80]);
        drop(job);

        switch.enqueue(true).await.expect("queue on");
        let (job, _) = knx.telegram_queue.dequeue_outgoing_job().await.expect("on");
        drop(job);
        tokio::task::yield_now().await;
        switch.enqueue(false).await.expect("queue off");
        let (job, _) = knx
            .telegram_queue
            .dequeue_outgoing_job()
            .await
            .expect("off");
        drop(job);
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(11)).await;
        tokio::task::yield_now().await;
        assert!(knx.telegram_queue.is_empty().await);

        let incoming = Telegram::received(
            IndividualAddress::new(1, 1, 1),
            address,
            TelegramType::GroupValueWrite,
            vec![1],
        );
        let response = Telegram::received(
            IndividualAddress::new(1, 1, 1),
            address,
            TelegramType::GroupValueResponse,
            vec![1],
        );
        knx.test_notify_telegram_received(&response).await;
        tokio::time::advance(Duration::from_secs(11)).await;
        assert!(knx.telegram_queue.is_empty().await);
        knx.test_notify_telegram_received(&incoming).await;
        tokio::task::yield_now().await;
        let off = Telegram::received(
            IndividualAddress::new(1, 1, 1),
            address,
            TelegramType::GroupValueWrite,
            vec![0],
        );
        knx.test_notify_telegram_received(&off).await;
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(11)).await;
        assert!(knx.telegram_queue.is_empty().await);
        knx.test_notify_telegram_received(&incoming).await;
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(10)).await;
        tokio::task::yield_now().await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(1),
            knx.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("automatic off timeout")
        .expect("automatic off");
        assert_eq!(job.telegram.encode_apdu(), [0x80]);
        drop(job);
        guard.close().await;
        knx.test_notify_telegram_received(&incoming).await;
        tokio::time::advance(Duration::from_secs(11)).await;
        assert!(knx.telegram_queue.is_empty().await);
    }

    #[tokio::test(start_paused = true)]
    async fn switch_auto_off_observes_feedback_on_another_client() {
        let command_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("command client");
        let state_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("state client");
        let command = "1/2/1".parse().expect("command address");
        let state = "1/2/2".parse().expect("state address");
        let switch = Switch::new(
            GroupControl::new(
                command_client
                    .group_address::<DPTSwitch>(command)
                    .expect("command"),
                state_client
                    .group_address::<DPTSwitch>(state)
                    .expect("state"),
            ),
            true,
        );
        let guard = switch
            .enable_auto_off(Duration::from_secs(5))
            .await
            .expect("enable");
        let incoming = Telegram::received(
            IndividualAddress::new(1, 1, 1),
            state,
            TelegramType::GroupValueWrite,
            vec![0],
        );
        state_client.test_notify_telegram_received(&incoming).await;
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(5)).await;
        tokio::task::yield_now().await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(1),
            command_client.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("automatic off timeout")
        .expect("off");
        assert_eq!(job.telegram.destination, Address::Group(command));
        assert_eq!(job.telegram.encode_apdu(), [0x81]);
        drop(job);
        state_client.test_notify_telegram_received(&incoming).await;
        tokio::task::yield_now().await;
        drop(guard);
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(command_client.telegram_queue.is_empty().await);
        state_client.test_notify_telegram_received(&incoming).await;
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(command_client.telegram_queue.is_empty().await);
    }

    #[tokio::test(start_paused = true)]
    async fn switch_auto_off_observes_passive_addresses_across_clients() {
        use crate::protocol::dpt::DPTScaling;

        let command_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("command client");
        let passive_client = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("passive client");
        let address = "1/2/1".parse().expect("address");
        let command = command_client
            .group_address::<DPTSwitch>(address)
            .expect("command");
        let passive = passive_client
            .group_address::<DPTSwitch>(address)
            .expect("passive");
        let switch = Switch::new(GroupControl::new(command.clone(), command.clone()), false);
        let guard = switch
            .enable_auto_off_with_passive(
                Duration::from_secs(5),
                [command, passive.clone(), passive],
            )
            .await
            .expect("enable");
        assert_eq!(command_client.total_callback_count().await, 1);
        assert_eq!(passive_client.total_callback_count().await, 1);
        let source = IndividualAddress::new(1, 1, 1);
        let response =
            Telegram::received(source, address, TelegramType::GroupValueResponse, vec![1]);
        passive_client
            .test_notify_telegram_received(&response)
            .await;
        let invalid = Telegram::received(source, address, TelegramType::GroupValueWrite, vec![2]);
        passive_client.test_notify_telegram_received(&invalid).await;
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(command_client.telegram_queue.is_empty().await);

        let incoming = Telegram::received(source, address, TelegramType::GroupValueWrite, vec![1]);
        passive_client
            .test_notify_telegram_received(&incoming)
            .await;
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(5)).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(1),
            command_client.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("automatic off timeout")
        .expect("automatic off");
        assert_eq!(job.telegram.destination, Address::Group(address));
        assert_eq!(job.telegram.encode_apdu(), [0x80]);
        drop(job);
        passive_client
            .unregister_group_address(address)
            .expect("unbind passive");
        passive_client
            .group_address::<DPTScaling>(address)
            .expect("rebind passive");
        passive_client
            .test_notify_telegram_received(&incoming)
            .await;
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(command_client.telegram_queue.is_empty().await);
        guard.close().await;
        assert_eq!(command_client.total_callback_count().await, 0);
        assert_eq!(passive_client.total_callback_count().await, 0);
        passive_client
            .test_notify_telegram_received(&incoming)
            .await;
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(command_client.telegram_queue.is_empty().await);
    }

    #[tokio::test(start_paused = true)]
    async fn switch_auto_off_restarts_while_an_off_write_waits_for_the_queue() {
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .build()
            .await
            .expect("build client");
        let address = "1/2/1".parse().expect("address");
        let group = knx.group_address::<DPTSwitch>(address).expect("group");
        let switch = Switch::new(GroupControl::new(group.clone(), group), false);
        let _guard = switch
            .enable_auto_off(Duration::from_secs(5))
            .await
            .expect("enable");
        switch.enqueue(true).await.expect("queue on");
        let (job, _) = knx.telegram_queue.dequeue_outgoing_job().await.expect("on");
        drop(job);
        tokio::task::yield_now().await;
        knx.telegram_queue
            .while_locked(async {
                tokio::time::advance(Duration::from_secs(5)).await;
                tokio::task::yield_now().await;
                let incoming = Telegram::received(
                    IndividualAddress::new(1, 1, 1),
                    address,
                    TelegramType::GroupValueWrite,
                    vec![1],
                );
                knx.test_notify_telegram_received(&incoming).await;
                tokio::task::yield_now().await;
            })
            .await;
        assert!(knx.telegram_queue.is_empty().await);
        tokio::time::advance(Duration::from_secs(4)).await;
        tokio::task::yield_now().await;
        assert!(knx.telegram_queue.is_empty().await);
        tokio::time::advance(Duration::from_secs(1)).await;
        let (job, _) = tokio::time::timeout(
            Duration::from_secs(1),
            knx.telegram_queue.dequeue_outgoing_job(),
        )
        .await
        .expect("automatic off timeout")
        .expect("automatic off");
        assert_eq!(job.telegram.encode_apdu(), [0x80]);
    }
}
