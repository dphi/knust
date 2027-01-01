//! Transport abstraction for sending/receiving complete KNX/IP frames.
//!
//! The KNX-layer tunnel state machine is identical over UDP and TCP; only the
//! byte transport differs:
//!
//! * **UDP** — one datagram is exactly one KNX/IP frame.
//! * **TCP** — a byte stream that must be re-framed using the 6-byte KNX/IP
//!   header's `total_length` field (bytes 4..6).
//!
//! [`FrameTransport`] hides that difference so a single `Tunnel` implementation
//! can drive both.

use std::fmt::{Debug, Formatter};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use async_trait::async_trait;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::time;

use crate::error::{Result, TransportError};
use crate::log_transport;
use crate::logging::LogLevel;

/// Restrict a socket to one network interface, or fail where that is impossible.
macro_rules! bind_to_device {
    ($socket:expr, $device:expr) => {{
        let bound: std::io::Result<()> = match $device {
            None => Ok(()),
            #[cfg(any(target_os = "android", target_os = "fuchsia", target_os = "linux"))]
            Some(device) => $socket.bind_device(Some(device.as_bytes())),
            #[cfg(not(any(target_os = "android", target_os = "fuchsia", target_os = "linux")))]
            Some(_) => Err(std::io::ErrorKind::Unsupported.into()),
        };
        bound
    }};
}

/// The kind of byte transport backing a tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TransportKind {
    /// UDP datagrams.
    Udp,
    /// A TCP byte stream.
    Tcp,
}

/// Sends and receives whole KNX/IP frames over a byte transport.
#[async_trait]
pub trait FrameTransport: Send + Sync {
    /// Send one already-serialized KNX/IP frame.
    async fn send_frame(&self, frame: &[u8]) -> Result<()>;

    /// Receive exactly one complete KNX/IP frame.
    async fn recv_frame(&self) -> Result<Vec<u8>>;

    /// Which transport this is.
    #[must_use]
    fn kind(&self) -> TransportKind;
}

/// Try to split one complete KNX/IP frame off the front of `buf`.
///
/// Returns `Ok(Some(frame))` and removes it from `buf` when a full frame is
/// buffered, `Ok(None)` when more bytes are needed, or `Err` if the length
/// field is malformed.
pub(crate) fn try_extract_frame(buf: &mut Vec<u8>) -> Result<Option<Vec<u8>>> {
    // KNX/IP header is 6 bytes: header_len, version, service(2), total_length(2).
    if buf.len() < 6 {
        return Ok(None);
    }
    let total_length = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    if total_length < 6 {
        return Err(TransportError::InvalidConfiguration {
            details: format!("Invalid KNX/IP frame length: {total_length}"),
        }
        .into());
    }
    if buf.len() < total_length {
        return Ok(None);
    }
    Ok(Some(buf.drain(..total_length).collect()))
}

/// A connected frame transport and the local socket address it uses.
#[derive(Debug)]
#[non_exhaustive]
pub struct ConnectedFrameTransport<T> {
    /// Connected transport.
    pub transport: T,
    /// Local address selected for the connection.
    pub local_addr: SocketAddr,
}

/// UDP frame transport over a socket connected to the gateway.
#[derive(Debug)]
pub struct UdpFrameTransport {
    socket: std::sync::Arc<UdpSocket>,
}

