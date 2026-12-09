//! DPT 17.xxx - Scene Number

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 17.001 - Scene Number
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneNumber {
    scene_number: u8,
    data: [u8; 1],
}

impl SceneNumber {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `scene_number` is outside `1..=64`.
    pub fn try_new(scene_number: u8) -> Result<Self> {
        if !(1..=64).contains(&scene_number) {
            return Err(ProtocolError::DptError {
                dpt_type: "17.001".to_string(),
                details: format!("Scene number {scene_number} out of range [1-64]"),
            }
            .into());
        }

        Ok(Self {
            scene_number,
            data: [scene_number - 1],
        })
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> u8 {
        self.scene_number
    }
}

impl DptValue for SceneNumber {
    const DPT_NUMBER: &'static str = "17.001";
    const BYTE_LENGTH: usize = 1;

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
        let scene_number = (bytes[0] & 0x3F) + 1;
        Ok(Self {
            scene_number,
            data: [scene_number - 1],
        })
    }

    fn validate(&self) -> Result<()> {
        if !(1..=64).contains(&self.scene_number) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Scene number {} out of range [1-64]", self.scene_number),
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
        1.0..=64.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for SceneNumber {
    type InnerType = u8;
    fn try_new(value: u8) -> Result<Self> {
        SceneNumber::try_new(value)
    }
    fn into_inner(self) -> u8 {
        self.scene_number
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::error::KnxError;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTSceneNumber, 17, 001, SceneNumber, None, None, checked);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: scene={} raw=[{:02X}]",
        dpt.number_str(),
        (bytes[0] & 0x3F) + 1,
        bytes[0]
    );
    Ok(DptView::Scene(SceneView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Scene(n) => Ok(
            crate::protocol::dpt::scene::scene_number::SceneNumber::try_new(*n)?
                .as_bytes()
                .to_vec(),
        ),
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
    crate::protocol::dpt::parse::parse_scene_number(s)
        .map(DptPayload::Scene)
        .ok_or_else(|| bad(format!("cannot parse {s:?} as a scene number (1-64)")))
}

/// A borrowed view of a DPT scene number and its control bit.
#[derive(Debug, Clone, Copy)]
pub struct SceneView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> SceneView<'payload> {
    /// Returns the one-based scene number, in the range 1–64.
    #[must_use]
    pub fn scene_number(&self) -> u8 {
        (self.0[0] & 0x3F) + 1
    }
    /// Returns whether the scene control requests learning rather than recall.
    #[must_use]
    pub fn learn(&self) -> bool {
        (self.0[0] & 0x80) != 0
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
