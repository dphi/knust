//! DPT 272.600 DALI emergency converter information.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Operating information for a DALI emergency converter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConverterInfo {
    /// Information validity code, in the range 0 through 2.
    pub info_valid: u8,

    /// The lamp emergency time.
    pub lamp_emergency_time: u16,

    /// The lamp total operation time.
    pub lamp_total_operation_time: u16,
    /// Emergency level; `None` represents the wire value 255.
    pub emergency_level: Option<u8>,
    /// DALI short address, in the range 0 through 63.
    pub short_address: u8,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "272.600".into(),
        details: "Invalid converter information".into(),
    }
    .into()
}
impl ConverterInfo {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 7]> {
        if self.info_valid > 2 || self.short_address > 63 || self.emergency_level == Some(255) {
            return Err(bad());
        }
        let emergency = self.lamp_emergency_time.to_be_bytes();
        let total = self.lamp_total_operation_time.to_be_bytes();
        Ok([
            self.info_valid,
            emergency[0],
            emergency[1],
            total[0],
            total[1],
            self.emergency_level.unwrap_or(255),
            self.short_address,
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 7]) -> Result<Self> {
        let value = Self {
            info_valid: raw[0],
            lamp_emergency_time: u16::from_be_bytes([raw[1], raw[2]]),
            lamp_total_operation_time: u16::from_be_bytes([raw[3], raw[4]]),
            emergency_level: (raw[5] != 255).then_some(raw[5]),
            short_address: raw[6],
        };
        value.encode()?;
        Ok(value)
    }
}
impl Display for ConverterInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let level = self
            .emergency_level
            .map_or_else(|| "none".into(), |v| v.to_string());
        write!(
            f,
            "{},{},{},{},{}",
            self.info_valid,
            self.lamp_emergency_time,
            self.lamp_total_operation_time,
            level,
            self.short_address
        )
    }
}
impl std::str::FromStr for ConverterInfo {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let info_valid: u8 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let lamp_emergency_time: u16 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let lamp_total_operation_time: u16 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let level = p.next().ok_or_else(bad)?;
        let emergency_level: Option<u8> = if level == "none" {
            None
        } else {
            Some(level.parse().map_err(|_| bad())?)
        };
        let short_address: u8 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        if p.next().is_some() {
            return Err(bad());
        }
        let value = Self {
            info_valid,
            lamp_emergency_time,
            lamp_total_operation_time,
            emergency_level,
            short_address,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 272.600 converter information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTConverterInfo([u8; 7]);
impl DPTConverterInfo {
    ///
    /// # Errors
    ///
    /// Returns an error if the information-validity code exceeds 2, the short address exceeds 63,
    /// or the emergency level is the reserved value 255.
    pub fn try_new(value: ConverterInfo) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterInfo {
        ConverterInfo::decode(self.0).expect("validated information")
    }
}
impl TryFrom<ConverterInfo> for DPTConverterInfo {
    type Error = KnxError;

    fn try_from(value: ConverterInfo) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTConverterInfo {
    const DPT_NUMBER: &'static str = "272.600";
    const BYTE_LENGTH: usize = 7;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad())?;
        ConverterInfo::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        ConverterInfo::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTConverterInfo> for ConverterInfo {
    fn resolve(self, _: DptType) -> Result<DPTConverterInfo> {
        DPTConverterInfo::try_new(self)
    }
}

/// Borrowed view of an encoded DPT 272.600 payload.
#[derive(Debug, Clone, Copy)]
pub struct ConverterInfoView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> ConverterInfoView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterInfo {
        ConverterInfo::decode(self.0.try_into().expect("validated length"))
            .expect("validated information")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::dali::converter_info::ConverterInfo::decode(
        bytes.try_into().expect("validated length"),
    )?;
    Ok(DptView::ConverterInfo(ConverterInfoView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ConverterInfo(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ConverterInfo)
}
