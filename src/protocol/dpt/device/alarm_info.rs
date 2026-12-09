//! DPT 219.001 alarm information.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Alarm attributes and status carried by DPT 219.001.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AlarmInfo {
    /// The log number.
    pub log_number: u8,
    /// Priority 0 through 2, or `None` for the wire value 3.
    pub alarm_priority: Option<u8>,
    /// Application area code; only defined KNX values can be encoded.
    pub application_area: u8,

    /// The error class.
    pub error_class: u8,

    /// Whether ack sup.
    pub ack_sup: bool,

    /// Whether time stamp sup.
    pub time_stamp_sup: bool,

    /// Whether alarm text sup.
    pub alarm_text_sup: bool,

    /// Whether error code sup.
    pub error_code_sup: bool,

    /// Whether in alarm.
    pub in_alarm: bool,

    /// Whether alarm un ack.
    pub alarm_un_ack: bool,

    /// Whether locked.
    pub locked: bool,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "219.001".into(),
        details: "Invalid alarm priority, application area or fields".into(),
    }
    .into()
}
impl AlarmInfo {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 6]> {
        let priority = match self.alarm_priority {
            None => 3,
            Some(v @ 0..=2) => v,
            _ => return Err(bad()),
        };
        if !matches!(self.application_area, 0 | 1 | 10..=14 | 20 | 30 | 40 | 50) {
            return Err(bad());
        }
        let attributes = u8::from(self.ack_sup)
            | u8::from(self.time_stamp_sup) << 1
            | u8::from(self.alarm_text_sup) << 2
            | u8::from(self.error_code_sup) << 3;
        let status =
            u8::from(self.in_alarm) | u8::from(self.alarm_un_ack) << 1 | u8::from(self.locked) << 2;
        Ok([
            self.log_number,
            priority,
            self.application_area,
            self.error_class,
            attributes,
            status,
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 6]) -> Result<Self> {
        let value = Self {
            log_number: raw[0],
            alarm_priority: if raw[1] == 3 { None } else { Some(raw[1]) },
            application_area: raw[2],
            error_class: raw[3],
            ack_sup: raw[4] & 1 != 0,
            time_stamp_sup: raw[4] & 2 != 0,
            alarm_text_sup: raw[4] & 4 != 0,
            error_code_sup: raw[4] & 8 != 0,
            in_alarm: raw[5] & 1 != 0,
            alarm_un_ack: raw[5] & 2 != 0,
            locked: raw[5] & 4 != 0,
        };
        value.encode()?;
        Ok(value)
    }
}
impl Display for AlarmInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let p = self
            .alarm_priority
            .map_or_else(|| "none".into(), |v| v.to_string());
        write!(
            f,
            "{},{},{},{},{},{},{},{},{},{},{}",
            self.log_number,
            p,
            self.application_area,
            self.error_class,
            self.ack_sup,
            self.time_stamp_sup,
            self.alarm_text_sup,
            self.error_code_sup,
            self.in_alarm,
            self.alarm_un_ack,
            self.locked
        )
    }
}
impl std::str::FromStr for AlarmInfo {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let log_number: u8 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let priority = p.next().ok_or_else(bad)?;
        let alarm_priority: Option<u8> = if priority == "none" {
            None
        } else {
            Some(priority.parse().map_err(|_| bad())?)
        };
        let value = Self {
            log_number,
            alarm_priority,
            application_area: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            error_class: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            ack_sup: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            time_stamp_sup: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            alarm_text_sup: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            error_code_sup: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            in_alarm: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            alarm_un_ack: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            locked: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
        };
        if p.next().is_some() {
            return Err(bad());
        }
        value.encode()?;
        Ok(value)
    }
}
/// Validated six-byte DPT 219.001 alarm information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTAlarmInfo([u8; 6]);
impl DPTAlarmInfo {
    ///
    /// # Errors
    ///
    /// Returns an error if the alarm priority or application area is not a defined value.
    pub fn try_new(value: AlarmInfo) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> AlarmInfo {
        AlarmInfo::decode(self.0).expect("validated alarm")
    }
}
impl TryFrom<AlarmInfo> for DPTAlarmInfo {
    type Error = KnxError;

    fn try_from(value: AlarmInfo) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTAlarmInfo {
    const DPT_NUMBER: &'static str = "219.001";
    const BYTE_LENGTH: usize = 6;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad())?;
        AlarmInfo::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        AlarmInfo::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTAlarmInfo> for AlarmInfo {
    fn resolve(self, _: DptType) -> Result<DPTAlarmInfo> {
        DPTAlarmInfo::try_new(self)
    }
}

/// Borrowed view of a validated DPT 219.001 payload.
#[derive(Debug, Clone, Copy)]
pub struct AlarmInfoView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> AlarmInfoView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> AlarmInfo {
        AlarmInfo::decode(self.0.try_into().expect("validated length")).expect("validated alarm")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::device::alarm_info::AlarmInfo::decode(
        bytes.try_into().expect("validated length"),
    )?;
    Ok(DptView::AlarmInfo(AlarmInfoView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::AlarmInfo(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::AlarmInfo)
}
