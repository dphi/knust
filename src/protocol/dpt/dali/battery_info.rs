//! DPT 246.600 DALI emergency battery information.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Decoded DPT 246.600 DALI emergency battery status and charge level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BatteryInfo {
    /// Whether battery failure.
    pub battery_failure: bool,

    /// Whether battery duration failure.
    pub battery_duration_failure: bool,

    /// Whether battery fully charged.
    pub battery_fully_charged: bool,
    /// Optional charge-level byte; wire value 255 represents `None`.
    pub charge_level: Option<u8>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "246.600".into(),
        details: "Invalid battery information".into(),
    }
    .into()
}
impl BatteryInfo {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 2]> {
        if self.charge_level == Some(255) {
            return Err(bad());
        }
        Ok([
            u8::from(self.battery_failure)
                | u8::from(self.battery_duration_failure) << 1
                | u8::from(self.battery_fully_charged) << 2,
            self.charge_level.unwrap_or(255),
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 2]) -> Self {
        Self {
            battery_failure: raw[0] & 1 != 0,
            battery_duration_failure: raw[0] & 2 != 0,
            battery_fully_charged: raw[0] & 4 != 0,
            charge_level: (raw[1] != 255).then_some(raw[1]),
        }
    }
}
impl Display for BatteryInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let level = self
            .charge_level
            .map_or_else(|| "none".into(), |v| v.to_string());
        write!(
            f,
            "{},{},{},{}",
            self.battery_failure, self.battery_duration_failure, self.battery_fully_charged, level
        )
    }
}
impl std::str::FromStr for BatteryInfo {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let battery_failure: bool = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let battery_duration_failure: bool =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let battery_fully_charged: bool = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let level = p.next().ok_or_else(bad)?;
        let charge_level: Option<u8> = if level == "none" {
            None
        } else {
            Some(level.parse().map_err(|_| bad())?)
        };
        if p.next().is_some() {
            return Err(bad());
        }
        let value = Self {
            battery_failure,
            battery_duration_failure,
            battery_fully_charged,
            charge_level,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 246.600 DALI emergency battery information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTBatteryInfo([u8; 2]);
impl DPTBatteryInfo {
    ///
    /// # Errors
    ///
    /// Returns an error if the charge level is the reserved value 255.
    pub fn try_new(value: BatteryInfo) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> BatteryInfo {
        BatteryInfo::decode(self.0)
    }
}
impl TryFrom<BatteryInfo> for DPTBatteryInfo {
    type Error = KnxError;

    fn try_from(value: BatteryInfo) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTBatteryInfo {
    const DPT_NUMBER: &'static str = "246.600";
    const BYTE_LENGTH: usize = 2;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| bad())?))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        Ok(())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTBatteryInfo> for BatteryInfo {
    fn resolve(self, _: DptType) -> Result<DPTBatteryInfo> {
        DPTBatteryInfo::try_new(self)
    }
}

/// Borrowed DPT 246.600 battery information.
#[derive(Debug, Clone, Copy)]
pub struct BatteryInfoView<'payload>(&'payload [u8; 2]);

impl<'payload> BatteryInfoView<'payload> {
    pub(in crate::protocol::dpt) fn from_bytes(bytes: &'payload [u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| bad())?))
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> BatteryInfo {
        BatteryInfo::decode(*self.0)
    }

    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    BatteryInfoView::from_bytes(bytes).map(DptView::BatteryInfo)
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::BatteryInfo(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::BatteryInfo)
}
