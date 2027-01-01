//! KNX/IP routing connection implementation.

use super::connection::{Connection, ConnectionStats, TransportState};
use crate::error::{Result, TransportError};
use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::knxip::{KnxIpFrame, ServiceType};
use std::any::Any;
use std::fmt::{Debug, Formatter};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Mutex as StdMutex;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::Notify;
use tokio::time::Instant as TokioInstant;

fn configure_multicast(socket: &UdpSocket, interface: Ipv4Addr) -> std::io::Result<()> {
    let socket_ref = socket2::SockRef::from(socket);
    socket_ref.set_multicast_ttl_v4(16)?;
    socket_ref.set_multicast_if_v4(&interface)
}

pub(super) fn bind_multicast_listener(
    group: Ipv4Addr,
    port: u16,
    interface: Ipv4Addr,
) -> std::io::Result<UdpSocket> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None)?;
    #[cfg(windows)]
    let bind_ip = Ipv4Addr::UNSPECIFIED;
    #[cfg(not(windows))]
    let bind_ip = group;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((bind_ip, port)).into())?;
    socket.join_multicast_v4(&group, &interface)?;
    UdpSocket::from_std(socket.into())
}

use super::flow_control::FlowControl;

/// KNX/IP routing connection using multicast
pub struct RoutingConnection {
    send_socket: Arc<UdpSocket>,
    receive_socket: Arc<UdpSocket>,
    multicast_addr: SocketAddr,
    local_addr: SocketAddr,
    interface: Ipv4Addr,
    state: Arc<RwLock<TransportState>>,
    stats: Arc<RwLock<ConnectionStats>>,
    established_at: Option<Instant>,
    routing_busy_count: Arc<RwLock<u32>>,
    lost_message_count: Arc<RwLock<u32>>,
    flow: StdMutex<FlowControl>,
    send_lock: AsyncMutex<()>,
    flow_changed: Notify,
}

impl Debug for RoutingConnection {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoutingConnection")
            .field("multicast_addr", &self.multicast_addr)
            .field("local_addr", &self.local_addr)
            .field("interface", &self.interface)
            .finish_non_exhaustive()
    }
}

impl RoutingConnection {
    /// Standard KNX/IP multicast address
    pub const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(224, 0, 23, 12);
    /// Standard KNX/IP routing multicast port.
    pub const MULTICAST_PORT: u16 = 3671;

