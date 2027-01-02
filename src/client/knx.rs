//! Main Knx library interface.

use crate::client::callbacks::{
    CallbackHandle, ConnectionCallbackFn, ConnectionState, EventHandler, OutgoingTelegrams,
    TelegramCallbackFn, TelegramFilter,
};
#[cfg(feature = "secure")]
use crate::error::SecurityError;
use crate::error::{ConfigurationError, DeviceError, Result, TransportError};
use crate::log_application;
use crate::logging::{Component, LogLevel, Timer};
use crate::protocol::cemi::CemiFrame;
#[cfg(feature = "dpt")]
use crate::protocol::dpt::GroupAddressRegistry;
use crate::protocol::{Address, IndividualAddress, RawGroupAddress, Telegram, TelegramType};
#[cfg(feature = "secure")]
use crate::security::KeyRing;
use crate::transport::telegram_queue::{OutgoingTelegram, QueueStats, TelegramQueue};
use crate::transport::{
    Connection, ConnectionConfig, ConnectionHealth, ConnectionStats, ConnectionType,
    DEFAULT_ROUTING_ADDRESS, ReceiveLimitConfig, ReceiveLimiterChannel, ReceiveRateLimiter,
    ReceiveStats, RoutingConnection, Tunnel,
};
use std::fmt::{Debug, Formatter};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
#[cfg(feature = "secure")]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::{Notify, RwLock, mpsc};
#[cfg(test)]
use tokio::task::AbortHandle;
use tokio::task::JoinHandle;

use super::KnxBuilder;
use super::p2p::ActiveP2pSessions;

#[derive(Clone, Default)]
pub(super) struct TaskSlot(Arc<StdMutex<Option<OwnedTask>>>);

struct OwnedTask(JoinHandle<()>);

impl Drop for OwnedTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl TaskSlot {
    fn replace(&self, task: JoinHandle<()>) {
        let previous = self
            .0
            .lock()
            .expect("task slot lock poisoned")
            .replace(OwnedTask(task));
        drop(previous);
    }

    fn take(&self) -> Option<OwnedTask> {
        self.0.lock().expect("task slot lock poisoned").take()
    }

    pub(super) fn is_running(&self) -> bool {
        self.0
            .lock()
            .expect("task slot lock poisoned")
            .as_ref()
            .is_some_and(|task| !task.0.is_finished())
    }

    #[cfg(test)]
    fn abort_handle(&self) -> Option<AbortHandle> {
        self.0
            .lock()
            .expect("task slot lock poisoned")
            .as_ref()
            .map(|task| task.0.abort_handle())
    }
}

/// Control events for connection management
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum ConnectionControlEvent {
    /// Tunnel was lost (e.g., `DisconnectRequest` received from server)
    TunnelLost {
        /// Tunnel channel identifier.
        channel_id: u8,
        /// Why the operation failed.
        reason: String,
    },
    /// Request to send a `DisconnectResponse`
    SendDisconnectResponse {
        /// Tunnel channel identifier.
        channel_id: u8,
    },
}

struct ConnectionControlMessage {
    event: ConnectionControlEvent,
    connection: Arc<dyn Connection>,
}

struct PendingCemiConfirmation {
    request: CemiFrame,
    result: tokio::sync::oneshot::Sender<Result<()>>,
}

type CemiConfirmationSlot = StdMutex<Option<PendingCemiConfirmation>>;

// A cancelled read must unregister its callback even though Drop cannot await.
pub(super) struct ReadCallbackGuard {
    pub(super) handler: Arc<EventHandler>,
    pub(super) handle: Option<CallbackHandle>,
}
impl Drop for ReadCallbackGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.handle
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let handler = self.handler.clone();
            runtime.spawn(async move {
                handler.unregister_callback(handle).await;
            });
        }
    }
}

type ActiveConnection = tokio::sync::watch::Sender<Option<Arc<dyn Connection>>>;

struct ConnectionLifecycle {
    state: ConnectionState,
    generation: u64,
}

struct ConnectionTransition {
    lifecycle: Arc<StdMutex<ConnectionLifecycle>>,
    generation: u64,
}

impl Drop for ConnectionTransition {
    fn drop(&mut self) {
        let mut lifecycle = self
            .lifecycle
            .lock()
            .expect("connection lifecycle lock poisoned");
        if lifecycle.generation == self.generation
            && matches!(
                lifecycle.state,
                ConnectionState::Connecting | ConnectionState::Disconnecting
            )
        {
            lifecycle.state = ConnectionState::Disconnected;
        }
    }
}

