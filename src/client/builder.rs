//! Builder for configuring a Knx client before connecting.

use super::Knx;
use crate::client::callbacks::{
    ConnectionCallbackFn, OutgoingTelegrams, TelegramCallbackFn, TelegramFilter,
};
use crate::error::{ConfigurationError, KnxError, Result};
use crate::log_application;
use crate::logging::LogLevel;
use crate::protocol::IndividualAddress;
#[cfg(feature = "secure")]
use crate::transport::SecurityConfig;
use crate::transport::{ConnectionConfig, ConnectionType};
use std::fmt::{Debug, Formatter};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

/// Whether the client reconnects automatically after a connection loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoReconnect {
    /// Reconnect automatically.
    Enabled,
    /// Report the loss and stay disconnected.
    Disabled,
}

/// Maximum number of callbacks that can be registered via builder
const MAX_BUILDER_CALLBACKS: usize = 1000;

/// Stored callback for transfer to Knx instance
enum StoredCallback {
    Telegram {
        callback: Box<dyn TelegramCallbackFn + Send + Sync>,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    },
    Connection {
        callback: Box<dyn ConnectionCallbackFn + Send + Sync>,
    },
}

/// Builder for creating Knx instances with custom configuration
pub struct KnxBuilder {
    config: ConnectionConfig,
    max_connections: usize,
    stored_callbacks: Vec<StoredCallback>,
}

impl Debug for KnxBuilder {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KnxBuilder")
            .field("connection_type", &self.config.connection_type)
            .field("gateway", &self.config.gateway)
            .field("max_connections", &self.max_connections)
            .finish_non_exhaustive()
    }
}

