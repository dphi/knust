//! Credentials and options for KNX IP Secure.

use crate::error::{ConfigurationError, Result};
#[cfg(feature = "secure")]
use crate::security::SessionConfig;
use std::fmt::{Debug, Formatter};
use std::time::Duration;

/// Security configuration for secure connections.
#[derive(Clone)]
pub struct SecurityConfig {
    /// Device authentication password (plaintext) — e.g. the FDSK printed on
    /// the device (strip the grouping hyphens/spaces first), or a custom
    /// device authentication password set via ETS. Derived via PBKDF2 the
    /// same way as `user_password` — pass the password as-is, not pre-derived
    /// key bytes.
    #[cfg_attr(not(feature = "secure"), allow(dead_code))]
    device_auth_password: String,

    /// User password (plaintext).
    #[cfg_attr(not(feature = "secure"), allow(dead_code))]
    user_password: String,

    user_id: u8,
    pub(super) keepalive_interval: Duration,
}

impl SecurityConfig {
    /// Create the credentials for an authenticated tunnel.
    #[must_use]
    pub fn new(device_auth_password: impl Into<String>, user_password: impl Into<String>) -> Self {
        Self {
            device_auth_password: device_auth_password.into(),
            user_password: user_password.into(),
            user_id: 1,
            keepalive_interval: Duration::from_secs(15),
        }
    }

    /// Select the configured KNX IP Secure user. The default is management user 1.
    ///
    /// # Errors
    /// Returns a configuration error for IDs outside `1..=127`.
    pub fn with_user_id(mut self, user_id: u8) -> Result<Self> {
        if !(1..=127).contains(&user_id) {
            return Err(ConfigurationError::InvalidValue {
                parameter: "user_id".into(),
                value: user_id.to_string(),
                reason: "Expected a KNX IP Secure user ID between 1 and 127".into(),
            }
            .into());
        }
        self.user_id = user_id;
        Ok(self)
    }

    /// Send a keepalive after the session has been idle for this duration.
    ///
    /// # Errors
    /// Returns a configuration error for intervals outside 1 to 15 seconds.
    pub fn with_keepalive_interval(mut self, interval: Duration) -> Result<Self> {
        if !(Duration::from_secs(1)..=Duration::from_secs(15)).contains(&interval) {
            return Err(ConfigurationError::InvalidValue {
                parameter: "keepalive_interval".into(),
                value: format!("{interval:?}"),
                reason: "Expected a keepalive interval between 1 and 15 seconds".into(),
            }
            .into());
        }
        self.keepalive_interval = interval;
        Ok(self)
    }

    #[cfg(feature = "secure")]
    pub(super) fn session_config(&self) -> SessionConfig {
        SessionConfig {
            user_id: self.user_id,
            user_password: self.user_password.clone(),
            device_auth_password: Some(self.device_auth_password.clone()),
            ..Default::default()
        }
    }
}

impl Debug for SecurityConfig {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecurityConfig")
            .field("user_id", &self.user_id)
            .field("keepalive_interval", &self.keepalive_interval)
            .finish_non_exhaustive()
    }
}
