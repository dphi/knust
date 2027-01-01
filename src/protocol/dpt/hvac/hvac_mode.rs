//! DPT 20.xxx - HVAC values, including the legacy Eberle status octet.

use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// KNX system error classes used by DPT 20.011.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
#[non_exhaustive]
pub enum ErrorClassSystem {
    /// Error class code `0`.
    NoFault = 0,
    /// Error class code `1`.
    GeneralDeviceFault = 1,
    /// Error class code `2`.
    CommunicationFault = 2,
    /// Error class code `3`.
    ConfigurationFault = 3,
    /// Error class code `4`.
    HardwareFault = 4,
    /// Error class code `5`.
    SoftwareFault = 5,
    /// Error class code `6`.
    InsufficientNonVolatileMemory = 6,
    /// Error class code `7`.
    InsufficientVolatileMemory = 7,
    /// Error class code `8`.
    MemoryAllocationSizeZero = 8,
    /// Error class code `9`.
    CrcError = 9,
    /// Error class code `10`.
    WatchdogReset = 10,
    /// Error class code `11`.
    InvalidOpcode = 11,
    /// Error class code `12`.
    GeneralProtectionFault = 12,
    /// Error class code `13`.
    MaximalTableLengthExceeded = 13,
    /// Error class code `14`.
    UndefinedLoadCommand = 14,
    /// Error class code `15`.
    GroupAddressTableNotSorted = 15,
    /// Error class code `16`.
    InvalidConnectionNumber = 16,
    /// Error class code `17`.
    InvalidGroupObjectNumber = 17,
    /// Error class code `18`.
    GroupObjectTypeTooLong = 18,
}

impl ErrorClassSystem {
    /// All defined error classes, in wire-value order.
    pub const ALL: [Self; 19] = [
        Self::NoFault,
        Self::GeneralDeviceFault,
        Self::CommunicationFault,
        Self::ConfigurationFault,
        Self::HardwareFault,
        Self::SoftwareFault,
        Self::InsufficientNonVolatileMemory,
        Self::InsufficientVolatileMemory,
        Self::MemoryAllocationSizeZero,
        Self::CrcError,
        Self::WatchdogReset,
        Self::InvalidOpcode,
        Self::GeneralProtectionFault,
        Self::MaximalTableLengthExceeded,
        Self::UndefinedLoadCommand,
        Self::GroupAddressTableNotSorted,
        Self::InvalidConnectionNumber,
        Self::InvalidGroupObjectNumber,
        Self::GroupObjectTypeTooLong,
    ];

    /// Return a human-readable description of the device error.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NoFault => "No Fault",
            Self::GeneralDeviceFault => "General Device Fault",
            Self::CommunicationFault => "Communication Fault",
            Self::ConfigurationFault => "Configuration Fault",
            Self::HardwareFault => "Hardware Fault",
            Self::SoftwareFault => "Software Fault",
            Self::InsufficientNonVolatileMemory => "Insufficient Non-Volatile Memory",
            Self::InsufficientVolatileMemory => "Insufficient Volatile Memory",
            Self::MemoryAllocationSizeZero => "Memory Allocation Size Zero",
            Self::CrcError => "CRC Error",
            Self::WatchdogReset => "Watchdog Reset",
            Self::InvalidOpcode => "Invalid Opcode",
            Self::GeneralProtectionFault => "General Protection Fault",
            Self::MaximalTableLengthExceeded => "Maximal Table Length Exceeded",
            Self::UndefinedLoadCommand => "Undefined Load Command",
            Self::GroupAddressTableNotSorted => "Group Address Table Not Sorted",
            Self::InvalidConnectionNumber => "Invalid Connection Number",
            Self::InvalidGroupObjectNumber => "Invalid Group Object Number",
            Self::GroupObjectTypeTooLong => "Group Object Type Too Long",
        }
    }
}

impl TryFrom<u8> for ErrorClassSystem {
    type Error = KnxError;

    fn try_from(value: u8) -> std::result::Result<Self, Self::Error> {
        Self::ALL.get(usize::from(value)).copied().ok_or_else(|| {
            crate::error::ProtocolError::DptError {
                dpt_type: "20.011".into(),
                details: format!("Reserved system error class {value}"),
            }
            .into()
        })
    }
}

/// Encoded DPT 20.011 system error class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DPTErrorClassSystem([u8; 1]);

impl DPTErrorClassSystem {
    /// Create a datapoint from its value.
    #[must_use]
    pub const fn new(value: ErrorClassSystem) -> Self {
        Self([value as u8])
    }

    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(self) -> ErrorClassSystem {
        ErrorClassSystem::try_from(self.0[0]).expect("validated DPT 20.011 value")
    }
}

impl From<ErrorClassSystem> for DPTErrorClassSystem {
    fn from(value: ErrorClassSystem) -> Self {
        Self::new(value)
    }
}

