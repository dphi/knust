//! KNXnet/IP device-management client connections.
//!
//! These connections access the server's own interface objects. They are
//! separate from [`super::Connection`], which carries telegrams to the KNX bus.

use std::collections::VecDeque;
use std::fmt::{Debug, Formatter};
use std::net::SocketAddr;
#[cfg(feature = "secure")]
use std::sync::Arc;
use std::time::Duration;

use tokio::net::UdpSocket;
#[cfg(feature = "secure")]
use tokio::sync::{Mutex, RwLock};
use tokio::time::Instant;

#[cfg(feature = "secure")]
use super::SecurityConfig;
use super::frame_transport::{FrameTransport, TcpFrameTransport};
use crate::error::{ProtocolError, Result, TransportError};
use crate::protocol::cemi::{CemiPropertyInfo, CemiPropertyInfoIndication, MessageCode};
use crate::protocol::knxip::{
    ConnectRequest, ConnectResponse, ConnectionRequestInfo, ConnectionstateRequest,
    ConnectionstateResponse, DisconnectRequest, DisconnectResponse, Hpai, KnxIpFrame, ServiceType,
    TunnellingAck, TunnellingRequest,
};
#[cfg(feature = "secure")]
use crate::protocol::knxip::{SessionAuthenticate, SessionRequest, SessionResponse, SessionStatus};
#[cfg(feature = "secure")]
use crate::security::SecureSession;

/// A KNXnet/IP device-management connection over UDP or TCP, optionally using
/// IP Secure.
///
/// Use [`request_cemi`](Self::request_cemi) to send one cEMI request and await
/// its matching response. Requests on a connection are serialized.
pub struct DeviceManagementConnection {
    transport: ManagementTransport,
    gateway: SocketAddr,
    data_endpoint: SocketAddr,
    local_hpai: Hpai,
    channel_id: u8,
    send_sequence: u8,
    receive_sequence: u8,
    pending_indications: VecDeque<CemiPropertyInfoIndication>,
    closed: bool,
}

impl Debug for DeviceManagementConnection {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceManagementConnection")
            .field("gateway", &self.gateway)
            .field("data_endpoint", &self.data_endpoint)
            .field("channel_id", &self.channel_id)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

enum ManagementTransport {
    Udp(UdpSocket),
    Tcp(TcpFrameTransport),
    #[cfg(feature = "secure")]
    Secure(SecureManagementTransport),
}

#[cfg(feature = "secure")]
enum PlainManagementTransport {
    Udp(UdpSocket),
    Tcp(TcpFrameTransport),
}

#[cfg(feature = "secure")]
impl PlainManagementTransport {
    async fn send(&self, destination: SocketAddr, frame: &[u8]) -> Result<()> {
        match self {
            Self::Udp(socket) => send_udp_frame(socket, destination, frame).await,
            Self::Tcp(transport) => transport.send_frame(frame).await,
        }
    }

