//! DPT 242.xxx - XYY Color

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 242.600 - XYY Color
///
/// Encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields does not update [`DptValue::as_bytes`]; construct a
/// new value to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorXYY {
    /// Raw x chromaticity coordinate, normalized by dividing by 65535.
    pub x: u16,
    /// Raw y chromaticity coordinate, normalized by dividing by 65535.
    pub y: u16,
    /// Raw brightness byte.
    pub brightness: u8,
    /// Whether the x and y coordinates are valid.
    pub color_valid: bool,
    /// Whether the brightness component is valid.
    pub brightness_valid: bool,
    data: [u8; 6],
}

/// Validity of the color coordinates and brightness components.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ColorXYYValidity {
    /// Whether the x and y coordinates are valid.
    pub color: bool,
    /// Whether the brightness component is valid.
    pub brightness: bool,
}

impl ColorXYY {
    /// Create a value with color and brightness marked valid.
    #[must_use]
    pub fn new(x: u16, y: u16, brightness: u8) -> Self {
        Self::new_with_validity(
            x,
            y,
            brightness,
            ColorXYYValidity {
                color: true,
                brightness: true,
            },
        )
    }

    /// Encodes invalid fields as zero while retaining the supplied field values.
    #[must_use]
    pub fn new_with_validity(x: u16, y: u16, brightness: u8, validity: ColorXYYValidity) -> Self {
        let color_valid = validity.color;
        let brightness_valid = validity.brightness;
        let x_bytes = if color_valid { x.to_be_bytes() } else { [0, 0] };
        let y_bytes = if color_valid { y.to_be_bytes() } else { [0, 0] };
        let encoded_brightness = if brightness_valid { brightness } else { 0 };
        let data = [
            x_bytes[0],
            x_bytes[1],
            y_bytes[0],
            y_bytes[1],
            encoded_brightness,
            (u8::from(color_valid) << 1) | u8::from(brightness_valid),
        ];

        Self {
            x,
            y,
            brightness,
            color_valid,
            brightness_valid,
            data,
        }
    }
}

impl DptValue for ColorXYY {
    const DPT_NUMBER: &'static str = "242.600";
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
        let x = u16::from_be_bytes([bytes[0], bytes[1]]);
        let y = u16::from_be_bytes([bytes[2], bytes[3]]);
        let brightness = bytes[4];
        Ok(Self::new_with_validity(
            x,
            y,
            brightness,
            ColorXYYValidity {
                color: ((bytes[5] >> 1) & 0x01) != 0,
                brightness: (bytes[5] & 0x01) != 0,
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
        0.0..=16_777_215.0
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
        "DPT {} decode: xyy raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5]
    );
    Ok(DptView::Xyy(XyyView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ColorXYY { x, y, brightness } => {
            if !(0.0..=1.0).contains(x) || !(0.0..=1.0).contains(y) {
                return Err(ProtocolError::DptError {
                    dpt_type: dpt.number_str(),
                    details: format!("Color coordinates must be finite and in 0..=1: x={x}, y={y}"),
                }
                .into());
            }
            let xr = (*x * 65535.0) as u16;
            let yr = (*y * 65535.0) as u16;
            let mut bytes = Vec::with_capacity(6);
            bytes.extend_from_slice(&xr.to_be_bytes());
            bytes.extend_from_slice(&yr.to_be_bytes());
            bytes.push(*brightness);
            bytes.push(0x03); // validity flags
            Ok(bytes)
        }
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
    parse_xyy(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as XYY (try \"XYY(x, y, brightness)\")"
        ))
    })
}

pub(in crate::protocol::dpt) fn parse_xyy(s: &str) -> Option<DptPayload> {
    let inner = crate::protocol::dpt::parse::strip_wrapper(s, "XYY(");
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [x, y, brightness] = parts[..] else {
        return None;
    };
    Some(DptPayload::ColorXYY {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
        brightness: brightness.parse().ok()?,
    })
}

/// A borrowed view of xy chromaticity coordinates and brightness.
///
/// Coordinates are normalized to `0.0..=1.0`; brightness is the raw byte.
/// Accessors return the encoded fields without checking the DPT 242 validity
/// flags. Inspect [`Self::raw`] when field validity matters.
#[derive(Debug, Clone, Copy)]
pub struct XyyView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> XyyView<'payload> {
    /// Return the normalized x chromaticity coordinate.
    #[must_use]
    pub fn x(&self) -> f32 {
        f32::from(u16::from_be_bytes([self.0[0], self.0[1]])) / 65535.0
    }
    /// Return the normalized y chromaticity coordinate.
    #[must_use]
    pub fn y(&self) -> f32 {
        f32::from(u16::from_be_bytes([self.0[2], self.0[3]])) / 65535.0
    }
    /// Return the encoded brightness byte.
    #[must_use]
    pub fn brightness(&self) -> u8 {
        self.0[4]
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
