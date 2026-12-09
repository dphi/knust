//! DPT 11.xxx - Date values

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 11.001 - Date
///
/// The encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields later does not update [`DptValue::as_bytes`]; use
/// [`Self::try_new`] to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Date {
    /// Day of month from 1 through 31.
    pub day: u8,
    /// Month from 1 through 12.
    pub month: u8,
    /// Two-digit year: 0 through 89 mean 2000–2089; 90 through 99 mean 1990–1999.
    pub year: u8,
    data: [u8; 3],
}

impl Date {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `day` is 0 or > 31, `month` is
    /// 0 or > 12, or `year > 99`.
    pub fn try_new(day: u8, month: u8, year: u8) -> Result<Self> {
        let value = Self {
            day,
            month,
            year,
            data: [day, month, year],
        };
        value.validate()?;
        Ok(value)
    }
}

impl DptValue for Date {
    const DPT_NUMBER: &'static str = "11.001";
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

        let day = bytes[0] & 0x1F;
        let month = bytes[1] & 0x0F;
        let year = bytes[2] & 0x7F;

        Self::try_new(day, month, year)
    }

    fn validate(&self) -> Result<()> {
        if self.day == 0 || self.day > 31 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Day {} out of range [1-31]", self.day),
            }
            .into());
        }
        if self.month == 0 || self.month > 12 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Month {} out of range [1-12]", self.month),
            }
            .into());
        }
        if self.year > 99 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Year {} out of range [0-99]", self.year),
            }
            .into());
        }
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=16_777_215.0 // 24-bit value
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
        "DPT {} decode: day={} month={} year={} raw=[{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        bytes[0] & 0x1F,
        bytes[1] & 0x0F,
        bytes[2] & 0x7F,
        bytes[0],
        bytes[1],
        bytes[2]
    );
    Ok(DptView::Date(DateView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Date { day, month, year } => {
            if (1990..=2089).contains(year) {
                let y = if *year >= 2000 {
                    (*year - 2000) as u8
                } else {
                    (*year - 1900) as u8
                };
                Ok(
                    crate::protocol::dpt::time::date::Date::try_new(*day, *month, y)?
                        .as_bytes()
                        .to_vec(),
                )
            } else {
                Err(ProtocolError::DptError {
                    dpt_type: dpt.number_str(),
                    details: format!("year {year} out of range 1990-2089 for DPT 11"),
                }
                .into())
            }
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
    crate::protocol::dpt::parse::parse_date(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as a date (expected \"YYYY-MM-DD\")"
        ))
    })
}

/// A borrowed view of a DPT 11 calendar date.
#[derive(Debug, Clone, Copy)]
pub struct DateView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> DateView<'payload> {
    /// Return the encoded day of the month.
    #[must_use]
    pub fn day(&self) -> u8 {
        self.0[0] & 0x1F
    }
    /// Return the encoded month.
    #[must_use]
    pub fn month(&self) -> u8 {
        self.0[1] & 0x0F
    }
    /// Expands years 90–99 to 1990–1999 and 0–89 to 2000–2089.
    /// Values 100–127 are invalid DPT 11 years and expand to 2000–2027.
    #[must_use]
    pub fn year(&self) -> u16 {
        let y = u16::from(self.0[2] & 0x7F);
        if y >= 90 { 1900 + y } else { 2000 + y }
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
