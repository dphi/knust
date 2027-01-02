//! Tries a KNX IP interface before it is used: what it says about itself and
//! which kinds of tunnel actually connect.
//!
//! ```no_run
//! # async fn run() -> knust::error::Result<()> {
//! use knust::transport::{probe_gateway, ConnectionConfig};
//!
//! let config = ConnectionConfig {
//!     gateway: Some("192.168.1.20:3671".parse().expect("address")),
//!     ..ConnectionConfig::default()
//! };
//! let probe = probe_gateway(&config).await?;
//! println!("use {:?}", probe.suggested_type());
//! # Ok(())
//! # }
//! ```

use crate::error::Result;
use crate::protocol::IndividualAddress;
use crate::transport::{ConnectionConfig, ConnectionType, GatewayInfo, GatewayScanner, Tunnel};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// What [`probe_gateway`] found.
#[derive(Debug)]
#[non_exhaustive]
pub struct GatewayProbe {
    /// The interface's own description, with its routing and security support.
    /// `None` if it did not answer; it may still accept a tunnel.
    pub description: Option<GatewayInfo>,
    /// A UDP tunnel: the address it was given, if any.
    pub udp: Result<Option<IndividualAddress>>,
    /// A TCP tunnel: the address it was given, if any.
    pub tcp: Result<Option<IndividualAddress>>,
}

impl GatewayProbe {
    /// The tunnel type that works, UDP preferred.
    #[must_use]
    pub fn suggested_type(&self) -> Option<ConnectionType> {
        if self.udp.is_ok() {
            Some(ConnectionType::Tunneling)
        } else if self.tcp.is_ok() {
            Some(ConnectionType::TcpTunneling)
        } else {
            None
        }
    }
}

/// Describes the interface at `config.gateway` and opens a UDP and then a TCP
/// tunnel to it, closing each again. `local_ip`, `bind_device` and `timeout` of
/// `config` apply; its connection type does not.
///
/// Routing is not tried: it has no connection to open. The description says
/// whether the device offers it.
///
/// # Errors
/// Returns a configuration error if `config.gateway` is not set.
pub async fn probe_gateway(config: &ConnectionConfig) -> Result<GatewayProbe> {
    let gateway = config.gateway_addr()?;
    let description = describe(gateway, config).await;
    // One after the other: many interfaces have a single free tunnel.
    let udp = try_tunnel(
        Tunnel::new_with_udp_and_timeout(gateway, config.timeout),
        config,
    )
    .await;
    let tcp = try_tunnel(
        Tunnel::new_with_tcp_and_timeout(gateway, config.timeout),
        config,
    )
    .await;
    Ok(GatewayProbe {
        description,
        udp,
        tcp,
    })
}

async fn describe(gateway: SocketAddr, config: &ConnectionConfig) -> Option<GatewayInfo> {
    let interface = match config.local_ip {
        Some(IpAddr::V4(address)) => address,
        _ => Ipv4Addr::UNSPECIFIED,
    };
    let scanner = GatewayScanner::try_new_with_interface(interface)
        .await
        .ok()?;
    scanner.describe(gateway, config.timeout).await.ok()
}

async fn try_tunnel(
    tunnel: Tunnel,
    config: &ConnectionConfig,
) -> Result<Option<IndividualAddress>> {
    let mut tunnel = tunnel.bind_to(config.local_ip, config.bind_device.clone());
    let connected = tunnel.connect().await;
    let address = tunnel.individual_address();
    // Also after a failed attempt: nothing may stay taken.
    tunnel.disconnect().await;
    connected.map(|()| address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::TunnelServer;
    use std::time::Duration;

    fn config(gateway: SocketAddr) -> ConnectionConfig {
        ConnectionConfig {
            gateway: Some(gateway),
            timeout: Duration::from_millis(500),
            ..ConnectionConfig::default()
        }
    }

    #[cfg(feature = "server")]
    #[tokio::test]
    async fn a_working_interface_suggests_udp_and_keeps_no_tunnel() {
        let server = TunnelServer::bind(
            "127.0.0.1:0".parse().expect("address"),
            IndividualAddress::new(1, 1, 200),
        )
        .await
        .expect("interface");
        for _ in 0..2 {
            let probe = probe_gateway(&config(server.local_addr()))
                .await
                .expect("probe");
            assert_eq!(probe.suggested_type(), Some(ConnectionType::Tunneling));
            assert!(probe.udp.expect("tunnel").is_some());
        }
        assert_eq!(server.client_count().await, 0);
    }

    #[tokio::test]
    async fn nothing_there_suggests_nothing() {
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("socket");
        let address = socket.local_addr().expect("address");
        let probe = probe_gateway(&config(address)).await.expect("probe");
        assert!(probe.description.is_none());
        assert!(probe.udp.is_err() && probe.tcp.is_err());
        assert_eq!(probe.suggested_type(), None);
    }
}
