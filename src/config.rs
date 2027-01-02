//! Configuration parsing for KNX/IP systems.
//!
//! This module provides parsers for various KNX configuration formats including:
//! - Keyring files (.knxkeys) for security credentials
//! - ETS CSV group-address exports
//! - XML and binary configuration formats

mod configuration;
#[cfg(feature = "secure")]
mod xml;

#[cfg(feature = "ets")]
pub mod ets_csv;
#[cfg(feature = "secure")]
pub mod keyring;
#[cfg(feature = "secure")]
pub mod keyring_export;
#[cfg(feature = "secure")]
pub mod validation;

#[cfg(test)]
mod tests;

#[cfg(feature = "ets")]
pub use ets_csv::{GroupAddressConfig, parse_ets_csv};
#[cfg(feature = "secure")]
pub use keyring::{
    KeyringConfig, KeyringDevice, KeyringGroupAssignment, KeyringInterface, KeyringParser,
};
#[cfg(feature = "secure")]
pub use keyring_export::{KeyringExport, KeyringTunnel, read_keyring_tunnels};
#[cfg(feature = "secure")]
pub use validation::{ConfigValidator, ValidationError, ValidationResult};

pub use configuration::{ConfigFormat, ConfigMetadata, Configuration};