    /// Create a new routing connection
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidConfiguration`] for an IPv6 interface.
    /// Returns [`TransportError::SocketError`] if the outbound interface cannot
    /// be determined or the UDP sockets cannot be opened.
    pub async fn try_new(local_addr: Option<IpAddr>) -> Result<Self> {
        Self::try_new_with_multicast(
            local_addr,
            SocketAddrV4::new(Self::MULTICAST_ADDR, Self::MULTICAST_PORT),
        )
        .await
    }

    /// Create a routing connection with a custom multicast group and port.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidConfiguration`] for an IPv6 interface,
    /// a non-multicast group, or port zero. Socket errors are also returned.
    pub async fn try_new_with_multicast(
        local_addr: Option<IpAddr>,
        multicast_addr: SocketAddrV4,
    ) -> Result<Self> {
        if !multicast_addr.ip().is_multicast() || multicast_addr.port() == 0 {
            return Err(TransportError::InvalidConfiguration {
                details: "Routing requires a multicast IPv4 address and a nonzero port".to_owned(),
            }
            .into());
        }
        let interface = match local_addr {
            Some(IpAddr::V4(ip)) => ip,
            Some(IpAddr::V6(_)) => {
                return Err(TransportError::InvalidConfiguration {
                    details: "KNX routing multicast requires an IPv4 interface".to_owned(),
                }
                .into());
            }
            None => Ipv4Addr::UNSPECIFIED,
        };
        Self::bind_with_multicast(interface, multicast_addr).await
    }

    /// Create a new routing connection with specific interface
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::SocketError`] if binding or configuring the UDP
    /// socket, querying its local address, or joining the KNX multicast group on
    /// `interface_addr` fails.
    pub async fn try_new_with_interface(interface_addr: Ipv4Addr) -> Result<Self> {
        Self::try_new(Some(interface_addr.into())).await
    }

    async fn bind_with_multicast(
        interface_addr: Ipv4Addr,
        multicast_addr: SocketAddrV4,
    ) -> Result<Self> {
        let (send_socket, receive_socket, local_addr, interface) = async {
            let interface = if interface_addr.is_unspecified() {
                let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
                route.connect(multicast_addr).await?;
                let SocketAddr::V4(address) = route.local_addr()? else {
                    return Err(std::io::Error::other(
                        "IPv4 multicast route returned an IPv6 address",
                    ));
                };
                *address.ip()
            } else {
                interface_addr
            };
            let send = UdpSocket::bind((interface, 0)).await?;
            configure_multicast(&send, interface)?;
            let receive =
                bind_multicast_listener(*multicast_addr.ip(), multicast_addr.port(), interface)?;
            let local_addr = send.local_addr()?;
            Ok::<_, std::io::Error>((send, receive, local_addr, interface))
        }
        .await
        .map_err(|source| TransportError::SocketError {
            operation: "bind_routing_multicast".to_owned(),
            source,
        })?;

        Ok(Self {
            send_socket: Arc::new(send_socket),
            receive_socket: Arc::new(receive_socket),
            multicast_addr: multicast_addr.into(),
            local_addr,
            interface,
            state: Arc::new(RwLock::new(TransportState::Connected)),
            stats: Arc::new(RwLock::new(ConnectionStats::default())),
            established_at: Some(Instant::now()),
            routing_busy_count: Arc::new(RwLock::new(0)),
            lost_message_count: Arc::new(RwLock::new(0)),
            flow: StdMutex::new(FlowControl::default()),
            send_lock: AsyncMutex::new(()),
            flow_changed: Notify::new(),
        })
    }

    /// Process incoming routing messages and handle routing-specific frames
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidConfiguration`] if `frame_data` isn't
    /// a valid KNX/IP frame.
    pub async fn process_routing_message(&self, frame_data: &[u8]) -> Result<Vec<u8>> {
        // Parse the KNX/IP frame
        let frame =
            KnxIpFrame::parse(frame_data).map_err(|e| TransportError::InvalidConfiguration {
                details: format!("Failed to parse routing frame: {e}"),
            })?;

        self.process_routing_frame(frame).await
    }

    async fn process_routing_frame(&self, frame: KnxIpFrame) -> Result<Vec<u8>> {
        match frame.header.service_type {
            ServiceType::RoutingIndication => {
                // This is a normal routing message containing CEMI data
                // Return the CEMI payload for further processing
                Ok(frame.body)
            }
            ServiceType::RoutingLostMessage => {
                // Handle lost message indication
                if frame.body.len() != 4 || frame.body[0] != 4 {
                    return Err(TransportError::InvalidConfiguration {
                        details: "Invalid routing lost message body".to_string(),
                    }
                    .into());
                }
                self.handle_routing_lost_message(&frame.body);
                // Return empty vec as this is a control message
                Ok(Vec::new())
            }
            ServiceType::RoutingBusy => {
                // Handle routing busy indication
                self.handle_routing_busy(&frame.body).await?;
                // Return empty vec as this is a control message
                Ok(Vec::new())
            }
            _ => {
                // For other service types, return the body as-is
                Ok(frame.body)
            }
        }
    }

    /// Handle routing lost message indication
    fn handle_routing_lost_message(&self, body: &[u8]) {
        // Increment lost message counter
        if let Ok(mut count) = self.lost_message_count.write() {
            *count += 1;
        }

        // Update statistics
        if let Ok(mut stats) = self.stats.write() {
            stats.record_receive_error(&"Routing lost message received");
        }

        log_transport!(
            LogLevel::Warn,
            "KNX/IP routing lost message indication: {} messages lost (device state {})",
            u16::from_be_bytes([body[2], body[3]]),
            body[1]
        );
    }

    async fn handle_routing_busy(&self, body: &[u8]) -> Result<()> {
        use rand::RngExt;

        if body.len() != 6 || body[0] != 6 {
            return Err(TransportError::InvalidConfiguration {
                details: "RoutingBusy must contain a six-byte structure".to_string(),
            }
            .into());
        }
        let wait = u16::from_be_bytes([body[2], body[3]]);
        let random = rand::rng().random::<f64>();
        self.flow.lock().expect("routing flow lock poisoned").busy(
            TokioInstant::now(),
            Duration::from_millis(u64::from(wait)),
            random,
        );
        self.flow_changed.notify_waiters();
        if let Ok(mut count) = self.routing_busy_count.write() {
            *count += 1;
        }
        if let Ok(mut stats) = self.stats.write() {
            stats.record_receive_error(&format!(
                "Routing busy: device_state=0x{:02X}, wait_time={wait}ms",
                body[1]
            ));
        }
        Ok(())
    }

    /// Send cEMI data in one KNX/IP routing indication.
    ///
    /// # Errors
    ///
    /// Returns an error if the connection is closed or sending the datagram fails.
    pub async fn send_routing_indication(&self, cemi_data: &[u8]) -> Result<()> {
        let frame = KnxIpFrame::try_new(ServiceType::RoutingIndication, cemi_data.to_vec())?;
        Connection::send(self, &frame.serialize()).await
    }

    /// Get routing-specific statistics
    #[must_use]
    pub fn routing_stats(&self) -> RoutingStats {
        let busy_count = self.routing_busy_count.read().map_or(0, |c| *c);
        let lost_count = self.lost_message_count.read().map_or(0, |c| *c);

        RoutingStats {
            routing_busy_count: busy_count,
            lost_message_count: lost_count,
            uptime: self.uptime(),
        }
    }

    /// Get connection uptime
    #[must_use]
    pub fn uptime(&self) -> Option<Duration> {
        self.established_at.map(|start| start.elapsed())
    }

    /// Check if connection is active
    #[must_use]
    pub fn is_connected(&self) -> bool {
        matches!(self.state(), TransportState::Connected)
    }

    /// Get the local address and ephemeral port used for outgoing datagrams.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Get multicast address
    #[must_use]
    pub fn multicast_addr(&self) -> SocketAddr {
        self.multicast_addr
    }
}

