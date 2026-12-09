//! Key management for KNX Secure communication.
//!
//! This module provides types and utilities for managing security keys,
//! including keyring parsing and credential storage.

use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Result, SecurityError};
use crate::protocol::address::{IndividualAddress, RawGroupAddress};

/// A security key with automatic zeroization on drop.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecurityKey {
    /// The raw key bytes
    key: Vec<u8>,
}

impl SecurityKey {
    /// Create a new security key from raw bytes.
    ///
    /// This does not validate the length. Operations that require a specific
    /// key size validate it when the key is used.
    #[must_use]
    pub fn new(key: Vec<u8>) -> Self {
        Self { key }
    }

    /// Create a security key from a hex string.
    ///
    /// # Errors
    ///
    /// Returns [`SecurityError::InvalidCredentials`] if `hex` (after
    /// stripping spaces/colons) is not valid hex.
    pub fn from_hex(hex: &str) -> Result<Self> {
        let key = hex::decode(hex.replace([' ', ':'], "")).map_err(|e| {
            SecurityError::InvalidCredentials {
                details: format!("Invalid hex key: {e}"),
            }
        })?;
        Ok(Self::new(key))
    }

    /// Get the key bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.key
    }

    /// Get the key length.
    #[must_use]
    pub fn len(&self) -> usize {
        self.key.len()
    }

    /// Check if the key is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }
}

impl std::str::FromStr for SecurityKey {
    type Err = crate::error::KnxError;

    fn from_str(hex: &str) -> Result<Self> {
        Self::from_hex(hex)
    }
}

impl Debug for SecurityKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        // Don't expose key contents in debug output
        write!(f, "SecurityKey([{} bytes])", self.key.len())
    }
}

/// Security credentials for a KNX/IP connection.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SecurityCredentials {
    /// User ID (1-127)
    pub user_id: u8,
    /// User password (derived)
    pub user_password: SecurityKey,
    /// Device authentication code (derived, optional)
    pub device_auth: Option<SecurityKey>,
    /// Backbone key for routing (optional)
    pub backbone_key: Option<SecurityKey>,
}

impl SecurityCredentials {
    /// Create credentials with no optional device or backbone key.
    ///
    /// The user ID and key length are stored without validation.
    ///
    /// ```
    /// use knust::security::{SecurityCredentials, SecurityKey};
    ///
    /// let password = SecurityKey::new(vec![0x42; 16]);
    /// let credentials = SecurityCredentials::new(1, password);
    /// assert_eq!(credentials.user_id, 1);
    /// ```
    #[must_use]
    pub fn new(user_id: u8, user_password: SecurityKey) -> Self {
        Self {
            user_id,
            user_password,
            device_auth: None,
            backbone_key: None,
        }
    }

    /// Set the device authentication code.
    #[must_use]
    pub fn with_device_auth(mut self, device_auth: SecurityKey) -> Self {
        self.device_auth = Some(device_auth);
        self
    }

    /// Set the backbone key for routing.
    #[must_use]
    pub fn with_backbone_key(mut self, backbone_key: SecurityKey) -> Self {
        self.backbone_key = Some(backbone_key);
        self
    }
}

/// Keyring for storing and managing KNX security keys.
///
/// The keyring stores group keys for Data Secure communication
/// and individual address sequence numbers for replay protection.
#[derive(Debug, Default)]
pub struct KeyRing {
    /// Group address to key mapping for Data Secure
    group_keys: HashMap<RawGroupAddress, SecurityKey>,
    /// Individual address to last sequence number mapping
    sequence_numbers: HashMap<IndividualAddress, u64>,
    /// Tunnel credentials by host address
    tunnel_credentials: HashMap<String, SecurityCredentials>,
}

impl KeyRing {
    /// Create a new empty keyring.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a group key for Data Secure communication.
    pub fn add_group_key(&mut self, address: RawGroupAddress, key: SecurityKey) {
        self.group_keys.insert(address, key);
    }

    /// Get the key for a group address.
    #[must_use]
    pub fn group_key(&self, address: &RawGroupAddress) -> Option<&SecurityKey> {
        self.group_keys.get(address)
    }

    /// Check if a group address has a key (is secured).
    #[must_use]
    pub fn is_group_secured(&self, address: &RawGroupAddress) -> bool {
        self.group_keys.contains_key(address)
    }

    /// Get all secured group addresses.
    pub fn secured_groups(&self) -> impl Iterator<Item = &RawGroupAddress> {
        self.group_keys.keys()
    }

    /// Set the last valid sequence number for a configured Data Secure sender.
    ///
    /// This replaces any previous value, including with a smaller one. Callers
    /// restoring replay state should preserve the last accepted sequence across
    /// restarts; lowering it can allow old telegrams to be accepted again.
    pub fn set_sequence_number(&mut self, address: IndividualAddress, seq: u64) {
        self.sequence_numbers.insert(address, seq);
    }

    /// Get the last valid sequence number for an individual address.
    #[must_use]
    pub fn sequence_number(&self, address: &IndividualAddress) -> Option<u64> {
        self.sequence_numbers.get(address).copied()
    }

    pub(crate) fn merge_sequence_baselines(&mut self, previous: &Self) {
        for (address, sequence) in &mut self.sequence_numbers {
            if let Some(old) = previous.sequence_number(address) {
                *sequence = (*sequence).max(old);
            }
        }
    }

    /// Validate and update sequence number for replay protection.
    ///
    pub(super) fn validate_sequence(&mut self, address: IndividualAddress, seq: u64) -> Result<()> {
        let last_seq = self.sequence_numbers.get_mut(&address).ok_or_else(|| {
            SecurityError::InvalidCredentials {
                details: format!("No Data Secure sender entry for {address}"),
            }
        })?;
        if seq <= *last_seq {
            return Err(SecurityError::CryptographicError {
                operation: "sequence validation".to_string(),
                reason: format!("Sequence number {seq} not greater than last valid {last_seq}"),
            }
            .into());
        }
        *last_seq = seq;
        Ok(())
    }

    /// Add tunnel credentials for a host.
    pub fn add_tunnel_credentials(&mut self, host: String, credentials: SecurityCredentials) {
        self.tunnel_credentials.insert(host, credentials);
    }

    /// Get tunnel credentials for a host.
    #[must_use]
    pub fn tunnel_credentials(&self, host: &str) -> Option<&SecurityCredentials> {
        self.tunnel_credentials.get(host)
    }

    /// Get the number of group keys stored.
    #[must_use]
    pub fn group_key_count(&self) -> usize {
        self.group_keys.len()
    }

    /// Get the number of tracked senders.
    #[must_use]
    pub fn sender_count(&self) -> usize {
        self.sequence_numbers.len()
    }
}
