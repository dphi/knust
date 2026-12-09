//! DPT 242.xxx - XYY Color

use super::DptValue;
use crate::error::{ProtocolError, Result};
use std::ops::RangeInclusive;

/// DPT 242.600 - XYY Color
///
/// Encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields does not update [`DptValue::as_bytes`]; construct a
/// new value to encode changed fields.
#[derive(Debug, Clone, PartialEq)]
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
    const VALUE_TYPE: &'static str = "color_xyy";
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