#[async_trait::async_trait]
impl Connection for RoutingConnection {
    async fn send(&self, frame: &[u8]) -> Result<()> {
        if !self.is_connected() {
            return Err(TransportError::ConnectionClosed.into());
        }

        let indication =
            KnxIpFrame::parse(frame)?.header.service_type == ServiceType::RoutingIndication;
        let _send_guard = if indication {
            Some(self.send_lock.lock().await)
        } else {
            None
        };
        if indication {
            loop {
                let changed = self.flow_changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !self.is_connected() {
                    return Err(TransportError::ConnectionClosed.into());
                }
                let now = TokioInstant::now();
                let until = self
                    .flow
                    .lock()
                    .expect("routing flow lock poisoned")
                    .deadline(now);
                if until <= now {
                    break;
                }
                tokio::select! {
                    () = tokio::time::sleep_until(until) => {}
                    () = &mut changed => {}
                }
            }
        }
        self.send_socket
            .send_to(frame, self.multicast_addr)
            .await
            .map_err(|e| {
                if let Ok(mut stats) = self.stats.write() {
                    stats.record_send_error(&e);
                }
                TransportError::SocketError {
                    operation: "send_to".to_string(),
                    source: e,
                }
            })?;

        if indication {
            self.flow
                .lock()
                .expect("routing flow lock poisoned")
                .sent(TokioInstant::now());
        }
        if let Ok(mut stats) = self.stats.write() {
            stats.frames_sent += 1;
        }
        Ok(())
    }

