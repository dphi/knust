//! DPT 12.xxx - Unsigned 32-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 12.001 - Value 4 Byte Unsigned
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value4ByteUnsigned {
    data: [u8; 4],
}

impl Value4ByteUnsigned {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: u32) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u32 {
        u32::from_be_bytes(self.data)
    }
}

impl From<u32> for Value4ByteUnsigned {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

impl DptValue for Value4ByteUnsigned {
    const DPT_NUMBER: &'static str = "12.001";
    const BYTE_LENGTH: usize = 4;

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
            data: [bytes[0], bytes[1], bytes[2], bytes[3]],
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
        0.0..=4_294_967_295.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Value4ByteUnsigned {
    type InnerType = u32;
    fn try_new(value: u32) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> u32 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(
    DPTValue4Ucount,
    12,
    001,
    Value4ByteUnsigned,
    Some("counter pulses"),
    None
);
dpt_alias!(
    DPTLongTimePeriodSec,
    12,
    100,
    Value4ByteUnsigned,
    Some("s"),
    None
);
dpt_alias!(
    DPTLongTimePeriodMin,
    12,
    101,
    Value4ByteUnsigned,
    Some("min"),
    None
);
dpt_alias!(
    DPTLongTimePeriodHrs,
    12,
    102,
    Value4ByteUnsigned,
    Some("h"),
    None
);
dpt_alias!(
    DPTVolumeLiquidLitre,
    12,
    1200,
    Value4ByteUnsigned,
    Some("L"),
    None
);
dpt_alias!(DPTVolumeM3, 12, 1201, Value4ByteUnsigned, Some("m³"), None);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let val = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        val,
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3]
    );
    Ok(DptView::U32(U32View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::UnsignedInt(v) => Ok(u32::try_from(*v)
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

/// A borrowed view of an unsigned, big-endian four-byte value.
#[derive(Debug, Clone, Copy)]
pub struct U32View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> U32View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> u32 {
        u32::from_be_bytes([self.0[0], self.0[1], self.0[2], self.0[3]])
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
