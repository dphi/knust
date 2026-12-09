//! DPT 5.xxx - Unsigned 8-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 5.001 scaling stored as a raw byte.
///
/// The wire range `0..=255` maps linearly to `0..=100%`; the constructor and
/// [`Self::value`] use the raw byte, not a percentage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scaling {
    data: [u8; 1],
}

impl Scaling {
    /// Store the raw DPT 5 byte without percentage conversion.
    #[must_use]
    pub fn new(value: u8) -> Self {
        Self { data: [value] }
    }

    /// Return the raw byte in the range `0..=255`.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.data[0]
    }
}

impl From<u8> for Scaling {
    fn from(value: u8) -> Self {
        Self::new(value)
    }
}

impl DptValue for Scaling {
    const DPT_NUMBER: &'static str = "5.001";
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
        0.0..=255.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Scaling {
    type InnerType = u8;
    fn try_new(value: u8) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> u8 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTScaling, 5, 001, Scaling, Some("%"), None);
dpt_alias!(DPTAngle, 5, 003, Scaling, Some("°"), None);
dpt_alias!(DPTPercentU8, 5, 004, Scaling, Some("%"), None);
dpt_alias!(DPTDecimalFactor, 5, 005, Scaling, None, None);
dpt_alias!(DPTTariff, 5, 006, Scaling, None, None);
dpt_alias!(DPTValue1Ucount, 5, 010, Scaling, None, None);
dpt_alias!(DPTFanStage, 5, 100, Scaling, None, None);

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
        bytes[0],
        bytes[0]
    );
    Ok(DptView::U8(U8View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::UnsignedInt(v) => {
            Ok(vec![u8::try_from(*v).map_err(|_| {
                crate::protocol::dpt::dpt_type::invalid_numeric_value(dpt, *v)
            })?])
        }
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

/// A borrowed view of an unsigned one-byte value.
#[derive(Debug, Clone, Copy)]
pub struct U8View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> U8View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.0[0]
    }
    /// Return the decoded integer as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        f64::from(self.0[0])
    }
    /// Maps the raw range `0..=255` linearly to `0.0..=100.0` percent.
    #[must_use]
    pub fn scaled_percent(&self) -> f64 {
        f64::from(self.0[0]) * 100.0 / 255.0
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
