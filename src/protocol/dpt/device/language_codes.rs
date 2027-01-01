//! DPT 234 two-letter language and region codes.
use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

pub(in crate::protocol::dpt) fn encode_code(value: &str, uppercase: bool) -> Result<[u8; 2]> {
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
pub(in crate::protocol::dpt) fn decode_code(bytes: &[u8], uppercase: bool) -> Result<String> {
    let text = std::str::from_utf8(bytes).map_err(|_| ProtocolError::DptError {
        dpt_type: "234".into(),
        details: "Expected ASCII letters".into(),
    })?;
    Ok(String::from_utf8(encode_code(text, uppercase)?.to_vec()).expect("ASCII code"))
}
macro_rules! code {
    ($name:ident, $number:literal, $upper:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, ".")]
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
code!(DPTLanguageCodeAlpha2ASCII, "234.001", false);
code!(DPTRegionCodeAlpha2ASCII, "234.002", true);

/// Borrowed view of a two-letter DPT 234 language or region code.
#[derive(Debug, Clone, Copy)]
pub struct CodeView<'payload> {
    pub(in crate::protocol::dpt) data: &'payload [u8],
    pub(in crate::protocol::dpt) uppercase: bool,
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

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::device::language_codes::decode_code(
        bytes,
        /* uppercase */ dpt.sub_or_zero() == 2,
    )?;
    Ok(DptView::Code(CodeView {
        data: bytes,
        uppercase: dpt.sub_or_zero() == 2,
    }))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::String(value) => {
            Ok(crate::protocol::dpt::device::language_codes::encode_code(
                value,
                /* uppercase */ dpt.sub_or_zero() == 2,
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
