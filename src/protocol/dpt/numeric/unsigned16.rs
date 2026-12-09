//! DPT 7.xxx - Unsigned 16-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 7.001 - Value 2 Byte Unsigned
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value2ByteUnsigned {
    data: [u8; 2],
}

impl Value2ByteUnsigned {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: u16) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u16 {
        u16::from_be_bytes(self.data)
    }
}

impl From<u16> for Value2ByteUnsigned {
    fn from(value: u16) -> Self {
        Self::new(value)
    }
}

impl DptValue for Value2ByteUnsigned {
    const DPT_NUMBER: &'static str = "7.001";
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
        0.0..=65535.0
    }
}

/// DPT 7.013 - Brightness (lux)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Brightness {
    data: [u8; 2],
}

impl Brightness {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: u16) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u16 {
        u16::from_be_bytes(self.data)
    }
}

impl From<u16> for Brightness {
    fn from(value: u16) -> Self {
        Self::new(value)
    }
}

impl DptValue for Brightness {
    const DPT_NUMBER: &'static str = "7.013";
    const UNIT: Option<&'static str> = Some("lux");
    const HA_DEVICE_CLASS: Option<&'static str> = Some("illuminance");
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
        0.0..=65535.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Value2ByteUnsigned {
    type InnerType = u16;
    fn try_new(value: u16) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> u16 {
        self.value()
    }
}

impl DptInnerType for Brightness {
    type InnerType = u16;
    fn try_new(value: u16) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> u16 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPT2Ucount, 7, 001, Value2ByteUnsigned, None, None);
dpt_alias!(
    DPTTimePeriodMsec,
    7,
    002,
    Value2ByteUnsigned,
    Some("ms"),
    None
);
dpt_alias!(
    DPTTimePeriod10Msec,
    7,
    003,
    Value2ByteUnsigned,
    Some("ms"),
    None
);
dpt_alias!(
    DPTTimePeriod100Msec,
    7,
    004,
    Value2ByteUnsigned,
    Some("ms"),
    None
);
dpt_alias!(
    DPTTimePeriodSec,
    7,
    005,
    Value2ByteUnsigned,
    Some("s"),
    None
);
dpt_alias!(
    DPTTimePeriodMin,
    7,
    006,
    Value2ByteUnsigned,
    Some("min"),
    None
);
dpt_alias!(
    DPTTimePeriodHrs,
    7,
    007,
    Value2ByteUnsigned,
    Some("h"),
    None
);
dpt_alias!(DPTPropDataType, 7, 010, Value2ByteUnsigned, None, None);
dpt_alias!(DPTLengthMm, 7, 011, Value2ByteUnsigned, Some("mm"), None);
dpt_alias!(
    DPTUElCurrentmA,
    7,
    012,
    Value2ByteUnsigned,
    Some("mA"),
    None
);
dpt_alias!(
    DPTBrightness,
    7,
    013,
    Brightness,
    Some("lux"),
    Some("illuminance")
);
dpt_alias!(
    DPTColorTemperature,
    7,
    600,
    Value2ByteUnsigned,
    Some("K"),
    None
);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let val = u16::from_be_bytes([bytes[0], bytes[1]]);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X},{:02X}]",
        dpt.number_str(),
        val,
        bytes[0],
        bytes[1]
    );
    Ok(DptView::U16(U16View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::UnsignedInt(v) => Ok(u16::try_from(*v)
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

/// A borrowed view of an unsigned, big-endian two-byte value.
#[derive(Debug, Clone, Copy)]
pub struct U16View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> U16View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> u16 {
        u16::from_be_bytes([self.0[0], self.0[1]])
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
