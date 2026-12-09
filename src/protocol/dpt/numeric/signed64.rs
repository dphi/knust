//! DPT 29.xxx - Signed 64-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 29.010 - Active Energy (8-byte signed)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActiveEnergy8Byte {
    value: i64,
    data: [u8; 8],
}

impl ActiveEnergy8Byte {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i64) -> Self {
        Self {
            value,
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i64 {
        self.value
    }
}

impl From<i64> for ActiveEnergy8Byte {
    fn from(value: i64) -> Self {
        Self::new(value)
    }
}

impl DptValue for ActiveEnergy8Byte {
    const DPT_NUMBER: &'static str = "29.010";
    const UNIT: Option<&'static str> = Some("Wh");
    const HA_DEVICE_CLASS: Option<&'static str> = Some("energy");
    const BYTE_LENGTH: usize = 8;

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
        let value = i64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]);
        Ok(Self::new(value))
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn value_range() -> RangeInclusive<f64> {
        i64::MIN as f64..=i64::MAX as f64
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for ActiveEnergy8Byte {
    type InnerType = i64;
    fn try_new(value: i64) -> Result<Self> {
        Ok(ActiveEnergy8Byte::new(value))
    }
    fn into_inner(self) -> i64 {
        self.value
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::error::KnxError;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(
    DPTActiveEnergy8Byte,
    29,
    010,
    ActiveEnergy8Byte,
    Some("Wh"),
    Some("energy")
);
dpt_alias!(
    DPTApparantEnergy8Byte,
    29,
    011,
    ActiveEnergy8Byte,
    Some("VAh"),
    None
);
dpt_alias!(
    DPTReactiveEnergy8Byte,
    29,
    012,
    ActiveEnergy8Byte,
    Some("VARh"),
    None
);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let val = i64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        val,
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7]
    );
    Ok(DptView::I64(I64View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SignedInt(v) => Ok(v.to_be_bytes().to_vec()),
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
    s.parse::<i64>()
        .map(DptPayload::SignedInt)
        .map_err(|_| bad(format!("cannot parse {s:?} as an integer")))
}

/// A borrowed view of a signed, big-endian eight-byte value.
#[derive(Debug, Clone, Copy)]
pub struct I64View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> I64View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> i64 {
        i64::from_be_bytes([
            self.0[0], self.0[1], self.0[2], self.0[3], self.0[4], self.0[5], self.0[6], self.0[7],
        ])
    }
    /// Converts the value to `f64`, which can lose precision for large integers.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        self.value() as f64
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
