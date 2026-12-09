//! DPT 241.800 shutter and sunblind actuator status.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{CombinedPosition, DptType, DptValue, WriteValue};
use crate::protocol::dpt::{DptPayload, DptView};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Decoded DPT 241.800 shutter and sunblind actuator status.
///
/// Positions are optional percentages; `None` represents an invalid or
/// unavailable position in the wire validity flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatusSAB {
    /// The height position.
    pub height_position: Option<u8>,

    /// The slats position.
    pub slats_position: Option<u8>,

    /// Whether upper end position.
    pub upper_end_position: bool,

    /// Whether lower end position.
    pub lower_end_position: bool,
    /// The lower predefined position is reached, typically with the height at
    /// 100% and the slats at less than 100%.
    pub lower_predefined_position: bool,
    /// The target position is reached; `false` means it has not been reached.
    pub target_position_reached: bool,
    /// A restriction prevents the target height from being reached.
    pub target_height_position_restricted: bool,
    /// A restriction prevents the target slat position from being reached.
    pub target_slats_position_restricted: bool,
    /// At least one wind, rain, or frost input is in alarm.
    pub weather_alarm: bool,
    /// An input is forcing the up/down position.
    pub forced: bool,
    /// Movement is locked.
    pub locked: bool,
    /// The actuator setpoint is overridden locally, for example by a user interface.
    pub local_override: bool,
    /// The actuator or its drive reports a general failure.
    pub failure: bool,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "241.800".into(),
        details: "Expected height,slats and eleven status bits".into(),
    }
    .into()
}
impl StatusSAB {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 4]> {
        let position = CombinedPosition {
            height_position: self.height_position,
            slats_position: self.slats_position,
        }
        .encode()?;
        let flags = [
            self.upper_end_position,
            self.lower_end_position,
            self.lower_predefined_position,
            self.target_position_reached,
            self.target_height_position_restricted,
            self.target_slats_position_restricted,
            self.weather_alarm,
            self.forced,
            self.locked,
            self.local_override,
            self.failure,
        ];
        let mut attributes = u16::from(position[2]) << 14;
        for (bit, enabled) in flags.into_iter().enumerate() {
            if enabled {
                attributes |= 1 << bit;
            }
        }
        let b = attributes.to_be_bytes();
        Ok([position[0], position[1], b[0], b[1]])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 4]) -> Self {
        let bits = u16::from_be_bytes([raw[2], raw[3]]);
        let pos = CombinedPosition::decode([raw[0], raw[1], (bits >> 14) as u8]);
        let flag = |bit: u32| bits & (1u16 << bit) != 0u16;
        Self {
            height_position: pos.height_position,
            slats_position: pos.slats_position,
            upper_end_position: flag(0),
            lower_end_position: flag(1),
            lower_predefined_position: flag(2),
            target_position_reached: flag(3),
            target_height_position_restricted: flag(4),
            target_slats_position_restricted: flag(5),
            weather_alarm: flag(6),
            forced: flag(7),
            locked: flag(8),
            local_override: flag(9),
            failure: flag(10),
        }
    }
}
impl Display for StatusSAB {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let position = CombinedPosition {
            height_position: self.height_position,
            slats_position: self.slats_position,
        };
        let flags = [
            self.upper_end_position,
            self.lower_end_position,
            self.lower_predefined_position,
            self.target_position_reached,
            self.target_height_position_restricted,
            self.target_slats_position_restricted,
            self.weather_alarm,
            self.forced,
            self.locked,
            self.local_override,
            self.failure,
        ];
        write!(f, "{position},")?;
        for flag in flags {
            write!(f, "{}", u8::from(flag))?;
        }
        Ok(())
    }
}
impl std::str::FromStr for StatusSAB {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let (position, flags) = s.rsplit_once(',').ok_or_else(bad)?;
        let position: CombinedPosition = position.parse()?;
        if flags.len() != 11 || !flags.bytes().all(|b| b == b'0' || b == b'1') {
            return Err(bad());
        }
        let mut raw = [0; 4];
        let p = position.encode()?;
        raw[0] = p[0];
        raw[1] = p[1];
        let mut attributes = u16::from(p[2]) << 14;
        for (bit, flag) in flags.bytes().enumerate() {
            if flag == b'1' {
                attributes |= 1 << bit;
            }
        }
        let a = attributes.to_be_bytes();
        raw[2] = a[0];
        raw[3] = a[1];
        Ok(Self::decode(raw))
    }
}
/// Encoded DPT 241.800 shutter and sunblind actuator status.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTStatusSAB([u8; 4]);
impl DPTStatusSAB {
    /// Encode the actuator status.
    /// # Errors
    ///
    /// Returns an error if a specified height or slats position exceeds 100 percent.
    pub fn try_new(value: StatusSAB) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> StatusSAB {
        StatusSAB::decode(self.0)
    }
}
impl TryFrom<StatusSAB> for DPTStatusSAB {
    type Error = KnxError;

    fn try_from(value: StatusSAB) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTStatusSAB {
    const DPT_NUMBER: &'static str = "241.800";
    const BYTE_LENGTH: usize = 4;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| bad())?))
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
impl WriteValue<DPTStatusSAB> for StatusSAB {
    fn resolve(self, _: DptType) -> Result<DPTStatusSAB> {
        DPTStatusSAB::try_new(self)
    }
}

/// Borrowed view of a DPT 241.800 payload.
#[derive(Debug, Clone, Copy)]
pub struct StatusSABView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> StatusSABView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> StatusSAB {
        StatusSAB::decode([self.0[0], self.0[1], self.0[2], self.0[3]])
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
    Ok(DptView::StatusSAB(StatusSABView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::StatusSAB(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::StatusSAB)
}
