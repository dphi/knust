//! DPT 4.xxx - single ASCII or Latin-1 characters.

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

pub(in crate::protocol::dpt) fn encode_character(value: &str, latin1: bool) -> Result<[u8; 1]> {
    let mut characters = value.chars();
    let character = characters.next().unwrap_or('\0');
    if characters.next().is_some() {
        return Err(ProtocolError::DptError {
            dpt_type: if latin1 { "4.002" } else { "4.001" }.to_string(),
            details: "Character value must contain at most one character".to_string(),
        }
        .into());
    }
    Ok([if character as u32 <= if latin1 { 0xff } else { 0x7f } {
        character as u8
    } else {
        b'?'
    }])
}

macro_rules! character_dpt {
    ($name:ident, $number:literal, $latin1:literal) => {
        #[doc = concat!("DPT ", $number, " - a single character, stored as one wire octet.")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 1]);

        impl $name {
            /// Empty input encodes as NUL; unrepresentable characters become `?`.
            ///
            /// # Errors
            ///
            /// Returns an error if `value` contains more than one character.
            pub fn try_new(value: impl AsRef<str>) -> Result<Self> {
                Ok(Self(encode_character(value.as_ref(), $latin1)?))
            }

            /// Decode the character, omitting NUL and replacing invalid ASCII.
            #[must_use]
            pub fn value(&self) -> String {
                CharacterView {
                    data: &self.0,
                    latin1: $latin1,
                }
                .to_text()
            }
        }

        impl std::str::FromStr for $name {
            type Err = crate::error::KnxError;

            fn from_str(value: &str) -> Result<Self> {
                Self::try_new(value)
            }
        }

        impl DptValue for $name {
            const DPT_NUMBER: &'static str = $number;
            const BYTE_LENGTH: usize = 1;

            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let payload = bytes.try_into().map_err(|_| ProtocolError::DptError {
                    dpt_type: Self::DPT_NUMBER.to_string(),
                    details: format!("Invalid length: expected 1, got {}", bytes.len()),
                })?;
                Ok(Self(payload))
            }

            fn as_bytes(&self) -> &[u8] {
                &self.0
            }

            fn validate(&self) -> Result<()> {
                Ok(())
            }

            fn value_range() -> RangeInclusive<f64> {
                0.0..=0.0
            }
        }
    };
}

character_dpt!(CharacterAscii, "4.001", false);
character_dpt!(CharacterLatin1, "4.002", true);

/// XKNX-compatible name for DPT 4.001.
pub type DPTCharacter = CharacterAscii;
/// XKNX-compatible name for DPT 4.002.
pub type DPTCharacterLatin1 = CharacterLatin1;

/// Zero-copy view of a DPT 4 ASCII or Latin-1 character.
#[derive(Debug, Clone, Copy)]
pub struct CharacterView<'payload> {
    pub(in crate::protocol::dpt) data: &'payload [u8],
    pub(in crate::protocol::dpt) latin1: bool,
}

impl<'payload> CharacterView<'payload> {
    /// Decode the character into an owned string; NUL yields an empty string.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self.data[0] {
            0 => String::new(),
            byte if self.latin1 || byte.is_ascii() => char::from(byte).to_string(),
            _ => "�".to_string(),
        }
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
    Ok(DptView::Character(CharacterView {
        data: bytes,
        latin1: dpt.sub_or_zero() == 2,
    }))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::String(value) => {
            Ok(crate::protocol::dpt::basic::character::encode_character(
                value,
                /* latin1 */ dpt.sub_or_zero() == 2,
            )?
            .to_vec())
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form; text types share one parser.
pub(in crate::protocol::dpt) fn parse(
    dpt: crate::protocol::dpt::DptType,
    s: &str,
) -> crate::error::Result<crate::protocol::dpt::DptPayload> {
    crate::protocol::dpt::basic::string::parse(dpt, s)
}
