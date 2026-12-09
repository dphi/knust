//! DPT 19.xxx - Date and Time

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 19.001 date and time.
///
/// The encoded bytes are captured when the value is constructed or decoded.
/// Mutating public fields later does not update [`DptValue::as_bytes`]; construct
/// a new value with [`Self::try_new_with_flags`] to encode changed fields.
/// See [`DateTimeFlags`] for the meanings of the status and validity flags.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DateTime {
    /// Year offset from 1900, covering 1900 through 2155.
    pub year: u8,
    /// Month, from 1 through 12 unless `no_date` is set.
    pub month: u8,
    /// Day of the month, from 1 through 31 unless `no_date` is set.
    pub day: u8,
    /// Day of the week: 0 is unspecified, and 1 through 7 are Monday through Sunday.
    pub day_of_week: u8,
    /// Hour, from 0 through 24 unless `no_time` is set.
    pub hour: u8,
    /// Minute, from 0 through 59 unless `no_time` is set.
    pub minute: u8,
    /// Second, from 0 through 59 unless `no_time` is set.
    pub second: u8,
    /// A clock fault makes the date and time unreliable.
    pub fault: bool,
    /// The date is a working day, unless `no_wd` is set.
    pub working_day: bool,
    /// The working-day flag is invalid.
    pub no_wd: bool,
    /// The year is absent.
    pub no_year: bool,
    /// The month and day of month are absent.
    pub no_date: bool,
    /// The day of week is absent.
    pub no_dow: bool,
    /// The hour, minute, and second are absent.
    pub no_time: bool,
    /// Summer time is in effect; the time already includes the adjustment.
    pub suti: bool,
    /// The clock has an external synchronization signal.
    pub external_sync: bool,
    /// The synchronization source is reliable, such as radio or Internet time.
    pub source_reliable: bool,
    data: [u8; 8],
}

/// Calendar and clock fields for [`DateTime::try_new_with_flags`].
///
/// A zero day of week means unspecified; 1 through 7 represent Monday through
/// Sunday. The `year` is the raw DPT 19 year byte. Valid ranges for the other
/// fields are documented on the constructor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DateTimeParts {
    /// Year offset from 1900, covering 1900 through 2155.
    pub year: u8,
    /// Month, from 1 through 12 when present.
    pub month: u8,
    /// Day of the month, from 1 through 31 when present.
    pub day: u8,
    /// Day of the week: 0 is unspecified, and 1 through 7 are Monday through Sunday.
    pub day_of_week: u8,
    /// Hour, from 0 through 24 when present.
    pub hour: u8,
    /// Minute, from 0 through 59 when present.
    pub minute: u8,
    /// Second, from 0 through 59 when present.
    pub second: u8,
}

/// Status and validity flags for [`DateTime::try_new_with_flags`].
///
/// The `no_*` fields mark the corresponding values as absent. Absent year,
/// date, day-of-week, and time fields are encoded as zero and are not range
/// checked. All flags default to `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DateTimeFlags {
    /// A clock fault makes the date and time unreliable.
    pub fault: bool,
    /// The date is a working day, unless `no_wd` is set.
    pub working_day: bool,
    /// The working-day flag is invalid.
    pub no_wd: bool,
    /// The year is absent.
    pub no_year: bool,
    /// The month and day of month are absent.
    pub no_date: bool,
    /// The day of week is absent.
    pub no_dow: bool,
    /// The hour, minute, and second are absent.
    pub no_time: bool,
    /// Summer time is in effect; the time already includes the adjustment.
    pub suti: bool,
    /// The clock has an external synchronization signal.
    pub external_sync: bool,
    /// The synchronization source is reliable, such as radio or Internet time.
    pub source_reliable: bool,
}

