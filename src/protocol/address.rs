//! KNX address types and parsing with type-safe newtype patterns.
//!
//! This module provides type-safe wrappers around KNX addresses with compile-time
//! validation and comprehensive trait implementations following Rust 2024 best practices.

use crate::error::{KnxError, ProtocolError, Result};
use std::fmt;
use std::str::FromStr;

/// KNX address enumeration with type-safe variants
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Address {
    /// Group address for logical communication
    Group(RawGroupAddress),

    /// Individual address for physical devices
    Individual(IndividualAddress),
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Address::Group(addr) => write!(f, "{addr}"),
            Address::Individual(addr) => write!(f, "{addr}"),
        }
    }
}

impl From<RawGroupAddress> for Address {
    fn from(addr: RawGroupAddress) -> Self {
        Address::Group(addr)
    }
}

impl From<IndividualAddress> for Address {
    fn from(addr: IndividualAddress) -> Self {
        Address::Individual(addr)
    }
}

impl TryFrom<&str> for Address {
    type Error = KnxError;

    fn try_from(s: &str) -> Result<Self> {
        // Try parsing as group address first (contains '/')
        if s.contains('/') {
            Ok(Address::Group(RawGroupAddress::from_str(s)?))
        } else if s.contains('.') {
            Ok(Address::Individual(IndividualAddress::from_str(s)?))
        } else {
            Err(ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Address must contain either '/' (group) or '.' (individual)".to_string(),
            }
            .into())
        }
    }
}

impl FromStr for Address {
    type Err = KnxError;

    fn from_str(s: &str) -> Result<Self> {
        Self::try_from(s)
    }
}

/// The main-group component of a [`RawGroupAddress`] (4 bits: 0-15).
///
/// Holding a `MainGroup` at all is proof the value is in range — there's no
/// way to construct one otherwise. Use [`Self::new`] for a value you
/// already trust (a literal, e.g. — invalid input there is a bug and
/// panics, or fails to compile if used in a `const`). For a genuinely
/// dynamic value where you want a recoverable [`AddressError`] instead of a
/// panic, use [`MainGroup::try_from`] or build the whole [`RawGroupAddress`]
/// via [`RawGroupAddress::try_new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MainGroup(u8);

impl MainGroup {
    /// Maximum valid value (4 bits)
    pub const MAX: u8 = 15;

    /// # Panics
    ///
    /// Panics if `value > Self::MAX`. In a `const` context this is a
    /// compile error instead of a runtime panic.
    #[must_use]
    pub const fn new(value: u8) -> Self {
        assert!(value <= Self::MAX, "main group out of range (0-15)");
        Self(value)
    }

    /// The validated value.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for MainGroup {
    type Error = AddressError;

    fn try_from(value: u8) -> std::result::Result<Self, Self::Error> {
        if value > Self::MAX {
            return Err(AddressError::InvalidRange {
                component: "main",
                value: u32::from(value),
                max: u32::from(Self::MAX),
            });
        }
        Ok(Self(value))
    }
}

impl fmt::Display for MainGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The middle-group component of a [`RawGroupAddress`] (3 bits: 0-7). See
/// [`MainGroup`] — same guarantee, same two ways to construct one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MiddleGroup(u8);

impl MiddleGroup {
    /// Maximum valid value (3 bits)
    pub const MAX: u8 = 7;

    /// # Panics
    ///
    /// Panics if `value > Self::MAX`. In a `const` context this is a
    /// compile error instead of a runtime panic.
    #[must_use]
    pub const fn new(value: u8) -> Self {
        assert!(value <= Self::MAX, "middle group out of range (0-7)");
        Self(value)
    }

    /// The validated value.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for MiddleGroup {
    type Error = AddressError;

    fn try_from(value: u8) -> std::result::Result<Self, Self::Error> {
        if value > Self::MAX {
            return Err(AddressError::InvalidRange {
                component: "middle",
                value: u32::from(value),
                max: u32::from(Self::MAX),
            });
        }
        Ok(Self(value))
    }
}

impl fmt::Display for MiddleGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Components of a three-level KNX group address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroupAddressParts {
    /// Four-bit main group.
    pub main: u8,
    /// Three-bit middle group.
    pub middle: u8,
    /// Eight-bit subgroup.
    pub sub: u8,
}

/// Components of a KNX individual address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndividualAddressParts {
    /// Four-bit area.
    pub area: u8,
    /// Four-bit line.
    pub line: u8,
    /// Eight-bit device number.
    pub device: u8,
}

