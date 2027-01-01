//! KNXnet/IP tunneling server: accepts incoming connections from external
//! KNX clients over one shared bound UDP socket.
//!
//! This is the inverse role of [`super::tunnel::Tunnel`]: instead of
//! connecting out to a gateway, [`TunnelServer`] *is* the gateway — it binds
//! one socket, replies to `ConnectRequest`s from arbitrary peers, and
//! demultiplexes subsequent frames by `communication_channel_id`. Each
//! connected client gets its own `ClientSession` (sequence counters,
//! heartbeat tracking), mirroring `Tunnel`'s state machine but as the
//! responder.
//!
//! `subscribe()` merges every connected client's outgoing writes into one
//! stream, while `send()` fans a telegram out to every connected client.

use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
#[cfg(test)]
use std::net::Ipv4Addr;
use std::net::SocketAddr;
#[cfg(feature = "secure")]
use std::sync::atomic::AtomicU16;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{RwLock, broadcast, oneshot, watch};

use crate::error::{ConfigurationError, Result, TransportError};
use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::address::IndividualAddress;
use crate::protocol::cemi::{CemiFrame, MessageCode};
use crate::protocol::knxip::{
    ConnectRequest, ConnectResponse, ConnectionRequestInfo, ConnectionstateRequest,
    ConnectionstateResponse, DisconnectRequest, DisconnectResponse, Hpai, KnxIpFrame, ServiceType,
    TunnellingAck, TunnellingRequest,
};
#[cfg(all(test, feature = "secure"))]
use crate::protocol::knxip::{SessionRequest, SessionResponse};
use crate::protocol::telegram::Telegram;
#[cfg(test)]
use crate::protocol::telegram::TelegramType;
#[cfg(all(test, feature = "secure"))]
use crate::security::SecureSession;
#[cfg(feature = "secure")]
use crate::security::SessionConfig;

mod access;
mod addresses;
#[cfg(feature = "secure")]
mod auth_limiter;
mod device_management;
mod discovery;
mod features;
mod reorder;
#[cfg(feature = "secure")]
mod secure;

pub use access::TunnelAccess;
pub use addresses::TunnelAddresses;

#[cfg(feature = "secure")]
use super::frame_transport::TransportKind;
use super::frame_transport::{FrameTransport, TcpFrameTransport};
use super::tunnel::SequenceValidationResult;
use reorder::ReorderBuffer;

#[cfg(feature = "secure")]
use auth_limiter::AuthLimiter;
#[cfg(feature = "secure")]
use secure::SecureSessionEntry;

pub use device_management::DeviceManagementHandler;

/// How long a connected client may go without a heartbeat before eviction.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// How often the staleness sweep runs.
const SWEEP_INTERVAL: Duration = Duration::from_secs(30);
/// How long to wait for a `TunnellingAck` before retrying once.
pub(super) const ACK_TIMEOUT: Duration = Duration::from_secs(1);
/// Conservative standard-frame limit until the application reports another.
pub(super) const DEFAULT_MAX_APDU_LENGTH: u8 = 15;

/// How to reach one connected client, abstracting over the shared UDP
/// socket (`send_to` a specific peer) vs. a TCP connection's own stream.
#[derive(Clone)]
pub(super) enum ClientLink {
    Udp {
        socket: Weak<UdpSocket>,
        peer_addr: SocketAddr,
    },
    Tcp {
        transport: Arc<TcpFrameTransport>,
        peer_addr: SocketAddr,
    },
}

impl ClientLink {
    pub(super) async fn send_frame(&self, frame: &[u8]) -> Result<()> {
        match self {
            ClientLink::Udp { socket, peer_addr } => {
                let socket = socket.upgrade().ok_or(TransportError::ConnectionClosed)?;
                socket.send_to(frame, *peer_addr).await.map_err(|e| {
                    TransportError::SocketError {
                        operation: "send_to".to_string(),
                        source: e,
                    }
                })?;
                Ok(())
            }
            ClientLink::Tcp { transport, .. } => transport.send_frame(frame).await,
        }
    }

    pub(super) fn peer_addr(&self) -> SocketAddr {
        match self {
            ClientLink::Udp { peer_addr, .. } | ClientLink::Tcp { peer_addr, .. } => *peer_addr,
        }
    }