impl UdpFrameTransport {
    /// Bind a local socket and connect it to `gateway_addr`.
    ///
    /// Connecting lets the OS pick a concrete local address and restricts the
    /// socket to the gateway, so `recv` only yields datagrams from it. Returns
    /// the transport and the bound local address (for diagnostics).
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::SocketError`] if binding, connecting, or
    /// querying the local address of the UDP socket fails.
    pub async fn connect(gateway_addr: SocketAddr) -> Result<ConnectedFrameTransport<Self>> {
        Self::connect_from(gateway_addr, None, None).await
    }

    pub(super) async fn connect_from(
        gateway_addr: SocketAddr,
        local_ip: Option<IpAddr>,
        device: Option<&str>,
    ) -> Result<ConnectedFrameTransport<Self>> {
        let local_ip = local_ip.unwrap_or_else(|| match gateway_addr {
            SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
            SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
        });
        let socket = UdpSocket::bind(SocketAddr::new(local_ip, 0))
            .await
            .map_err(|source| TransportError::SocketError {
                operation: "bind".to_owned(),
                source,
            })?;
        bind_to_device!(socket, device).map_err(|source| TransportError::SocketError {
            operation: "bind_device".to_owned(),
            source,
        })?;
        socket
            .connect(gateway_addr)
            .await
            .map_err(|e| TransportError::SocketError {
                operation: "connect".to_string(),
                source: e,
            })?;
        let local_addr = socket
            .local_addr()
            .map_err(|e| TransportError::SocketError {
                operation: "get_local_addr".to_string(),
                source: e,
            })?;
        Ok(ConnectedFrameTransport {
            transport: Self {
                socket: std::sync::Arc::new(socket),
            },
            local_addr,
        })
    }
}

#[async_trait]
impl FrameTransport for UdpFrameTransport {
    async fn send_frame(&self, frame: &[u8]) -> Result<()> {
        self.socket
            .send(frame)
            .await
            .map_err(|e| TransportError::SocketError {
                operation: "send".to_string(),
                source: e,
            })?;
        Ok(())
    }

    async fn recv_frame(&self) -> Result<Vec<u8>> {
        // A KNX/IP frame length is encoded in 16 bits. Reserve enough space
        // for the largest possible datagram so the socket cannot truncate it.
        let mut buf = vec![0u8; usize::from(u16::MAX)];
        let len = self
            .socket
            .recv(&mut buf)
            .await
            .map_err(|e| TransportError::SocketError {
                operation: "recv".to_string(),
                source: e,
            })?;
        Ok(buf[..len].to_vec())
    }

    fn kind(&self) -> TransportKind {
        TransportKind::Udp
    }
}

struct TcpReader {
    half: OwnedReadHalf,
    buf: Vec<u8>,
}

/// TCP frame transport that re-frames the byte stream into KNX/IP frames.
pub struct TcpFrameTransport {
    write: tokio::sync::Mutex<OwnedWriteHalf>,
    read: tokio::sync::Mutex<TcpReader>,
}

impl Debug for TcpFrameTransport {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpFrameTransport").finish_non_exhaustive()
    }
}

impl TcpFrameTransport {
    /// Connect a TCP stream to the gateway (with timeout) and split it for
    /// concurrent send/recv. Returns the transport and the local address.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Timeout`] if `connect_timeout` elapses first,
    /// [`TransportError::ConnectionFailed`] if the TCP connect fails, or
    /// [`TransportError::SocketError`] if querying the local address fails.
    pub async fn connect(
        gateway_addr: SocketAddr,
        connect_timeout: Duration,
    ) -> Result<ConnectedFrameTransport<Self>> {
        Self::connect_from(gateway_addr, connect_timeout, None, None).await
    }

    pub(super) async fn connect_from(
        gateway_addr: SocketAddr,
        connect_timeout: Duration,
        local_ip: Option<IpAddr>,
        device: Option<&str>,
    ) -> Result<ConnectedFrameTransport<Self>> {
        let socket = match gateway_addr {
            SocketAddr::V4(_) => TcpSocket::new_v4(),
            SocketAddr::V6(_) => TcpSocket::new_v6(),
        }
        .and_then(|socket| {
            if let Some(ip) = local_ip {
                socket.bind(SocketAddr::new(ip, 0))?;
            }
            bind_to_device!(socket, device)?;
            Ok(socket)
        })
        .map_err(|source| TransportError::SocketError {
            operation: "bind".to_owned(),
            source,
        })?;
        let stream = time::timeout(connect_timeout, socket.connect(gateway_addr))
            .await
            .map_err(|_| TransportError::Timeout {
                timeout_ms: connect_timeout.as_millis() as u64,
            })?
            .map_err(|e| TransportError::ConnectionFailed {
                address: gateway_addr.to_string(),
                source: e,
            })?;
        let local_addr = stream
            .local_addr()
            .map_err(|e| TransportError::SocketError {
                operation: "get_local_addr".to_string(),
                source: e,
            })?;
        let (read_half, write_half) = stream.into_split();
        Ok(ConnectedFrameTransport {
            transport: Self {
                write: tokio::sync::Mutex::new(write_half),
                read: tokio::sync::Mutex::new(TcpReader {
                    half: read_half,
                    buf: Vec::with_capacity(1024),
                }),
            },
            local_addr,
        })
    }

    /// Wrap an already-accepted TCP stream (server side of a connection),
    /// as opposed to `connect`, which dials out.
    #[must_use]
    pub fn from_accepted_stream(stream: TcpStream) -> Self {
        let (read_half, write_half) = stream.into_split();
        Self {
            write: tokio::sync::Mutex::new(write_half),
            read: tokio::sync::Mutex::new(TcpReader {
                half: read_half,
                buf: Vec::with_capacity(1024),
            }),
        }
    }
}