    async fn receive(&self) -> Result<(KnxIpFrame, Option<SocketAddr>)> {
        match self {
            Self::Udp(socket) => {
                let (frame, source) = receive_udp_frame(socket).await?;
                Ok((frame, Some(source)))
            }
            Self::Tcp(transport) => Ok((KnxIpFrame::parse(&transport.recv_frame().await?)?, None)),
        }
    }
}

#[cfg(feature = "secure")]
struct SecureManagementTransport {
    transport: Arc<PlainManagementTransport>,
    session: Arc<RwLock<SecureSession>>,
    send_lock: Arc<Mutex<()>>,
    last_activity: Arc<Mutex<Instant>>,
    activity_changed: Arc<tokio::sync::Notify>,
    keepalive_cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

#[cfg(feature = "secure")]
impl SecureManagementTransport {
    fn new(
        transport: PlainManagementTransport,
        session: SecureSession,
        destination: SocketAddr,
        interval: Duration,
    ) -> Self {
        let transport = Arc::new(transport);
        let session = Arc::new(RwLock::new(session));
        let send_lock = Arc::new(Mutex::new(()));
        let last_activity = Arc::new(Mutex::new(Instant::now()));
        let activity_changed = Arc::new(tokio::sync::Notify::new());
        let (cancel, mut cancelled) = tokio::sync::oneshot::channel();
        let task_transport = transport.clone();
        let task_session = session.clone();
        let task_send_lock = send_lock.clone();
        let task_activity = last_activity.clone();
        let task_changed = activity_changed.clone();
        let task_destination = destination;
        tokio::spawn(async move {
            let interval = interval.max(Duration::from_secs(1));
            loop {
                let deadline = *task_activity.lock().await + interval;
                tokio::select! {
                    () = tokio::time::sleep_until(deadline) => {
                        let _guard = task_send_lock.lock().await;
                        if Instant::now() < *task_activity.lock().await + interval {
                            continue;
                        }
                        let keepalive = KnxIpFrame::new(
                            ServiceType::SessionStatus,
                            SessionStatus { status: SessionStatus::STATUS_KEEPALIVE }.serialize(),
                        )
                        .serialize();
                        let Ok(encrypted) = task_session
                            .read()
                            .await
                            .encrypt_frame(&keepalive)
                            .await
                        else {
                            break;
                        };
                        if task_transport.send(task_destination, &encrypted).await.is_err() {
                            break;
                        }
                        *task_activity.lock().await = Instant::now();
                        task_changed.notify_one();
                    }
                    () = task_changed.notified() => {}
                    _ = &mut cancelled => break,
                }
            }
        });
        Self {
            transport,
            session,
            send_lock,
            last_activity,
            activity_changed,
            keepalive_cancel: Some(cancel),
        }
    }

    async fn send(&self, destination: SocketAddr, frame: &[u8]) -> Result<()> {
        let _guard = self.send_lock.lock().await;
        let encrypted = self.session.read().await.encrypt_frame(frame).await?;
        self.transport.send(destination, &encrypted).await?;
        *self.last_activity.lock().await = Instant::now();
        self.activity_changed.notify_one();
        Ok(())
    }

    async fn receive(&self) -> Result<(KnxIpFrame, Option<SocketAddr>)> {
        loop {
            let (frame, source) = self.transport.receive().await?;
            if frame.header.service_type != ServiceType::SecureWrapper {
                continue;
            }
            let plain = self
                .session
                .read()
                .await
                .decrypt_frame(&frame.serialize())
                .await?;
            let frame = KnxIpFrame::parse(&plain)?;
            *self.last_activity.lock().await = Instant::now();
            self.activity_changed.notify_one();
            return Ok((frame, source));
        }
    }
}

impl ManagementTransport {
    fn is_tcp(&self) -> bool {
        match self {
            Self::Udp(_) => false,
            Self::Tcp(_) => true,
            #[cfg(feature = "secure")]
            Self::Secure(transport) => {
                matches!(
                    transport.transport.as_ref(),
                    PlainManagementTransport::Tcp(_)
                )
            }
        }
    }

    async fn send(&self, destination: SocketAddr, frame: &[u8]) -> Result<()> {
        match self {
            Self::Udp(socket) => send_udp_frame(socket, destination, frame).await,
            Self::Tcp(transport) => transport.send_frame(frame).await,
            #[cfg(feature = "secure")]
            Self::Secure(transport) => transport.send(destination, frame).await,
        }
    }

    async fn receive(&self) -> Result<(KnxIpFrame, Option<SocketAddr>)> {
        match self {
            Self::Udp(socket) => {
                let (frame, source) = receive_udp_frame(socket).await?;
                Ok((frame, Some(source)))
            }
            Self::Tcp(transport) => Ok((KnxIpFrame::parse(&transport.recv_frame().await?)?, None)),
            #[cfg(feature = "secure")]
            Self::Secure(transport) => transport.receive().await,
        }
    }