impl DateTime {
    /// Construct a date and time with all status flags cleared.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `month`, `day`, `day_of_week`,
    /// `hour`, `minute`, or `second` is out of its valid range (see
    /// [`Self::try_new_with_flags`], which this delegates to with default flags).
    pub fn try_new(
        year: u8,
        month: u8,
        day: u8,
        day_of_week: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Result<Self> {
        Self::try_new_with_flags(
            DateTimeParts {
                year,
                month,
                day,
                day_of_week,
                hour,
                minute,
                second,
            },
            DateTimeFlags::default(),
        )
    }

    /// Construct a date and time with explicit status and validity flags.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if, for fields not marked absent by
    /// the corresponding `no_*` flag: `month` is 0 or > 12, `day` is 0 or > 31,
    /// `day_of_week > 7`, `hour > 24`, `minute > 59`, or `second > 59`.
    /// An hour of 24 requires both minute and second to be zero.
    pub fn try_new_with_flags(parts: DateTimeParts, flags: DateTimeFlags) -> Result<Self> {
        let mut value = Self {
            year: parts.year,
            month: parts.month,
            day: parts.day,
            day_of_week: parts.day_of_week,
            hour: parts.hour,
            minute: parts.minute,
            second: parts.second,
            fault: flags.fault,
            working_day: flags.working_day,
            no_wd: flags.no_wd,
            no_year: flags.no_year,
            no_date: flags.no_date,
            no_dow: flags.no_dow,
            no_time: flags.no_time,
            suti: flags.suti,
            external_sync: flags.external_sync,
            source_reliable: flags.source_reliable,
            data: [0; 8],
        };
        value.validate()?;
        value.data = value.encode_data();
        Ok(value)
    }

    pub(in crate::protocol::dpt) fn encode_data(&self) -> [u8; 8] {
        let year = if self.no_year { 0 } else { self.year };
        let month = if self.no_date { 0 } else { self.month };
        let day = if self.no_date { 0 } else { self.day };
        let day_of_week = if self.no_dow { 0 } else { self.day_of_week };
        let hour = if self.no_time { 0 } else { self.hour };
        let minute = if self.no_time { 0 } else { self.minute };
        let second = if self.no_time { 0 } else { self.second };

        [
            year,
            month,
            day,
            (day_of_week << 5) | hour,
            minute,
            second,
            (u8::from(self.fault) << 7)
                | (u8::from(self.working_day) << 6)
                | (u8::from(self.no_wd) << 5)
                | (u8::from(self.no_year) << 4)
                | (u8::from(self.no_date) << 3)
                | (u8::from(self.no_dow) << 2)
                | (u8::from(self.no_time) << 1)
                | u8::from(self.suti),
            (u8::from(self.external_sync) << 7) | (u8::from(self.source_reliable) << 6),
        ]
    }
}

impl DptValue for DateTime {
    const DPT_NUMBER: &'static str = "19.001";
    const BYTE_LENGTH: usize = 8;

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

        let year = bytes[0];
        let month = bytes[1] & 0x0F;
        let day = bytes[2] & 0x1F;
        let day_of_week = (bytes[3] >> 5) & 0x07;
        let hour = bytes[3] & 0x1F;
        let minute = bytes[4] & 0x3F;
        let second = bytes[5] & 0x3F;

        let flags = bytes[6];
        let fault = (flags & 0x80) != 0;
        let working_day = (flags & 0x40) != 0;
        let no_wd = (flags & 0x20) != 0;
        let no_year = (flags & 0x10) != 0;
        let no_date = (flags & 0x08) != 0;
        let no_dow = (flags & 0x04) != 0;
        let no_time = (flags & 0x02) != 0;
        let suti = (flags & 0x01) != 0;
        let external_sync = (bytes[7] & 0x80) != 0;
        let source_reliable = (bytes[7] & 0x40) != 0;

        let mut value = DateTime {
            year,
            month,
            day,
            day_of_week,
            hour,
            minute,
            second,
            fault,
            working_day,
            no_wd,
            no_year,
            no_date,
            no_dow,
            no_time,
            suti,
            external_sync,
            source_reliable,
            data: [0; 8],
        };
        value.validate()?;
        value.data = value.encode_data();
        Ok(value)
    }

