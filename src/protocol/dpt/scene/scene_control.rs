//! DPT 18.xxx - Scene Control

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView, SceneView};
use std::ops::RangeInclusive;

/// Command carried by a scene-control telegram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SceneCommand {
    /// Activate the stored scene.
    Activate,
    /// Store the current settings as the scene.
    Learn,
}

/// DPT 18.001 - Scene Control
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneControl {
    scene_number: u8,
    command: SceneCommand,
    data: [u8; 1],
}

impl SceneControl {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `scene_number` is outside `1..=64`.
    pub fn try_new(scene_number: u8, command: SceneCommand) -> Result<Self> {
        if !(1..=64).contains(&scene_number) {
            return Err(ProtocolError::DptError {
                dpt_type: "18.001".to_string(),
                details: format!("Scene number {scene_number} out of range [1-64]"),
            }
            .into());
        }

        let mut byte = scene_number - 1;
        if command == SceneCommand::Learn {
            byte |= 0x80;
        }

        Ok(Self {
            scene_number,
            command,
            data: [byte],
        })
    }

    /// Scene number in the KNX range 1 through 64.
    #[must_use]
    pub fn scene_number(&self) -> u8 {
        self.scene_number
    }

    /// Whether this telegram activates or stores the scene.
    #[must_use]
    pub fn command(&self) -> SceneCommand {
        self.command
    }
}

impl DptValue for SceneControl {
    const DPT_NUMBER: &'static str = "18.001";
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

        let byte = bytes[0];
        let command = if byte & 0x80 == 0 {
            SceneCommand::Activate
        } else {
            SceneCommand::Learn
        };
        let scene_number = (byte & 0x3F) + 1;

        Ok(SceneControl {
            scene_number,
            command,
            data: [byte],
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

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: scene={} learn={} raw=[{:02X}]",
        dpt.number_str(),
        (bytes[0] & 0x3F) + 1,
        bytes[0] & 0x80 != 0,
        bytes[0]
    );
    Ok(DptView::Scene(SceneView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SceneControl { scene, learn } => {
            let command = if *learn {
                crate::protocol::dpt::scene::scene_control::SceneCommand::Learn
            } else {
                crate::protocol::dpt::scene::scene_control::SceneCommand::Activate
            };
            Ok(
                crate::protocol::dpt::scene::scene_control::SceneControl::try_new(*scene, command)?
                    .as_bytes()
                    .to_vec(),
            )
        }
        // `DptPayload::from_view` yields a plain scene for an activate command.
        DptPayload::Scene(scene) => Ok(
            crate::protocol::dpt::scene::scene_control::SceneControl::try_new(
                *scene,
                crate::protocol::dpt::scene::scene_control::SceneCommand::Activate,
            )?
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
    parse_scene_control(s)
        .ok_or_else(|| bad(format!("cannot parse {s:?} as a scene control value")))
}

/// Parse a DPT 18 scene control value: `"Scene N (learn)"`,
/// `"Scene N (activate)"`, or a bare scene number (defaults to activate).
pub(in crate::protocol::dpt) fn parse_scene_control(s: &str) -> Option<DptPayload> {
    let s = s.trim();
    let (num_part, learn) = match s.strip_suffix(')').and_then(|s| {
        let idx = s.rfind('(')?;
        Some((&s[..idx], s[idx + 1..].trim().to_ascii_lowercase()))
    }) {
        Some((num_part, mode)) => (num_part.trim(), mode == "learn"),
        None => (s, false),
    };
    let scene = crate::protocol::dpt::parse::parse_scene_number(num_part)?;
    Some(DptPayload::SceneControl { scene, learn })
}