    fn stop_keepalive(&mut self) {
        #[cfg(feature = "secure")]
        if let Self::Secure(transport) = self {
            transport.keepalive_cancel.take();
        }
    }
}

#[cfg(feature = "secure")]
async fn secure_management_transport(
    transport: PlainManagementTransport,
    gateway: SocketAddr,
    local_hpai: Hpai,
    security: &SecurityConfig,
    timeout: Duration,
) -> Result<ManagementTransport> {
    let config = security.session_config();
    let mut session = SecureSession::new(&config);
    let public_key: [u8; 32] = session.initialize().await.try_into().map_err(|_| {
        TransportError::InvalidConfiguration {
            details: "ECDH public key was not 32 bytes".into(),
        }
    })?;
    let request = SessionRequest {
        control_endpoint: local_hpai,
        public_key,
    };
    transport
        .send(
            gateway,
            &KnxIpFrame::new(ServiceType::SessionRequest, request.serialize()).serialize(),
        )
        .await?;

    let response = loop {
        let (frame, source) = tokio::time::timeout(timeout, transport.receive())
            .await
            .map_err(|_| TransportError::Timeout {
                timeout_ms: timeout.as_millis() as u64,
            })??;
        if source.is_some_and(|source| source != gateway)
            || frame.header.service_type != ServiceType::SessionResponse
        {
            continue;
        }
        break SessionResponse::parse(&frame.body)?;
    };
    let auth_mac = session
        .process_session_response(response.session_id, &response.public_key, &response.mac)
        .await?;
    let auth = SessionAuthenticate {
        user_id: config.user_id,
        mac: auth_mac
            .try_into()
            .map_err(|_| TransportError::InvalidConfiguration {
                details: "SessionAuthenticate MAC was not 16 bytes".into(),
            })?,
    };
    let frame = KnxIpFrame::new(ServiceType::SessionAuthenticate, auth.serialize()).serialize();
    transport
        .send(gateway, &session.encrypt_frame(&frame).await?)
        .await?;

    let status = loop {
        let (frame, source) = tokio::time::timeout(timeout, transport.receive())
            .await
            .map_err(|_| TransportError::Timeout {
                timeout_ms: timeout.as_millis() as u64,
            })??;
        if source.is_some_and(|source| source != gateway)
            || frame.header.service_type != ServiceType::SecureWrapper
        {
            continue;
        }
        let plain = session.decrypt_frame(&frame.serialize()).await?;
        let frame = KnxIpFrame::parse(&plain)?;
        if frame.header.service_type != ServiceType::SessionStatus {
            continue;
        }
        break SessionStatus::parse(&frame.body)?;
    };
    session.complete_authentication(status.status).await?;
    Ok(ManagementTransport::Secure(SecureManagementTransport::new(
        transport,
        session,
        gateway,
        security.keepalive_interval,
    )))
}

impl DeviceManagementConnection {
    /// Open a UDP device-management connection.
    ///
    /// # Errors
    ///
    /// Returns a socket error if binding or communication fails, a timeout if
    /// no connection response arrives, or a protocol/connection error if the
    /// gateway returns a malformed or rejected response.
    pub async fn connect(
        gateway: SocketAddr,
        local: SocketAddr,
        timeout: Duration,
    ) -> Result<Self> {
        let socket =
            UdpSocket::bind(local)
                .await
                .map_err(|source| TransportError::SocketError {
                    operation: "bind device-management UDP socket".into(),
                    source,
                })?;
        let bound_addr = socket
            .local_addr()
            .map_err(|source| TransportError::SocketError {
                operation: "read device-management UDP socket address".into(),
                source,
            })?;
        let local_hpai = if bound_addr.ip().is_unspecified() {
            Hpai::new_with_route_back()
        } else {
            Hpai::new(bound_addr)
        };
        Self::establish(
            ManagementTransport::Udp(socket),
            gateway,
            local_hpai.clone(),
            local_hpai.clone(),
            local_hpai,
            timeout,
        )
        .await
    }

