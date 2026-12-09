//! DPT 232.xxx - RGB Color

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 232.600 - RGB Color
///
/// Encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields does not update [`DptValue::as_bytes`]; use
/// [`Self::new`] to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColorRGB {
    /// The red.
    pub red: u8,

    /// The green.
    pub green: u8,

    /// The blue.
    pub blue: u8,
    data: [u8; 3],
}

impl ColorRGB {
    /// Create a color from its red, green, and blue channels.
    #[must_use]
    pub fn new(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            data: [red, green, blue],
        }
    }
}

impl DptValue for ColorRGB {
    const DPT_NUMBER: &'static str = "232.600";
    const BYTE_LENGTH: usize = 3;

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
        Ok(Self::new(bytes[0], bytes[1], bytes[2]))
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
        0.0..=16_777_215.0 // 24-bit RGB
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: r={} g={} b={} raw=[{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[0],
        bytes[1],
        bytes[2]
    );
    Ok(DptView::Rgb(RgbView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ColorRGB { r, g, b } => Ok(vec![*r, *g, *b]),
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
    parse_rgb(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as RGB (try \"RGB(r, g, b)\" or \"#RRGGBB\")"
        ))
    })
}

pub(in crate::protocol::dpt) fn parse_rgb(s: &str) -> Option<DptPayload> {
    let inner = crate::protocol::dpt::parse::strip_wrapper(s, "RGB(");
    if let Some(hex) = inner.strip_prefix('#') {
        let r = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
        let g = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
        let b = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
        return Some(DptPayload::ColorRGB { r, g, b });
    }
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [r, g, b] = parts[..] else { return None };
    Some(DptPayload::ColorRGB {
        r: r.parse().ok()?,
        g: g.parse().ok()?,
        b: b.parse().ok()?,
    })
}

/// A borrowed view of red, green, and blue channel values.
#[derive(Debug, Clone, Copy)]
pub struct RgbView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> RgbView<'payload> {
    /// Return the red channel.
    #[must_use]
    pub fn r(&self) -> u8 {
        self.0[0]
    }
    /// Return the green channel.
    #[must_use]
    pub fn g(&self) -> u8 {
        self.0[1]
    }
    /// Return the blue channel.
    #[must_use]
    pub fn b(&self) -> u8 {
        self.0[2]
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
