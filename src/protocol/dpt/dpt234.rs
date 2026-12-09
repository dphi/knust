//! DPT 234 two-letter language and region codes.
use super::DptValue;
use crate::error::{ProtocolError, Result};
use std::ops::RangeInclusive;

pub(super) fn encode_code(value: &str, uppercase: bool) -> Result<[u8; 2]> {
    let bytes = value.as_bytes();
    if bytes.len() != 2 || !bytes.iter().all(u8::is_ascii_alphabetic) {
        return Err(ProtocolError::DptError {
            dpt_type: if uppercase { "234.002" } else { "234.001" }.into(),
            details: "Expected two ASCII letters".into(),
        }
        .into());
    }
    let convert = |b: u8| {
        if uppercase {
            b.to_ascii_uppercase()
        } else {
            b.to_ascii_lowercase()
        }
    };
    Ok([convert(bytes[0]), convert(bytes[1])])
}
pub(super) fn decode_code(bytes: &[u8], uppercase: bool) -> Result<String> {
    let text = std::str::from_utf8(bytes).map_err(|_| ProtocolError::DptError {
        dpt_type: "234".into(),
        details: "Expected ASCII letters".into(),
    })?;
    Ok(String::from_utf8(encode_code(text, uppercase)?.to_vec()).expect("ASCII code"))
}
macro_rules! code {
    ($name:ident, $number:literal, $kind:literal, $upper:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, " (", $kind, ").")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 2]);
        impl $name {
            /// Encode two ASCII letters, normalizing their case for this subtype.
            ///
            /// # Errors
            ///
            /// Returns an error if the input is not exactly two ASCII letters.
            pub fn try_new(value: &str) -> Result<Self> {
                Ok(Self(encode_code(value, $upper)?))
            }
            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> String {
                decode_code(&self.0, $upper).expect("validated code")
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
            const VALUE_TYPE: &'static str = $kind;
            const BYTE_LENGTH: usize = 2;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                decode_code(bytes, $upper)?;
                Ok(Self([bytes[0], bytes[1]]))
            }
            fn as_bytes(&self) -> &[u8] {
                &self.0
            }
            fn validate(&self) -> Result<()> {
                decode_code(&self.0, $upper).map(|_| ())
            }
            fn value_range() -> RangeInclusive<f64> {
                0.0..=0.0
            }
        }
    };
}
code!(
    DPTLanguageCodeAlpha2ASCII,
    "234.001",
    "language_code_alpha2",
    false
);
code!(
    DPTRegionCodeAlpha2ASCII,
    "234.002",
    "region_code_alpha2",
    true
);

/// Borrowed view of a two-letter DPT 234 language or region code.
#[derive(Debug, Clone, Copy)]
pub struct CodeView<'payload> {
    pub(super) data: &'payload [u8],
    pub(super) uppercase: bool,
}
impl<'payload> CodeView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> String {
        decode_code(self.data, self.uppercase).expect("validated code")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.data
    }
}
