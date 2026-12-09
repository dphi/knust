//! DPT 240.800 combined blind position.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Optional blind height and slat positions for DPT 240.800.
///
/// Positions are percentages from 0 through 100; `None` marks a position
/// as unspecified on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombinedPosition {
    /// Blind height percentage, if specified.
    pub height_position: Option<u8>,
    /// Slat position percentage, if specified.
    pub slats_position: Option<u8>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "240.800".into(),
        details: "Expected two percentages in 0..=100 or none".into(),
    }
    .into()
}
impl CombinedPosition {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 3]> {
        fn scale(v: Option<u8>) -> Result<u8> {
            match v {
                None => Ok(0),
                Some(v) if v <= 100 => Ok((f64::from(v) / 100.0 * 255.0).round_ties_even() as u8),
                _ => Err(bad()),
            }
        }
        Ok([
            scale(self.height_position)?,
            scale(self.slats_position)?,
            u8::from(self.height_position.is_some()) | u8::from(self.slats_position.is_some()) << 1,
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 3]) -> Self {
        let scale = |v: u8| (f64::from(v) / 255.0 * 100.0).round_ties_even() as u8;
        Self {
            height_position: (raw[2] & 1 != 0).then(|| scale(raw[0])),
            slats_position: (raw[2] & 2 != 0).then(|| scale(raw[1])),
        }
    }
}
impl Display for CombinedPosition {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let p = |v: Option<u8>| v.map_or_else(|| "none".into(), |x| x.to_string());
        write!(f, "{},{}", p(self.height_position), p(self.slats_position))
    }
}
impl std::str::FromStr for CombinedPosition {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let parse = |s: &str| -> Result<Option<u8>> {
            if s.trim() == "none" {
                Ok(None)
            } else {
                Ok(Some(s.trim().parse().map_err(|_| bad())?))
            }
        };
        let (height, slats) = s.split_once(',').ok_or_else(bad)?;
        let value = Self {
            height_position: parse(height)?,
            slats_position: parse(slats)?,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 240.800 combined blind position.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTCombinedPosition([u8; 3]);
impl DPTCombinedPosition {
    ///
    /// # Errors
    ///
    /// Returns an error if a specified height or slats position exceeds 100 percent.
    pub fn try_new(value: CombinedPosition) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> CombinedPosition {
        CombinedPosition::decode(self.0)
    }
}
impl TryFrom<CombinedPosition> for DPTCombinedPosition {
    type Error = KnxError;

    fn try_from(value: CombinedPosition) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTCombinedPosition {
    const DPT_NUMBER: &'static str = "240.800";
    const BYTE_LENGTH: usize = 3;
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
impl WriteValue<DPTCombinedPosition> for CombinedPosition {
    fn resolve(self, _: DptType) -> Result<DPTCombinedPosition> {
        DPTCombinedPosition::try_new(self)
    }
}

/// Borrowed view of a DPT 240.800 combined blind position payload.
#[derive(Debug, Clone, Copy)]
pub struct CombinedPositionView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> CombinedPositionView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> CombinedPosition {
        CombinedPosition::decode([self.0[0], self.0[1], self.0[2]])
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
    Ok(DptView::CombinedPosition(CombinedPositionView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::CombinedPosition(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::CombinedPosition)
}
