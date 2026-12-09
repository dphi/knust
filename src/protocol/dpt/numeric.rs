//! Numeric datapoint types.
use crate::error::KnxError;
use crate::error::ProtocolError;
use crate::error::Result;
use crate::protocol::dpt::{DptPayload, DptType};

pub mod float16;
pub mod float32;
pub mod signed16;
pub mod signed32;
pub mod signed64;
pub mod signed8;
pub mod unsigned16;
pub mod unsigned32;
pub mod unsigned8;

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    let bad = |details: String| -> KnxError {
        ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details,
        }
        .into()
    };
    match dpt.main() {
        5 | 6 | 7 | 8 | 12 | 13 => {
            let value = crate::protocol::dpt::parse::parse_number(s, dpt)
                .ok_or_else(|| bad(format!("cannot parse {s:?} as a number")))?;
            let (min, max) = int_range(dpt.main());
            if value < min || value > max {
                return Err(bad(format!("{value} out of range {min}..={max}")));
            }
            if matches!(dpt.main(), 6 | 8 | 13) {
                Ok(DptPayload::SignedInt(value as i64))
            } else {
                Ok(DptPayload::UnsignedInt(value as u64))
            }
        }
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

/// Valid (min, max) range for the raw integer encoding of a numeric DPT
/// main number. Unbounded mains (e.g. DPT 29's i64) return the full f64
/// range.
pub(in crate::protocol::dpt) fn int_range(main: u16) -> (f64, f64) {
    match main {
        5 => (0.0, 255.0),
        6 => (-128.0, 127.0),
        7 => (0.0, 65535.0),
        8 => (-32768.0, 32767.0),
        12 => (0.0, 4_294_967_295.0),
        13 => (-2_147_483_648.0, 2_147_483_647.0),
        _ => (f64::MIN, f64::MAX),
    }
}