impl From<TcpStream> for TcpFrameTransport {
    fn from(stream: TcpStream) -> Self {
        Self::from_accepted_stream(stream)
    }
}

#[async_trait]
impl FrameTransport for TcpFrameTransport {
    async fn send_frame(&self, frame: &[u8]) -> Result<()> {
        use tokio::io::AsyncWriteExt;

        let mut w = self.write.lock().await;
        w.write_all(frame)
            .await
            .map_err(|e| TransportError::SocketError {
                operation: "tcp_write".to_string(),
                source: e,
            })?;
        w.flush().await.map_err(|e| TransportError::SocketError {
            operation: "tcp_flush".to_string(),
            source: e,
        })?;
        Ok(())
    }

    async fn recv_frame(&self) -> Result<Vec<u8>> {
        use tokio::io::AsyncReadExt;

        let mut r = self.read.lock().await;
        loop {
            if let Some(frame) = try_extract_frame(&mut r.buf)? {
                return Ok(frame);
            }
            let mut tmp = [0u8; 1024];
            let n = r.half.read(&mut tmp).await.map_err(|e| {
                log_transport!(LogLevel::Error, "Failed to read from TCP stream: {}", e);
                TransportError::SocketError {
                    operation: "tcp_read".to_string(),
                    source: e,
                }
            })?;
            if n == 0 {
                return Err(TransportError::ConnectionClosed.into());
            }
            r.buf.extend_from_slice(&tmp[..n]);
        }
    }