/// KNX group address (logical address) with compile-time validation
///
/// Group addresses are used for logical communication in KNX networks.
/// They follow the format main/middle/sub where:
/// - main: 0-15 (4 bits)
/// - middle: 0-7 (3 bits)
/// - sub: 0-255 (8 bits)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RawGroupAddress(u16);

impl RawGroupAddress {
    /// Maximum valid main group value (4 bits)
    pub const MAX_MAIN: u8 = 15;

    /// Maximum valid middle group value (3 bits)
    pub const MAX_MIDDLE: u8 = 7;

    /// Maximum valid sub group value (8 bits)
    pub const MAX_SUB: u8 = 255;

    /// Maximum valid raw address value
    pub const MAX_RAW: u16 = 0x7FFF;

    /// Create a group address from a validated main/middle component pair
    /// and a sub-group byte.
    ///
    /// `main`/`middle` are [`MainGroup`]/[`MiddleGroup`] — types that can
    /// only hold an in-range value — so unlike a raw `u8`-based
    /// constructor, this can never silently corrupt the packed
    /// representation on out-of-range input, whether that input came from
    /// a literal or a dynamic source: `MainGroup`/`MiddleGroup` already
    /// forced that check when they were constructed.
    #[must_use]
    pub const fn new(main: MainGroup, middle: MiddleGroup, sub: u8) -> Self {
        let raw = ((main.0 as u16) << 11) | ((middle.0 as u16) << 8) | (sub as u16);
        Self(raw)
    }

    /// Create a group address from main/middle/sub components with validation
    ///
    /// # Errors
    ///
    /// Returns [`AddressError::InvalidRange`] if `main > `[`Self::MAX_MAIN`]
    /// or `middle > `[`Self::MAX_MIDDLE`].
    pub const fn try_new(main: u8, middle: u8, sub: u8) -> std::result::Result<Self, AddressError> {
        if main > Self::MAX_MAIN {
            return Err(AddressError::InvalidRange {
                component: "main",
                value: main as u32,
                max: Self::MAX_MAIN as u32,
            });
        }

        if middle > Self::MAX_MIDDLE {
            return Err(AddressError::InvalidRange {
                component: "middle",
                value: middle as u32,
                max: Self::MAX_MIDDLE as u32,
            });
        }

        let raw = ((main as u16) << 11) | ((middle as u16) << 8) | (sub as u16);
        Ok(Self(raw))
    }

    /// Create a group address from raw value with validation
    ///
    /// # Errors
    ///
    /// Returns [`AddressError::InvalidRange`] if `raw > `[`Self::MAX_RAW`].
    pub const fn try_from_raw(raw: u16) -> std::result::Result<Self, AddressError> {
        if raw > Self::MAX_RAW {
            return Err(AddressError::InvalidRange {
                component: "raw",
                value: raw as u32,
                max: Self::MAX_RAW as u32,
            });
        }
        Ok(Self(raw))
    }

    /// Create a group address from raw value without validation
    ///
    /// Values above [`Self::MAX_RAW`] produce an address outside the supported
    /// three-level range. Use [`Self::try_from_raw`] to validate untrusted input.
    #[must_use]
    pub const fn from_raw_unchecked(raw: u16) -> Self {
        Self(raw)
    }

