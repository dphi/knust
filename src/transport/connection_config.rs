//! KNX/IP connection settings.

use super::{BackoffConfig, RoutingConnection, SecurityConfig};
use crate::error::{ConfigurationError, Result};
use crate::protocol::address::IndividualAddress;
use std::net::{IpAddr, SocketAddr, SocketAddrV4};
use std::time::Duration;

/// Configuration for KNX/IP connections
#[derive(Debug, Clone)]
pub struct ConnectionConfig {
    /// Type of connection to establish
    pub connection_type: ConnectionType,

    /// Gateway endpoint for tunneling, including its port.
    pub gateway: Option<SocketAddr>,

    /// Local IP address to bind to
    pub local_ip: Option<IpAddr>,

    /// Multicast group and port for routing connections.
    pub routing_multicast: SocketAddrV4,

    /// Source address for routing and for tunnels that return no assigned address.
    pub individual_address: IndividualAddress,

    /// Security configuration
    pub security: Option<SecurityConfig>,

    /// Deadline for opening the transport and for each tunnel handshake step.
    pub timeout: Duration,

    /// Enable automatic reconnection
    pub auto_reconnect: bool,

    /// Reconnection backoff settings
    pub reconnect_backoff: BackoffConfig,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            connection_type: ConnectionType::Tunneling,
            gateway: None,
            local_ip: None,
            routing_multicast: SocketAddrV4::new(
                RoutingConnection::MULTICAST_ADDR,
                RoutingConnection::MULTICAST_PORT,
            ),
            individual_address: IndividualAddress::new(1, 1, 240), // Default client address
            security: None,
            timeout: Duration::from_secs(5),
            auto_reconnect: true,
            reconnect_backoff: BackoffConfig::default(),
        }
    }
}

impl ConnectionConfig {
    /// Validate the settings before opening a socket or starting tasks.
    ///
    /// # Errors
    /// Returns a configuration error if this mode has unsupported, missing, or
    /// inconsistent settings.
    pub fn validate(&self) -> Result<()> {
        if self.security.is_some() && self.connection_type != ConnectionType::SecureTunneling {
            return Err(ConfigurationError::ValidationError {
                details: "Security settings require SecureTunneling".to_owned(),
            }
            .into());
        }
        match self.connection_type {
            ConnectionType::Tunneling
            | ConnectionType::TcpTunneling
            | ConnectionType::SecureTunneling => {
                let gateway = self.gateway_addr()?;
                if let Some(local) = self.local_ip
                    && local.is_ipv4() != gateway.is_ipv4()
                {
                    return Err(ConfigurationError::ValidationError {
                        details: "The local address and gateway must use the same IP family"
                            .to_owned(),
                    }
                    .into());
                }
            }
            ConnectionType::Routing if self.local_ip.is_some_and(|ip| ip.is_ipv6()) => {
                return Err(ConfigurationError::ValidationError {
                    details: "Routing requires an IPv4 interface".to_owned(),
                }
                .into());
            }
            ConnectionType::Routing
                if !self.routing_multicast.ip().is_multicast()
                    || self.routing_multicast.port() == 0 =>
            {
                return Err(ConfigurationError::ValidationError {
                    details: "Routing requires a multicast IPv4 address and a nonzero port"
                        .to_owned(),
                }
                .into());
            }
            ConnectionType::SecureRouting => {
                return Err(ConfigurationError::ValidationError {
                    details: "SecureRouting (KNX IP Secure over multicast) is not yet implemented"
                        .to_owned(),
                }
                .into());
            }
            ConnectionType::Routing => {}
        }

        if self.connection_type == ConnectionType::SecureTunneling {
            if !cfg!(feature = "secure") {
                return Err(ConfigurationError::ValidationError {
                    details: "SecureTunneling requires the `secure` feature".to_owned(),
                }
                .into());
            }
            if self.security.is_none() {
                return Err(ConfigurationError::MissingParameter {
                    parameter: "security".to_owned(),
                }
                .into());
            }
        }

        if self.connection_type != ConnectionType::Routing && self.timeout.is_zero() {
            return Err(ConfigurationError::InvalidValue {
                parameter: "timeout".to_owned(),
                value: format!("{:?}", self.timeout),
                reason: "Timeout must be greater than 0".to_owned(),
            }
            .into());
        }
        Ok(())
    }

    pub(crate) fn gateway_addr(&self) -> Result<SocketAddr> {
        let gateway = self
            .gateway
            .ok_or_else(|| ConfigurationError::MissingParameter {
                parameter: "gateway".to_owned(),
            })?;
        let ip = gateway.ip();
        if gateway.port() == 0
            || ip.is_unspecified()
            || ip.is_multicast()
            || ip == IpAddr::from([255; 4])
        {
            return Err(ConfigurationError::InvalidValue {
                parameter: "gateway".to_owned(),
                value: gateway.to_string(),
                reason: "Expected a unicast gateway address and a nonzero port".to_owned(),
            }
            .into());
        }
        if self.connection_type == ConnectionType::Tunneling && ip.is_ipv6() {
            return Err(ConfigurationError::ValidationError {
                details: "UDP tunneling requires an IPv4 gateway".to_owned(),
            }
            .into());
        }
        Ok(gateway)
    }
}

/// Types of KNX/IP connections
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectionType {
    /// Point-to-point tunneling connection (UDP)
    Tunneling,

    /// Point-to-point tunneling connection (TCP)
    TcpTunneling,

    /// Multicast routing connection
    Routing,

    /// Secure tunneling connection
    SecureTunneling,

    /// Secure routing connection
    SecureRouting,
}