impl DptValue for DPTErrorClassSystem {
    const DPT_NUMBER: &'static str = "20.011";
    const BYTE_LENGTH: usize = 1;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let [value] = bytes else {
            return Err(crate::error::ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.into(),
                details: format!("Expected one byte, got {}", bytes.len()),
            }
            .into());
        };
        ErrorClassSystem::try_from(*value)?;
        Ok(Self([*value]))
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn validate(&self) -> Result<()> {
        ErrorClassSystem::try_from(self.0[0]).map(|_| ())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=18.0
    }
}

impl crate::protocol::dpt::WriteValue<DPTErrorClassSystem> for ErrorClassSystem {
    fn resolve(self, _: crate::protocol::dpt::DptType) -> Result<DPTErrorClassSystem> {
        Ok(DPTErrorClassSystem::new(self))
    }
}

/// DPT 20.102 - HVAC Mode
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HVACMode {
    value: u8,
    data: [u8; 1],
}

impl HVACMode {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value > 4`.
    pub fn try_new(value: u8) -> Result<Self> {
        if value > 4 {
            return Err(ProtocolError::DptError {
                dpt_type: "20.102".to_string(),
                details: format!("HVAC mode {value} out of range [0-4]"),
            }
            .into());
        }

        Ok(Self {
            value,
            data: [value],
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.value
    }
}

impl TryFrom<u8> for HVACMode {
    type Error = KnxError;

    fn try_from(value: u8) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for HVACMode {
    const DPT_NUMBER: &'static str = "20.102";
    const BYTE_LENGTH: usize = 1;

    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != Self::BYTE_LENGTH {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!(
                    "Invalid length: expected {}, got {}",
                    Self::BYTE_LENGTH,
                    bytes.len()
                ),
            }
            .into());
        }
        Self::try_new(bytes[0])
    }

    fn validate(&self) -> Result<()> {
        // HVAC modes: 0=Auto, 1=Comfort, 2=Standby, 3=Economy, 4=Building Protection
        if self.value > 4 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("HVAC mode {} out of range [0-4]", self.value),
            }
            .into());
        }
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=4.0
    }
}

/// DPT 20.105 - HVAC Controller Mode
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HVACControllerMode {
    value: u8,
    data: [u8; 1],
}

impl HVACControllerMode {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value > 17` and `value != 20`.
    pub fn try_new(value: u8) -> Result<Self> {
        if value > 17 && value != 20 {
            return Err(ProtocolError::DptError {
                dpt_type: "20.105".to_string(),
                details: format!(
                    "HVAC controller mode {value} out of Python-compatible range [0-17, 20]"
                ),
            }
            .into());
        }

        Ok(Self {
            value,
            data: [value],
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.value
    }
}

impl TryFrom<u8> for HVACControllerMode {
    type Error = KnxError;

    fn try_from(value: u8) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for HVACControllerMode {
    const DPT_NUMBER: &'static str = "20.105";
    const BYTE_LENGTH: usize = 1;

    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != Self::BYTE_LENGTH {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!(
                    "Invalid length: expected {}, got {}",
                    Self::BYTE_LENGTH,
                    bytes.len()
                ),
            }
            .into());
        }
        Self::try_new(bytes[0])
    }

    fn validate(&self) -> Result<()> {
        if self.value > 17 && self.value != 20 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!(
                    "HVAC controller mode {} out of Python-compatible range [0-17, 20]",
                    self.value
                ),
            }
            .into());
        }
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=20.0
    }
}

/// Legacy, non-standard Eberle HVAC status octet (DPT 20.60102).
///
/// KNX DPT 21.107 and 22.103 replace this format. It remains supported for
/// decoding installations that still use the Eberle status octet.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HVACStatus {
    /// The mode.
    pub mode: HVACMode,

    /// Whether dew point.
    pub dew_point: bool,
    /// The wire bit is set for heating and clear for cooling.
    pub heat_cool: bool,

    /// Whether inactive.
    pub inactive: bool,

    /// Whether frost alarm.
    pub frost_alarm: bool,
}

/// DPT 20.60102 - Legacy HVAC status byte.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTHVACStatus([u8; 1]);

impl DPTHVACStatus {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: HVACStatus) -> Self {
        let mode_bit = match value.mode.value() {
            1 => 0x01,
            2 => 0x02,
            3 => 0x04,
            4 => 0x08,
            _ => 0,
        };
        Self([mode_bit
            | (u8::from(value.dew_point) << 4)
            | (u8::from(value.heat_cool) << 5)
            | (u8::from(value.inactive) << 6)
            | (u8::from(value.frost_alarm) << 7)])
    }

    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> HVACStatus {
        let raw = self.0[0];
        let mode = if raw & 0x01 != 0 {
            1
        } else if raw & 0x02 != 0 {
            2
        } else if raw & 0x04 != 0 {
            3
        } else if raw & 0x08 != 0 {
            4
        } else {
            0
        };
        HVACStatus {
            mode: HVACMode::try_new(mode).expect("decoded HVAC mode is in range"),
            dew_point: raw & 0x10 != 0,
            heat_cool: raw & 0x20 != 0,
            inactive: raw & 0x40 != 0,
            frost_alarm: raw & 0x80 != 0,
        }
    }
}

