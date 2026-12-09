//! DPT 10.xxx - Time values

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 10.001 - Time of Day
///
/// The encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields later does not update [`DptValue::as_bytes`]; use
/// [`Self::try_new`] to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TimeOfDay {
    /// Day of week: 0 means unspecified, and 1 through 7 mean Monday through Sunday.
    pub day: u8,
    /// Hour from 0 through 23.
    pub hour: u8,
    /// Minute from 0 through 59.
    pub minute: u8,
    /// Second from 0 through 59.
    pub second: u8,
    data: [u8; 3],
}

impl TimeOfDay {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `day > 7`, `hour > 23`,
    /// `minute > 59`, or `second > 59`.
    pub fn try_new(day: u8, hour: u8, minute: u8, second: u8) -> Result<Self> {
        let value = Self {
            day,
            hour,
            minute,
            second,
            data: [(day << 5) | hour, minute, second],
        };
        value.validate()?;
        Ok(value)
    }
}

impl DptValue for TimeOfDay {
    const DPT_NUMBER: &'static str = "10.001";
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

        let day = (bytes[0] >> 5) & 0x07;
        let hour = bytes[0] & 0x1F;
        let minute = bytes[1] & 0x3F;
        let second = bytes[2] & 0x3F;

        Self::try_new(day, hour, minute, second)
    }

    fn validate(&self) -> Result<()> {
        if self.day > 7 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Day {} out of range [0-7]", self.day),
            }
            .into());
        }
        if self.hour > 23 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Hour {} out of range [0-23]", self.hour),
            }
            .into());
        }
        if self.minute > 59 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Minute {} out of range [0-59]", self.minute),
            }
            .into());
        }
        if self.second > 59 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Second {} out of range [0-59]", self.second),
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
        "DPT {} decode: day={} hour={} min={} sec={} raw=[{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        (bytes[0] >> 5) & 0x07,
        bytes[0] & 0x1F,
        bytes[1] & 0x3F,
        bytes[2] & 0x3F,
        bytes[0],
        bytes[1],
        bytes[2]
    );
    Ok(DptView::Time(TimeView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match (dpt.main(), payload) {
        (
            10,
            DptPayload::Time {
                day,
                hour,
                minute,
                second,
            },
        ) => Ok(crate::protocol::dpt::time::time_of_day::TimeOfDay::try_new(
            *day, *hour, *minute, *second,
        )?
        .as_bytes()
        .to_vec()),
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
    parse_time(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as a time (expected \"HH:MM:SS\")"
        ))
    })
}

pub(in crate::protocol::dpt) fn parse_time(s: &str) -> Option<DptPayload> {
    let (time_part, day) = crate::protocol::dpt::parse::split_weekday_suffix(s);
    let mut it = time_part.splitn(3, ':');
    let hour: u8 = it.next()?.trim().parse().ok()?;
    let minute: u8 = it.next()?.trim().parse().ok()?;
    let second: u8 = it.next()?.trim().parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(DptPayload::Time {
        day,
        hour,
        minute,
        second,
    })
}

/// A borrowed view of a DPT 10 day-of-week and time value.
#[derive(Debug, Clone, Copy)]
pub struct TimeView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> TimeView<'payload> {
    /// Returns 0 for no day, or 1–7 for Monday through Sunday.
    #[must_use]
    pub fn day(&self) -> u8 {
        (self.0[0] >> 5) & 0x07
    }
    /// Return the encoded hour.
    #[must_use]
    pub fn hour(&self) -> u8 {
        self.0[0] & 0x1F
    }
    /// Return the encoded minute.
    #[must_use]
    pub fn minute(&self) -> u8 {
        self.0[1] & 0x3F
    }
    /// Return the encoded second.
    #[must_use]
    pub fn second(&self) -> u8 {
        self.0[2] & 0x3F
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
