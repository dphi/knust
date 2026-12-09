//! DPT 26.001 scene information.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Scene number and active state for DPT 26.001.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SceneInfo {
    /// Scene number in `1..=64`.
    pub scene_number: u8,
    /// An active scene is encoded with bit 6 clear.
    pub active: bool,
}
impl SceneInfo {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<u8> {
        if !(1..=64).contains(&self.scene_number) {
            return Err(ProtocolError::DptError {
                dpt_type: "26.001".into(),
                details: "Scene number must be in 1..=64".into(),
            }
            .into());
        }
        Ok((self.scene_number - 1) | if self.active { 0 } else { 0x40 })
    }
    pub(in crate::protocol::dpt) fn decode(raw: u8) -> Self {
        Self {
            scene_number: (raw & 0x3f) + 1,
            active: raw & 0x40 == 0,
        }
    }
}
impl Display for SceneInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{}", self.scene_number, self.active)
    }
}
impl std::str::FromStr for SceneInfo {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || ProtocolError::DptError {
            dpt_type: "26.001".into(),
            details: "Expected scene_number,active".into(),
        };
        let (number, active) = s.split_once(',').ok_or_else(bad)?;
        let value = Self {
            scene_number: number.trim().parse().map_err(|_| bad())?,
            active: active.trim().parse().map_err(|_| bad())?,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 26.001 scene information.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTSceneInfo([u8; 1]);
impl DPTSceneInfo {
    ///
    /// # Errors
    ///
    /// Returns an error if the scene number is outside 1..=64.
    pub fn try_new(value: SceneInfo) -> Result<Self> {
        Ok(Self([value.encode()?]))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> SceneInfo {
        SceneInfo::decode(self.0[0])
    }
}
impl TryFrom<SceneInfo> for DPTSceneInfo {
    type Error = KnxError;

    fn try_from(value: SceneInfo) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTSceneInfo {
    const DPT_NUMBER: &'static str = "26.001";
    const BYTE_LENGTH: usize = 1;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let [raw] = bytes else {
            return Err(ProtocolError::DptError {
                dpt_type: "26.001".into(),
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
impl WriteValue<DPTSceneInfo> for SceneInfo {
    fn resolve(self, _: DptType) -> Result<DPTSceneInfo> {
        DPTSceneInfo::try_new(self)
    }
}

/// Borrowed view of encoded DPT 26.001 scene information.
#[derive(Debug, Clone, Copy)]
pub struct SceneInfoView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> SceneInfoView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> SceneInfo {
        SceneInfo::decode(self.0[0])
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
    Ok(DptView::SceneInfo(SceneInfoView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SceneInfo(value) => Ok(vec![value.encode()?]),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::SceneInfo)
}