    #[cfg(feature = "secure")]
    /// Open a UDP device-management connection over KNX IP Secure.
    ///
    /// # Errors
    ///
    /// Returns a socket, timeout, protocol, or connection error if setup fails,
    /// or a security error if session authentication fails.
    pub async fn connect_secure(
        gateway: SocketAddr,
        local: SocketAddr,
        security: &SecurityConfig,
        timeout: Duration,
    ) -> Result<Self> {
        let socket =
            UdpSocket::bind(local)
                .await
                .map_err(|source| TransportError::SocketError {
                    operation: "bind secure device-management UDP socket".into(),
                    source,
                })?;
        let bound_addr = socket
            .local_addr()
            .map_err(|source| TransportError::SocketError {
                operation: "read secure device-management UDP socket address".into(),
                source,
            })?;
        let local_hpai = if bound_addr.ip().is_unspecified() {
            Hpai::new_with_route_back()
        } else {
            Hpai::new(bound_addr)
        };
        let transport = secure_management_transport(
            PlainManagementTransport::Udp(socket),
            gateway,
            local_hpai.clone(),
            security,
            timeout,
        )
        .await?;
        Self::establish(
            transport,
            gateway,
            local_hpai.clone(),
            local_hpai.clone(),
            local_hpai,
            timeout,
        )
        .await
    }

    /// Open a TCP device-management connection.
    ///
    /// # Errors
    ///
    /// Returns a connection or socket error if TCP setup or communication
    /// fails, a timeout if no response arrives, or a protocol/connection error
    /// for a malformed or rejected response.
    pub async fn connect_tcp(gateway: SocketAddr, timeout: Duration) -> Result<Self> {
        let transport = TcpFrameTransport::connect(gateway, timeout)
            .await?
            .transport;
        let hpai = Hpai::new_with_tcp_route_back();
        Self::establish(
            ManagementTransport::Tcp(transport),
            gateway,
            hpai.clone(),
            hpai.clone(),
            hpai,
            timeout,
        )
        .await
    }

    #[cfg(feature = "secure")]
    /// Open a TCP device-management connection over KNX IP Secure.
    ///
    /// # Errors
    ///
    /// Returns a connection, socket, timeout, or protocol error if setup fails,
    /// or a security error if session authentication fails.
    pub async fn connect_tcp_secure(
        gateway: SocketAddr,
        security: &SecurityConfig,
        timeout: Duration,
    ) -> Result<Self> {
        let transport = TcpFrameTransport::connect(gateway, timeout)
            .await?
            .transport;
        let local_hpai = Hpai::new_with_tcp_route_back();
        let transport = secure_management_transport(
            PlainManagementTransport::Tcp(transport),
            gateway,
            local_hpai.clone(),
            security,
            timeout,
        )
        .await?;
        Self::establish(
            transport,
            gateway,
            local_hpai.clone(),
            local_hpai.clone(),
            local_hpai,
            timeout,
        )
        .await
    }

    async fn establish(
        transport: ManagementTransport,
        gateway: SocketAddr,
        control_endpoint: Hpai,
        data_endpoint: Hpai,
        local_hpai: Hpai,
        timeout: Duration,
    ) -> Result<Self> {
        let connect = ConnectRequest {
            control_endpoint,
            data_endpoint,
            cri: ConnectionRequestInfo::new_with_device_management(),
        };
        let frame = KnxIpFrame::new(ServiceType::ConnectRequest, connect.serialize()).serialize();
        transport.send(gateway, &frame).await?;

        let response = loop {
            let (frame, source) = tokio::time::timeout(timeout, transport.receive())
                .await
                .map_err(|_| TransportError::Timeout {
                    timeout_ms: timeout.as_millis() as u64,
                })??;
            if source.is_some_and(|source| source != gateway)
                || frame.header.service_type != ServiceType::ConnectResponse
            {
                continue;
            }
            break ConnectResponse::parse(&frame.body)?;
        };
        if !response.is_success() {
            return Err(TransportError::ConnectionFailed {
                address: gateway.to_string(),
                source: std::io::Error::other(format!(
                    "device-management connection rejected with status 0x{:02X}",
                    response.status
                )),
            }
            .into());
        }
        let response_endpoint = if response.data_endpoint.port == 0
            || response.data_endpoint.ip_addr.is_unspecified()
        {
            gateway
        } else {
            response.data_endpoint.socket_addr()
        };
        let data_endpoint = if matches!(transport, ManagementTransport::Tcp(_)) {
            gateway
        } else {
            response_endpoint
        };

        Ok(Self {
            transport,
            gateway,
            data_endpoint,
            local_hpai,
            channel_id: response.channel_id,
            send_sequence: 0,
            receive_sequence: 0,
            pending_indications: VecDeque::new(),
            closed: false,
        })
    }

