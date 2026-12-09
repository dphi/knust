//! DPT 8.xxx - Signed 16-bit values

use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 8.001 - Value 2 Byte Signed
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value2ByteSigned {
    data: [u8; 2],
}

impl Value2ByteSigned {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i16) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i16 {
        i16::from_be_bytes(self.data)
    }
}

impl From<i16> for Value2ByteSigned {
    fn from(value: i16) -> Self {
        Self::new(value)
    }
}

impl DptValue for Value2ByteSigned {
    const DPT_NUMBER: &'static str = "8.001";
    const BYTE_LENGTH: usize = 2;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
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
        Ok(Self {
            data: [bytes[0], bytes[1]],
        })
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        -32768.0..=32767.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Value2ByteSigned {
    type InnerType = i16;
    fn try_new(value: i16) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> i16 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTValue2Count, 8, 001, Value2ByteSigned, None, None);
dpt_alias!(DPTDeltaTimeMsec, 8, 002, Value2ByteSigned, Some("ms"), None);
dpt_alias!(
    DPTDeltaTime10Msec,
    8,
    003,
    Value2ByteSigned,
    Some("ms"),
    None
);
dpt_alias!(
    DPTDeltaTime100Msec,
    8,
    004,
    Value2ByteSigned,
    Some("ms"),
    None
);
dpt_alias!(DPTDeltaTimeSec, 8, 005, Value2ByteSigned, Some("s"), None);
dpt_alias!(DPTDeltaTimeMin, 8, 006, Value2ByteSigned, Some("min"), None);
dpt_alias!(DPTDeltaTimeHrs, 8, 007, Value2ByteSigned, Some("h"), None);
/// DPT 8.010 - Percent V16 with 0.01% resolution
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTPercentV16 {
    data: [u8; 2],
}

impl DPTPercentV16 {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value` is not finite (NaN or infinite).
    pub fn try_new(value: f64) -> Result<Self> {
        if !value.is_finite() {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: "Value must be finite".to_string(),
            }
            .into());
        }

        let raw = (value / 0.01) as i32;
        if !(i32::from(i16::MIN)..=i32::from(i16::MAX)).contains(&raw) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Percent V16 {value} out of range [-327.68, 327.67]"),
            }
            .into());
        }

        Ok(Self {
            data: (raw as i16).to_be_bytes(),
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> f64 {
        f64::from(i16::from_be_bytes(self.data)) * 0.01
    }
}

impl TryFrom<f64> for DPTPercentV16 {
    type Error = KnxError;

    fn try_from(value: f64) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTPercentV16 {
    const DPT_NUMBER: &'static str = "8.010";
    const UNIT: Option<&'static str> = Some("%");
    const BYTE_LENGTH: usize = 2;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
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
        Ok(Self {
            data: [bytes[0], bytes[1]],
        })
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        -327.68..=327.67
    }
}
dpt_alias!(DPTRotationAngle, 8, 011, Value2ByteSigned, Some("°"), None);
dpt_alias!(DPTLengthM, 8, 012, Value2ByteSigned, Some("m"), None);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let val = i16::from_be_bytes([bytes[0], bytes[1]]);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X},{:02X}]",
        dpt.number_str(),
        val,
        bytes[0],
        bytes[1]
    );
    Ok(DptView::I16(I16View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SignedInt(v) => Ok(i16::try_from(*v)
            .map_err(|_| crate::protocol::dpt::dpt_type::invalid_numeric_value(dpt, *v))?
            .to_be_bytes()
            .to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form; numeric types share one parser.
pub(in crate::protocol::dpt) fn parse(
    dpt: crate::protocol::dpt::DptType,
    s: &str,
) -> crate::error::Result<crate::protocol::dpt::DptPayload> {
    super::parse(dpt, s)
}

/// A borrowed view of a signed, big-endian two-byte value.
#[derive(Debug, Clone, Copy)]
pub struct I16View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> I16View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> i16 {
        i16::from_be_bytes([self.0[0], self.0[1]])
    }
    /// Return the decoded integer as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        f64::from(self.value())
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
