//! DPT 247.600 DALI converter test information.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DateTime, DptType, DptValue, WriteValue};
use crate::protocol::dpt::{DptPayload, DptView};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Test schedule and execution information for a DALI converter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConverterTestInfo {
    /// Start date and time of the preceding test execution.
    pub test_start: DateTime,
    /// Interval between automatic tests, in hours; zero disables automatic tests.
    /// A converter may round this value to the resolution it supports.
    pub automated_test_interval: u16,
    /// Duration of the preceding test execution, in seconds.
    pub test_execution_time: u16,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "247.600".into(),
        details: "Invalid converter test information".into(),
    }
    .into()
}
impl ConverterTestInfo {
    pub(in crate::protocol::dpt) fn encode(&self) -> Result<[u8; 12]> {
        self.test_start.validate()?;
        let date = self.test_start.encode_data();
        let interval = self.automated_test_interval.to_be_bytes();
        let time = self.test_execution_time.to_be_bytes();
        Ok([
            date[0],
            date[1],
            date[2],
            date[3],
            date[4],
            date[5],
            date[6],
            date[7],
            interval[0],
            interval[1],
            time[0],
            time[1],
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: &[u8]) -> Result<Self> {
        Ok(Self {
            test_start: DateTime::decode(&raw[..8])?,
            automated_test_interval: u16::from_be_bytes([raw[8], raw[9]]),
            test_execution_time: u16::from_be_bytes([raw[10], raw[11]]),
        })
    }
}
impl Display for ConverterTestInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{},{},{}",
            hex::encode(self.test_start.encode_data()),
            self.automated_test_interval,
            self.test_execution_time
        )
    }
}
impl std::str::FromStr for ConverterTestInfo {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let date = hex::decode(p.next().ok_or_else(bad)?).map_err(|_| bad())?;
        let value = Self {
            test_start: DateTime::decode(&date)?,
            automated_test_interval: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            test_execution_time: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
        };
        if p.next().is_some() {
            return Err(bad());
        }
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 247.600 converter test information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DPTConverterTestInfo([u8; 12]);
impl DPTConverterTestInfo {
    /// Encode the test schedule and execution information.
    /// # Errors
    ///
    /// Returns an error if the test start date and time fail validation.
    pub fn try_new(value: ConverterTestInfo) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Decode the stored test information.
    #[must_use]
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterTestInfo {
        ConverterTestInfo::decode(&self.0).expect("validated date/time")
    }
}
impl TryFrom<ConverterTestInfo> for DPTConverterTestInfo {
    type Error = KnxError;

    fn try_from(value: ConverterTestInfo) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTConverterTestInfo {
    const DPT_NUMBER: &'static str = "247.600";
    const BYTE_LENGTH: usize = 12;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw: [u8; 12] = bytes.try_into().map_err(|_| bad())?;
        ConverterTestInfo::decode(&raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        ConverterTestInfo::decode(&self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTConverterTestInfo> for ConverterTestInfo {
    fn resolve(self, _: DptType) -> Result<DPTConverterTestInfo> {
        DPTConverterTestInfo::try_new(self)
    }
}

/// Borrowed view of an encoded DPT 247.600 payload.
#[derive(Debug, Clone, Copy)]
pub struct ConverterTestInfoView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> ConverterTestInfoView<'payload> {
    /// Decode the borrowed test information.
    #[must_use]
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterTestInfo {
        ConverterTestInfo::decode(self.0).expect("validated date/time")
    }
    /// Return the original encoded payload.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::dali::converter_test_info::ConverterTestInfo::decode(bytes)?;
    Ok(DptView::ConverterTestInfo(ConverterTestInfoView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ConverterTestInfo(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ConverterTestInfo)
}