    /// Send a cEMI frame and wait for a response with the requested message code.
    ///
    /// The KNXnet/IP request is repeated up to three times if its device-configuration
    /// acknowledgement is lost. `timeout` bounds each acknowledgement and response wait.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an empty request,
    /// [`TransportError::ConnectionClosed`] for a closed channel, or
    /// [`TransportError::Timeout`] if acknowledgement or response waits expire.
    /// Transport and protocol errors from sending or receiving are propagated.
    pub async fn request_cemi(
        &mut self,
        cemi: &[u8],
        expected_response: MessageCode,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        self.request_cemi_matching(
            cemi,
            expected_response,
            |response| response.first() == Some(&expected_response.to_u8()),
            timeout,
        )
        .await
    }

    /// Read a property of the KNXnet/IP server's own interface objects.
    ///
    /// # Errors
    ///
    /// Returns a property-header validation error, a channel, transport, or
    /// timeout error, or [`TransportError::InvalidConfiguration`] when the
    /// device returns a cEMI property error.
    pub async fn read_property(
        &mut self,
        property: CemiPropertyInfo,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        use crate::protocol::cemi::{CemiPropertyReadRequest, CemiPropertyReadResponse};

        let request = CemiPropertyReadRequest { property }.encode()?;
        let response = self
            .request_cemi_matching(
                &request,
                MessageCode::MPropReadCon,
                |bytes| {
                    CemiPropertyReadResponse::decode(bytes)
                        .is_ok_and(|response| same_property(response.property, property))
                },
                timeout,
            )
            .await?;
        let response = CemiPropertyReadResponse::decode(&response)?;
        if let Some(error_code) = response.error_code {
            return Err(TransportError::InvalidConfiguration {
                details: format!("property read failed with cEMI error 0x{error_code:02X}"),
            }
            .into());
        }
        Ok(response.data)
    }

    /// Write a property of the KNXnet/IP server's own interface objects.
    ///
    /// # Errors
    ///
    /// Returns a property-request validation error, a channel, transport, or
    /// timeout error, or [`TransportError::InvalidConfiguration`] when the
    /// device returns a cEMI property error.
    pub async fn write_property(
        &mut self,
        property: CemiPropertyInfo,
        data: &[u8],
        timeout: Duration,
    ) -> Result<()> {
        use crate::protocol::cemi::{CemiPropertyWriteRequest, CemiPropertyWriteResponse};

        let request = CemiPropertyWriteRequest {
            property,
            data: data.to_vec(),
        }
        .encode()?;
        let response = self
            .request_cemi_matching(
                &request,
                MessageCode::MPropWriteCon,
                |bytes| {
                    CemiPropertyWriteResponse::decode(bytes)
                        .is_ok_and(|response| same_property(response.property, property))
                },
                timeout,
            )
            .await?;
        let response = CemiPropertyWriteResponse::decode(&response)?;
        if let Some(error_code) = response.error_code {
            return Err(TransportError::InvalidConfiguration {
                details: format!("property write failed with cEMI error 0x{error_code:02X}"),
            }
            .into());
        }
        Ok(())
    }