impl KnxBuilder {
    /// Create a new builder with default configuration
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: ConnectionConfig::default(),
            max_connections: 10, // Default max 10 connections in pool
            stored_callbacks: Vec::new(),
        }
    }

    /// Set the connection type
    #[must_use]
    pub fn connection_type(mut self, connection_type: ConnectionType) -> Self {
        self.config.connection_type = connection_type;
        self
    }

    /// Set the IP address and port of the tunneling gateway.
    #[must_use]
    pub fn gateway(mut self, address: SocketAddr) -> Self {
        self.config.gateway = Some(address);
        self
    }

    /// Select UDP tunneling to a gateway with a known endpoint.
    #[must_use]
    pub fn tunnel(mut self, gateway: SocketAddr) -> Self {
        self.config.security = None;
        self.connection_type(ConnectionType::Tunneling)
            .gateway(gateway)
    }

    /// Select TCP tunneling to a gateway with a known endpoint.
    #[must_use]
    pub fn tcp_tunnel(mut self, gateway: SocketAddr) -> Self {
        self.config.security = None;
        self.connection_type(ConnectionType::TcpTunneling)
            .gateway(gateway)
    }

    /// Select authenticated KNX IP Secure tunneling over TCP.
    #[cfg(feature = "secure")]
    #[must_use]
    pub fn secure_tunnel(mut self, gateway: SocketAddr, security: SecurityConfig) -> Self {
        self.config.security = Some(security);
        self.connection_type(ConnectionType::SecureTunneling)
            .gateway(gateway)
    }

    /// Select multicast routing, optionally on a specific IPv4 interface.
    #[must_use]
    pub fn routing(mut self, interface: Option<Ipv4Addr>) -> Self {
        self.config.security = None;
        self.config.gateway = None;
        self.config.local_ip = interface.map(Into::into);
        self.connection_type(ConnectionType::Routing)
    }

    /// Set the multicast group and port used by routing.
    #[must_use]
    pub fn routing_multicast(mut self, multicast: SocketAddrV4) -> Self {
        self.config.routing_multicast = multicast;
        self
    }

    /// Set the local IP address for binding
    #[must_use]
    pub fn local_ip(mut self, ip: IpAddr) -> Self {
        self.config.local_ip = Some(ip);
        self
    }

    /// Use only this network interface for a tunnel (Linux only).
    #[must_use]
    pub fn bind_device(mut self, interface: impl Into<String>) -> Self {
        self.config.bind_device = Some(interface.into());
        self
    }

    /// Set the source address for routing or a tunnel without an assigned address.
    #[must_use]
    pub fn individual_address(mut self, address: IndividualAddress) -> Self {
        self.config.individual_address = Some(address);
        self
    }

    /// Set the connection deadline for either tunnel transport.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }

    /// Enable or disable automatic reconnection
    #[must_use]
    pub fn auto_reconnect(mut self, mode: AutoReconnect) -> Self {
        self.config.auto_reconnect = mode == AutoReconnect::Enabled;
        self
    }

    /// Set maximum number of connections in pool (default: 10)
    #[must_use]
    pub fn max_connections(mut self, max: usize) -> Self {
        self.max_connections = max;
        self
    }

    /// Register a telegram callback
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// The builder instance for method chaining
    ///
    /// # Errors
    /// Returns an error if the maximum number of callbacks has been reached
    pub fn telegram_callback<F>(mut self, callback: F) -> Result<Self>
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        if self.stored_callbacks.len() >= MAX_BUILDER_CALLBACKS {
            return Err(KnxError::Configuration(
                ConfigurationError::ValidationError {
                    details: format!(
                        "Maximum number of builder callbacks ({MAX_BUILDER_CALLBACKS}) exceeded"
                    ),
                },
            ));
        }

        self.stored_callbacks.push(StoredCallback::Telegram {
            callback: Box::new(callback),
            filter: TelegramFilter::All,
            include_outgoing: OutgoingTelegrams::Exclude,
        });
        Ok(self)
    }

    /// Register a telegram callback with filtering
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    /// * `filter` - Filter to limit callback scope
    /// * `include_outgoing` - Whether to include outgoing telegrams
    ///
    /// # Returns
    /// The builder instance for method chaining
    ///
    /// # Errors
    /// Returns an error if the maximum number of callbacks has been reached
    pub fn telegram_callback_filtered<F>(
        mut self,
        callback: F,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    ) -> Result<Self>
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        if self.stored_callbacks.len() >= MAX_BUILDER_CALLBACKS {
            return Err(KnxError::Configuration(
                ConfigurationError::ValidationError {
                    details: format!(
                        "Maximum number of builder callbacks ({MAX_BUILDER_CALLBACKS}) exceeded"
                    ),
                },
            ));
        }

        self.stored_callbacks.push(StoredCallback::Telegram {
            callback: Box::new(callback),
            filter,
            include_outgoing,
        });
        Ok(self)
    }

    /// Register a connection state callback
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// The builder instance for method chaining
    ///
    /// # Errors
    /// Returns an error if the maximum number of callbacks has been reached
    pub fn connection_callback<F>(mut self, callback: F) -> Result<Self>
    where
        F: ConnectionCallbackFn + Send + Sync + 'static,
    {
        if self.stored_callbacks.len() >= MAX_BUILDER_CALLBACKS {
            return Err(KnxError::Configuration(
                ConfigurationError::ValidationError {
                    details: format!(
                        "Maximum number of builder callbacks ({MAX_BUILDER_CALLBACKS}) exceeded"
                    ),
                },
            ));
        }

        self.stored_callbacks.push(StoredCallback::Connection {
            callback: Box::new(callback),
        });
        Ok(self)
    }

    /// Build the Knx instance
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Knx::try_new_with_options`].
    pub async fn build(self) -> Result<Knx> {
        log_application!(
            LogLevel::Info,
            "Building Knx instance with configuration: {:?}",
            self.config.connection_type
        );

        // Log callback statistics
        let telegram_count = self
            .stored_callbacks
            .iter()
            .filter(|cb| matches!(cb, StoredCallback::Telegram { .. }))
            .count();
        let connection_count = self
            .stored_callbacks
            .iter()
            .filter(|cb| matches!(cb, StoredCallback::Connection { .. }))
            .count();

        log_application!(
            LogLevel::Debug,
            "Registering {} callbacks: {} telegram, {} connection",
            self.stored_callbacks.len(),
            telegram_count,
            connection_count
        );

        let knx = Knx::try_new_with_options(self.config, self.max_connections).await?;

        // Transfer stored callbacks to the Knx instance
        let mut successful_transfers = 0;
        for stored_callback in self.stored_callbacks {
            match stored_callback {
                StoredCallback::Telegram {
                    callback,
                    filter,
                    include_outgoing,
                } => {
                    knx.event_handler
                        .register_telegram_callback_boxed(callback, filter, include_outgoing)
                        .await;
                    successful_transfers += 1;
                }
                StoredCallback::Connection { callback } => {
                    knx.event_handler
                        .register_connection_callback_boxed(callback)
                        .await;
                    successful_transfers += 1;
                }
            }
        }

        log_application!(
            LogLevel::Info,
            "Successfully transferred {} callbacks to Knx instance",
            successful_transfers
        );

        Ok(knx)
    }

    /// Build the client, connect it, and start processing telegrams.
    ///
    /// # Errors
    /// Returns configuration, connection, or startup errors.
    pub async fn connect(self) -> Result<Knx> {
        let knx = self.build().await?;
        knx.connect_and_start().await?;
        Ok(knx)
    }
}

impl Default for KnxBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod debug_tests {
    use super::KnxBuilder;
    use crate::transport::SecurityConfig;

    #[test]
    fn builder_debug_omits_credentials() {
        let mut builder = KnxBuilder::new();
        let device_password = hex::encode(rand::random::<[u8; 16]>());
        let user_password = hex::encode(rand::random::<[u8; 16]>());
        builder.config.security = Some(SecurityConfig::new(&device_password, &user_password));
        let output = format!("{builder:?}");
        assert!(!output.contains(&device_password));
        assert!(!output.contains(&user_password));
    }
}

#[cfg(test)]
mod bind_device_tests {
    use super::*;

    #[test]
    fn the_builder_sets_the_interface() {
        let builder = KnxBuilder::new().bind_device("wg-site1");
        assert_eq!(builder.config.bind_device.as_deref(), Some("wg-site1"));
    }
}