impl From<HVACStatus> for DPTHVACStatus {
    fn from(value: HVACStatus) -> Self {
        Self::new(value)
    }
}

impl DptValue for DPTHVACStatus {
    const DPT_NUMBER: &'static str = "20.60102";
    const BYTE_LENGTH: usize = 1;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| {
            ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.into(),
                details: format!("Invalid length: expected 1, got {}", bytes.len()),
            }
        })?))
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=255.0
    }
}

impl crate::protocol::dpt::WriteValue<DPTHVACStatus> for HVACStatus {
    fn resolve(self, _: crate::protocol::dpt::DptType) -> Result<DPTHVACStatus> {
        Ok(DPTHVACStatus::new(self))
    }
}

// Helper trait for aliases
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptInnerType;
use crate::protocol::dpt::{DptPayload, DptType, DptView, U8View};

impl DptInnerType for HVACMode {
    type InnerType = u8;
    fn try_new(value: u8) -> Result<Self> {
        HVACMode::try_new(value)
    }
    fn into_inner(self) -> u8 {
        self.value
    }
}

impl DptInnerType for HVACControllerMode {
    type InnerType = u8;
    fn try_new(value: u8) -> Result<Self> {
        HVACControllerMode::try_new(value)
    }
    fn into_inner(self) -> u8 {
        self.value
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    match dpt.main() {
        20 if dpt.sub_or_zero() == 60_102 => Ok(DptView::U8(U8View(bytes))),
        20 => {
            dpt.validate_mode(bytes[0])?;
            log_protocol!(
                LogLevel::Trace,
                "DPT {} decode: enum_value={} raw=[{:02X}]",
                dpt.number_str(),
                bytes[0],
                bytes[0]
            );
            Ok(DptView::Enum(EnumView(bytes)))
        }
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match (dpt.main(), payload) {
        (20, DptPayload::UnsignedInt(v)) if dpt.sub_or_zero() == 60_102 && *v <= 255 => {
            Ok(vec![*v as u8])
        }
        (20, DptPayload::Enum(v)) => {
            dpt.validate_mode(*v)?;
            Ok(vec![*v])
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    let bad = |details: String| -> KnxError {
        ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details,
        }
        .into()
    };
    match dpt.main() {
        20 if dpt.sub_or_zero() == 60_102 => s
            .parse::<u8>()
            .map(u64::from)
            .map(DptPayload::UnsignedInt)
            .map_err(|_| bad(format!("cannot parse {s:?} as an HVAC status byte"))),
        20 => parse_enum(s, dpt)
            .map(DptPayload::Enum)
            .ok_or_else(|| bad(format!("cannot parse {s:?} as an enum value"))),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

pub(in crate::protocol::dpt) fn parse_enum(s: &str, dpt: DptType) -> Option<u8> {
    if let Ok(n) = s.trim().parse::<u8>() {
        return Some(n);
    }
    let lower = s.trim().to_ascii_lowercase();
    match dpt {
        DptType::ErrorClassSystem => {
            let normalized = lower.replace([' ', '-'], "_");
            crate::protocol::dpt::ErrorClassSystem::ALL
                .into_iter()
                .find(|class| {
                    class.label().to_ascii_lowercase().replace([' ', '-'], "_") == normalized
                })
                .map(|class| class as u8)
        }
        DptType::ChangeoverMode => match lower.as_str() {
            "auto" => Some(0),
            "cooling only" | "cooling_only" => Some(1),
            "heating only" | "heating_only" => Some(2),
            _ => None,
        },
        DptType::EnableHCStage => match lower.as_str() {
            "disabled" => Some(0),
            "stage a" | "stage_a" => Some(1),
            "stage b" | "stage_b" => Some(2),
            "both stages" | "both_stages" => Some(3),
            _ => None,
        },
        DptType::HVACMode => match lower.as_str() {
            "auto" => Some(0),
            "comfort" => Some(1),
            "standby" => Some(2),
            "economy" => Some(3),
            "building protection" => Some(4),
            _ => None,
        },
        DptType::HVACContrMode => match lower.as_str() {
            "auto" => Some(0),
            "heat" => Some(1),
            "morning warmup" => Some(2),
            "cool" => Some(3),
            "night purge" => Some(4),
            "precool" => Some(5),
            "off" => Some(6),
            "test" => Some(7),
            "emergency heat" => Some(8),
            "fan only" => Some(9),
            "free cool" => Some(10),
            "ice" => Some(11),
            "maximum heating mode" => Some(12),
            "economic heat/cool mode" => Some(13),
            "dehumidification" => Some(14),
            "calibration mode" => Some(15),
            "emergency cool mode" => Some(16),
            "emergency steam mode" => Some(17),
            "no demand" => Some(20),
            _ => None,
        },
        _ => None,
    }
}
/// A borrowed view of a one-byte enumeration value.
#[derive(Debug, Clone, Copy)]
pub struct EnumView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> EnumView<'payload> {
    /// Return the encoded enumeration value.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.0[0]
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::dpt::{DptPayload, DptType};

    #[test]
    fn legacy_hvac_status_decodes_and_encodes_all_octets() {
        let dpt = DptType::from_number(20, 60_102)
            .expect("DptType::from_number(20, 60_102) should succeed");

        for raw in u8::MIN..=u8::MAX {
            let decoded = DPTHVACStatus::from_bytes(&[raw])
                .expect("DPTHVACStatus::from_bytes(&[raw]) should succeed");
            let value = decoded.value();
            let mode_bit = if raw & 0x01 != 0 {
                0x01
            } else if raw & 0x02 != 0 {
                0x02
            } else if raw & 0x04 != 0 {
                0x04
            } else if raw & 0x08 != 0 {
                0x08
            } else {
                0
            };
            assert_eq!(
                DPTHVACStatus::new(value).as_bytes(),
                &[raw & 0xf0 | mode_bit]
            );
            assert_eq!(
                dpt.parse(&raw.to_string())
                    .expect("test value should be available"),
                [raw]
            );
            assert_eq!(
                dpt.encode(&DptPayload::UnsignedInt(u64::from(raw)))
                    .expect("value should be present"),
                [raw]
            );
        }
    }

    #[test]
    fn error_class_system_is_typed_registered_and_validated() {
        let dpt =
            DptType::from_number(20, 11).expect("DptType::from_number(20, 11) should succeed");
        assert_eq!(dpt, DptType::ErrorClassSystem);
        assert_eq!(
            "20.011"
                .parse::<DptType>()
                .expect("datapoint operation should succeed")
                .value_type(),
            "error_class_system"
        );

        for (raw, expected) in ErrorClassSystem::ALL.into_iter().enumerate() {
            let decoded = DPTErrorClassSystem::from_bytes(&[raw as u8])
                .expect("DPTErrorClassSystem::from_bytes(&[raw as u8]) should succeed");
            assert_eq!(decoded.value(), expected);
            assert_eq!(DPTErrorClassSystem::from(expected), decoded);
            assert_eq!(decoded.as_bytes(), &[raw as u8]);
            let bytes = [raw as u8];
            let view = dpt
                .decode_ref(&bytes)
                .expect("dpt.decode_ref(&bytes) should succeed");
            assert_eq!(view.formatted(dpt), expected.label());
        }

        assert_eq!(
            dpt.parse("General Device Fault")
                .expect("dpt.parse(\"General Device Fault\") should succeed"),
            [1]
        );
        assert_eq!(
            dpt.parse("group_address_table_not_sorted")
                .expect("dpt.parse(\"group_address_table_not_sorted\") should succeed"),
            [15]
        );
        assert!(DPTErrorClassSystem::from_bytes(&[]).is_err());
        assert!(DPTErrorClassSystem::from_bytes(&[19]).is_err());
        assert!(dpt.parse("19").is_err());
        assert!(dpt.parse("Not an error class").is_err());

        let decoded =
            DPTErrorClassSystem::decode(&[18]).expect("datapoint operation should succeed");
        assert_eq!(decoded.value(), ErrorClassSystem::GroupObjectTypeTooLong);
    }

    #[test]
    fn legacy_hvac_status_is_registered_and_rejects_bad_lengths() {
        let metadata = "20.60102"
            .parse::<DptType>()
            .expect("datapoint operation should succeed");
        assert_eq!(metadata.value_type(), "hvac_status");

        let decoded = DPTHVACStatus::decode(&[0xF1]).expect("datapoint operation should succeed");
        assert_eq!(decoded.value().mode.value(), 1);

        assert!(DPTHVACStatus::from_bytes(&[]).is_err());
        assert!(DPTHVACStatus::from_bytes(&[0, 1]).is_err());
        assert!(
            DptType::from_number(20, 60_102)
                .expect("value should be present")
                .parse("256")
                .is_err()
        );
    }
}

// Python-style aliases
use crate::dpt_alias;

dpt_alias!(DPTHVACMode, 20, 102, HVACMode, None, None, checked);
dpt_alias!(
    DPTHVACContrMode,
    20,
    105,
    HVACControllerMode,
    None,
    None,
    checked
);