    async fn request_cemi_matching<F>(
        &mut self,
        cemi: &[u8],
        expected_response: MessageCode,
        matches: F,
        timeout: Duration,
    ) -> Result<Vec<u8>>
    where
        F: Fn(&[u8]) -> bool,
    {
        if self.closed {
            return Err(TransportError::ConnectionClosed.into());
        }
        if cemi.is_empty() {
            return Err(ProtocolError::InvalidFrame {
                details: "Device-management request must contain a cEMI frame".into(),
            }
            .into());
        }

        let sequence = self.send_sequence;
        let request = TunnellingRequest::new(self.channel_id, sequence, cemi.to_vec());
        let frame =
            KnxIpFrame::try_new(ServiceType::DeviceConfigurationRequest, request.serialize())?
                .serialize();
        let mut response = None;
        let mut acknowledged = false;

        let is_tcp = self.transport.is_tcp();
        for _ in 0..=if is_tcp { 0 } else { 3 } {
            self.transport.send(self.data_endpoint, &frame).await?;
            let deadline = Instant::now() + timeout;
            loop {
                let event =
                    match tokio::time::timeout_at(deadline, self.next_event(expected_response))
                        .await
                    {
                        Ok(result) => result?,
                        Err(_) => break,
                    };
                match event {
                    DeviceManagementEvent::Acknowledged => {
                        acknowledged = true;
                        break;
                    }
                    DeviceManagementEvent::Response(raw_cemi) if matches(&raw_cemi) => {
                        response = Some(raw_cemi);
                        if is_tcp {
                            break;
                        }
                    }
                    DeviceManagementEvent::Indication(indication) => {
                        self.pending_indications.push_back(indication);
                    }
                    DeviceManagementEvent::Response(_)
                    | DeviceManagementEvent::Heartbeat(_)
                    | DeviceManagementEvent::Ignored => {}
                }
            }
            if acknowledged || response.is_some() {
                break;
            }
        }

        if !acknowledged && response.is_none() {
            self.closed = true;
            return Err(TransportError::Timeout {
                timeout_ms: timeout.as_millis() as u64,
            }
            .into());
        }
        self.send_sequence = self.send_sequence.wrapping_add(1);
        if let Some(response) = response {
            return Ok(response);
        }

        let deadline = Instant::now() + timeout;
        loop {
            match tokio::time::timeout_at(deadline, self.next_event(expected_response)).await {
                Ok(Ok(DeviceManagementEvent::Response(raw_cemi))) if matches(&raw_cemi) => {
                    return Ok(raw_cemi);
                }
                Ok(Ok(DeviceManagementEvent::Indication(indication))) => {
                    self.pending_indications.push_back(indication);
                }
                Ok(Ok(
                    DeviceManagementEvent::Acknowledged
                    | DeviceManagementEvent::Heartbeat(_)
                    | DeviceManagementEvent::Ignored
                    | DeviceManagementEvent::Response(_),
                )) => {}
                Ok(Err(error)) => return Err(error),
                Err(_) => {
                    return Err(TransportError::Timeout {
                        timeout_ms: timeout.as_millis() as u64,
                    }
                    .into());
                }
            }
        }
    }

