//! DPT 251.xxx - RGBW Color

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 251.600 - RGBW Color
///
/// Encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields does not update [`DptValue::as_bytes`]; construct a
/// new value to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColorRGBW {
    /// Red channel value.
    pub red: u8,
    /// Green channel value.
    pub green: u8,
    /// Blue channel value.
    pub blue: u8,
    /// White channel value.
    pub white: u8,
    /// Whether the red channel is valid.
    pub red_valid: bool,
    /// Whether the green channel is valid.
    pub green_valid: bool,
    /// Whether the blue channel is valid.
    pub blue_valid: bool,
    /// Whether the white channel is valid.
    pub white_valid: bool,
    data: [u8; 6],
}

/// Validity flags for the channels of a DPT 251.600 RGBW value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ColorRGBWValidity {
    /// Whether the red channel is valid.
    pub red: bool,
    /// Whether the green channel is valid.
    pub green: bool,
    /// Whether the blue channel is valid.
    pub blue: bool,
    /// Whether the white channel is valid.
    pub white: bool,
}

impl ColorRGBW {
    /// Create a value with all four channels marked valid.
    #[must_use]
    pub fn new(red: u8, green: u8, blue: u8, white: u8) -> Self {
        Self::new_with_validity(
            red,
            green,
            blue,
            white,
            ColorRGBWValidity {
                red: true,
                green: true,
                blue: true,
                white: true,
            },
        )
    }

    /// Encodes invalid channels as zero while retaining the supplied channel values.
    #[must_use]
    pub fn new_with_validity(
        red: u8,
        green: u8,
        blue: u8,
        white: u8,
        validity: ColorRGBWValidity,
    ) -> Self {
        let data = [
            if validity.red { red } else { 0 },
            if validity.green { green } else { 0 },
            if validity.blue { blue } else { 0 },
            if validity.white { white } else { 0 },
            0,
            (u8::from(validity.red) << 3)
                | (u8::from(validity.green) << 2)
                | (u8::from(validity.blue) << 1)
                | u8::from(validity.white),
        ];

        Self {
            red,
            green,
            blue,
            white,
            red_valid: validity.red,
            green_valid: validity.green,
            blue_valid: validity.blue,
            white_valid: validity.white,
            data,
        }
    }
}

impl DptValue for ColorRGBW {
    const DPT_NUMBER: &'static str = "251.600";
    const BYTE_LENGTH: usize = 6;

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
        Ok(Self::new_with_validity(
            bytes[0],
            bytes[1],
            bytes[2],
            bytes[3],
            ColorRGBWValidity {
                red: ((bytes[5] >> 3) & 0x01) != 0,
                green: ((bytes[5] >> 2) & 0x01) != 0,
                blue: ((bytes[5] >> 1) & 0x01) != 0,
                white: (bytes[5] & 0x01) != 0,
            },
        ))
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
        0.0..=4_294_967_295.0 // 32-bit RGBW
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
        "DPT {} decode: rgbw raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5]
    );
    Ok(DptView::Rgbw(RgbwView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ColorRGBW { r, g, b, w } => Ok(vec![*r, *g, *b, *w, 0x00, 0x0F]),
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
    parse_rgbw(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as RGBW (try \"RGBW(r, g, b, w)\" or \"#RRGGBBWW\")"
        ))
    })
}

pub(in crate::protocol::dpt) fn parse_rgbw(input: &str) -> Option<DptPayload> {
    let inner = crate::protocol::dpt::parse::strip_wrapper(input, "RGBW(");
    if let Some(hex) = inner.strip_prefix('#') {
        let red = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
        let green = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
        let blue = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
        let white = u8::from_str_radix(hex.get(6..8)?, 16).ok()?;
        return Some(DptPayload::ColorRGBW {
            r: red,
            g: green,
            b: blue,
            w: white,
        });
    }
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [red, green, blue, white] = parts[..] else {
        return None;
    };
    Some(DptPayload::ColorRGBW {
        r: red.parse().ok()?,
        g: green.parse().ok()?,
        b: blue.parse().ok()?,
        w: white.parse().ok()?,
    })
}

/// A borrowed view of red, green, blue, and white channel values.
///
/// Accessors return the encoded channels without checking the DPT 251
/// validity flags. Inspect [`Self::raw`] when channel validity matters.
#[derive(Debug, Clone, Copy)]
pub struct RgbwView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> RgbwView<'payload> {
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
    /// Return the white channel.
    #[must_use]
    pub fn w(&self) -> u8 {
        self.0[3]
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