    async fn recv(&self) -> Result<Vec<u8>> {
        if !self.is_connected() {
            return Err(TransportError::ConnectionClosed.into());
        }

        loop {
            let mut buf = vec![0u8; 1024];
            let (len, source) = self.receive_socket.recv_from(&mut buf).await.map_err(|e| {
                if let Ok(mut stats) = self.stats.write() {
                    stats.record_receive_error(&e);
                }
                TransportError::SocketError {
                    operation: "recv_from".to_string(),
                    source: e,
                }
            })?;
            if source == self.local_addr {
                continue;
            }
            buf.truncate(len);

            let Ok(frame) = KnxIpFrame::parse(&buf) else {
                continue;
            };
            if !matches!(
                frame.header.service_type,
                ServiceType::RoutingIndication
                    | ServiceType::RoutingBusy
                    | ServiceType::RoutingLostMessage
            ) {
                continue;
            }

            // Consume routing control messages; the application expects full KNX/IP frames.
            if self.process_routing_frame(frame).await?.is_empty() {
                continue;
            }
            if let Ok(mut stats) = self.stats.write() {
                stats.frames_received += 1;
            }
            return Ok(buf);
        }
    }

    async fn close(&self) -> Result<()> {
        *self.state.write().expect("routing state lock poisoned") = TransportState::Disconnecting;

        self.flow_changed.notify_waiters();

        // Leave multicast group
        let SocketAddr::V4(multicast_addr) = self.multicast_addr else {
            return Err(TransportError::InvalidConfiguration {
                details: "Routing multicast address must be IPv4".to_owned(),
            }
            .into());
        };
        let result = self
            .receive_socket
            .leave_multicast_v4(*multicast_addr.ip(), self.interface);

        *self.state.write().expect("routing state lock poisoned") = TransportState::Disconnected;

        result.map_err(|e| TransportError::SocketError {
            operation: "leave_multicast".to_string(),
            source: e,
        })?;

        Ok(())
    }

    fn state(&self) -> TransportState {
        *self.state.read().expect("routing state lock poisoned")
    }

