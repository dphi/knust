//! Tries a KNX IP interface before it is used: what it says about itself and
//! which kinds of tunnel actually connect. The result gives the configuration to
//! connect with.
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
//! let config = probe.connection_config().expect("a tunnel connects");
//! # Ok(())
//! # }
//! ```

#[cfg(not(feature = "secure"))]
use crate::error::ConfigurationError;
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
    /// A KNX IP Secure tunnel. `None` without `security` in the configuration.
    pub secure: Option<Result<Option<IndividualAddress>>>,
    /// What was probed with, for [`Self::connection_config`].
    config: ConnectionConfig,
}

impl GatewayProbe {
    /// The tunnel type that works: secure if credentials were given and it
    /// connects, else UDP before TCP.
    #[must_use]
    pub fn suggested_type(&self) -> Option<ConnectionType> {
        if matches!(self.secure, Some(Ok(_))) {
            Some(ConnectionType::SecureTunneling)
        } else if self.secure.is_some() {
            // Secure was asked for: never fall back to an open tunnel.
            None
        } else if self.udp.is_ok() {
            Some(ConnectionType::Tunneling)
        } else if self.tcp.is_ok() {
            Some(ConnectionType::TcpTunneling)
        } else {
            None
        }
    }

    /// The probed configuration with the tunnel type that works, ready for
    /// `Knx::try_new`. `None` if no tunnel of the wanted kind connects.
    #[must_use]
    pub fn connection_config(&self) -> Option<ConnectionConfig> {
        Some(ConnectionConfig {
            connection_type: self.suggested_type()?,
            ..self.config.clone()
        })
    }
}

/// Describes the interface at `config.gateway` and opens a UDP and then a TCP
/// tunnel to it, closing each again; with `config.security` also a secure one.
/// `local_ip`, `bind_device` and `timeout` of `config` apply; its connection type
/// does not.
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
    let secure = secure_tunnel(gateway, config).await;
    Ok(GatewayProbe {
        description,
        udp,
        tcp,
        secure,
        config: config.clone(),
    })
}

/// Opens a secure tunnel, which runs over TCP, if there are credentials.
#[cfg(feature = "secure")]
async fn secure_tunnel(
    gateway: SocketAddr,
    config: &ConnectionConfig,
) -> Option<Result<Option<IndividualAddress>>> {
    let security = config.security.as_ref()?;
    let mut tunnel = Tunnel::new_with_tcp_and_timeout(gateway, config.timeout)
        .bind_to(config.local_ip, config.bind_device.clone());
    let connected = tunnel.connect_secure(security).await;
    let address = tunnel.individual_address();
    tunnel.disconnect().await;
    Some(connected.map(|()| address))
}

#[cfg(not(feature = "secure"))]
async fn secure_tunnel(
    _gateway: SocketAddr,
    config: &ConnectionConfig,
) -> Option<Result<Option<IndividualAddress>>> {
    config.security.as_ref()?;
    Some(Err(ConfigurationError::ValidationError {
        details: "SecureTunneling requires the `secure` feature".to_string(),
    }
    .into()))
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

    #[cfg(all(feature = "server", feature = "secure"))]
    #[tokio::test]
    async fn secure_credentials_give_a_secure_config_and_never_an_open_one() {
        use crate::SessionConfig;
        use crate::security::generate_password;
        use crate::transport::SecurityConfig;

        let device_auth = generate_password();
        let password = generate_password();
        let server = TunnelServer::bind_secure(
            "127.0.0.1:0".parse().expect("address"),
            IndividualAddress::new(1, 1, 200),
            SessionConfig {
                user_id: 1,
                user_password: password.clone(),
                device_auth_password: Some(device_auth.clone()),
                keepalive_interval: 60,
            },
        )
        .await
        .expect("interface");

        let mut wanted = config(server.local_addr());
        wanted.security = Some(SecurityConfig::new(device_auth.clone(), password));
        let probe = probe_gateway(&wanted).await.expect("probe");
        let found = probe.connection_config().expect("secure tunnel");
        assert_eq!(found.connection_type, ConnectionType::SecureTunneling);
        assert_eq!(found.gateway, wanted.gateway);
        assert!(found.security.is_some());

        wanted.security = Some(SecurityConfig::new(device_auth, generate_password()));
        let probe = probe_gateway(&wanted).await.expect("probe");
        assert!(matches!(probe.secure, Some(Err(_))));
        assert!(probe.connection_config().is_none());
    }
}
