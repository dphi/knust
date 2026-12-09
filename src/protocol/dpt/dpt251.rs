//! DPT 251.xxx - RGBW Color

use super::DptValue;
use crate::error::{ProtocolError, Result};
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
    const VALUE_TYPE: &'static str = "color_rgbw";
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