    fn same_peer(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Udp { peer_addr: a, .. }, Self::Udp { peer_addr: b, .. }) => a == b,
            (Self::Tcp { transport: a, .. }, Self::Tcp { transport: b, .. }) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    #[cfg(feature = "secure")]
    pub(super) fn session_peer(&self) -> (TransportKind, SocketAddr) {
        let kind = match self {
            Self::Udp { .. } => TransportKind::Udp,
            Self::Tcp { .. } => TransportKind::Tcp,
        };
        (kind, self.peer_addr())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClientSessionKind {
    Tunnel,
    DeviceManagement,
}

/// A tunnel address held by one client; dropping it releases the address
/// to the [`TunnelAccess`] that assigned it.
struct TunnelLease {
    address: IndividualAddress,
    access: Option<Arc<dyn TunnelAccess>>,
}

impl Drop for TunnelLease {
    fn drop(&mut self) {
        if let Some(access) = &self.access {
            access.release_tunnel(self.address);
        }
    }
}

pub(super) struct ClientSession {
    pub(super) channel_id: u8,
    control_link: ClientLink,
    pub(super) link: ClientLink,
    kind: ClientSessionKind,
    /// The tunnel address this client holds; dropping the session gives it back.
    tunnel: Option<TunnelLease>,
    pub(super) send_seq: AtomicU8,
    recv_seq: AtomicU8,
    recv_reorder: std::sync::Mutex<ReorderBuffer>,
    last_heartbeat: std::sync::Mutex<Instant>,
    pub(super) send_lock: tokio::sync::Mutex<()>,
    pub(super) pending_ack: std::sync::Mutex<Option<(u8, oneshot::Sender<TunnellingAck>)>>,
    pub(super) last_device_response: std::sync::Mutex<Option<(u8, u8, Vec<u8>)>>,
}

impl ClientSession {
    fn new(
        channel_id: u8,
        control_link: ClientLink,
        link: ClientLink,
        kind: ClientSessionKind,
        tunnel: Option<TunnelLease>,
    ) -> Self {
        Self {
            channel_id,
            control_link,
            link,
            kind,
            tunnel,
            send_seq: AtomicU8::new(0),
            recv_seq: AtomicU8::new(0),
            recv_reorder: std::sync::Mutex::new(ReorderBuffer::default()),
            last_heartbeat: std::sync::Mutex::new(Instant::now()),
            send_lock: tokio::sync::Mutex::new(()),
            pending_ack: std::sync::Mutex::new(None),
            last_device_response: std::sync::Mutex::new(None),
        }
    }

    pub(super) fn validate_recv_seq(&self, received: u8) -> SequenceValidationResult {
        let expected = self.recv_seq.load(Ordering::SeqCst);
        if received == expected {
            self.recv_seq
                .store(expected.wrapping_add(1), Ordering::SeqCst);
            SequenceValidationResult::Valid
        } else if received == expected.wrapping_sub(1) {
            SequenceValidationResult::Duplicate
        } else {
            SequenceValidationResult::Invalid { expected, received }
        }
    }

    pub(super) fn touch(&self) {
        *self
            .last_heartbeat
            .lock()
            .expect("client heartbeat lock poisoned") = Instant::now();
    }

    fn is_stale(&self) -> bool {
        self.last_heartbeat
            .lock()
            .expect("client heartbeat lock poisoned")
            .elapsed()
            > CLIENT_TIMEOUT
    }
}

/// A KNXnet/IP tunneling server bound to one UDP socket and one TCP listener
/// on the same address. Dropping the last handle stops the server.
pub struct TunnelServer {
    pub(super) socket: Weak<UdpSocket>,
    pub(super) local_addr: SocketAddr,
    /// The address every connecting client is assigned.
    pub(super) individual_address: IndividualAddress,
    /// The server's own address, reported in search and description responses.
    pub(super) device_address: IndividualAddress,
    sessions: RwLock<HashMap<u8, Arc<ClientSession>>>,
    /// The application's policy for users and tunnel addresses, if set.
    pub(super) access: std::sync::RwLock<Option<Arc<dyn TunnelAccess>>>,
    pub(super) device_management_handler: RwLock<Option<Arc<dyn DeviceManagementHandler>>>,
    /// Application-reported bus connection: unknown, disconnected, connected.
    bus_connection_status: AtomicU8,
    max_apdu_length: AtomicU8,
    /// Present only if this endpoint requires KNX IP Secure; if so, plain
    /// ConnectRequest/TunnellingRequest/etc. are rejected and clients must
    /// complete a SessionRequest/Response/Authenticate/Status handshake
    /// first, wrapping everything else in `SecureWrapper`.
    #[cfg(feature = "secure")]
    pub(super) secure_config: Option<SessionConfig>,
    /// Per-peer secure sessions, keyed by address regardless of transport —
    /// covers both in-progress handshakes (before a tunnel channel exists)
    /// and established sessions (used to decrypt/encrypt every frame after).
    #[cfg(feature = "secure")]
    pub(super) secure_sessions:
        RwLock<HashMap<(TransportKind, SocketAddr), Arc<SecureSessionEntry>>>,
    #[cfg(feature = "secure")]
    pub(super) next_secure_session_id: AtomicU16,
    /// Failed `SessionAuthenticate` attempts, to slow down guessing.
    #[cfg(feature = "secure")]
    auth_limiter: AuthLimiter,
    telegram_tx: broadcast::Sender<Telegram>,
    pub(super) shutdown: watch::Sender<bool>,
    pub(super) discovery_handle: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Debug for TunnelServer {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TunnelServer")
            .field("local_addr", &self.local_addr)
            .field("individual_address", &self.individual_address)
            .field("device_address", &self.device_address)
            .finish_non_exhaustive()
    }
}

impl TunnelServer {
    /// Bind a plaintext-only tunneling server (UDP + TCP) on `addr`.
    ///
    /// `addresses.tunnel` is reported to every connecting client as its
    /// assigned tunnel address (this server does not allocate distinct KNX
    /// individual addresses per client — it's a software bridge endpoint, not
    /// a full line's worth of real device addresses). `addresses.device` is
    /// the server's own address in search and description responses. A single
    /// [`IndividualAddress`] uses one address for both.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::SocketError`] if binding the UDP or TCP
    /// listener on `addr` fails.
    pub async fn bind(
        addr: SocketAddr,
        addresses: impl Into<TunnelAddresses>,
    ) -> Result<Arc<Self>> {
        #[cfg(feature = "secure")]
        return Self::bind_with_security(addr, addresses.into(), None).await;
        #[cfg(not(feature = "secure"))]
        return Self::bind_with_security(addr, addresses.into()).await;
    }

    pub(super) async fn bind_with_security(
        addr: SocketAddr,
        addresses: TunnelAddresses,
        #[cfg(feature = "secure")] secure_config: Option<SessionConfig>,
    ) -> Result<Arc<Self>> {
        let socket = UdpSocket::bind(addr)
            .await
            .map_err(|e| TransportError::SocketError {
                operation: "bind".to_string(),
                source: e,
            })?;
        let local_addr = socket
            .local_addr()
            .map_err(|e| TransportError::SocketError {
                operation: "get_local_addr".to_string(),
                source: e,
            })?;
        // Bind TCP on the same resolved address (UDP and TCP port namespaces
        // are independent, so this works even when `addr`'s port was 0).
        let tcp_listener =
            TcpListener::bind(local_addr)
                .await
                .map_err(|e| TransportError::SocketError {
                    operation: "tcp_bind".to_string(),
                    source: e,
                })?;
        let (telegram_tx, _) = broadcast::channel(1024);

        let socket = Arc::new(socket);
        let server = Arc::new(Self {
            socket: Arc::downgrade(&socket),
            local_addr,
            individual_address: addresses.tunnel,
            device_address: addresses.device,
            sessions: RwLock::new(HashMap::new()),
            access: std::sync::RwLock::new(None),
            device_management_handler: RwLock::new(None),
            bus_connection_status: AtomicU8::new(0),
            max_apdu_length: AtomicU8::new(DEFAULT_MAX_APDU_LENGTH),
            #[cfg(feature = "secure")]
            secure_config,
            #[cfg(feature = "secure")]
            secure_sessions: RwLock::new(HashMap::new()),
            #[cfg(feature = "secure")]
            next_secure_session_id: AtomicU16::new(1),
            #[cfg(feature = "secure")]
            auth_limiter: AuthLimiter::default(),
            telegram_tx,
            shutdown: watch::Sender::new(false),
            discovery_handle: std::sync::Mutex::new(None),
        });
        server.spawn_dispatch_loop(socket);
        server.spawn_tcp_accept_loop(tcp_listener);
        server.spawn_sweep_loop();
        log_transport!(
            LogLevel::Info,
            "TunnelServer listening on {} (udp+tcp)",
            local_addr
        );
        Ok(server)
    }

    /// Set the downstream bus connection status reported to tunnel clients.
    ///
    /// The status is initially unknown. Pass `None` when the application
    /// cannot determine whether the bus is connected.
    pub fn set_bus_connected(&self, connected: Option<bool>) {
        let value = match connected {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        self.bus_connection_status.store(value, Ordering::Relaxed);
    }

    /// Return the last bus connection status supplied by the application.
    #[must_use]
    pub fn bus_connected(&self) -> Option<bool> {
        match self.bus_connection_status.load(Ordering::Relaxed) {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    }

    /// Set the maximum APDU length reported to clients.
    ///
    /// The default is 15, the standard-frame limit. Applications should
    /// report no more than the connected bus and this server can transport.
    /// The length excludes the leading TPCI octet.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::InvalidValue`] unless `length` is 1–254.
    pub fn set_max_apdu_length(&self, length: u8) -> Result<()> {
        if !(1..=254).contains(&length) {
            return Err(ConfigurationError::InvalidValue {
                parameter: "max_apdu_length".to_owned(),
                value: length.to_string(),
                reason: "must be between 1 and 254".to_owned(),
            }
            .into());
        }
        self.max_apdu_length.store(length, Ordering::Relaxed);
        Ok(())
    }

    /// Return the maximum APDU length reported to clients.
    #[must_use]
    pub fn max_apdu_length(&self) -> u8 {
        self.max_apdu_length.load(Ordering::Relaxed)
    }

    /// Let `access` decide secure users and tunnel addresses from now on.
    /// Without it every client gets the one tunnel address and a secure
    /// server checks the user it was bound with.
    ///
    /// # Panics
    ///
    /// Panics if the access lock was poisoned.
    pub fn set_access(&self, access: Arc<dyn TunnelAccess>) {
        *self.access.write().expect("tunnel access lock poisoned") = Some(access);
    }

    pub(super) fn access(&self) -> Option<Arc<dyn TunnelAccess>> {
        self.access
            .read()
            .expect("tunnel access lock poisoned")
            .clone()
    }

    /// Return the server's listening address.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Number of currently-connected clients.
    #[must_use]
    pub async fn client_count(&self) -> usize {
        self.sessions.read().await.len()
    }

    /// Disconnect every connected tunnelling client.
    ///
    /// Each client receives a `DisconnectRequest` and its channel is removed.
    /// Used by applications as a fail-safe when continuing would be unsafe.
    pub async fn disconnect_clients(&self) {
        let sessions: Vec<_> = self
            .sessions
            .write()
            .await
            .extract_if(|_, session| session.kind == ClientSessionKind::Tunnel)
            .map(|(_, session)| session)
            .collect();
        for session in sessions {
            self.send_disconnect_request(&session).await;
            #[cfg(feature = "secure")]
            {
                let peer = session.control_link.session_peer();
                let sessions = self.sessions.read().await;
                if !sessions
                    .values()
                    .any(|remaining| remaining.control_link.session_peer() == peer)
                {
                    self.secure_sessions.write().await.remove(&peer);
                }
            }
        }
    }

    fn spawn_dispatch_loop(self: &Arc<Self>, socket: Arc<UdpSocket>) {
        let server = Arc::downgrade(self);
        let mut shutdown = self.shutdown.subscribe();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 1024];
            loop {
                let (len, peer_addr) = tokio::select! {
                    biased;
                    _ = shutdown.wait_for(|closed| *closed) => break,
                    result = socket.recv_from(&mut buf) => match result {
                        Ok(v) => v,
                        Err(e) => {
                            log_transport!(LogLevel::Warn, "TunnelServer: recv error: {}", e);
                            continue;
                        }
                    },
                };
                let Some(server) = server.upgrade() else {
                    break;
                };
                let link = ClientLink::Udp {
                    socket: server.socket.clone(),
                    peer_addr,
                };
                if let Err(e) = server.handle_frame(&buf[..len], link).await {
                    log_transport!(
                        LogLevel::Warn,
                        "TunnelServer: error handling frame from {}: {}",
                        peer_addr,
                        e
                    );
                }
            }
            if let Some(server) = server.upgrade() {
                server.sessions.write().await.clear();
                #[cfg(feature = "secure")]
                server.secure_sessions.write().await.clear();
            }
        });
    }

    /// Accept TCP tunneling connections; each accepted stream gets its own
    /// task doing its own re-framed `recv_frame()` loop, feeding the same
    /// `handle_frame` dispatch the UDP loop uses.
    fn spawn_tcp_accept_loop(self: &Arc<Self>, listener: TcpListener) {
        let server = Arc::downgrade(self);
        let mut shutdown = self.shutdown.subscribe();
        tokio::spawn(async move {
            loop {
                let (stream, peer_addr) = tokio::select! {
                    biased;
                    _ = shutdown.wait_for(|closed| *closed) => break,
                    result = listener.accept() => match result {
                        Ok(v) => v,
                        Err(e) => {
                            log_transport!(LogLevel::Warn, "TunnelServer: tcp accept error: {}", e);
                            continue;
                        }
                    },
                };
                let server = server.clone();
                let mut shutdown = shutdown.clone();
                tokio::spawn(async move {
                    let transport = Arc::new(TcpFrameTransport::from_accepted_stream(stream));
                    let link = ClientLink::Tcp {
                        transport: transport.clone(),
                        peer_addr,
                    };
                    loop {
                        let received = tokio::select! {
                            biased;
                            _ = shutdown.wait_for(|closed| *closed) => break,
                            received = transport.recv_frame() => received,
                        };
                        let Some(server) = server.upgrade() else {
                            break;
                        };
                        match received {
                            Ok(data) => match server.handle_frame(&data, link.clone()).await {
                                Ok(()) => {}
                                Err(e) => log_transport!(
                                    LogLevel::Warn,
                                    "TunnelServer: tcp frame error from {}: {}",
                                    peer_addr,
                                    e
                                ),
                            },
                            Err(_) => break,
                        }
                    }
                    let Some(server) = server.upgrade() else {
                        return;
                    };
                    server
                        .sessions
                        .write()
                        .await
                        .retain(|_, session| !session.control_link.same_peer(&link));
                    #[cfg(feature = "secure")]
                    server
                        .secure_sessions
                        .write()
                        .await
                        .remove(&link.session_peer());
                });
            }
        });
    }

    fn spawn_sweep_loop(self: &Arc<Self>) {
        let server = Arc::downgrade(self);
        let mut shutdown = self.shutdown.subscribe();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = tokio::time::sleep(SWEEP_INTERVAL) => {}
                    _ = shutdown.wait_for(|closed| *closed) => break,
                }
                let Some(server) = server.upgrade() else {
                    break;
                };
                let stale: Vec<u8> = {
                    let sessions = server.sessions.read().await;
                    sessions
                        .iter()
                        .filter(|(_, s)| s.is_stale())
                        .map(|(id, _)| *id)
                        .collect()
                };
                if !stale.is_empty() {
                    let mut sessions = server.sessions.write().await;
                    for id in stale {
                        sessions.remove(&id);
                        log_transport!(
                            LogLevel::Info,
                            "TunnelServer: evicted stale channel {}",
                            id
                        );
                    }
                }
            }
        });
    }

    /// Dispatch one received frame.
    async fn handle_frame(self: &Arc<Self>, data: &[u8], link: ClientLink) -> Result<()> {
        let frame = KnxIpFrame::parse(data)?;
        match frame.header.service_type {
            ServiceType::SearchRequest
            | ServiceType::SearchRequestExtended
            | ServiceType::DescriptionRequest => {
                self.handle_discovery_request(frame, &link).await?;
                Ok(())
            }
            #[cfg(feature = "secure")]
            ServiceType::SessionRequest => {
                self.handle_session_request(&frame.body, link).await?;
                Ok(())
            }
            #[cfg(feature = "secure")]
            ServiceType::SecureWrapper => self.handle_secure_wrapper(data, link).await,
            _ => {
                self.dispatch_plain_frame(frame, link, /* was_encrypted= */ false)
                    .await
            }
        }
    }

    /// Dispatches plaintext frames and frames unwrapped from a `SecureWrapper`.
    /// Secure-only endpoints reject plaintext to avoid transport fallback.
    pub(super) async fn dispatch_plain_frame(
        self: &Arc<Self>,
        frame: KnxIpFrame,
        link: ClientLink,
        #[cfg_attr(not(feature = "secure"), allow(unused_variables))] was_encrypted: bool,
    ) -> Result<()> {
        #[cfg(feature = "secure")]
        if self.secure_config.is_some() && !was_encrypted {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: rejecting plaintext {:?} from {} (secure required)",
                frame.header.service_type,
                link.peer_addr()
            );
            return Ok(());
        }
        match frame.header.service_type {
            ServiceType::ConnectRequest => self.handle_connect_request(&frame.body, link).await,
            ServiceType::TunnellingRequest
            | ServiceType::TunnellingFeatureGet
            | ServiceType::TunnellingFeatureSet
            | ServiceType::DeviceConfigurationRequest => {
                self.handle_sequenced_frame(frame, link).await
            }
            ServiceType::TunnellingAck => {
                self.handle_tunnelling_ack(&frame.body, &link, ClientSessionKind::Tunnel)
                    .await
            }
            ServiceType::DeviceConfigurationAck => {
                self.handle_tunnelling_ack(&frame.body, &link, ClientSessionKind::DeviceManagement)
                    .await
            }
            ServiceType::ConnectionstateRequest => {
                self.handle_connectionstate_request(&frame.body, link).await
            }
            ServiceType::DisconnectRequest => {
                self.handle_disconnect_request(&frame.body, link).await
            }
            other => {
                log_transport!(
                    LogLevel::Trace,
                    "TunnelServer: unhandled frame {:?} from {}",
                    other,
                    link.peer_addr()
                );
                Ok(())
            }
        }
    }

    #[cfg(not(feature = "secure"))]
    pub(super) async fn send_session_frame(&self, frame: &[u8], link: &ClientLink) -> Result<()> {
        link.send_frame(frame).await
    }

    /// Route-back (`0.0.0.0:0` / port 0) means "reply to the packet's source
    /// address". Alternate ports on the same host support split UDP endpoints.
    fn resolve_link(&self, hpai: &Hpai, link: &ClientLink) -> ClientLink {
        #[cfg(feature = "secure")]
        if self.secure_config.is_some() {
            return link.clone();
        }
        match link {
            ClientLink::Udp { socket, peer_addr } => {
                let resolved = if hpai.port != 0
                    && hpai.host_protocol_code == Hpai::PROTOCOL_UDP
                    && (hpai.ip_addr.is_unspecified() || hpai.ip_addr == peer_addr.ip())
                {
                    SocketAddr::new(peer_addr.ip(), hpai.port)
                } else {
                    *peer_addr
                };
                ClientLink::Udp {
                    socket: socket.clone(),
                    peer_addr: resolved,
                }
            }
            ClientLink::Tcp { .. } => link.clone(),
        }
    }

    fn allocate_channel_id(sessions: &HashMap<u8, Arc<ClientSession>>) -> Option<u8> {
        (1u8..=255).find(|id| !sessions.contains_key(id))
    }

    /// The secure user the client on `link` authenticated as.
    async fn secure_user(&self, link: &ClientLink) -> Option<u8> {
        #[cfg(feature = "secure")]
        return self
            .secure_sessions
            .read()
            .await
            .get(&link.session_peer())
            .and_then(|entry| entry.user_id());
        #[cfg(not(feature = "secure"))]
        {
            let _ = link;
            None
        }
    }

    async fn handle_connect_request(&self, body: &[u8], link: ClientLink) -> Result<()> {
        let request = ConnectRequest::parse(body)?;
        let kind = match request.cri.connection_type {
            ConnectionRequestInfo::TUNNEL_CONNECTION => ClientSessionKind::Tunnel,
            ConnectionRequestInfo::DEVICE_MANAGEMENT_CONNECTION => {
                if self.device_management_handler.read().await.is_none() {
                    let response = ConnectResponse {
                        channel_id: 0,
                        status: ConnectResponse::STATUS_ERROR_CONNECTION_TYPE,
                        data_endpoint: Hpai::new(self.local_addr),
                        crd: Vec::new(),
                        assigned_address: None,
                    };
                    self.send_reply(ServiceType::ConnectResponse, &response.serialize(), &link)
                        .await?;
                    return Ok(());
                }
                ClientSessionKind::DeviceManagement
            }
            _ => {
                let response = ConnectResponse {
                    channel_id: 0,
                    status: ConnectResponse::STATUS_ERROR_CONNECTION_TYPE,
                    data_endpoint: Hpai::new(self.local_addr),
                    crd: Vec::new(),
                    assigned_address: None,
                };
                self.send_reply(ServiceType::ConnectResponse, &response.serialize(), &link)
                    .await?;
                return Ok(());
            }
        };
        let control_link = self.resolve_link(&request.control_endpoint, &link);
        let data_link = self.resolve_link(&request.data_endpoint, &link);
        let tunnel = if kind == ClientSessionKind::Tunnel {
            let access = self.access();
            let address = match &access {
                Some(access) => access.assign_tunnel(
                    self.secure_user(&link).await,
                    request.cri.individual_address,
                ),
                None => Some(self.individual_address),
            };
            let Some(address) = address else {
                let response = ConnectResponse {
                    channel_id: 0,
                    status: ConnectResponse::STATUS_ERROR_NO_MORE_CONNECTIONS,
                    data_endpoint: Hpai::new(self.local_addr),
                    crd: Vec::new(),
                    assigned_address: None,
                };
                self.send_reply(
                    ServiceType::ConnectResponse,
                    &response.serialize(),
                    &control_link,
                )
                .await?;
                return Ok(());
            };
            Some(TunnelLease { address, access })
        } else {
            None
        };
        let tunnel_address = tunnel.as_ref().map(|lease| lease.address);

        let channel_id = {
            let mut sessions = self.sessions.write().await;
            if let Some(id) = Self::allocate_channel_id(&sessions) {
                sessions.insert(
                    id,
                    Arc::new(ClientSession::new(
                        id,
                        control_link.clone(),
                        data_link.clone(),
                        kind,
                        tunnel,
                    )),
                );
                id
            } else {
                let response = ConnectResponse {
                    channel_id: 0,
                    status: ConnectResponse::STATUS_ERROR_NO_MORE_CONNECTIONS,
                    data_endpoint: Hpai::new(self.local_addr),
                    crd: Vec::new(),
                    assigned_address: None,
                };
                drop(sessions);
                self.send_reply(
                    ServiceType::ConnectResponse,
                    &response.serialize(),
                    &control_link,
                )
                .await?;
                return Ok(());
            }
        };

        let (data_endpoint, crd, assigned_address) = match kind {
            ClientSessionKind::Tunnel => (
                match data_link {
                    ClientLink::Tcp { .. } => Hpai::new_with_tcp_route_back(),
                    ClientLink::Udp { .. } => Hpai::new(self.local_addr),
                },
                build_tunnel_crd(tunnel_address.expect("tunnel sessions hold an address")),
                tunnel_address,
            ),
            ClientSessionKind::DeviceManagement => (
                match data_link {
                    ClientLink::Tcp { .. } => Hpai::new_with_tcp_route_back(),
                    ClientLink::Udp { .. } => Hpai::new(self.local_addr),
                },
                ConnectionRequestInfo::new_with_device_management().serialize(),
                None,
            ),
        };
        let response = ConnectResponse {
            channel_id,
            status: ConnectResponse::STATUS_OK,
            data_endpoint,
            crd,
            assigned_address,
        };
        self.send_reply(
            ServiceType::ConnectResponse,
            &response.serialize(),
            &control_link,
        )
        .await?;
        log_transport!(
            LogLevel::Info,
            "TunnelServer: client {} connected, channel_id={}",
            control_link.peer_addr(),
            channel_id
        );
        Ok(())
    }

    pub(super) async fn data_session(
        &self,
        channel_id: u8,
        link: &ClientLink,
        kind: ClientSessionKind,
    ) -> Option<Arc<ClientSession>> {
        self.sessions
            .read()
            .await
            .get(&channel_id)
            .filter(|session| session.kind == kind && session.link.same_peer(link))
            .cloned()
    }

    /// Process a tunnelling request whose sequence is in order.
    async fn handle_tunnelling_request(
        self: &Arc<Self>,
        body: &[u8],
        session: Arc<ClientSession>,
    ) -> Result<()> {
        let request = TunnellingRequest::parse(body)?;
        let ack = TunnellingAck::new_with_ok_status(
            request.communication_channel_id,
            request.sequence_counter,
        );
        self.send_tunnel_ack(ack, &session.link).await?;
        match parse_cemi_to_telegram(&request.raw_cemi) {
            Ok(mut telegram) => {
                // A client may leave its source empty; the server fills in the
                // tunnel address, so that replies find their way back.
                if telegram.source == IndividualAddress::default()
                    && let Some(lease) = &session.tunnel
                {
                    telegram.source = lease.address;
                }
                let _ = self.telegram_tx.send(telegram);
                let server = self.clone();
                let raw_cemi = request.raw_cemi;
                tokio::spawn(async move {
                    if let Err(error) = server.send_cemi_confirmation(&session, &raw_cemi).await {
                        log_transport!(
                            LogLevel::Warn,
                            "TunnelServer: failed to send L_Data.con: {}",
                            error
                        );
                    }
                });
            }
            Err(e) => {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: bad CEMI from {}: {}",
                    session.link.peer_addr(),
                    e
                );
            }
        }
        Ok(())
    }

    async fn send_tunnel_ack(&self, ack: TunnellingAck, link: &ClientLink) -> Result<()> {
        if matches!(link, ClientLink::Udp { .. }) {
            self.send_reply(ServiceType::TunnellingAck, &ack.serialize(), link)
                .await?;
        }
        Ok(())
    }

    async fn send_cemi_confirmation(&self, session: &ClientSession, raw_cemi: &[u8]) -> Result<()> {
        let mut cemi = CemiFrame::parse(raw_cemi)?;
        if cemi.message_code != MessageCode::LDataReq {
            return Ok(());
        }
        cemi.message_code = MessageCode::LDataCon;
        self.send_cemi_to_session(session, &cemi.serialize()?).await
    }

    async fn handle_tunnelling_ack(
        &self,
        body: &[u8],
        link: &ClientLink,
        kind: ClientSessionKind,
    ) -> Result<()> {
        let ack = TunnellingAck::parse(body)?;
        let session = self
            .data_session(ack.communication_channel_id, link, kind)
            .await;
        if let Some(session) = session {
            let mut pending_ack = session
                .pending_ack
                .lock()
                .expect("pending acknowledgement lock poisoned");
            if let Some((sequence, _)) = pending_ack.as_ref()
                && *sequence == ack.sequence_counter
                && let Some((_, tx)) = pending_ack.take()
            {
                let _ = tx.send(ack);
            }
        }
        Ok(())
    }

    async fn handle_connectionstate_request(&self, body: &[u8], link: ClientLink) -> Result<()> {
        let request = ConnectionstateRequest::parse(body)?;
        let status = {
            let sessions = self.sessions.read().await;
            match sessions
                .get(&request.communication_channel_id)
                .filter(|session| session.control_link.same_peer(&link))
            {
                Some(session) => {
                    session.touch();
                    ConnectionstateResponse::STATUS_OK
                }
                None => ConnectResponse::STATUS_ERROR_CONNECTION_ID,
            }
        };
        let response = ConnectionstateResponse::new(request.communication_channel_id, status);
        self.send_reply(
            ServiceType::ConnectionstateResponse,
            &response.serialize(),
            &link,
        )
        .await
    }

    async fn handle_disconnect_request(&self, body: &[u8], link: ClientLink) -> Result<()> {
        let request = DisconnectRequest::parse(body)?;
        let removed = {
            let mut sessions = self.sessions.write().await;
            if sessions
                .get(&request.communication_channel_id)
                .is_some_and(|session| session.control_link.same_peer(&link))
            {
                sessions.remove(&request.communication_channel_id);
                true
            } else {
                false
            }
        };
        let status = if removed {
            log_transport!(
                LogLevel::Info,
                "TunnelServer: client channel {} disconnected",
                request.communication_channel_id
            );
            DisconnectResponse::STATUS_OK
        } else {
            DisconnectResponse::STATUS_ERROR_CONNECTION_ID
        };
        let response = DisconnectResponse::new(request.communication_channel_id, status);
        let result = self
            .send_reply(
                ServiceType::DisconnectResponse,
                &response.serialize(),
                &link,
            )
            .await;
        #[cfg(feature = "secure")]
        if removed {
            self.secure_sessions
                .write()
                .await
                .remove(&link.session_peer());
        }
        result
    }

    pub(super) async fn send_reply(
        &self,
        service_type: ServiceType,
        body: &[u8],
        link: &ClientLink,
    ) -> Result<()> {
        let frame = KnxIpFrame::try_new(service_type, body.to_vec())?.serialize();
        self.send_session_frame(&frame, link).await
    }

    /// Send one CEMI frame, retrying UDP once after an ACK timeout.
    async fn send_cemi_to_session(&self, session: &ClientSession, cemi: &[u8]) -> Result<()> {
        self.send_to_session(session, ServiceType::TunnellingRequest, |seq| {
            TunnellingRequest::new(session.channel_id, seq, cemi.to_vec()).serialize()
        })
        .await
    }

    /// Send a frame that takes the session's next sequence number, built by
    /// `body`, retrying UDP once after an ACK timeout.
    async fn send_to_session(
        &self,
        session: &ClientSession,
        service_type: ServiceType,
        body: impl FnOnce(u8) -> Vec<u8>,
    ) -> Result<()> {
        let _guard = session.send_lock.lock().await;
        let seq = session.send_seq.load(Ordering::SeqCst);
        let frame = KnxIpFrame::try_new(service_type, body(seq))?.serialize();
        if matches!(session.link, ClientLink::Tcp { .. }) {
            self.send_session_frame(&frame, &session.link).await?;
            session
                .send_seq
                .store(seq.wrapping_add(1), Ordering::SeqCst);
            return Ok(());
        }

        for attempt in 0..2u8 {
            let (tx, rx) = oneshot::channel();
            *session
                .pending_ack
                .lock()
                .expect("pending acknowledgement lock poisoned") = Some((seq, tx));
            self.send_session_frame(&frame, &session.link).await?;

            match tokio::time::timeout(ACK_TIMEOUT, rx).await {
                Ok(Ok(ack)) if ack.status_code == TunnellingAck::STATUS_OK => {
                    session
                        .send_seq
                        .store(seq.wrapping_add(1), Ordering::SeqCst);
                    return Ok(());
                }
                Ok(Ok(_)) => {
                    return Err(TransportError::InvalidConfiguration {
                        details: format!("client rejected {service_type:?}"),
                    }
                    .into());
                }
                _ if attempt == 0 => {
                    log_transport!(
                        LogLevel::Warn,
                        "TunnelServer: ack timeout for channel {}, retrying once",
                        session.channel_id
                    );
                }
                _ => {}
            }
        }
        Err(TransportError::Timeout {
            timeout_ms: ACK_TIMEOUT.as_millis() as u64,
        }
        .into())
    }
}