    /// Alias for `try_new` for backward compatibility
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::try_new`].
    pub const fn from_parts(
        main: u8,
        middle: u8,
        sub: u8,
    ) -> std::result::Result<Self, AddressError> {
        Self::try_new(main, middle, sub)
    }

    /// Get the raw address value
    #[must_use]
    pub const fn raw(&self) -> u16 {
        self.0
    }

    /// Get the main group (4 bits: 0-15)
    #[must_use]
    pub const fn main(&self) -> u8 {
        ((self.0 >> 11) & 0x0F) as u8
    }

    /// Get the middle group (3 bits: 0-7)
    #[must_use]
    pub const fn middle(&self) -> u8 {
        ((self.0 >> 8) & 0x07) as u8
    }

    /// Get the sub group (8 bits: 0-255)
    #[must_use]
    pub const fn sub(&self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    /// Return the main, middle, and sub group components.
    ///
    /// For values created with [`Self::from_raw_unchecked`] above
    /// [`Self::MAX_RAW`], the high bit is omitted from these components.
    #[must_use]
    pub const fn parts(&self) -> GroupAddressParts {
        GroupAddressParts {
            main: self.main(),
            middle: self.middle(),
            sub: self.sub(),
        }
    }

    /// Check if this is a broadcast address (0/0/0)
    #[must_use]
    pub const fn is_broadcast(&self) -> bool {
        self.0 == 0
    }

    /// Create a broadcast group address (0/0/0)
    #[must_use]
    pub const fn broadcast() -> Self {
        Self(0)
    }
}

impl fmt::Display for RawGroupAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.main(), self.middle(), self.sub())
    }
}

impl FromStr for RawGroupAddress {
    type Err = KnxError;

    fn from_str(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.split('/').collect();
        if parts.len() != 3 {
            return Err(ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Group address must have format main/middle/sub".to_string(),
            }
            .into());
        }

        let main = parts[0]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid main group number".to_string(),
            })?;

        let middle = parts[1]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid middle group number".to_string(),
            })?;

        let sub = parts[2]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid sub group number".to_string(),
            })?;

        Self::try_new(main, middle, sub).map_err(|e| {
            ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: e.to_string(),
            }
            .into()
        })
    }
}

impl TryFrom<u16> for RawGroupAddress {
    type Error = AddressError;

    fn try_from(raw: u16) -> std::result::Result<Self, Self::Error> {
        Self::try_from_raw(raw)
    }
}

impl From<RawGroupAddress> for u16 {
    fn from(addr: RawGroupAddress) -> Self {
        addr.raw()
    }
}

impl TryFrom<GroupAddressParts> for RawGroupAddress {
    type Error = AddressError;

    fn try_from(parts: GroupAddressParts) -> std::result::Result<Self, Self::Error> {
        Self::try_new(parts.main, parts.middle, parts.sub)
    }
}

impl TryFrom<RawGroupAddress> for GroupAddressParts {
    type Error = AddressError;

    fn try_from(addr: RawGroupAddress) -> std::result::Result<Self, Self::Error> {
        RawGroupAddress::try_from_raw(addr.raw())?;
        Ok(addr.parts())
    }
}

/// KNX individual address (physical address) with compile-time validation
///
/// Individual addresses are used for physical device identification in KNX networks.
/// They follow the format area.line.device where:
/// - area: 0-15 (4 bits)
/// - line: 0-15 (4 bits)
/// - device: 0-255 (8 bits)
///
/// ```
/// use knust::IndividualAddress;
///
/// let address: IndividualAddress = "1.2.3".parse()?;
/// assert_eq!(address.to_string(), "1.2.3");
/// # Ok::<(), knust::KnxError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IndividualAddress(u16);

impl IndividualAddress {
    /// Maximum valid area value (4 bits)
    pub const MAX_AREA: u8 = 15;

    /// Maximum valid line value (4 bits)
    pub const MAX_LINE: u8 = 15;

    /// Maximum valid device value (8 bits)
    pub const MAX_DEVICE: u8 = 255;

    /// Maximum valid raw address value
    pub const MAX_RAW: u16 = 0xFFFF;

    /// Create an individual address from area/line/device components
    ///
    /// # Panics
    /// Panics if the area or line is out of range. Use [`Self::try_new`] for
    /// unchecked input.
    #[must_use]
    pub const fn new(area: u8, line: u8, device: u8) -> Self {
        assert!(area <= Self::MAX_AREA, "area out of range");
        assert!(line <= Self::MAX_LINE, "line out of range");

        let raw = ((area as u16) << 12) | ((line as u16) << 8) | (device as u16);
        Self(raw)
    }

    /// Create an individual address from area/line/device components with validation
    ///
    /// # Errors
    ///
    /// Returns [`AddressError::InvalidRange`] if `area > `[`Self::MAX_AREA`]
    /// or `line > `[`Self::MAX_LINE`].
    pub const fn try_new(
        area: u8,
        line: u8,
        device: u8,
    ) -> std::result::Result<Self, AddressError> {
        if area > Self::MAX_AREA {
            return Err(AddressError::InvalidRange {
                component: "area",
                value: area as u32,
                max: Self::MAX_AREA as u32,
            });
        }

        if line > Self::MAX_LINE {
            return Err(AddressError::InvalidRange {
                component: "line",
                value: line as u32,
                max: Self::MAX_LINE as u32,
            });
        }

        let raw = ((area as u16) << 12) | ((line as u16) << 8) | (device as u16);
        Ok(Self(raw))
    }

