//! Typed switch control using separate command and feedback addresses.

use super::callbacks::{OutgoingTelegrams, TelegramCallbackFn, TelegramFilter};
use super::{ControlChanges, ControlUpdateSource, GroupAddress, GroupControl, ReadCallbackGuard};
use crate::error::Result;
use crate::protocol::dpt::DPTSwitch;
use crate::protocol::{Telegram, TelegramType};
use std::sync::{Arc, Weak};
use std::time::Duration;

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
}

impl Switch {
    /// Create a switch from typed command and feedback addresses.
    #[must_use]
    pub fn new(control: GroupControl<DPTSwitch>, inverted: bool) -> Self {
        Self { control, inverted }
    }

    /// Send a command and wait for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::write`].
    pub async fn set(&self, on: bool) -> Result<()> {
        self.control.write(on ^ self.inverted).await
    }

    /// Queue a command without waiting for transmission.
    ///
    /// # Errors
    /// Returns the errors from [`GroupControl::enqueue_write`].
    pub async fn enqueue(&self, on: bool) -> Result<()> {
        self.control.enqueue_write(on ^ self.inverted).await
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

    /// Answer incoming reads on the command address with cached feedback.
    ///
    /// No response is sent until feedback is available. The returned guard
    /// controls the registration; dropping it disables future responses.
    /// A callback already in progress may still queue a response.
    pub async fn enable_read_responses(&self) -> SwitchReadResponder {
        let switch = Arc::new(self.clone());
        let client = self.control.command().client();
        let callback = SwitchReadCallback {
            switch: Arc::downgrade(&switch),
        };
        let handle = client
            .register_telegram_callback_filtered(
                callback,
                TelegramFilter::GroupAddresses(vec![self.control.command().address()]),
                OutgoingTelegrams::Exclude,
            )
            .await;
        SwitchReadResponder {
            switch,
            guard: ReadCallbackGuard {
                handler: client.event_handler.clone(),
                handle: Some(handle),
            },
        }
    }
}

struct SwitchReadCallback {
    switch: Weak<Switch>,
}

#[async_trait::async_trait]
impl TelegramCallbackFn for SwitchReadCallback {
    async fn call(&self, telegram: &Telegram) {
        if telegram.telegram_type != TelegramType::GroupValueRead {
            return;
        }
        let Some(switch) = self.switch.upgrade() else {
            return;
        };
        match switch.state() {
            Ok(Some(on)) => {
                if let Err(error) = switch
                    .control
                    .command()
                    .enqueue_response(on ^ switch.inverted)
                    .await
                {
                    log::warn!("Could not queue switch read response: {error}");
                }
            }
            Ok(None) => {}
            Err(error) => log::warn!("Could not read switch feedback: {error}"),
        }
    }
}

/// Keeps a switch read responder registered while it is held.
#[must_use = "dropping the guard disables the responder"]
pub struct SwitchReadResponder {
    switch: Arc<Switch>,
    guard: ReadCallbackGuard,
}

impl SwitchReadResponder {
    /// Unregister the responder and wait for removal from the callback list.
    ///
    /// A callback already in progress may still queue a response.
    pub async fn close(mut self) -> bool {
        let Some(handle) = self.guard.handle else {
            return false;
        };
        let removed = self.guard.handler.unregister_callback(handle).await;
        self.guard.handle = None;
        removed
    }
}

impl std::fmt::Debug for SwitchReadResponder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SwitchReadResponder")
            .field("switch", &self.switch)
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
            TelegramType::GroupValueRead,
            Vec::new(),
        ))
        .await;
        knx.test_notify_telegram_received(&Telegram::received(
            source,
            command,
            TelegramType::GroupValueWrite,
            vec![0],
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
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);
        knx.group_registry.record_seen(feedback, &[1]);

        assert!(responder.close().await);
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);
        let responder = switch.enable_read_responses().await;
        drop(responder);
        knx.test_notify_telegram_received(&read).await;
        assert!(knx.telegram_queue.is_empty().await);
    }
}