impl TunnelServer {
    /// Send a telegram to every currently connected tunnelling client.
    ///
    /// # Errors
    ///
    /// Returns an error if the telegram cannot be serialized. Transport failures
    /// are logged and the failed tunnel session is removed.
    pub async fn send(&self, telegram: Telegram) -> Result<()> {
        let cemi = CemiFrame::from_telegram(&telegram, MessageCode::LDataInd).serialize()?;
        let sessions: Vec<_> = self
            .sessions
            .read()
            .await
            .values()
            .filter(|session| session.kind == ClientSessionKind::Tunnel)
            .cloned()
            .collect();
        for session in &sessions {
            if let Err(e) = self.send_cemi_to_session(session, &cemi).await {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: send to {} failed: {}",
                    session.link.peer_addr(),
                    e
                );
                let mut sessions = self.sessions.write().await;
                if sessions
                    .get(&session.channel_id)
                    .is_some_and(|current| Arc::ptr_eq(current, session))
                {
                    sessions.remove(&session.channel_id);
                }
            }
        }
        Ok(())
    }

    /// Subscribe to telegrams received from connected tunnelling clients.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Telegram> {
        self.telegram_tx.subscribe()
    }

    /// Signal the server and all of its connection loops to shut down.
    ///
    /// # Panics
    ///
    /// Panics if the discovery handle lock was poisoned by another thread.
    pub fn shutdown(&self) {
        self.shutdown.send_replace(true);
        if let Some(discovery) = self
            .discovery_handle
            .lock()
            .expect("discovery task lock poisoned")
            .take()
        {
            discovery.abort();
        }
        log_transport!(LogLevel::Info, "TunnelServer shutdown requested");
    }

    /// Return whether shutdown has been requested.
    #[must_use]
    pub fn is_shutdown(&self) -> bool {
        *self.shutdown.borrow()
    }
}