    /// Wait for the next unsolicited `M_PropInfo.ind` message from the server.
    ///
    /// Indications received while another request is in progress are queued
    /// and returned here afterward.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ConnectionClosed`] for a closed channel or
    /// [`TransportError::Timeout`] if no indication arrives before the deadline.
    /// Transport and protocol errors from receiving are propagated.
    pub async fn receive_property_info_indication(
        &mut self,
        timeout: Duration,
    ) -> Result<CemiPropertyInfoIndication> {
        if let Some(indication) = self.pending_indications.pop_front() {
            return Ok(indication);
        }
        if self.closed {
            return Err(TransportError::ConnectionClosed.into());
        }
        let deadline = Instant::now() + timeout;
        loop {
            match tokio::time::timeout_at(deadline, self.next_event(MessageCode::MPropInfoInd))
                .await
            {
                Ok(Ok(DeviceManagementEvent::Indication(indication))) => return Ok(indication),
                Ok(Ok(
                    DeviceManagementEvent::Acknowledged
                    | DeviceManagementEvent::Heartbeat(_)
                    | DeviceManagementEvent::Ignored
                    | DeviceManagementEvent::Response(_),
                )) => {}
                Ok(Err(error)) => return Err(error),
                Err(_) => {
                    return Err(TransportError::Timeout {
                        timeout_ms: timeout.as_millis() as u64,
                    }
                    .into());
                }
            }
        }
    }

    /// Check that the device-management channel is still open.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ConnectionClosed`] for a closed or rejected
    /// channel, [`TransportError::Timeout`] if no response arrives, or a
    /// transport or protocol error if communication or parsing fails.
    pub async fn heartbeat(&mut self, timeout: Duration) -> Result<()> {
        if self.closed {
            return Err(TransportError::ConnectionClosed.into());
        }
        let request = ConnectionstateRequest::new(self.channel_id, self.local_hpai.clone());
        self.transport
            .send(
                self.gateway,
                &KnxIpFrame::new(ServiceType::ConnectionstateRequest, request.serialize())
                    .serialize(),
            )
            .await?;
        let deadline = Instant::now() + timeout;
        loop {
            let event =
                tokio::time::timeout_at(deadline, self.next_event(MessageCode::MPropInfoInd))
                    .await
                    .map_err(|_| TransportError::Timeout {
                        timeout_ms: timeout.as_millis() as u64,
                    })??;
            match event {
                DeviceManagementEvent::Heartbeat(success) => {
                    return if success {
                        Ok(())
                    } else {
                        Err(TransportError::ConnectionClosed.into())
                    };
                }
                DeviceManagementEvent::Indication(indication) => {
                    self.pending_indications.push_back(indication);
                }
                DeviceManagementEvent::Acknowledged
                | DeviceManagementEvent::Response(_)
                | DeviceManagementEvent::Ignored => {}
            }
        }
    }

    /// Close the device-management channel with a KNXnet/IP disconnect exchange.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::ConnectionClosed`] if the gateway rejects
    /// the disconnect, [`TransportError::Timeout`] if no response arrives, or
    /// a transport or protocol error if communication or parsing fails.
    pub async fn disconnect(&mut self, timeout: Duration) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        let request = DisconnectRequest::new(self.channel_id, self.local_hpai.clone());
        self.transport
            .send(
                self.gateway,
                &KnxIpFrame::new(ServiceType::DisconnectRequest, request.serialize()).serialize(),
            )
            .await?;
        let deadline = Instant::now() + timeout;
        loop {
            let (frame, source) = tokio::time::timeout_at(deadline, self.transport.receive())
                .await
                .map_err(|_| TransportError::Timeout {
                    timeout_ms: timeout.as_millis() as u64,
                })??;
            if source.is_some_and(|source| source != self.gateway)
                || frame.header.service_type != ServiceType::DisconnectResponse
            {
                continue;
            }
            let response = DisconnectResponse::parse(&frame.body)?;
            if response.communication_channel_id == self.channel_id {
                self.closed = true;
                self.transport.stop_keepalive();
                return if response.is_success() {
                    Ok(())
                } else {
                    Err(TransportError::ConnectionClosed.into())
                };
            }
        }
    }