    fn stats(&self) -> ConnectionStats {
        let mut stats = self
            .stats
            .read()
            .expect("routing statistics lock poisoned")
            .clone();

        // Update uptime if connected
        if let Some(uptime) = self.uptime() {
            stats.uptime_seconds = uptime.as_secs();
        }

        stats
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Routing-specific statistics
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct RoutingStats {
    /// Number of routing busy messages received
    pub routing_busy_count: u32,

    /// Number of lost message indications received
    pub lost_message_count: u32,

    /// Connection uptime
    pub uptime: Option<Duration>,
}

#[cfg(test)]
mod health_tests {
    use super::*;

    async fn test_connection(destination: SocketAddr) -> RoutingConnection {
        let socket = Arc::new(
            UdpSocket::bind("127.0.0.1:0")
                .await
                .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed"),
        );
        let local_addr = socket
            .local_addr()
            .expect("socket.local_addr() should succeed");
        RoutingConnection {
            send_socket: socket.clone(),
            receive_socket: socket,
            multicast_addr: destination,
            local_addr,
            interface: Ipv4Addr::LOCALHOST,
            state: Arc::new(RwLock::new(TransportState::Connected)),
            stats: Arc::new(RwLock::new(ConnectionStats::default())),
            established_at: Some(Instant::now()),
            routing_busy_count: Arc::new(RwLock::new(0)),
            lost_message_count: Arc::new(RwLock::new(0)),
            flow: StdMutex::new(FlowControl::default()),
            send_lock: AsyncMutex::new(()),
            flow_changed: Notify::new(),
        }
    }

    #[tokio::test]
    async fn multicast_socket_uses_knx_ttl_and_selected_interface() {
        let socket = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        configure_multicast(&socket, Ipv4Addr::LOCALHOST)
            .expect("configure_multicast(&socket, Ipv4Addr::LOCALHOST) should succeed");
        let socket_ref = socket2::SockRef::from(&socket);
        assert_eq!(
            socket_ref
                .multicast_ttl_v4()
                .expect("socket_ref.multicast_ttl_v4() should succeed"),
            16
        );
        assert_eq!(
            socket_ref
                .multicast_if_v4()
                .expect("socket_ref.multicast_if_v4() should succeed"),
            Ipv4Addr::LOCALHOST
        );
    }

    #[tokio::test]
    async fn routing_peers_use_configured_multicast_group_and_port() {
        let probe = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("a temporary port should be available");
        let port = probe
            .local_addr()
            .expect("the port should be available")
            .port();
        drop(probe);
        let multicast = SocketAddrV4::new(Ipv4Addr::new(239, 255, 42, 1), port);
        let first =
            RoutingConnection::try_new_with_multicast(Some(Ipv4Addr::LOCALHOST.into()), multicast)
                .await
                .expect("the first routing peer should connect");
        let second =
            RoutingConnection::try_new_with_multicast(Some(Ipv4Addr::LOCALHOST.into()), multicast)
                .await
                .expect("the second routing peer should connect");
        assert_eq!(first.multicast_addr(), SocketAddr::V4(multicast));

        let frame = KnxIpFrame::new(ServiceType::RoutingIndication, vec![1]);
        first
            .send(&frame.serialize())
            .await
            .expect("send should succeed");
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), second.recv())
                .await
                .expect("the second peer should receive the frame")
                .expect("receive should succeed"),
            frame.serialize()
        );
        first.close().await.expect("the first peer should close");
        second.close().await.expect("the second peer should close");
    }

    #[tokio::test]
    async fn routing_rejects_invalid_multicast_endpoints() {
        use crate::transport::{ConnectionConfig, ConnectionType};

        for endpoint in [
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 3671),
            SocketAddrV4::new(Ipv4Addr::new(239, 255, 42, 1), 0),
        ] {
            assert!(
                RoutingConnection::try_new_with_multicast(None, endpoint)
                    .await
                    .is_err()
            );
            let config = ConnectionConfig {
                connection_type: ConnectionType::Routing,
                routing_multicast: endpoint,
                ..Default::default()
            };
            assert!(config.validate().is_err());
        }
    }

    #[tokio::test]
    async fn routing_peers_exchange_multicast_without_receiving_their_own_frames() {
        let interface = Ipv4Addr::LOCALHOST;
        let first = RoutingConnection::try_new(Some(interface.into()))
            .await
            .expect("RoutingConnection::try_new(Some(interface.into(... should succeed");
        let second = RoutingConnection::try_new_with_interface(interface)
            .await
            .expect("RoutingConnection::try_new_with_interface(inter... should succeed");
        assert_eq!(first.local_addr().ip(), IpAddr::V4(interface));
        assert_ne!(first.local_addr(), second.local_addr());

        let search = KnxIpFrame::new(ServiceType::SearchRequest, vec![8, 1, 0, 0, 0, 0, 0, 0]);
        first
            .send(&search.serialize())
            .await
            .expect("first.send(&search.serialize()).await should succeed");
        let outbound = KnxIpFrame::new(ServiceType::RoutingIndication, vec![1]);
        first
            .send(&outbound.serialize())
            .await
            .expect("first.send(&outbound.serialize()).await should succeed");
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), second.recv())
                .await
                .expect("value should be present")
                .expect("value should be present"),
            outbound.serialize()
        );

        let reply = KnxIpFrame::new(ServiceType::RoutingIndication, vec![2]);
        second
            .send(&reply.serialize())
            .await
            .expect("second.send(&reply.serialize()).await should succeed");
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), first.recv())
                .await
                .expect("value should be present")
                .expect("value should be present"),
            reply.serialize()
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(50), second.recv())
                .await
                .is_err()
        );

        first
            .close()
            .await
            .expect("first.close().await should succeed");
        assert_eq!(first.state(), TransportState::Disconnected);
        second
            .close()
            .await
            .expect("second.close().await should succeed");
    }

    #[tokio::test]
    async fn routing_send_preserves_frames_and_wraps_cemi_only_once() {
        use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
        use crate::protocol::cemi::MessageCode;
        use crate::protocol::{CemiFrame, GroupValueService};
        let receiver = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection = test_connection(
            receiver
                .local_addr()
                .expect("receiver.local_addr() should succeed"),
        )
        .await;
        let cemi = CemiFrame::new(
            MessageCode::LDataReq,
            IndividualAddress::new(1, 1, 1),
            Address::Group(
                RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            ),
            GroupValueService::Write(vec![1]).encode(),
        )
        .serialize()
        .expect("CemiFrame::new( MessageCode::LDataReq, Individu... should succeed");
        let expected = KnxIpFrame::new(ServiceType::RoutingIndication, cemi.clone()).serialize();
        let mut bytes = [0; 1024];

        Connection::send(&connection, &expected)
            .await
            .expect("Connection::send(&connection, &expected).await should succeed");
        let len = tokio::time::timeout(Duration::from_secs(1), receiver.recv(&mut bytes))
            .await
            .expect("tokio::time::timeout(Duration::from_secs(1), re... should succeed")
            .expect("tokio::time::timeout(Duration::from_secs(1), re... should succeed");
        assert_eq!(&bytes[..len], expected);
        assert_eq!(
            KnxIpFrame::parse(&bytes[..len])
                .expect("KnxIpFrame::parse(&bytes[..len]) should succeed")
                .body,
            cemi
        );

        connection
            .send_routing_indication(&cemi)
            .await
            .expect("connection.send_routing_indication(&cemi).await should succeed");
        let len = tokio::time::timeout(Duration::from_secs(1), receiver.recv(&mut bytes))
            .await
            .expect("tokio::time::timeout(Duration::from_secs(1), re... should succeed")
            .expect("tokio::time::timeout(Duration::from_secs(1), re... should succeed");
        assert_eq!(&bytes[..len], expected);
        assert_eq!(connection.stats().frames_sent, 2);

        *connection
            .state
            .write()
            .expect("connection.state.write() should succeed") = TransportState::Disconnected;
        assert!(Connection::send(&connection, &expected).await.is_err());
        assert!(connection.send_routing_indication(&cemi).await.is_err());
        assert_eq!(connection.stats().frames_sent, 2);
    }

    #[tokio::test]
    async fn routing_receive_preserves_header_and_consumes_control_messages() {
        let peer = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection =
            test_connection(peer.local_addr().expect("peer.local_addr() should succeed")).await;
        let lost = KnxIpFrame::new(ServiceType::RoutingLostMessage, vec![4, 0, 0, 1]).serialize();
        let indication =
            KnxIpFrame::new(ServiceType::RoutingIndication, vec![0x33, 0x44]).serialize();
        peer.send_to(&lost, connection.local_addr())
            .await
            .expect("peer.send_to(&lost, connection.local_addr()).await should succeed");
        peer.send_to(&indication, connection.local_addr())
            .await
            .expect("peer.send_to(&indication, connection.local_addr... should succeed");
        let received = tokio::time::timeout(Duration::from_secs(1), Connection::recv(&connection))
            .await
            .expect("tokio::time::timeout(Duration::from_secs(1), Co... should succeed")
            .expect("tokio::time::timeout(Duration::from_secs(1), Co... should succeed");
        assert_eq!(received, indication);
        assert_eq!(
            KnxIpFrame::parse(&received)
                .expect("KnxIpFrame::parse(&received) should succeed")
                .body,
            [0x33, 0x44]
        );
        assert_eq!(connection.stats().frames_received, 1);
        assert_eq!(connection.routing_stats().lost_message_count, 1);
    }

    #[tokio::test]
    async fn concurrent_routing_sends_are_spaced_and_cancelled_waiters_do_not_block() {
        let peer = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection = Arc::new(
            test_connection(peer.local_addr().expect("peer.local_addr() should succeed")).await,
        );
        let frame = KnxIpFrame::new(ServiceType::RoutingIndication, vec![1]).serialize();
        let mut jobs = Vec::new();
        for _ in 0..3 {
            let connection = connection.clone();
            let frame = frame.clone();
            jobs.push(tokio::spawn(async move {
                connection
                    .send(&frame)
                    .await
                    .expect("connection.send(&frame).await should succeed");
                TokioInstant::now()
            }));
        }
        let mut bytes = [0; 64];
        for _ in 0..3 {
            tokio::time::timeout(Duration::from_secs(1), peer.recv(&mut bytes))
                .await
                .expect("tokio::time::timeout(Duration::from_secs(1), pe... should succeed")
                .expect("tokio::time::timeout(Duration::from_secs(1), pe... should succeed");
        }
        let mut sent_at = Vec::new();
        for job in jobs {
            sent_at.push(job.await.expect("job.await should succeed"));
        }
        sent_at.sort();
        for pair in sent_at.windows(2) {
            assert!(pair[1].duration_since(pair[0]) >= Duration::from_millis(20));
        }
        connection
            .handle_routing_busy(&[6, 0, 0x03, 0xe8, 0, 0])
            .await
            .expect("connection .handle_routing_busy(&[6, 0, 0x03, 0... should succeed");
        let blocked = tokio::spawn({
            let connection = connection.clone();
            let frame = frame.clone();
            async move { connection.send(&frame).await }
        });
        tokio::task::yield_now().await;
        blocked.abort();
        let _ = blocked.await;
        // Close wakes the following waiter even though the busy delay has not elapsed.
        let next = tokio::spawn({
            let connection = connection.clone();
            async move { connection.send(&frame).await }
        });
        tokio::task::yield_now().await;
        let _ = connection.close().await;
        assert!(
            tokio::time::timeout(Duration::from_millis(100), next)
                .await
                .expect("value should be present")
                .expect("value should be present")
                .is_err()
        );
    }

    #[tokio::test]
    async fn lost_message_validates_wire_structure_before_counting() {
        let peer = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection =
            test_connection(peer.local_addr().expect("peer.local_addr() should succeed")).await;
        for body in [
            &[][..],
            &[4, 0, 0][..],
            &[3, 0, 0, 1][..],
            &[4, 0, 0, 1, 0][..],
        ] {
            let frame = KnxIpFrame::new(ServiceType::RoutingLostMessage, body.to_vec());
            assert!(
                connection
                    .process_routing_message(&frame.serialize())
                    .await
                    .is_err()
            );
        }
        assert_eq!(connection.routing_stats().lost_message_count, 0);
        assert_eq!(connection.health().recv_errors, 0);
        let frame = KnxIpFrame::new(ServiceType::RoutingLostMessage, vec![4, 2, 1, 2]);
        assert_eq!(
            connection
                .process_routing_message(&frame.serialize())
                .await
                .expect("value should be present"),
            [] as [u8; 0]
        );
        assert_eq!(connection.routing_stats().lost_message_count, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn busy_handling_is_nonblocking_and_validates_the_entire_body() {
        let peer = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection =
            test_connection(peer.local_addr().expect("peer.local_addr() should succeed")).await;
        for body in [
            &[][..],
            &[6, 0, 0, 1][..],
            &[5, 0, 0, 1, 0, 0][..],
            &[6, 0, 0, 1, 0, 0, 0][..],
        ] {
            assert!(connection.handle_routing_busy(body).await.is_err());
        }
        let now = TokioInstant::now();
        connection
            .handle_routing_busy(&[6, 2, 0, 100, 0, 0])
            .await
            .expect("connection .handle_routing_busy(&[6, 2, 0, 100,... should succeed");
        assert_eq!(
            TokioInstant::now(),
            now,
            "busy handler blocked receive processing"
        );
        assert!(
            connection
                .flow
                .lock()
                .expect("routing flow lock poisoned")
                .deadline(now)
                >= now + Duration::from_millis(100)
        );
        assert_eq!(connection.routing_stats().routing_busy_count, 1);
    }

    #[tokio::test]
    // `score()` returns literal 0.0/1.0 constants for the connected-without-
    // errors and disconnected states asserted here, not a computed ratio.
    #[allow(clippy::float_cmp)]
    async fn connection_health_tracks_routing_lifecycle_counters_and_errors() {
        let outbound_receiver = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection = test_connection(
            outbound_receiver
                .local_addr()
                .expect("outbound_receiver.local_addr() should succeed"),
        )
        .await;

        let initial = connection.health();
        assert_eq!(initial.state, TransportState::Connected);
        assert_eq!(initial.score(), 1.0);
        assert_eq!(initial.total_errors(), 0);
        assert!(initial.connected_since.is_some());

        connection
            .send_routing_indication(&[0x11, 0x22])
            .await
            .expect("connection .send_routing_indication(&[0x11, 0x2... should succeed");
        let mut outbound = [0_u8; 64];
        outbound_receiver
            .recv_from(&mut outbound)
            .await
            .expect("outbound_receiver.recv_from(&mut outbound).await should succeed");

        let inbound_sender = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let inbound = KnxIpFrame::new(ServiceType::RoutingIndication, vec![0x33, 0x44]);
        inbound_sender
            .send_to(&inbound.serialize(), connection.local_addr())
            .await
            .expect("inbound_sender .send_to(&inbound.serialize(), c... should succeed");
        assert_eq!(
            Connection::recv(&connection)
                .await
                .expect("await should succeed"),
            inbound.serialize()
        );

        let error_window_start = Instant::now();
        let lost = KnxIpFrame::new(ServiceType::RoutingLostMessage, vec![4, 0, 0, 1]);
        assert_eq!(
            connection
                .process_routing_message(&lost.serialize())
                .await
                .expect("value should be present"),
            []
        );

        let active = connection.health();
        assert_eq!(active.frames_sent, 1);
        assert_eq!(active.frames_received, 1);
        assert_eq!(active.recv_errors, 1);
        assert_eq!(active.total_errors(), 1);
        assert_eq!(
            active.last_error.as_deref(),
            Some("Routing lost message received")
        );
        assert!(
            active
                .last_error_at
                .is_some_and(|at| at >= error_window_start)
        );
        assert!(active.score() < 1.0);
        assert!(active.score() > 0.1);

        let _ = Connection::close(&connection).await;
        let stopped = connection.health();
        assert_eq!(stopped.state, TransportState::Disconnected);
        assert_eq!(stopped.score(), 0.0);
        assert!(stopped.connected_since.is_none());
        assert_eq!(stopped.frames_sent, 1);
        assert_eq!(stopped.frames_received, 1);
        assert_eq!(stopped.recv_errors, 1);
    }

    #[tokio::test]
    // `score()` returns the literal 1.0 constant for an error-free connected
    // connection, not a computed ratio.
    #[allow(clippy::float_cmp)]
    async fn connection_health_is_independent_between_routing_connections() {
        let sink_a = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let sink_b = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connection_a = test_connection(
            sink_a
                .local_addr()
                .expect("sink_a.local_addr() should succeed"),
        )
        .await;
        let connection_b = test_connection(
            sink_b
                .local_addr()
                .expect("sink_b.local_addr() should succeed"),
        )
        .await;

        let lost = KnxIpFrame::new(ServiceType::RoutingLostMessage, vec![4, 0, 0, 1]);
        connection_a
            .process_routing_message(&lost.serialize())
            .await
            .expect("connection_a .process_routing_message(&lost.ser... should succeed");
        connection_a
            .send_routing_indication(&[0x01])
            .await
            .expect("connection_a.send_routing_indication(&[0x01]).a... should succeed");

        let health_a = connection_a.health();
        let health_b = connection_b.health();
        assert_eq!(health_a.frames_sent, 1);
        assert_eq!(health_a.recv_errors, 1);
        assert!(health_a.last_error.is_some());
        assert_eq!(health_b.frames_sent, 0);
        assert_eq!(health_b.recv_errors, 0);
        assert!(health_b.last_error.is_none());
        assert_eq!(health_b.score(), 1.0);
    }
}
