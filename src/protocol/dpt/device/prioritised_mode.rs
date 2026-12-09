//! DPT 236.001 prioritised mode control.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Priority and mode selection for DPT 236.001.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrioritisedModeControl {
    /// Priority encoded in three bits, from 0 through 7.
    pub priority_level: u8,
    /// Mode encoded in four bits, from 0 through 15.
    pub mode_level: u8,
    /// Whether to deactivate the selected priority.
    pub deactivate_priority: bool,
}
impl PrioritisedModeControl {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<u8> {
        if self.priority_level > 7 || self.mode_level > 15 {
            return Err(ProtocolError::DptError {
                dpt_type: "236.001".into(),
                details: "Priority must be 0..=7 and mode 0..=15".into(),
            }
            .into());
        }
        Ok(
            (u8::from(self.deactivate_priority) << 7)
                | (self.priority_level << 4)
                | self.mode_level,
        )
    }
    pub(in crate::protocol::dpt) fn decode(raw: u8) -> Self {
        Self {
            priority_level: (raw >> 4) & 7,
            mode_level: raw & 15,
            deactivate_priority: raw & 0x80 != 0,
        }
    }
}
impl Display for PrioritisedModeControl {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{},{},{}",
            self.priority_level, self.mode_level, self.deactivate_priority
        )
    }
}
impl std::str::FromStr for PrioritisedModeControl {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || ProtocolError::DptError {
            dpt_type: "236.001".into(),
            details: "Expected priority,mode,deactivate".into(),
        };
        let mut p = s.split(',').map(str::trim);
        let value = Self {
            priority_level: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            mode_level: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            deactivate_priority: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
        };
        if p.next().is_some() {
            return Err(bad().into());
        }
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 236.001 prioritised mode control.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTPrioritisedModeControl([u8; 1]);
impl DPTPrioritisedModeControl {
    ///
    /// # Errors
    ///
    /// Returns an error if the priority exceeds 7 or the mode exceeds 15.
    pub fn try_new(value: PrioritisedModeControl) -> Result<Self> {
        Ok(Self([value.encode()?]))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> PrioritisedModeControl {
        PrioritisedModeControl::decode(self.0[0])
    }
}
impl TryFrom<PrioritisedModeControl> for DPTPrioritisedModeControl {
    type Error = KnxError;

    fn try_from(value: PrioritisedModeControl) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTPrioritisedModeControl {
    const DPT_NUMBER: &'static str = "236.001";
    const BYTE_LENGTH: usize = 1;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let [raw] = bytes else {
            return Err(ProtocolError::DptError {
                dpt_type: "236.001".into(),
                details: "Expected one byte".into(),
            }
            .into());
        };
        Ok(Self([*raw]))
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
impl WriteValue<DPTPrioritisedModeControl> for PrioritisedModeControl {
    fn resolve(self, _: DptType) -> Result<DPTPrioritisedModeControl> {
        DPTPrioritisedModeControl::try_new(self)
    }
}

/// Borrowed view of a DPT 236.001 prioritised mode control payload.
#[derive(Debug, Clone, Copy)]
pub struct PrioritisedModeControlView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> PrioritisedModeControlView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> PrioritisedModeControl {
        PrioritisedModeControl::decode(self.0[0])
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    Ok(DptView::PrioritisedModeControl(PrioritisedModeControlView(
        bytes,
    )))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::PrioritisedModeControl(value) => Ok(vec![value.encode()?]),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::PrioritisedModeControl)
}