    async fn next_event(&mut self, expected: MessageCode) -> Result<DeviceManagementEvent> {
        let (frame, source) = self.transport.receive().await?;
        if source.is_some_and(|source| source != self.gateway && source != self.data_endpoint) {
            return Ok(DeviceManagementEvent::Ignored);
        }
        match frame.header.service_type {
            ServiceType::ConnectionstateResponse
                if source.is_none_or(|source| source == self.gateway) =>
            {
                let response = ConnectionstateResponse::parse(&frame.body)?;
                if response.communication_channel_id == self.channel_id {
                    return Ok(DeviceManagementEvent::Heartbeat(response.is_success()));
                }
            }
            ServiceType::DeviceConfigurationAck => {
                if self.transport.is_tcp() {
                    return Ok(DeviceManagementEvent::Ignored);
                }
                let ack = TunnellingAck::parse(&frame.body)?;
                if ack.communication_channel_id == self.channel_id
                    && ack.sequence_counter == self.send_sequence
                {
                    if !ack.is_success() {
                        return Err(TransportError::InvalidConfiguration {
                            details: format!(
                                "device-management request rejected with status 0x{:02X}",
                                ack.status_code
                            ),
                        }
                        .into());
                    }
                    return Ok(DeviceManagementEvent::Acknowledged);
                }
            }
            ServiceType::DeviceConfigurationRequest => {
                let request = TunnellingRequest::parse(&frame.body)?;
                if request.communication_channel_id != self.channel_id {
                    return Ok(DeviceManagementEvent::Ignored);
                }
                let expected_sequence = self.receive_sequence;
                let repeated_sequence = expected_sequence.wrapping_sub(1);
                if self.transport.is_tcp() || request.sequence_counter == expected_sequence {
                    self.receive_sequence = expected_sequence.wrapping_add(1);
                    if !self.transport.is_tcp() {
                        self.send_device_configuration_ack(request.sequence_counter)
                            .await?;
                    }
                    if request.raw_cemi.first() == Some(&MessageCode::MPropInfoInd.to_u8()) {
                        return Ok(DeviceManagementEvent::Indication(
                            CemiPropertyInfoIndication::parse(&request.raw_cemi)?,
                        ));
                    }
                    if request.raw_cemi.first() == Some(&expected.to_u8()) {
                        return Ok(DeviceManagementEvent::Response(request.raw_cemi));
                    }
                } else if request.sequence_counter == repeated_sequence {
                    self.send_device_configuration_ack(request.sequence_counter)
                        .await?;
                } else {
                    return Ok(DeviceManagementEvent::Ignored);
                }
            }
            _ => {}
        }
        Ok(DeviceManagementEvent::Ignored)
    }

    async fn send_device_configuration_ack(&self, sequence: u8) -> Result<()> {
        let ack = TunnellingAck::new(self.channel_id, sequence, TunnellingAck::STATUS_OK);
        self.transport
            .send(
                self.data_endpoint,
                &KnxIpFrame::new(ServiceType::DeviceConfigurationAck, ack.serialize()).serialize(),
            )
            .await
    }
}

enum DeviceManagementEvent {
    Acknowledged,
    Heartbeat(bool),
    Response(Vec<u8>),
    Indication(CemiPropertyInfoIndication),
    Ignored,
}

fn same_property(left: CemiPropertyInfo, right: CemiPropertyInfo) -> bool {
    left.object_type == right.object_type
        && left.object_instance == right.object_instance
        && left.property_id == right.property_id
}

async fn send_udp_frame(socket: &UdpSocket, destination: SocketAddr, frame: &[u8]) -> Result<()> {
    socket
        .send_to(frame, destination)
        .await
        .map(|_| ())
        .map_err(|source| {
            TransportError::SocketError {
                operation: "send device-management frame".into(),
                source,
            }
            .into()
        })
}

async fn receive_udp_frame(socket: &UdpSocket) -> Result<(KnxIpFrame, SocketAddr)> {
    let mut buffer = vec![0; usize::from(u16::MAX)];
    let (length, source) =
        socket
            .recv_from(&mut buffer)
            .await
            .map_err(|source| TransportError::SocketError {
                operation: "receive device-management frame".into(),
                source,
            })?;
    Ok((KnxIpFrame::parse(&buffer[..length])?, source))
}

#[cfg(test)]
mod tests;
