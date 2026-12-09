//! Core connection trait and state management.

use crate::error::Result;
use async_trait::async_trait;
use std::any::Any;
use std::fmt;
use std::time::Instant;

use super::connection_health::ConnectionHealth;

/// Trait for KNX/IP connections
#[async_trait]
pub trait Connection: Send + Sync {
    /// Send one complete serialized KNX/IP frame.
    async fn send(&self, frame: &[u8]) -> Result<()>;

    /// Receive one complete serialized KNX/IP frame, including its header.
    async fn recv(&self) -> Result<Vec<u8>>;

    /// Close the connection
    async fn close(&self) -> Result<()>;

    /// Get current connection state
    #[must_use]
    fn state(&self) -> TransportState;

    /// Get connection statistics
    #[must_use]
    fn stats(&self) -> ConnectionStats;

    /// Capture health for this connection only.
    #[must_use]
    fn health(&self) -> ConnectionHealth {
        ConnectionHealth::from_state_and_stats(self.state(), self.stats())
    }

    /// Start connection-specific liveness checks if this transport provides them.
    fn start_heartbeat(
        self: std::sync::Arc<Self>,
        _label: String,
    ) -> Option<super::tunnel::HeartbeatHandle> {
        None
    }

    /// Get reference to underlying concrete type (for downcasting)
    #[must_use]
    fn as_any(&self) -> &dyn Any;
}

/// Connection state enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransportState {
    /// Connection is being established
    Connecting,

    /// Connection is active and ready
    Connected,

    /// Connection is being closed
    Disconnecting,

    /// Connection is closed
    Disconnected,

    /// Connection failed
    Failed,
}

impl fmt::Display for TransportState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportState::Connecting => write!(f, "connecting"),
            TransportState::Connected => write!(f, "connected"),
            TransportState::Disconnecting => write!(f, "disconnecting"),
            TransportState::Disconnected => write!(f, "disconnected"),
            TransportState::Failed => write!(f, "failed"),
        }
    }
}

/// Connection statistics
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ConnectionStats {
    /// Number of frames sent
    pub frames_sent: u64,

    /// Number of frames received
    pub frames_received: u64,

    /// Number of send errors
    pub send_errors: u64,

    /// Number of receive errors
    pub recv_errors: u64,

    /// Number of failed connection-establishment attempts
    pub connection_errors: u64,

    /// Connection uptime in seconds
    pub uptime_seconds: u64,

    /// Last error message
    pub last_error: Option<String>,

    /// Time at which the last error was recorded
    pub last_error_at: Option<Instant>,
}

impl ConnectionStats {
    pub(crate) fn record_connection_error(&mut self, error: &impl fmt::Display) {
        self.connection_errors += 1;
        self.record_error(error);
    }

    pub(crate) fn record_send_error(&mut self, error: &impl fmt::Display) {
        self.send_errors += 1;
        self.record_error(error);
    }

    pub(crate) fn record_receive_error(&mut self, error: &impl fmt::Display) {
        self.recv_errors += 1;
        self.record_error(error);
    }

    fn record_error(&mut self, error: &impl fmt::Display) {
        self.last_error = Some(error.to_string());
        self.last_error_at = Some(Instant::now());
    }
}