    fn validate(&self) -> Result<()> {
        if !self.no_date && (self.month == 0 || self.month > 12) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Month {} out of range [1-12]", self.month),
            }
            .into());
        }
        if !self.no_date && (self.day == 0 || self.day > 31) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Day {} out of range [1-31]", self.day),
            }
            .into());
        }
        if !self.no_dow && self.day_of_week > 7 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Day of week {} out of range [0-7]", self.day_of_week),
            }
            .into());
        }
        if !self.no_time && self.hour > 24 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Hour {} out of range [0-24]", self.hour),
            }
            .into());
        }
        if !self.no_time && self.minute > 59 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Minute {} out of range [0-59]", self.minute),
            }
            .into());
        }
        if !self.no_time && self.second > 59 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Second {} out of range [0-59]", self.second),
            }
            .into());
        }
        if !self.no_time && self.hour == 24 && (self.minute != 0 || self.second != 0) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: "When hour is 24, minute and second must be 0".to_string(),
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
        0.0..=0.0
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
        "DPT {} decode: datetime raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7]
    );
    Ok(DptView::DateTime(DateTimeView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match (dpt.main(), payload) {
        (
            19,
            DptPayload::DateTime {
                year,
                month,
                day,
                day_of_week,
                hour,
                minute,
                second,
            },
        ) => {
            if (1900..=2155).contains(year) {
                Ok(crate::protocol::dpt::time::date_time::DateTime::try_new(
                    (*year - 1900) as u8,
                    *month,
                    *day,
                    *day_of_week,
                    *hour,
                    *minute,
                    *second,
                )?
                .as_bytes()
                .to_vec())
            } else {
                Err(ProtocolError::DptError {
                    dpt_type: dpt.number_str(),
                    details: format!("year {year} out of range 1900-2155 for DPT 19"),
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
    parse_datetime(s).ok_or_else(|| {
        bad(format!(
            "cannot parse {s:?} as a date/time (expected \"YYYY-MM-DD HH:MM:SS\")"
        ))
    })
}

pub(in crate::protocol::dpt) fn parse_datetime(s: &str) -> Option<DptPayload> {
    let (main_part, day_of_week) = crate::protocol::dpt::parse::split_weekday_suffix(s);
    let (date_part, time_part) = main_part.split_once(' ')?;
    let Some(DptPayload::Date { day, month, year }) =
        crate::protocol::dpt::parse::parse_date(date_part)
    else {
        return None;
    };
    let mut it = time_part.trim().splitn(3, ':');
    let hour: u8 = it.next()?.trim().parse().ok()?;
    let minute: u8 = it.next()?.trim().parse().ok()?;
    let second: u8 = it.next()?.trim().parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(DptPayload::DateTime {
        year,
        month,
        day,
        day_of_week,
        hour,
        minute,
        second,
    })
}

/// A borrowed view of the date and time fields in a DPT 19 payload.
///
/// Accessors return the encoded fields without checking their validity flags.
/// Inspect [`Self::raw`] before using fields that may be marked absent.
#[derive(Debug, Clone, Copy)]
pub struct DateTimeView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> DateTimeView<'payload> {
    /// Expand the encoded year offset to a four-digit year from 1900 to 2155.
    #[must_use]
    pub fn year(&self) -> u16 {
        u16::from(self.0[0]) + 1900
    }
    /// Return the encoded month.
    #[must_use]
    pub fn month(&self) -> u8 {
        self.0[1] & 0x0F
    }
    /// Return the encoded day of the month.
    #[must_use]
    pub fn day(&self) -> u8 {
        self.0[2] & 0x1F
    }
    /// Return 0 for unspecified, or 1–7 for Monday through Sunday.
    #[must_use]
    pub fn day_of_week(&self) -> u8 {
        (self.0[3] >> 5) & 0x07
    }
    /// Return the encoded hour.
    #[must_use]
    pub fn hour(&self) -> u8 {
        self.0[3] & 0x1F
    }
    /// Return the encoded minute.
    #[must_use]
    pub fn minute(&self) -> u8 {
        self.0[4] & 0x3F
    }
    /// Return the encoded second.
    #[must_use]
    pub fn second(&self) -> u8 {
        self.0[5] & 0x3F
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
