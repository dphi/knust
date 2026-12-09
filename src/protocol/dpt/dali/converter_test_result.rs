//! DPT 245.600 DALI emergency converter test result.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Decoded DPT 245.600 DALI emergency converter test results.
///
/// Test results and start methods retain their numeric KNX codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConverterTestResult {
    /// The function test result.
    pub function_test_result: u8,

    /// The duration test result.
    pub duration_test_result: u8,

    /// The partial duration test result.
    pub partial_duration_test_result: u8,

    /// The function test start method.
    pub function_test_start_method: u8,

    /// The duration test start method.
    pub duration_test_start_method: u8,

    /// The partial duration test start method.
    pub partial_duration_test_start_method: u8,
    /// Duration test discharge time; encoded values are limited to 0 through 510.
    pub duration_test_discharge_time: u16,
    /// Optional charge-level byte; wire value 255 represents `None`.
    pub partial_duration_test_charge_level: Option<u8>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "245.600".into(),
        details: "Invalid converter test result".into(),
    }
    .into()
}
impl ConverterTestResult {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 6]> {
        if self.function_test_result > 5
            || self.duration_test_result > 5
            || self.partial_duration_test_result > 5
            || self.function_test_start_method > 2
            || self.duration_test_start_method > 2
            || self.partial_duration_test_start_method > 2
            || self.duration_test_discharge_time > 510
            || self.partial_duration_test_charge_level == Some(255)
        {
            return Err(bad());
        }
        let time = self.duration_test_discharge_time.to_be_bytes();
        Ok([
            self.function_test_result << 4 | self.duration_test_result,
            self.partial_duration_test_result << 4,
            self.function_test_start_method << 6
                | self.duration_test_start_method << 4
                | self.partial_duration_test_start_method << 2,
            time[0],
            time[1],
            self.partial_duration_test_charge_level.unwrap_or(255),
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 6]) -> Result<Self> {
        let value = Self {
            function_test_result: raw[0] >> 4,
            duration_test_result: raw[0] & 15,
            partial_duration_test_result: raw[1] >> 4,
            function_test_start_method: raw[2] >> 6,
            duration_test_start_method: (raw[2] >> 4) & 3,
            partial_duration_test_start_method: (raw[2] >> 2) & 3,
            duration_test_discharge_time: u16::from_be_bytes([raw[3], raw[4]]),
            partial_duration_test_charge_level: (raw[5] != 255).then_some(raw[5]),
        };
        value.encode()?;
        Ok(value)
    }
}
impl Display for ConverterTestResult {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let level = self
            .partial_duration_test_charge_level
            .map_or_else(|| "none".into(), |v| v.to_string());
        write!(
            f,
            "{},{},{},{},{},{},{},{}",
            self.function_test_result,
            self.duration_test_result,
            self.partial_duration_test_result,
            self.function_test_start_method,
            self.duration_test_start_method,
            self.partial_duration_test_start_method,
            self.duration_test_discharge_time,
            level
        )
    }
}
impl std::str::FromStr for ConverterTestResult {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let function_test_result: u8 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let duration_test_result: u8 = p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let partial_duration_test_result: u8 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let function_test_start_method: u8 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let duration_test_start_method: u8 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let partial_duration_test_start_method: u8 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let duration_test_discharge_time: u16 =
            p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        let level = p.next().ok_or_else(bad)?;
        let partial_duration_test_charge_level: Option<u8> = if level == "none" {
            None
        } else {
            Some(level.parse().map_err(|_| bad())?)
        };
        if p.next().is_some() {
            return Err(bad());
        }
        let value = Self {
            function_test_result,
            duration_test_result,
            partial_duration_test_result,
            function_test_start_method,
            duration_test_start_method,
            partial_duration_test_start_method,
            duration_test_discharge_time,
            partial_duration_test_charge_level,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 245.600 DALI emergency converter test results.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTConverterTestResult([u8; 6]);
impl DPTConverterTestResult {
    ///
    /// # Errors
    ///
    /// Returns an error if a test result exceeds 5, a start method exceeds 2, the discharge time
    /// exceeds 510, or the charge level is the reserved value 255.
    pub fn try_new(value: ConverterTestResult) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterTestResult {
        ConverterTestResult::decode(self.0).expect("validated result")
    }
}
impl TryFrom<ConverterTestResult> for DPTConverterTestResult {
    type Error = KnxError;

    fn try_from(value: ConverterTestResult) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTConverterTestResult {
    const DPT_NUMBER: &'static str = "245.600";
    const BYTE_LENGTH: usize = 6;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad())?;
        ConverterTestResult::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        ConverterTestResult::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTConverterTestResult> for ConverterTestResult {
    fn resolve(self, _: DptType) -> Result<DPTConverterTestResult> {
        DPTConverterTestResult::try_new(self)
    }
}

/// Borrowed view of a DPT 245.600 payload.
#[derive(Debug, Clone, Copy)]
pub struct ConverterTestResultView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> ConverterTestResultView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ConverterTestResult {
        ConverterTestResult::decode(self.0.try_into().expect("validated length"))
            .expect("validated result")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::dali::converter_test_result::ConverterTestResult::decode(
        bytes.try_into().expect("validated length"),
    )?;
    Ok(DptView::ConverterTestResult(ConverterTestResultView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ConverterTestResult(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ConverterTestResult)
}