    /// Create an individual address from raw value
    #[must_use]
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    /// Create an individual address from area, line, and device without validation.
    ///
    /// Values above 15 for `area` or `line` do not round-trip: excess area bits
    /// are discarded, and excess line bits can affect the area. Use
    /// [`Self::try_new`] to validate untrusted input.
    #[must_use]
    pub const fn from_parts_unchecked(area: u8, line: u8, device: u8) -> Self {
        let raw = ((area as u16) << 12) | ((line as u16) << 8) | (device as u16);
        Self(raw)
    }

    /// Get the raw address value
    #[must_use]
    pub const fn raw(&self) -> u16 {
        self.0
    }

    /// Get the area (4 bits: 0-15)
    #[must_use]
    pub const fn area(&self) -> u8 {
        ((self.0 >> 12) & 0x0F) as u8
    }

    /// Get the line (4 bits: 0-15)
    #[must_use]
    pub const fn line(&self) -> u8 {
        ((self.0 >> 8) & 0x0F) as u8
    }

    /// Get the device (8 bits: 0-255)
    #[must_use]
    pub const fn device(&self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    /// Return the area, line, and device components.
    #[must_use]
    pub const fn parts(&self) -> IndividualAddressParts {
        IndividualAddressParts {
            area: self.area(),
            line: self.line(),
            device: self.device(),
        }
    }

    /// Check if this is a broadcast address (0.0.0)
    #[must_use]
    pub const fn is_broadcast(&self) -> bool {
        self.0 == 0
    }

    /// Create a broadcast individual address (0.0.0)
    #[must_use]
    pub const fn broadcast() -> Self {
        Self(0)
    }
}

impl fmt::Display for IndividualAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.area(), self.line(), self.device())
    }
}

impl Default for IndividualAddress {
    /// `0.0.0` (see [`Self::broadcast`]) — the placeholder
    /// [`Telegram::group_read`](crate::protocol::Telegram::group_read) and
    /// [`Telegram::group_write`](crate::protocol::Telegram::group_write)
    /// use for `source`, since `Knx::send_telegram` overwrites it with the
    /// bus's own configured address before sending.
    fn default() -> Self {
        Self::broadcast()
    }
}

impl FromStr for IndividualAddress {
    type Err = KnxError;

    fn from_str(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Individual address must have format area.line.device".to_string(),
            }
            .into());
        }

        let area = parts[0]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid area number".to_string(),
            })?;

        let line = parts[1]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid line number".to_string(),
            })?;

        let device = parts[2]
            .parse::<u8>()
            .map_err(|_| ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: "Invalid device number".to_string(),
            })?;

        Self::try_new(area, line, device).map_err(|e| {
            ProtocolError::InvalidAddress {
                address: s.to_string(),
                reason: e.to_string(),
            }
            .into()
        })
    }
}

impl From<u16> for IndividualAddress {
    fn from(raw: u16) -> Self {
        Self::from_raw(raw)
    }
}

impl From<IndividualAddress> for u16 {
    fn from(addr: IndividualAddress) -> Self {
        addr.raw()
    }
}

impl TryFrom<IndividualAddressParts> for IndividualAddress {
    type Error = AddressError;

    fn try_from(parts: IndividualAddressParts) -> std::result::Result<Self, Self::Error> {
        Self::try_new(parts.area, parts.line, parts.device)
    }
}

impl From<IndividualAddress> for IndividualAddressParts {
    fn from(addr: IndividualAddress) -> Self {
        addr.parts()
    }
}

/// Structured error type for address validation
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum AddressError {
    /// Address component value is out of valid range
    InvalidRange {
        /// Component that was exceeded.
        component: &'static str,

        /// Offending value.
        value: u32,

        /// Maximum allowed value.
        max: u32,
    },
    /// Invalid address format during parsing
    InvalidFormat {
        /// Input that failed to parse.
        input: String,

        /// Expected input format.
        expected: &'static str,
    },
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AddressError::InvalidRange {
                component,
                value,
                max,
            } => {
                write!(f, "Invalid {component} value: {value} (max: {max})")
            }
            AddressError::InvalidFormat { input, expected } => {
                write!(
                    f,
                    "Invalid address format: '{input}' (expected: {expected})"
                )
            }
        }
    }
}

impl std::error::Error for AddressError {}

#[cfg(test)]
mod tests;
