//! Transport layer for KNX/IP communication.
//!
//! This module provides the low-level networking functionality for KNX/IP
//! communication, including UDP socket management, connection establishment,
//! and data transmission/reception.

mod backoff_config;
mod connection_config;
mod flow_control;
mod security_config;
#[cfg(feature = "server")]
#[path = "server/device_management.rs"]
mod server_device_management;
#[cfg(feature = "server")]
#[path = "server/discovery.rs"]
mod server_discovery;
#[cfg(all(feature = "server", feature = "secure"))]
#[path = "server/secure.rs"]
mod server_secure;

pub mod address_probe;
pub mod address_registry;
pub mod connection;
pub mod connection_health;
pub mod device_management_connection;
pub mod frame_router;
pub mod frame_transport;
pub mod gateway_scanner;
pub mod heartbeat_monitor;
pub mod jittered_backoff;
pub mod rate_limiter;
pub mod receive_rate_limiter;
pub mod routing_connection;
pub mod telegram_queue;
pub mod tunnel;
#[cfg(feature = "server")]
pub mod tunnel_server;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tunneling_test;

#[cfg(test)]
mod integration_tests;

pub use address_probe::{auto_select_address, probe_address};
pub use address_registry::AddressRegistry;
pub use backoff_config::BackoffConfig;
pub use connection::{Connection, ConnectionStats, TransportState};
pub use connection_config::{ConnectionConfig, ConnectionType};
pub use connection_health::ConnectionHealth;
pub use device_management_connection::DeviceManagementConnection;
pub use frame_router::FrameRouter;
pub use frame_transport::{
    ConnectedFrameTransport, FrameTransport, TcpFrameTransport, TransportKind, UdpFrameTransport,
};
pub use gateway_scanner::{
    GatewayCapabilities, GatewayInfo, GatewayScanner, GatewayTunnelingInfo, ServiceFamily,
    TunnelingSlotStatus,
};
pub use jittered_backoff::JitteredBackoff;
pub use rate_limiter::{RateLimitConfig, RateLimiter};
pub use receive_rate_limiter::{
    ReceiveLimitConfig, ReceiveLimiterChannel, ReceiveRateLimiter, ReceiveResult, ReceiveStats,
};
pub use routing_connection::RoutingConnection;
pub use security_config::SecurityConfig;
pub use telegram_queue::{QueueConfig, QueueStats, TelegramQueue};
pub use tunnel::{SequenceValidationResult, Tunnel};
#[cfg(feature = "server")]
pub use tunnel_server::{DeviceManagementHandler, TunnelServer};