#[cfg(test)]
fn build_tunnelling_frame_with_code(
    telegram: &Telegram,
    channel_id: u8,
    sequence: u8,
    message_code: MessageCode,
) -> Result<Vec<u8>> {
    let request = TunnellingRequest::new(
        channel_id,
        sequence,
        CemiFrame::from_telegram(telegram, message_code).serialize()?,
    );
    Ok(KnxIpFrame::new(ServiceType::TunnellingRequest, request.serialize()).serialize())
}

#[cfg(test)]
fn build_tunnelling_frame(telegram: &Telegram, channel_id: u8, sequence: u8) -> Result<Vec<u8>> {
    build_tunnelling_frame_with_code(telegram, channel_id, sequence, MessageCode::LDataReq)
}

/// Build the Connection Response Data for a tunnel connection CRD:
/// `[struct_len=4, TUNNEL_CONNECTION, addr_high, addr_low]`.
fn build_tunnel_crd(addr: IndividualAddress) -> Vec<u8> {
    let [hi, lo] = addr.raw().to_be_bytes();
    vec![4, ConnectionRequestInfo::TUNNEL_CONNECTION, hi, lo]
}

fn parse_cemi_to_telegram(cemi_data: &[u8]) -> Result<Telegram> {
    Telegram::from_cemi_frame(CemiFrame::parse(cemi_data)?)
}

#[cfg(test)]
mod tests;
