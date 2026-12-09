//! DPT 6.xxx - Signed 8-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 6.001 - Percent V8 (-128% to 127%)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PercentV8 {
    data: [u8; 1],
}

impl PercentV8 {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i8) -> Self {
        Self {
            data: [value as u8],
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i8 {
        self.data[0] as i8
    }
}

impl From<i8> for PercentV8 {
    fn from(value: i8) -> Self {
        Self::new(value)
    }
}

impl DptValue for PercentV8 {
    const DPT_NUMBER: &'static str = "6.001";
    const UNIT: Option<&'static str> = Some("%");
    const BYTE_LENGTH: usize = 1;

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
        Ok(Self { data: [bytes[0]] })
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
        -128.0..=127.0
    }
}

/// DPT 6.010 - Value 1 Count
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value1Count {
    data: [u8; 1],
}

impl Value1Count {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i8) -> Self {
        Self {
            data: [value as u8],
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i8 {
        self.data[0] as i8
    }
}

impl From<i8> for Value1Count {
    fn from(value: i8) -> Self {
        Self::new(value)
    }
}

impl DptValue for Value1Count {
    const DPT_NUMBER: &'static str = "6.010";
    const BYTE_LENGTH: usize = 1;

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
        Ok(Self { data: [bytes[0]] })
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
        -128.0..=127.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for PercentV8 {
    type InnerType = i8;
    fn try_new(value: i8) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> i8 {
        self.value()
    }
}

impl DptInnerType for Value1Count {
    type InnerType = i8;
    fn try_new(value: i8) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> i8 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTPercentV8, 6, 001, PercentV8, Some("%"), None);
dpt_alias!(
    DPTValue1Count,
    6,
    010,
    Value1Count,
    Some("counter pulses"),
    None
);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X}]",
        dpt.number_str(),
        bytes[0] as i8,
        bytes[0]
    );
    Ok(DptView::I8(I8View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SignedInt(v) => Ok(i8::try_from(*v)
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

/// A borrowed view of a signed one-byte value.
#[derive(Debug, Clone, Copy)]
pub struct I8View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> I8View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> i8 {
        self.0[0] as i8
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