const CEMI_CONFIRMATION_TIMEOUT: Duration = Duration::from_secs(3);

/// Main Knx library interface
///
/// Knx provides a high-level interface for KNX/IP communication.
/// It manages connections and telegram processing. It has no built-in device
/// abstraction layer — send/receive telegrams directly via `send_telegram`,
/// `read_group_value`, and `register_telegram_callback`, or build your own
/// device-like types on top (see `examples/custom_devices.rs`).
///
/// # Example
///
/// ```rust,no_run
/// use knust::{Knx, ConnectionConfig, ConnectionType};
///
/// #[tokio::main]
/// async fn main() -> Result<(), knust::KnxError> {
///     // Create Knx instance using builder
///     let knx = Knx::builder()
///         .connection_type(ConnectionType::Routing)
///         .build()
///         .await?;
///     
///     // Connect and start processing
///     knx.connect().await?;
///     knx.start().await?;
///     
///     // ... use the library ...
///     
///     // Cleanup
///     knx.shutdown().await?;
///     Ok(())
/// }
/// ```
// Group address ↔ DPT bindings live in `group_registry` (see
// `group_address`, `group_address_dpt`, `decode_group_value`). Every
// address is bound to exactly one DPT for the lifetime of the registry, so
// a generic bus-monitoring/logging tool built on this crate can auto-decode
// raw telegram payloads once the addresses it cares about are registered.
//
// The registry also tracks last-seen value/time and an optional per-address
// refresh TTL (`set_group_address_refresh`, `group_address_state`) — a
// background task re-reads any address that's gone stale (see
// `start_group_refresh_task`), paced and low-priority so it can't flood the
// bus.
#[derive(Clone)]
pub struct Knx {
    /// Connection configuration
    pub(super) config: ConnectionConfig,

    #[cfg(feature = "secure")]
    data_secure_keyring: Arc<RwLock<Option<KeyRing>>>,
    #[cfg(feature = "secure")]
    data_secure_sequence: Arc<AtomicU64>,

    /// Active connection
    pub(super) connection: ActiveConnection,

    /// Connection state and the generation that may publish it.
    connection_lifecycle: Arc<StdMutex<ConnectionLifecycle>>,

    /// Shutdown flag for graceful termination
    pub(super) shutdown_flag: Arc<AtomicBool>,

    /// Notified when the library shuts down (for `run()` to wake from)
    shutdown_notify: Arc<Notify>,
    pub(super) shutdown_started: Arc<Notify>,
    receiving_stop: Arc<AtomicBool>,
    lifecycle_lock: Arc<AsyncMutex<()>>,
    pub(super) individual_request_lock: Arc<AsyncMutex<()>>,
    pub(super) active_p2p_sessions: ActiveP2pSessions,
    pending_cemi_confirmation: Arc<CemiConfirmationSlot>,

    /// Handle to the telegram processing task
    processing_task: TaskSlot,

    /// Handle to the telegram receiving task
    receiving_task: TaskSlot,

    /// Outgoing sender and receive-limiter drain tasks.
    pub(super) sending_task: TaskSlot,
    receive_drain_task: TaskSlot,

    /// Handle to the connection control task
    control_task: TaskSlot,

    /// Handle to the reconnection task (if running)
    reconnect_task: TaskSlot,

    /// Telegram queue for ordered processing
    pub(super) telegram_queue: Arc<TelegramQueue>,

    /// Event handler for managing callbacks
    pub(super) event_handler: Arc<EventHandler>,

    /// Channel for connection control events (tunnel lost, disconnect, etc.)
    control_tx: mpsc::Sender<ConnectionControlMessage>,

    /// Receiver for connection control events (wrapped in Option for taking)
    control_rx: Arc<RwLock<Option<mpsc::Receiver<ConnectionControlMessage>>>>,

    /// Receive-path rate limiter
    receive_limiter: Option<Arc<ReceiveRateLimiter>>,

    /// Group address → DPT bindings, shared by the typed write path
    /// ([`Knx::group_address`]) and the incoming-telegram decode path
    /// ([`Knx::decode_group_value`]).
    #[cfg(feature = "dpt")]
    pub(super) group_registry: Arc<GroupAddressRegistry>,

    /// Handle to the group-address refresh task (see
    /// [`Knx::start_group_refresh_task`]).
    #[cfg(feature = "dpt")]
    pub(super) refresh_task: TaskSlot,
}

impl Debug for Knx {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Knx")
            .field("connection_type", &self.config.connection_type)
            .field("gateway", &self.config.gateway)
            .finish_non_exhaustive()
    }
}

