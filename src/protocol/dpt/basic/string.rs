//! DPT 16.xxx - String values

use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

fn validate_string_length(value: &str, dpt_type: &'static str) -> Result<()> {
    if value.chars().count() > 14 {
        return Err(ProtocolError::DptError {
            dpt_type: dpt_type.to_string(),
            details: format!("String too long: {} > {}", value.chars().count(), 14),
        }
        .into());
    }

    Ok(())
}

pub(in crate::protocol::dpt) fn encode_ascii_payload(value: &str) -> Result<[u8; 14]> {
    validate_string_length(value, "16.000")?;

    let mut payload = [0u8; 14];
    for (index, character) in value.chars().enumerate() {
        payload[index] = if character.is_ascii() {
            character as u8
        } else {
            b'?'
        };
    }

    Ok(payload)
}

pub(in crate::protocol::dpt) fn encode_latin1_payload(value: &str) -> Result<[u8; 14]> {
    validate_string_length(value, "16.001")?;

    let mut payload = [0u8; 14];
    for (index, character) in value.chars().enumerate() {
        payload[index] = if (character as u32) <= 0xFF {
            character as u8
        } else {
            b'?'
        };
    }

    Ok(payload)
}

pub(in crate::protocol::dpt) fn decode_ascii_value(bytes: &[u8]) -> String {
    bytes
        .iter()
        .copied()
        .filter(|byte| *byte != 0)
        .map(|byte| if byte.is_ascii() { byte as char } else { '�' })
        .collect()
}

pub(in crate::protocol::dpt) fn decode_latin1_value(bytes: &[u8]) -> String {
    bytes
        .iter()
        .copied()
        .filter(|byte| *byte != 0)
        .map(char::from)
        .collect()
}

/// DPT 16.000 - String (ASCII)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StringAscii {
    value: String,
    payload: [u8; 14],
}

impl StringAscii {
    /// Create an ASCII payload, replacing non-ASCII characters with `?` on the wire.
    ///
    /// [`Self::value`] retains the original input. Decoding the payload reflects
    /// the substitution and removes NUL bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value` is longer than 14 characters.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self> {
        let value = value.as_ref();
        let payload = encode_ascii_payload(value)?;
        Ok(Self {
            value: value.to_string(),
            payload,
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl std::str::FromStr for StringAscii {
    type Err = KnxError;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for StringAscii {
    const DPT_NUMBER: &'static str = "16.000";
    const BYTE_LENGTH: usize = 14;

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

        Ok(Self {
            value: decode_ascii_value(bytes),
            payload: bytes.try_into().expect("validated 14-byte DPT16 payload"),
        })
    }

    fn validate(&self) -> Result<()> {
        validate_string_length(&self.value, Self::DPT_NUMBER)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.payload
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}

/// DPT 16.001 - String (Latin-1)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StringLatin1 {
    value: String,
    payload: [u8; 14],
}

impl StringLatin1 {
    /// Create a Latin-1 payload, replacing characters outside Latin-1 with `?` on the wire.
    ///
    /// [`Self::value`] retains the original input. Decoding the payload reflects
    /// the substitution and removes NUL bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value` is longer than 14 characters.
    pub fn try_new(value: impl AsRef<str>) -> Result<Self> {
        let value = value.as_ref();
        let payload = encode_latin1_payload(value)?;
        Ok(Self {
            value: value.to_string(),
            payload,
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl std::str::FromStr for StringLatin1 {
    type Err = KnxError;

    fn from_str(value: &str) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for StringLatin1 {
    const DPT_NUMBER: &'static str = "16.001";
    const BYTE_LENGTH: usize = 14;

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

        Ok(Self {
            value: decode_latin1_value(bytes),
            payload: bytes.try_into().expect("validated 14-byte DPT16 payload"),
        })
    }

    fn validate(&self) -> Result<()> {
        validate_string_length(&self.value, Self::DPT_NUMBER)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.payload
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}

/// Borrowed view of a DPT 16 ASCII or Latin-1 string payload.
#[derive(Debug, Clone, Copy)]
pub struct StrView<'payload> {
    pub(in crate::protocol::dpt) data: &'payload [u8],
    pub(in crate::protocol::dpt) latin1: bool,
}
impl<'payload> StrView<'payload> {
    /// Decode the stored ASCII or Latin-1 bytes into an owned string.
    #[must_use]
    pub fn to_text(&self) -> String {
        if self.latin1 {
            decode_latin1_value(self.data)
        } else {
            decode_ascii_value(self.data)
        }
    }

    /// View the bytes as UTF-8 up to the first NUL.
    ///
    /// Returns an empty string if those bytes are not valid UTF-8; use
    /// [`Self::to_text`] to decode Latin-1 text.
    #[must_use]
    pub fn as_str(&self) -> &'payload str {
        let end = self
            .data
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.data.len());
        std::str::from_utf8(&self.data[..end]).unwrap_or("")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.data
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let view = StrView {
        data: bytes,
        latin1: dpt.sub_or_zero() == 1,
    };
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: str={:?} len={}",
        dpt.number_str(),
        view.as_str(),
        bytes.len()
    );
    Ok(DptView::Str(view))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::String(s) => {
            let bytes = if dpt.sub_or_zero() == 1 {
                crate::protocol::dpt::basic::string::encode_latin1_payload(s)?
            } else {
                crate::protocol::dpt::basic::string::encode_ascii_payload(s)?
            };
            Ok(bytes.to_vec())
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    match dpt.main() {
        4 | 16 | 234 => Ok(DptPayload::String(s.to_string())),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}
