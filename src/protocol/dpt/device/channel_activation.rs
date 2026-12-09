//! DPT 30.1010 channel activation.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Activation states for 24 channels in DPT 30.1010.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChannelActivation24 {
    /// Each index maps to the corresponding wire bit, starting with the least significant bit.
    pub channels: [bool; 24],
}
impl ChannelActivation24 {
    pub(in crate::protocol::dpt) fn encode(self) -> [u8; 3] {
        let mut raw = 0u32;
        for (bit, active) in self.channels.iter().enumerate() {
            if *active {
                raw |= 1 << bit;
            }
        }
        let bytes = raw.to_be_bytes();
        [bytes[1], bytes[2], bytes[3]]
    }
    pub(in crate::protocol::dpt) fn decode(bytes: [u8; 3]) -> Self {
        let raw = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        Self {
            channels: std::array::from_fn(|bit| raw & (1 << bit) != 0),
        }
    }
}
impl Display for ChannelActivation24 {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        for value in self.channels {
            write!(f, "{}", u8::from(value))?;
        }
        Ok(())
    }
}
impl std::str::FromStr for ChannelActivation24 {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || ProtocolError::DptError {
            dpt_type: "30.1010".into(),
            details: "Expected 24 channel states using 0 or 1".into(),
        };
        if s.len() != 24 {
            return Err(bad().into());
        }
        let mut channels = [false; 24];
        for (index, byte) in s.bytes().enumerate() {
            channels[index] = match byte {
                b'0' => false,
                b'1' => true,
                _ => return Err(bad().into()),
            };
        }
        Ok(Self { channels })
    }
}
/// Encoded DPT 30.1010 channel activation states.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTChannelActivation24([u8; 3]);
impl DPTChannelActivation24 {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: ChannelActivation24) -> Self {
        Self(value.encode())
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> ChannelActivation24 {
        ChannelActivation24::decode(self.0)
    }
}
impl From<ChannelActivation24> for DPTChannelActivation24 {
    fn from(value: ChannelActivation24) -> Self {
        Self::new(value)
    }
}

impl DptValue for DPTChannelActivation24 {
    const DPT_NUMBER: &'static str = "30.1010";
    const BYTE_LENGTH: usize = 3;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| {
            ProtocolError::DptError {
                dpt_type: "30.1010".into(),
                details: "Expected three bytes".into(),
            }
        })?))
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
impl WriteValue<DPTChannelActivation24> for ChannelActivation24 {
    fn resolve(self, _: DptType) -> Result<DPTChannelActivation24> {
        Ok(DPTChannelActivation24::new(self))
    }
}

/// Borrowed view of encoded DPT 30.1010 channel activation states.
#[derive(Debug, Clone, Copy)]
pub struct ChannelActivation24View<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> ChannelActivation24View<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> ChannelActivation24 {
        ChannelActivation24::decode([self.0[0], self.0[1], self.0[2]])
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
    Ok(DptView::ChannelActivation24(ChannelActivation24View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ChannelActivation24(value) => Ok(value.encode().to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ChannelActivation24)
}