struct GroupValueReadCallback {
    address: RawGroupAddress,
    tx: mpsc::Sender<Telegram>,
}

#[async_trait::async_trait]
impl TelegramCallbackFn for GroupValueReadCallback {
    async fn call(&self, telegram: &Telegram) {
        if telegram.telegram_type == TelegramType::GroupValueResponse
            && telegram.destination == Address::Group(self.address)
            && !telegram.payload.is_empty()
        {
            let _ = self.tx.try_send(telegram.clone());
        }
    }
}
#[cfg(feature = "secure")]
fn next_data_secure_sequence(sequence: &AtomicU64) -> Result<u64> {
    let mut current = sequence.load(Ordering::Relaxed);
    loop {
        if current > 0xFFFF_FFFF_FFFF {
            return Err(SecurityError::CryptographicError {
                operation: "group encrypt".to_string(),
                reason: "48-bit sequence number exhausted".to_string(),
            }
            .into());
        }
        match sequence.compare_exchange_weak(
            current,
            current + 1,
            Ordering::SeqCst,
            Ordering::Relaxed,
        ) {
            Ok(_) => return Ok(current),
            Err(actual) => current = actual,
        }
    }
}

mod frames;
mod tasks;

impl Knx {
    /// Create a new builder for Knx configuration
    #[must_use]
    pub fn builder() -> KnxBuilder {
        KnxBuilder::new()
    }