    fn kind(&self) -> TransportKind {
        TransportKind::Tcp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal KNX/IP frame of `total_length` bytes (header + filler).
    fn frame(total_length: u16) -> Vec<u8> {
        let mut f = vec![0x06, 0x10, 0x02, 0x06];
        f.extend_from_slice(&total_length.to_be_bytes());
        f.resize(total_length as usize, 0xAB);
        f
    }

    #[tokio::test]
    async fn an_unusable_interface_fails_the_connection() {
        let gateway = "127.0.0.1:3671".parse().expect("valid address");
        let error = UdpFrameTransport::connect_from(gateway, None, Some("nosuchif0")).await;
        let Err(error) = error else {
            panic!("a missing interface must not be ignored");
        };
        assert!(error.to_string().contains("bind_device"), "{error}");
        let tcp = TcpFrameTransport::connect_from(
            gateway,
            std::time::Duration::from_secs(1),
            None,
            Some("nosuchif0"),
        )
        .await;
        assert!(tcp.is_err());
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn the_loopback_interface_reaches_a_local_gateway() {
        let gateway = UdpSocket::bind("127.0.0.1:0").await.expect("bind gateway");
        let address = gateway.local_addr().expect("gateway address");
        UdpFrameTransport::connect_from(address, None, Some("lo"))
            .await
            .expect("binding to lo reaches loopback");
    }

    #[tokio::test]
    async fn udp_receives_frames_larger_than_one_kibibyte() {
        let gateway = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
        let connected = UdpFrameTransport::connect(
            gateway
                .local_addr()
                .expect("gateway.local_addr() should succeed"),
        )
        .await
        .expect("UdpFrameTransport::connect(gateway.local_addr()... should succeed");
        let sent = frame(2048);
        gateway
            .send_to(&sent, connected.local_addr)
            .await
            .expect("gateway.send_to(&sent, connected.local_addr).await should succeed");
        let received = connected
            .transport
            .recv_frame()
            .await
            .expect("connected.transport.recv_frame().await should succeed");
        assert_eq!(received, sent);
    }

    #[tokio::test]
    async fn tcp_stream_conversion_preserves_frame_transport() {
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("TcpListener::bind(\"127.0.0.1:0\").await should succeed");
        let client = TcpStream::connect(
            listener
                .local_addr()
                .expect("listener.local_addr() should succeed"),
        )
        .await
        .expect("TcpStream::connect(listener.local_addr().expect... should succeed");
        let (server, _) = listener
            .accept()
            .await
            .expect("listener.accept().await should succeed");
        let client = TcpFrameTransport::from(client);
        let server = TcpFrameTransport::from_accepted_stream(server);
        let sent = frame(12);
        client
            .send_frame(&sent)
            .await
            .expect("client.send_frame(&sent).await should succeed");
        assert_eq!(
            server.recv_frame().await.expect("await should succeed"),
            sent
        );
    }

    #[test]
    fn extract_returns_none_for_partial_header() {
        let mut buf = vec![0x06, 0x10, 0x02];
        assert!(
            try_extract_frame(&mut buf)
                .expect("try_extract_frame(&mut buf) should succeed")
                .is_none()
        );
        assert_eq!(buf.len(), 3, "buffer must be left intact");
    }

    #[test]
    fn extract_returns_none_for_partial_body() {
        let full = frame(10);
        let mut buf = full[..8].to_vec(); // header says 10, only 8 present
        assert!(
            try_extract_frame(&mut buf)
                .expect("try_extract_frame(&mut buf) should succeed")
                .is_none()
        );
        assert_eq!(buf.len(), 8);
    }

    #[test]
    fn extract_returns_exact_frame() {
        let full = frame(10);
        let mut buf = full.clone();
        let extracted = try_extract_frame(&mut buf)
            .expect("try_extract_frame(&mut buf) should succeed")
            .expect("a frame");
        assert_eq!(extracted, full);
        assert!(buf.is_empty(), "frame should be consumed");
    }

    #[test]
    fn extract_splits_coalesced_frames() {
        let a = frame(8);
        let b = frame(12);
        let mut buf = a.clone();
        buf.extend_from_slice(&b);

        let first = try_extract_frame(&mut buf)
            .expect("try_extract_frame(&mut buf) should succeed")
            .expect("first frame");
        assert_eq!(first, a);
        let second = try_extract_frame(&mut buf)
            .expect("try_extract_frame(&mut buf) should succeed")
            .expect("second frame");
        assert_eq!(second, b);
        assert_eq!(buf, [] as [u8; 0]);
        assert!(
            try_extract_frame(&mut buf)
                .expect("try_extract_frame(&mut buf) should succeed")
                .is_none()
        );
    }

    #[test]
    fn malformed_complete_tcp_frame_does_not_poison_next_frame() {
        let mut malformed = frame(6);
        malformed[0] = 5; // Invalid header length; total_length still bounds this frame.
        let next = frame(8);
        let mut buf = malformed.clone();
        buf.extend_from_slice(&next);

        let first = try_extract_frame(&mut buf)
            .expect("try_extract_frame(&mut buf) should succeed")
            .expect("malformed frame is bounded");
        assert_eq!(first, malformed);
        assert!(crate::protocol::knxip::KnxIpFrame::parse(&first).is_err());
        assert_eq!(
            try_extract_frame(&mut buf).expect("try_extract_frame(&mut buf) should succeed"),
            Some(next)
        );
        assert_eq!(buf, [] as [u8; 0]);
    }

    #[test]
    fn extract_rejects_bad_length() {
        // total_length field = 3 (< 6 header) is malformed.
        let mut buf = vec![0x06, 0x10, 0x02, 0x06, 0x00, 0x03, 0xFF];
        assert!(try_extract_frame(&mut buf).is_err());
    }
}
