//! Background tasks of [`Knx`]: receiving, processing, sending, connection control and refresh.

use crate::client::callbacks::{ConnectionState, EventHandler};
use crate::error::{ConfigurationError, DeviceError, KnxError, Result, TransportError};
use crate::log_application;
use crate::logging::LogLevel;
use crate::protocol::Address;
#[cfg(feature = "dpt")]
use crate::protocol::Priority;
use crate::protocol::cemi::CemiFrame;
#[cfg(feature = "dpt")]
use crate::protocol::dpt::GroupAddressRegistry;
use crate::protocol::knxip::KnxIpFrame;
#[cfg(feature = "dpt")]
use crate::protocol::{Telegram, TelegramType};
use crate::transport::telegram_queue::SendReceipt;
use crate::transport::{Connection, ConnectionConfig, Tunnel};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::Knx;
use super::{
    ActiveConnection, CEMI_CONFIRMATION_TIMEOUT, CemiConfirmationSlot, ConnectionControlEvent,
    ConnectionControlMessage, ConnectionLifecycle, PendingCemiConfirmation, TaskSlot,
};

impl Knx {
    /// Start the group-address refresh task.
    ///
    /// Each tick, sends at most one `GroupValueRead` — for whichever
    /// registered address has gone longest without a refresh attempt among
    /// those past their configured TTL (see [`Self::set_group_address_refresh`]).
    /// Paced at one per second and tagged [`Priority::Low`] so a
    /// large stale backlog (e.g. right after startup) trickles out instead
    /// of bursting onto the bus or crowding out real application traffic —
    /// the existing priority queue and rate limiter in
    /// [`TelegramQueue`] take care of the rest.
    #[cfg(feature = "dpt")]
    pub(super) async fn start_group_refresh_task(&self) -> Result<()> {
        let shutdown_flag = self.shutdown_flag.clone();
        let group_registry = self.group_registry.clone();
        let knx = self.clone();

        let handle = tokio::spawn(async move {
            log_application!(LogLevel::Info, "Group address refresh task started");

            loop {
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }

                tokio::time::sleep(Duration::from_secs(1)).await;

                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }

                let now = std::time::Instant::now();
                group_registry.expire_unanswered(now);
                if let Some(address) = group_registry.next_stale(now) {
                    let mut read_telegram = Telegram::group_read(address);
                    read_telegram.priority = Priority::Low;

                    match knx.send_telegram(&read_telegram).await {
                        Ok(()) => group_registry.record_tried(address),
                        Err(e) => {
                            log_application!(
                                LogLevel::Warn,
                                "Failed to send refresh GroupValueRead for {}: {}",
                                address,
                                e
                            );
                        }
                    }
                }
            }

            log_application!(LogLevel::Info, "Group address refresh task stopped");
        });

        self.refresh_task.replace(handle);

        Ok(())
    }

    /// Start the connection control task that handles disconnect/reconnect events
    /// Following Python implementation pattern for `tunnel_lost` handling
    pub(super) async fn start_connection_control_task(&self) -> Result<()> {
        use crate::protocol::knxip::{DisconnectResponse, KnxIpFrame, ServiceType};

        let shutdown_flag = self.shutdown_flag.clone();
        let auto_reconnect = self.config.auto_reconnect;
        let config = self.config.clone();
        let connection_arc = self.connection.clone();
        let lifecycle = self.connection_lifecycle.clone();
        let event_handler = self.event_handler.clone();
        let reconnect_task = self.reconnect_task.clone();

        // Take the receiver from the stored field
        let mut control_rx = self.control_rx.write().await.take().ok_or_else(|| {
            KnxError::Configuration(ConfigurationError::ValidationError {
                details: "Control receiver already taken".to_string(),
            })
        })?;

        log_application!(LogLevel::Debug, "Starting connection control task");

        let handle = tokio::spawn(async move {
            log_application!(
                LogLevel::Info,
                "Connection control task started (auto_reconnect={})",
                auto_reconnect
            );

            loop {
                tokio::select! {
                    // Check for control events
                    Some(message) = control_rx.recv() => {
                        let connection = message.connection;
                        let is_current = connection_arc
                            .borrow()
                            .as_ref()
                            .is_some_and(|current| Arc::ptr_eq(current, &connection));
                        if !is_current {
                            continue;
                        }
                        match message.event {
                            ConnectionControlEvent::SendDisconnectResponse { channel_id } => {
                                log_application!(
                                    LogLevel::Debug,
                                    "Sending DisconnectResponse for channel {}",
                                    channel_id
                                );

                                // Create and send DisconnectResponse
                                let response = DisconnectResponse::new(
                                    channel_id,
                                    DisconnectResponse::STATUS_OK,
                                );
                                let response_body = response.serialize();
                                let response_frame = KnxIpFrame::new(
                                    ServiceType::DisconnectResponse,
                                    response_body,
                                );
                                let response_data = response_frame.serialize();

                                if let Err(e) = connection.send(&response_data).await {
                                    log_application!(
                                        LogLevel::Warn,
                                        "Failed to send DisconnectResponse: {}",
                                        e
                                    );
                                } else {
                                    log_application!(
                                        LogLevel::Info,
                                        "DisconnectResponse sent for channel {}",
                                        channel_id
                                    );
                                }
                            }
                            ConnectionControlEvent::TunnelLost { channel_id, reason } => {
                                let generation = {
                                    let mut lifecycle = lifecycle
                                        .lock()
                                        .expect("connection lifecycle lock poisoned");
                                    let removed = connection_arc.send_if_modified(|active| {
                                        if active
                                            .as_ref()
                                            .is_some_and(|current| Arc::ptr_eq(current, &connection))
                                        {
                                            *active = None;
                                            true
                                        } else {
                                            false
                                        }
                                    });
                                    if !removed {
                                        continue;
                                    }
                                    lifecycle.state = ConnectionState::Disconnected;
                                    lifecycle.generation
                                };
                                log_application!(
                                    LogLevel::Warn,
                                    "Tunnel lost for channel {}: {}",
                                    channel_id,
                                    reason
                                );

                                // Notify callbacks
                                event_handler
                                    .notify_connection_state_changed(ConnectionState::Disconnected)
                                    .await;

                                if let Err(e) = connection.close().await {
                                    log_application!(
                                        LogLevel::Warn,
                                        "Failed to close connection: {}",
                                        e
                                    );
                                }

                                let current = lifecycle
                                    .lock()
                                    .expect("connection lifecycle lock poisoned");
                                if auto_reconnect
                                    && current.generation == generation
                                    && !shutdown_flag.load(Ordering::SeqCst)
                                    && connection_arc.borrow().is_none()
                                {
                                    log_application!(
                                        LogLevel::Info,
                                        "Auto-reconnect enabled, starting reconnection task"
                                    );

                                    // Check if reconnection is already in progress
                                    if reconnect_task.is_running() {
                                        log_application!(
                                            LogLevel::Debug,
                                            "Reconnection already in progress"
                                        );
                                    } else {
                                        // Start reconnection task (following Python pattern)
                                        let reconnect_handle = Self::start_reconnection_task(
                                            config.clone(),
                                            connection_arc.clone(),
                                            lifecycle.clone(),
                                            event_handler.clone(),
                                            generation,
                                            shutdown_flag.clone(),
                                        );

                                        reconnect_task.replace(reconnect_handle);
                                        log_application!(
                                            LogLevel::Debug,
                                            "Reconnection task started"
                                        );
                                    }
                                } else {
                                    log_application!(
                                        LogLevel::Warn,
                                        "Auto-reconnect disabled, tunnel connection closed"
                                    );
                                }
                            }
                        }
                    }
                    // Check shutdown flag periodically
                    () = tokio::time::sleep(Duration::from_millis(100)) => {
                        if shutdown_flag.load(Ordering::SeqCst) {
                            log_application!(
                                LogLevel::Info,
                                "Shutdown flag set, stopping connection control task"
                            );
                            break;
                        }
                    }
                }
            }

            log_application!(LogLevel::Info, "Connection control task stopped");
        });

        // Store the task handle
        self.control_task.replace(handle);

        Ok(())
    }

    pub(super) fn start_reconnection_task(
        config: ConnectionConfig,
        connection_arc: ActiveConnection,
        lifecycle: Arc<StdMutex<ConnectionLifecycle>>,
        event_handler: Arc<EventHandler>,
        generation: u64,
        shutdown_flag: Arc<AtomicBool>,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            let backoff = &config.reconnect_backoff;
            let mut delay_ms = backoff.initial_delay_ms;
            // `max_attempts == 0` retries until connected or shut down.
            let unlimited = backoff.max_attempts == 0;
            let mut attempt: u32 = 0;
            loop {
                attempt = attempt.saturating_add(1);
                if !unlimited && attempt > backoff.max_attempts {
                    break;
                }
                if shutdown_flag.load(Ordering::SeqCst)
                    || lifecycle
                        .lock()
                        .expect("connection lifecycle lock poisoned")
                        .generation
                        != generation
                {
                    break;
                }
                match Self::create_connection(&config).await {
                    Ok(connection) => {
                        let installed = {
                            let mut lifecycle = lifecycle
                                .lock()
                                .expect("connection lifecycle lock poisoned");
                            if lifecycle.generation == generation
                                && !shutdown_flag.load(Ordering::SeqCst)
                            {
                                lifecycle.state = ConnectionState::Connected;
                                connection_arc.send_replace(Some(connection.clone()));
                                true
                            } else {
                                false
                            }
                        };
                        if installed {
                            event_handler
                                .notify_connection_state_changed(ConnectionState::Connected)
                                .await;
                        } else {
                            let _ = connection.close().await;
                        }
                        return;
                    }
                    Err(error) => {
                        log_application!(
                            LogLevel::Warn,
                            "Reconnect attempt {} failed: {}",
                            attempt,
                            error
                        );
                    }
                }
                if unlimited || attempt < backoff.max_attempts {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    delay_ms =
                        ((delay_ms as f64 * backoff.multiplier) as u64).min(backoff.max_delay_ms);
                }
            }
        })
    }

    pub(super) async fn start_telegram_receiving_task(&self) -> Result<()> {
        let mut active = self.connection.subscribe();
        let shutdown_flag = self.receiving_stop.clone();
        let telegram_queue = self.telegram_queue.clone();
        let control_tx = self.control_tx.clone();
        let receive_limiter = self.receive_limiter.clone();
        let pending_cemi_confirmation = self.pending_cemi_confirmation.clone();
        #[cfg(feature = "secure")]
        let data_secure_keyring = self.data_secure_keyring.clone();
        let handle = tokio::spawn(async move {
            let mut heartbeat: Option<(
                Arc<dyn Connection>,
                crate::transport::tunnel::HeartbeatHandle,
            )> = None;
            while !shutdown_flag.load(Ordering::SeqCst) {
                let connection = active.borrow_and_update().clone();
                let Some(connection) = connection else {
                    heartbeat = None;
                    tokio::select! {
                        _ = active.changed() => {}
                        () = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                    continue;
                };
                if heartbeat
                    .as_ref()
                    .is_none_or(|(current, _)| !Arc::ptr_eq(current, &connection))
                {
                    heartbeat = connection
                        .clone()
                        .start_heartbeat("knust".to_string())
                        .map(|handle| (connection.clone(), handle));
                }
                let heartbeat_lost = heartbeat.as_ref().map(|(_, handle)| handle.lost());
                let channel_id = connection
                    .as_any()
                    .downcast_ref::<Tunnel>()
                    .map(Tunnel::channel_id);

                if connection
                    .as_any()
                    .downcast_ref::<Tunnel>()
                    .is_some_and(Tunnel::receive_sequence_gap_expired)
                {
                    let _ = control_tx
                        .send(ConnectionControlMessage {
                            event: ConnectionControlEvent::TunnelLost {
                                channel_id: channel_id.unwrap_or(0),
                                reason: "Tunnelling receive sequence gap timed out".to_string(),
                            },
                            connection: connection.clone(),
                        })
                        .await;
                    tokio::select! {
                        _ = active.changed() => {}
                        () = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                    continue;
                }

                tokio::select! {
                    () = async {
                        match heartbeat_lost.as_ref() {
                            Some(lost) => lost.notified().await,
                            None => std::future::pending().await,
                        }
                    } => {
                        let _ = control_tx.send(ConnectionControlMessage {
                            event: ConnectionControlEvent::TunnelLost {
                                channel_id: channel_id.unwrap_or(0),
                                reason: "ConnectionState heartbeat failed".to_string(),
                            },
                            connection: connection.clone(),
                        }).await;
                    }
                    _ = active.changed() => {}
                    () = tokio::time::sleep(Duration::from_millis(100)) => {}
                    received = connection.recv() => {
                        let is_current = active.borrow().as_ref()
                            .is_some_and(|current| Arc::ptr_eq(current, &connection));
                        if !is_current { continue; }
                        match received {
                            Ok(frame_data) => {
                                if let Some(tunnel) = connection.as_any().downcast_ref::<Tunnel>()
                                    && let Ok(frame) = KnxIpFrame::parse(&frame_data)
                                    && tunnel.router().dispatch(frame).is_none()
                                {
                                    continue;
                                }
                                if let Err(error) = Self::handle_incoming_frame(
                                    &frame_data, &telegram_queue, &control_tx, channel_id,
                                    &connection, receive_limiter.as_deref(),
                                    Some(&pending_cemi_confirmation),
                                    #[cfg(feature = "secure")] &data_secure_keyring,
                                ).await {
                                    log_application!(
                                        LogLevel::Warn,
                                        "Failed to handle incoming frame: {}",
                                        error
                                    );
                                }
                            }
                            Err(error) => {
                                let _ = control_tx.send(ConnectionControlMessage {
                                    event: ConnectionControlEvent::TunnelLost {
                                        channel_id: channel_id.unwrap_or(0),
                                        reason: error.to_string(),
                                    },
                                    connection: connection.clone(),
                                }).await;
                                // Avoid spinning on EOF while control handles this generation.
                                tokio::select! {
                                    _ = active.changed() => {}
                                    () = tokio::time::sleep(Duration::from_millis(100)) => {}
                                }
                            }
                        }
                    }
                }
            }
        });
        self.receiving_task.replace(handle);
        Ok(())
    }

    /// If `telegram` is a real `GroupValueWrite`/`GroupValueResponse` for a
    /// group address, record it as this bus's last known value for that
    /// address (see [`Self::group_address_state`]). No-op for anything else
    /// — a `GroupValueRead` carries no value, and an unregistered address
    /// has nothing to record it in.
    #[cfg(feature = "dpt")]
    pub(super) fn record_group_value_if_present(
        group_registry: &GroupAddressRegistry,
        telegram: &Telegram,
    ) {
        if let Address::Group(addr) = telegram.destination
            && matches!(
                telegram.telegram_type,
                TelegramType::GroupValueWrite | TelegramType::GroupValueResponse
            )
        {
            group_registry.record_seen(addr, &telegram.payload);
        }
    }

    /// Start the telegram processing task that processes from the queue
    pub(super) async fn start_telegram_processing_task(&self) -> Result<()> {
        let shutdown_flag = self.shutdown_flag.clone();
        let event_handler = self.event_handler.clone();
        let telegram_queue = self.telegram_queue.clone();
        #[cfg(feature = "dpt")]
        let group_registry = self.group_registry.clone();

        log_application!(LogLevel::Debug, "Starting telegram processing task");

        let handle = tokio::spawn(async move {
            log_application!(LogLevel::Info, "Telegram processing task started");
            let mut process_count = 0u64;

            loop {
                // Check shutdown flag
                if shutdown_flag.load(Ordering::SeqCst) && telegram_queue.is_empty().await {
                    log_application!(
                        LogLevel::Info,
                        "Shutdown flag set and queue empty, stopping telegram processing (processed {} telegrams)",
                        process_count
                    );
                    break;
                }

                // Dequeue incoming telegram for processing
                if let Some(telegram) = telegram_queue.dequeue_incoming().await {
                    process_count += 1;

                    log_application!(
                        LogLevel::Debug,
                        "Processing telegram #{}: {} -> {}",
                        process_count,
                        telegram.source,
                        match &telegram.destination {
                            Address::Group(addr) => addr.to_string(),
                            Address::Individual(addr) => addr.to_string(),
                        }
                    );

                    #[cfg(feature = "dpt")]
                    Self::record_group_value_if_present(&group_registry, &telegram);

                    // Notify telegram callbacks
                    event_handler.notify_telegram_received(&telegram).await;

                    log_application!(
                        LogLevel::Trace,
                        "Successfully processed telegram #{}",
                        process_count
                    );
                } else {
                    // Queue is closed and empty, exit
                    log_application!(
                        LogLevel::Debug,
                        "Telegram queue closed, stopping processing task"
                    );
                    break;
                }
            }

            log_application!(
                LogLevel::Info,
                "Telegram processing task stopped (total processed: {})",
                process_count
            );
        });

        // Store the task handle
        self.processing_task.replace(handle);

        Ok(())
    }

    /// Start the telegram sending task that sends outgoing telegrams
    pub(super) fn start_telegram_sending_task(&self) -> JoinHandle<()> {
        let mut active = self.connection.subscribe();
        let control_tx = self.control_tx.clone();
        let shutdown_flag = self.shutdown_flag.clone();
        let telegram_queue = self.telegram_queue.clone();
        let pending_cemi_confirmation = self.pending_cemi_confirmation.clone();
        #[cfg(feature = "secure")]
        let data_secure_keyring = self.data_secure_keyring.clone();
        #[cfg(feature = "secure")]
        let data_secure_sequence = self.data_secure_sequence.clone();
        let fallback_address = self.config.individual_address;

        log_application!(LogLevel::Debug, "Starting telegram sending task");

        tokio::spawn(async move {
            log_application!(LogLevel::Info, "Telegram sending task started");
            let mut send_count = 0u64;

            loop {
                // Check shutdown flag
                if shutdown_flag.load(Ordering::SeqCst) && telegram_queue.is_empty().await {
                    log_application!(
                        LogLevel::Info,
                        "Shutdown flag set and queue empty, stopping telegram sending (sent {} telegrams)",
                        send_count
                    );
                    break;
                }

                // Dequeue outgoing telegram for sending
                if let Some((mut job, enqueued_at)) = telegram_queue.dequeue_outgoing_job().await {
                    let mut receipt = job.receipt.take();
                    if receipt.as_ref().is_some_and(SendReceipt::is_closed) {
                        continue;
                    }
                    let max_age = telegram_queue.max_outgoing_age();
                    let acquired = tokio::time::timeout(
                        max_age.saturating_sub(enqueued_at.elapsed()),
                        async {
                            telegram_queue.acquire_send_token().await;
                            loop {
                                if let Some(connection) = active.borrow_and_update().clone() {
                                    break Some(connection);
                                }
                                if shutdown_flag.load(Ordering::SeqCst)
                                    || receipt.as_ref().is_some_and(SendReceipt::is_closed)
                                {
                                    break None;
                                }
                                tokio::select! {
                                    _ = active.changed() => {}
                                    () = tokio::time::sleep(Duration::from_millis(100)) => {}
                                }
                            }
                        },
                    )
                    .await;
                    let connection = match acquired {
                        Ok(Some(connection)) if enqueued_at.elapsed() < max_age => connection,
                        Ok(None) => continue,
                        _ => {
                            drop(job);
                            if let Some(receipt) = receipt {
                                let _ = receipt
                                    .completed
                                    .send(Err(telegram_queue.outgoing_timeout_error()));
                            }
                            log_application!(
                                LogLevel::Warn,
                                "Outgoing telegram expired while waiting to send"
                            );
                            continue;
                        }
                    };
                    if receipt.as_ref().is_some_and(SendReceipt::is_closed) {
                        continue;
                    }
                    let telegram = &mut job.telegram;
                    telegram.source = Self::active_individual_address(
                        Some(connection.as_ref()),
                        fallback_address,
                    );

                    send_count += 1;

                    log_application!(
                        LogLevel::Debug,
                        "Sending telegram #{}: {} -> {} (priority: {:?})",
                        send_count,
                        telegram.source,
                        match &telegram.destination {
                            Address::Group(addr) => addr.to_string(),
                            Address::Individual(addr) => addr.to_string(),
                        },
                        telegram.priority
                    );

                    #[cfg(feature = "secure")]
                    let frame_result = Self::build_outgoing_frame_with_security(
                        telegram,
                        connection.as_ref(),
                        &data_secure_keyring,
                        &data_secure_sequence,
                    )
                    .await;
                    #[cfg(not(feature = "secure"))]
                    let frame_result =
                        Self::build_outgoing_frame_for_connection(telegram, connection.as_ref());
                    let frame_was_built = frame_result.is_ok();
                    let result = match frame_result {
                        Ok(frame_data) => {
                            Self::send_telegram_frame_with_confirmation(
                                connection.as_ref(),
                                &frame_data,
                                2,
                                &mut receipt,
                                &pending_cemi_confirmation,
                            )
                            .await
                        }
                        Err(error) => Err(error),
                    };
                    if frame_was_built
                        && let Err(error) = &result
                        && !Self::is_cemi_confirmation_error(error)
                    {
                        if receipt.as_ref().is_some_and(SendReceipt::is_closed) {
                            continue;
                        }
                        Self::report_connection_failure(
                            &control_tx,
                            connection.clone(),
                            error.to_string(),
                        )
                        .await;
                    }
                    match &result {
                        Ok(()) => {
                            log_application!(
                                LogLevel::Trace,
                                "Successfully sent telegram #{}",
                                send_count
                            );
                        }
                        Err(e) => {
                            log_application!(
                                LogLevel::Error,
                                "Failed to send telegram #{}: {}",
                                send_count,
                                e
                            );
                        }
                    }
                    drop(job);
                    if let Some(receipt) = receipt {
                        let _ = receipt.completed.send(result);
                    }
                } else {
                    // Queue is closed and empty, exit
                    log_application!(
                        LogLevel::Debug,
                        "Outgoing telegram queue closed, stopping sending task"
                    );
                    break;
                }
            }

            log_application!(
                LogLevel::Info,
                "Telegram sending task stopped (total sent: {})",
                send_count
            );
        })
    }

    pub(super) async fn send_telegram_frame(
        connection: &dyn Connection,
        frame: &[u8],
        attempts: u8,
        receipt: &mut Option<SendReceipt>,
    ) -> Result<()> {
        let mut untracked = None;
        let signal = receipt
            .as_mut()
            .map_or(&mut untracked, |receipt| &mut receipt.transmitted);
        if let Some(tunnel) = connection.as_any().downcast_ref::<Tunnel>() {
            tunnel.send_acknowledged(frame, attempts, signal).await
        } else {
            if let Some(tx) = signal.as_mut() {
                tokio::select! {
                    result = connection.send(frame) => result?,
                    () = tx.closed() => return Err(TransportError::QueueClosed.into()),
                }
            } else {
                connection.send(frame).await?;
            }
            if let Some(tx) = signal.take() {
                let _ = tx.send(());
            }
            Ok(())
        }
    }

    pub(super) async fn send_telegram_frame_with_confirmation(
        connection: &dyn Connection,
        frame: &[u8],
        attempts: u8,
        receipt: &mut Option<SendReceipt>,
        pending_confirmation: &CemiConfirmationSlot,
    ) -> Result<()> {
        let receiver = if connection.as_any().is::<Tunnel>() {
            use crate::protocol::knxip::{KnxIpFrame, TunnellingRequest};

            let request = TunnellingRequest::parse(&KnxIpFrame::parse(frame)?.body)?;
            let request = CemiFrame::parse(&request.raw_cemi)?;
            let (result, receiver) = tokio::sync::oneshot::channel();
            *pending_confirmation
                .lock()
                .expect("pending confirmation lock poisoned") =
                Some(PendingCemiConfirmation { request, result });
            Some(receiver)
        } else {
            None
        };
        if let Err(error) = Self::send_telegram_frame(connection, frame, attempts, receipt).await {
            if receiver.is_some() {
                pending_confirmation
                    .lock()
                    .expect("pending confirmation lock poisoned")
                    .take();
            }
            return Err(error);
        }
        if let Some(receiver) = receiver {
            match tokio::time::timeout(CEMI_CONFIRMATION_TIMEOUT, receiver).await {
                Ok(Ok(result)) => return result,
                Ok(Err(_)) => return Err(TransportError::ConnectionClosed.into()),
                Err(_) => {
                    pending_confirmation
                        .lock()
                        .expect("pending confirmation lock poisoned")
                        .take();
                    return Err(DeviceError::CommunicationTimeout {
                        device: "L_Data.con".to_string(),
                        timeout_ms: CEMI_CONFIRMATION_TIMEOUT.as_millis() as u64,
                    }
                    .into());
                }
            }
        }
        Ok(())
    }

    pub(super) async fn report_connection_failure(
        control: &mpsc::Sender<ConnectionControlMessage>,
        connection: Arc<dyn Connection>,
        reason: String,
    ) {
        let channel_id = connection
            .as_any()
            .downcast_ref::<Tunnel>()
            .map_or(0, Tunnel::channel_id);
        let _ = control
            .send(ConnectionControlMessage {
                event: ConnectionControlEvent::TunnelLost { channel_id, reason },
                connection,
            })
            .await;
    }

    pub(super) fn is_cemi_confirmation_error(error: &KnxError) -> bool {
        matches!(
            error,
            KnxError::Transport(TransportError::NegativeConfirmation)
        ) || matches!(
            error,
            KnxError::Device(DeviceError::CommunicationTimeout { device, .. })
                if device == "L_Data.con"
        )
    }

    pub(super) async fn finish_task(task: &TaskSlot, grace: Duration) {
        let handle = task.take();
        if let Some(mut handle) = handle
            && tokio::time::timeout(grace, &mut handle.0).await.is_err()
        {
            handle.0.abort();
            let _ = (&mut handle.0).await;
        }
    }
}