    /// Create a new Knx instance with the given configuration
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::try_new_with_options`].
    pub async fn try_new(config: ConnectionConfig) -> Result<Self> {
        Self::try_new_with_options(config, 10).await // Default 10 connections
    }

    /// Create a new Knx instance with a custom connection limit
    ///
    /// # Errors
    ///
    /// Returns the configuration errors documented in [`ConnectionConfig::validate`].
    pub async fn try_new_with_options(
        config: ConnectionConfig,
        max_connections: usize,
    ) -> Result<Self> {
        let timer = Timer::start(Component::Application, "knx_new");
        log_application!(LogLevel::Info, "Creating new Knx instance");
        log_application!(
            LogLevel::Debug,
            "Configuration: connection_type={:?}, timeout={:?}, auto_reconnect={}, max_connections={}",
            config.connection_type,
            config.timeout,
            config.auto_reconnect,
            max_connections
        );

        // Validate configuration
        config.validate()?;
        log_application!(LogLevel::Debug, "Configuration validation passed");

        // Initialize event handler
        let event_handler = Arc::new(EventHandler::new());

        // Initialize telegram queue
        let telegram_queue = Arc::new(TelegramQueue::new());

        // Create control channel for connection events
        let (control_tx, control_rx) = mpsc::channel::<ConnectionControlMessage>(32);

        // Create receive rate limiter
        let channel = ReceiveLimiterChannel::new(ReceiveLimitConfig::default());
        let receive_limiter = Arc::new(channel.limiter);
        let mut receive_limiter_rx = channel.receiver;

        // Spawn drain task — telegrams gated through the limiter are forwarded
        // into the telegram queue by the receive path directly; this drain just
        // prevents the internal channel from filling up.
        let tq_for_drain = telegram_queue.clone();
        let receive_drain_handle = tokio::spawn(async move {
            while let Some(telegram) = receive_limiter_rx.recv().await {
                let _ = tq_for_drain.enqueue_incoming(telegram).await;
            }
        });

        #[cfg(feature = "secure")]
        let data_secure_sequence = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let knx = Self {
            config,
            #[cfg(feature = "secure")]
            data_secure_keyring: Arc::new(RwLock::new(None)),
            #[cfg(feature = "secure")]
            data_secure_sequence: Arc::new(AtomicU64::new(data_secure_sequence)),
            connection: tokio::sync::watch::channel(None).0,
            connection_lifecycle: Arc::new(StdMutex::new(ConnectionLifecycle {
                state: ConnectionState::Disconnected,
                generation: 0,
            })),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            shutdown_notify: Arc::new(Notify::new()),
            shutdown_started: Arc::new(Notify::new()),
            receiving_stop: Arc::new(AtomicBool::new(false)),
            lifecycle_lock: Arc::new(AsyncMutex::new(())),
            individual_request_lock: Arc::new(AsyncMutex::new(())),
            active_p2p_sessions: Arc::new(StdMutex::new(std::collections::HashSet::new())),
            pending_cemi_confirmation: Arc::new(StdMutex::new(None)),
            processing_task: TaskSlot::default(),
            receiving_task: TaskSlot::default(),
            sending_task: TaskSlot::default(),
            receive_drain_task: TaskSlot::default(),
            control_task: TaskSlot::default(),
            reconnect_task: TaskSlot::default(),
            event_handler,
            telegram_queue,
            control_tx,
            control_rx: Arc::new(RwLock::new(Some(control_rx))),
            receive_limiter: Some(receive_limiter),
            #[cfg(feature = "dpt")]
            group_registry: Arc::new(GroupAddressRegistry::new()),
            #[cfg(feature = "dpt")]
            refresh_task: TaskSlot::default(),
        };

        knx.receive_drain_task.replace(receive_drain_handle);

        log_application!(LogLevel::Info, "Knx instance created successfully");
        timer.finish_with_message("Knx instance created");

        Ok(knx)
    }

    /// Create a new connection based on configuration (helper for reconnection)
    async fn create_connection(config: &ConnectionConfig) -> Result<Arc<dyn Connection>> {
        match config.connection_type {
            ConnectionType::Tunneling
            | ConnectionType::TcpTunneling
            | ConnectionType::SecureTunneling => {
                let gateway_addr = config.gateway_addr()?;
                let timeout = config.timeout;
                let mut tunnel = if config.connection_type == ConnectionType::Tunneling {
                    Tunnel::new_with_udp_and_timeout(gateway_addr, timeout)
                } else {
                    Tunnel::new_with_tcp_and_timeout(gateway_addr, timeout)
                }
                .bind_to(config.local_ip, config.bind_device.clone());

                if config.connection_type == ConnectionType::SecureTunneling {
                    #[cfg(feature = "secure")]
                    {
                        let security = config.security.as_ref().ok_or_else(|| {
                            ConfigurationError::MissingParameter {
                                parameter: "security".to_string(),
                            }
                        })?;
                        tunnel.connect_secure(security).await?;
                    }
                    #[cfg(not(feature = "secure"))]
                    {
                        return Err(ConfigurationError::ValidationError {
                            details: "SecureTunneling requires the `secure` feature".to_string(),
                        }
                        .into());
                    }
                } else {
                    tunnel.connect().await?;
                }

                Ok(Arc::new(tunnel))
            }
            ConnectionType::Routing => {
                let routing_conn = RoutingConnection::try_new_with_multicast(
                    config.local_ip,
                    config.routing_multicast,
                )
                .await?;
                Ok(Arc::new(routing_conn))
            }
            ConnectionType::SecureRouting => Err(ConfigurationError::ValidationError {
                details: "SecureRouting (KNX IP Secure over multicast) is not yet implemented"
                    .to_string(),
            }
            .into()),
        }
    }

    fn begin_connection_transition(
        &self,
        lifecycle: &mut ConnectionLifecycle,
        state: ConnectionState,
    ) -> ConnectionTransition {
        lifecycle.generation += 1;
        lifecycle.state = state;
        drop(self.reconnect_task.take());
        ConnectionTransition {
            lifecycle: self.connection_lifecycle.clone(),
            generation: lifecycle.generation,
        }
    }

    /// Connect to the configured KNX/IP network.
    ///
    /// Calling this on a connected client reuses its current connection.
    ///
    /// # Errors
    ///
    /// Returns configuration, handshake or transport errors for the selected connection.
    /// Returns [`TransportError::QueueClosed`] after processing has been stopped,
    /// and [`TransportError::ConnectionTransitionInProgress`] while another
    /// connection or disconnection is in progress.
    ///
    /// # Panics
    /// Panics if the connection lifecycle lock is poisoned.
    pub async fn connect(&self) -> Result<()> {
        use TransportError;

        if self.telegram_queue.is_closed().await {
            return Err(TransportError::QueueClosed.into());
        }
        let attempt = {
            let mut lifecycle = self
                .connection_lifecycle
                .lock()
                .expect("connection lifecycle lock poisoned");
            if self.connection.borrow().is_some() {
                return Ok(());
            }
            if matches!(
                lifecycle.state,
                ConnectionState::Connecting | ConnectionState::Disconnecting
            ) {
                return Err(TransportError::ConnectionTransitionInProgress.into());
            }
            self.begin_connection_transition(&mut lifecycle, ConnectionState::Connecting)
        };
        self.notify_connection_state_changed(ConnectionState::Connecting)
            .await;
        if self
            .connection_lifecycle
            .lock()
            .expect("connection lifecycle lock poisoned")
            .generation
            != attempt.generation
        {
            return Err(TransportError::ConnectionClosed.into());
        }

        let created = Self::create_connection(&self.config).await;
        let stopped = self.telegram_queue.is_closed().await;
        let state = {
            let mut lifecycle = self
                .connection_lifecycle
                .lock()
                .expect("connection lifecycle lock poisoned");
            if stopped || lifecycle.generation != attempt.generation {
                None
            } else {
                lifecycle.state = match &created {
                    Ok(connection) => {
                        self.connection.send_replace(Some(connection.clone()));
                        ConnectionState::Connected
                    }
                    Err(_) => ConnectionState::Error,
                };
                Some(lifecycle.state)
            }
        };
        if let Some(state) = state {
            self.notify_connection_state_changed(state).await;
            created.map(|_| ())
        } else {
            if let Ok(connection) = created {
                let _ = connection.close().await;
            }
            Err(if stopped {
                TransportError::QueueClosed
            } else {
                TransportError::ConnectionClosed
            }
            .into())
        }
    }

    /// Disconnect from the KNX/IP network and cancel automatic reconnect.
    ///
    /// # Errors
    /// Returns the underlying connection's close error, if any, or
    /// [`TransportError::ConnectionTransitionInProgress`] if a disconnect is
    /// already in progress.
    ///
    /// # Panics
    /// Panics if the connection lifecycle lock is poisoned.
    pub async fn disconnect(&self) -> Result<()> {
        let (transition, connection) = {
            let mut lifecycle = self
                .connection_lifecycle
                .lock()
                .expect("connection lifecycle lock poisoned");
            if lifecycle.state == ConnectionState::Disconnecting {
                return Err(TransportError::ConnectionTransitionInProgress.into());
            }
            // Nothing to close: tell callbacks nothing twice.
            if lifecycle.state == ConnectionState::Disconnected
                && self.connection.borrow().is_none()
            {
                drop(self.reconnect_task.take());
                return Ok(());
            }
            let transition =
                self.begin_connection_transition(&mut lifecycle, ConnectionState::Disconnecting);
            (transition, self.connection.send_replace(None))
        };

        self.notify_connection_state_changed(ConnectionState::Disconnecting)
            .await;
        let result = match connection {
            Some(connection) => connection.close().await,
            None => Ok(()),
        };
        {
            let mut lifecycle = self
                .connection_lifecycle
                .lock()
                .expect("connection lifecycle lock poisoned");
            if lifecycle.generation == transition.generation {
                lifecycle.state = ConnectionState::Disconnected;
            }
        }
        self.notify_connection_state_changed(ConnectionState::Disconnected)
            .await;
        result
    }

    /// Install group Data Secure keys and sender sequence baselines.
    ///
    /// Reloading preserves the highest sequence already accepted for each
    /// sender still present in the new keyring.
    #[cfg(feature = "secure")]
    pub async fn set_data_secure_keyring(&self, mut keyring: KeyRing) {
        let mut current = self.data_secure_keyring.write().await;
        if let Some(previous) = current.as_ref() {
            keyring.merge_sequence_baselines(previous);
        }
        *current = Some(keyring);
    }

    /// Enqueue a telegram for transmission by the processing task.
    ///
    /// The client supplies the source address from [`Self::individual_address`]
    /// when the telegram is sent.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::QueueClosed`](TransportError::QueueClosed)
    /// if the outgoing queue has been closed, or
    /// [`TransportError::QueueFull`](TransportError::QueueFull)
    /// if it is at capacity.
    pub async fn send_telegram(&self, telegram: &Telegram) -> Result<()> {
        self.telegram_queue.enqueue_outgoing(telegram.clone()).await
    }

    /// Transmit a telegram and wait for its cEMI confirmation on a tunnel.
    ///
    /// On routing connections, success means the socket accepted the telegram.
    /// A timeout does not prove that the telegram was not transmitted: a send
    /// may already be in progress when the deadline expires.
    ///
    /// # Errors
    /// Returns queue, transport, or confirmation errors.
    pub async fn send_telegram_confirmed(&self, telegram: &Telegram) -> Result<()> {
        let job = OutgoingTelegram::new(telegram.clone());
        self.send_tracked_job(job).await
    }

    pub(super) async fn send_tracked_job(&self, job: OutgoingTelegram) -> Result<()> {
        let (_sent, completed) = self.telegram_queue.enqueue_tracked_job(job).await?;
        tokio::time::timeout(Duration::from_secs(10), completed)
            .await
            .map_err(|_| TransportError::QueueTimeout { timeout_ms: 10_000 })?
            .map_err(|_| TransportError::QueueClosed)?
    }

    /// Read a group value, starting the response deadline after transmission.
    ///
    /// # Errors
    ///
    /// Returns queue/transport errors, a send timeout if the read cannot be sent
    /// within ten seconds, or a response timeout after `timeout_duration`.
    pub async fn read_group_value(
        &self,
        address: RawGroupAddress,
        timeout_duration: Duration,
    ) -> Result<Vec<u8>> {
        Ok(self
            .read_group_response(address, timeout_duration)
            .await?
            .payload)
    }

    /// Read a group address and return the responding telegram with its source
    /// and wire payload format. The response deadline starts after transmission.
    ///
    /// # Errors
    /// Returns queue or transport errors, a send timeout after ten seconds,
    /// or a response timeout after `timeout_duration`.
    pub async fn read_group_response(
        &self,
        address: RawGroupAddress,
        timeout_duration: Duration,
    ) -> Result<Telegram> {
        let stopping = self.shutdown_started.notified();
        tokio::pin!(stopping);
        stopping.as_mut().enable();
        if self.shutdown_flag.load(Ordering::SeqCst) {
            return Err(TransportError::QueueClosed.into());
        }
        let (tx, mut rx) = mpsc::channel(1);
        let handle = self
            .register_telegram_callback(GroupValueReadCallback { address, tx })
            .await;
        let mut guard = ReadCallbackGuard {
            handler: self.event_handler.clone(),
            handle: Some(handle),
        };
        let operation = async {
            let read = Telegram::group_read(address);
            let (sent, mut completed) = self.telegram_queue.enqueue_outgoing_tracked(read).await?;
            tokio::time::timeout(Duration::from_secs(10), async {
                tokio::select! {
                    sent = sent => match sent {
                        Ok(()) => Ok(()),
                        Err(_) => completed.await.map_err(|_| TransportError::QueueClosed)?,
                    },
                    result = &mut completed => result.map_err(|_| TransportError::QueueClosed)?,
                }
            })
            .await
            .map_err(|_| TransportError::QueueTimeout { timeout_ms: 10_000 })??;
            match tokio::time::timeout(timeout_duration, rx.recv()).await {
                Ok(Some(telegram)) => Ok(telegram),
                _ => Err(DeviceError::CommunicationTimeout {
                    device: format!("group address {address}"),
                    timeout_ms: timeout_duration.as_millis() as u64,
                }
                .into()),
            }
        };
        let result = tokio::select! {
            result = operation => result,
            () = &mut stopping => Err(TransportError::QueueClosed.into()),
        };
        self.unregister_callback(handle).await;
        guard.handle = None;
        result
    }

    /// Start the main event loop for processing incoming telegrams
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::ValidationError`] if the client is not
    /// connected, or [`TransportError::QueueClosed`] after processing has been
    /// stopped.
    pub async fn start(&self) -> Result<()> {
        let _lifecycle = self.lifecycle_lock.lock().await;
        if self.telegram_queue.is_closed().await {
            return Err(TransportError::QueueClosed.into());
        }
        if self.sending_task.is_running() {
            return Ok(());
        }
        self.receiving_stop.store(false, Ordering::SeqCst);
        let timer = Timer::start(Component::Application, "knx_start");
        log_application!(
            LogLevel::Info,
            "Starting Knx telegram processing with queue"
        );

        if self.connection.borrow().is_none() {
            return Err(ConfigurationError::ValidationError {
                details: "Not connected to KNX network".to_string(),
            }
            .into());
        }

        // Start the connection control task (handles disconnect/reconnect events)
        self.start_connection_control_task().await?;

        // Start the telegram receiving task
        self.start_telegram_receiving_task().await?;

        // Start the telegram processing task
        self.start_telegram_processing_task().await?;

        // Start the outgoing telegram sending task
        self.sending_task
            .replace(self.start_telegram_sending_task());

        // Start the group-address refresh task
        #[cfg(feature = "dpt")]
        self.start_group_refresh_task().await?;

        log_application!(
            LogLevel::Info,
            "Knx telegram processing started successfully with queue"
        );
        timer.finish_with_message("Knx telegram processing started");

        Ok(())
    }

    /// Stop processing, allowing queued work to finish within bounded deadlines.
    ///
    /// Tasks still blocked at their deadline are cancelled and joined before returning.
    /// The connection is closed, for tunnels and routing alike.
    /// This permanently closes the queue; create a new client to resume processing.
    pub async fn stop(&self) {
        let _lifecycle = self.lifecycle_lock.lock().await;
        log_application!(LogLevel::Info, "Stopping Knx telegram processing");
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.shutdown_started.notify_waiters();

        // Control must stop first so it cannot create another reconnect task.
        Self::finish_task(&self.control_task, Duration::ZERO).await;
        Self::finish_task(&self.reconnect_task, Duration::ZERO).await;
        self.telegram_queue.close().await;

        Self::finish_task(&self.sending_task, Duration::from_secs(5)).await;
        self.receiving_stop.store(true, Ordering::SeqCst);
        Self::finish_task(&self.receiving_task, Duration::from_secs(5)).await;
        Self::finish_task(&self.processing_task, Duration::from_secs(5)).await;
        Self::finish_task(&self.receive_drain_task, Duration::ZERO).await;
        #[cfg(feature = "dpt")]
        Self::finish_task(&self.refresh_task, Duration::from_secs(2)).await;

        // Release queued read receipts after the sender has finished or been cancelled.
        self.telegram_queue.clear().await;
        // After the queued telegrams went out. An open tunnel would stay taken,
        // and interfaces have only a few.
        if let Err(error) = self.disconnect().await {
            log_application!(LogLevel::Warn, "Closing the connection failed: {error}");
        }
        self.shutdown_flag.store(false, Ordering::SeqCst);
        self.shutdown_notify.notify_waiters();
        log_application!(LogLevel::Info, "Knx telegram processing stopped");
    }

    /// Shutdown the library completely (disconnect and cleanup)
    ///
    /// This method provides a clean shutdown sequence:
    /// 1. Stop telegram processing
    /// 2. Disconnect from the network
    /// 3. Clean up resources
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::disconnect`].
    pub async fn shutdown(&self) -> Result<()> {
        let timer = Timer::start(Component::Application, "knx_shutdown");
        log_application!(LogLevel::Info, "Shutting down Knx library");

        // Stop processing first
        self.stop().await;

        // Then disconnect
        self.disconnect().await?;

        log_application!(LogLevel::Info, "Knx shutdown complete");
        timer.finish_with_message("Knx shutdown complete");
        Ok(())
    }

    /// Run the library (connect, start, and block until shutdown)
    ///
    /// This is a convenience method that combines `connect()` and `start()`
    /// and blocks until the library is shut down.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::connect`] and [`Self::start`].
    pub async fn run(&self) -> Result<()> {
        let stopped = self.shutdown_notify.notified();
        tokio::pin!(stopped);
        stopped.as_mut().enable();
        self.connect_and_start().await?;
        stopped.await;
        Ok(())
    }

    /// Run with a shutdown signal
    ///
    /// This method runs the library until the provided future completes,
    /// then performs a clean shutdown.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::connect`], [`Self::start`], and
    /// [`Self::shutdown`].
    pub async fn run_until<F>(&self, shutdown_signal: F) -> Result<()>
    where
        F: std::future::Future<Output = ()>,
    {
        self.connect_and_start().await?;

        // Wait for shutdown signal
        shutdown_signal.await;

        // Perform clean shutdown
        self.shutdown().await?;

        Ok(())
    }

    pub(super) async fn connect_and_start(&self) -> Result<()> {
        self.connect().await?;
        if let Err(error) = self.start().await {
            let _ = self.disconnect().await;
            return Err(error);
        }
        Ok(())
    }

    /// Get the current library state
    ///
    /// # Panics
    /// Panics if the connection lifecycle lock is poisoned.
    #[must_use]
    pub fn state(&self) -> ConnectionState {
        self.connection_lifecycle
            .lock()
            .expect("connection lifecycle lock poisoned")
            .state
    }

    /// Check if connected to the KNX network
    #[must_use]
    pub fn is_connected(&self) -> bool {
        matches!(self.state(), ConnectionState::Connected)
    }

    /// The individual address in use: what the interface assigned to the tunnel
    /// (else the configured one), or the routing address. `None` while not
    /// connected, or if a tunnel has none.
    #[must_use]
    pub fn individual_address(&self) -> Option<IndividualAddress> {
        let connection = self.connection.borrow();
        connection.as_deref()?;
        let address =
            Self::active_individual_address(connection.as_deref(), self.config.individual_address);
        (address.raw() != 0).then_some(address)
    }

    /// The source address for outgoing frames. `0.0.0` leaves it to the
    /// interface.
    pub(super) fn active_individual_address(
        connection: Option<&dyn Connection>,
        configured: Option<IndividualAddress>,
    ) -> IndividualAddress {
        match connection.and_then(|connection| connection.as_any().downcast_ref::<Tunnel>()) {
            Some(tunnel) => tunnel
                .individual_address()
                .or(configured)
                .unwrap_or_else(|| IndividualAddress::from_raw(0)),
            None => configured.unwrap_or(DEFAULT_ROUTING_ADDRESS),
        }
    }

    /// Get connection statistics
    pub async fn connection_stats(&self) -> Option<ConnectionStats> {
        let connection = self.connection.borrow().clone();
        connection.as_ref().map(|c| c.stats())
    }

    /// Capture health for this instance's current connection.
    pub async fn connection_health(&self) -> Option<ConnectionHealth> {
        let connection = self.connection.borrow().clone();
        connection.as_ref().map(|connection| connection.health())
    }

    /// Get telegram queue statistics
    #[must_use]
    pub async fn telegram_queue_stats(&self) -> QueueStats {
        self.telegram_queue.stats().await
    }

    /// Get receive rate limiter statistics
    #[must_use]
    pub fn receive_stats(&self) -> Option<ReceiveStats> {
        self.receive_limiter.as_ref().map(|l| l.stats())
    }

    /// Get telegram queue size
    #[must_use]
    pub async fn telegram_queue_size(&self) -> usize {
        self.telegram_queue.len().await
    }

    /// Check if telegram queue is empty
    #[must_use]
    pub async fn telegram_queue_is_empty(&self) -> bool {
        self.telegram_queue.is_empty().await
    }

    /// Register a telegram callback
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback<F>(&self, callback: F) -> CallbackHandle
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        self.event_handler
            .register_telegram_callback(callback)
            .await
    }

    /// Register a telegram callback with filtering
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    /// * `filter` - Filter to limit callback scope
    /// * `include_outgoing` - Whether to include outgoing telegrams
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback_filtered<F>(
        &self,
        callback: F,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    ) -> CallbackHandle
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        self.event_handler
            .register_telegram_callback_filtered(callback, filter, include_outgoing)
            .await
    }

    /// Register a connection state callback
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_connection_callback<F>(&self, callback: F) -> CallbackHandle
    where
        F: ConnectionCallbackFn + Send + Sync + 'static,
    {
        self.event_handler
            .register_connection_callback(callback)
            .await
    }

    /// Unregister any callback by its handle
    ///
    /// # Arguments
    /// * `handle` - The handle returned when the callback was registered
    ///
    /// # Returns
    /// `true` if the callback was found and removed, `false` otherwise
    pub async fn unregister_callback(&self, handle: CallbackHandle) -> bool {
        self.event_handler.unregister_callback(handle).await
    }

    /// Get the total number of registered callbacks (for testing)
    #[cfg(test)]
    #[must_use]
    pub async fn total_callback_count(&self) -> usize {
        self.event_handler.total_callback_count().await
    }

    /// Get the number of registered telegram callbacks (for testing)
    #[cfg(test)]
    #[must_use]
    pub async fn telegram_callback_count(&self) -> usize {
        self.event_handler.telegram_callback_count().await
    }

    /// Get the number of registered connection callbacks (for testing)
    #[cfg(test)]
    #[must_use]
    pub async fn connection_callback_count(&self) -> usize {
        self.event_handler.connection_callback_count().await
    }

    /// Clear all registered callbacks (for testing)
    #[cfg(test)]
    pub async fn clear_all_callbacks(&self) {
        self.event_handler.clear_all_callbacks().await;
    }

    /// Notify connection state changed (internal use)
    pub(crate) async fn notify_connection_state_changed(&self, state: ConnectionState) {
        self.event_handler
            .notify_connection_state_changed(state)
            .await;
    }

    /// Notify telegram received (for testing)
    #[cfg(test)]
    pub async fn test_notify_telegram_received(&self, telegram: &Telegram) {
        self.event_handler.notify_telegram_received(telegram).await;
    }

    /// Notify connection state changed (for testing)
    #[cfg(test)]
    pub async fn test_notify_connection_state_changed(&self, state: ConnectionState) {
        self.notify_connection_state_changed(state).await;
    }

    /// Get the current configuration
    #[must_use]
    pub fn config(&self) -> &ConnectionConfig {
        &self.config
    }

    /// Check if the library is shutting down
    #[must_use]
    pub fn is_shutting_down(&self) -> bool {
        self.shutdown_flag.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod handover_tests;

#[cfg(test)]
mod shutdown_tests;

#[cfg(test)]
mod channel_tests;

#[cfg(test)]
mod integration_tests;
