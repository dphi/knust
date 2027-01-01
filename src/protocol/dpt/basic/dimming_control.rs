//! DPT 3.xxx - Control values (4-bit)

use crate::error::KnxError;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// Direction of a relative brightness change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimmingDirection {
    /// Decrease brightness.
    Decrease,
    /// Increase brightness.
    Increase,
}

/// Direction of a relative blinds movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlindsDirection {
    /// Move the blinds up.
    Up,
    /// Move the blinds down.
    Down,
}

/// DPT 3.007 - Control Dimming
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ControlDimming {
    data: [u8; 1],
}

impl ControlDimming {
    /// Create a relative control value. A step code of zero stops movement;
    /// codes 1 through 7 select progressively finer relative steps.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `step_code > 7`.
    pub fn try_new(direction: DimmingDirection, step_code: u8) -> Result<Self> {
        if step_code > 7 {
            return Err(ProtocolError::DptError {
                dpt_type: "3.007".to_string(),
                details: format!("Step code {step_code} out of range [0-7]"),
            }
            .into());
        }
        let control_bit = if direction == DimmingDirection::Increase {
            0x08
        } else {
            0x00
        };
        let step_code = step_code & 0x07;
        Ok(Self {
            data: [control_bit | step_code],
        })
    }

    /// Return the direction bit: `true` means increase, `false` means decrease.
    #[must_use]
    pub fn control(&self) -> bool {
        (self.data[0] & 0x08) != 0
    }

    /// Return the direction represented by the control bit.
    #[must_use]
    pub fn direction(&self) -> DimmingDirection {
        if self.control() {
            DimmingDirection::Increase
        } else {
            DimmingDirection::Decrease
        }
    }

    /// Return the encoded step code; zero stops and 1–7 select a relative step.
    #[must_use]
    pub fn step_code(&self) -> u8 {
        self.data[0] & 0x07
    }
}

impl DptValue for ControlDimming {
    const DPT_NUMBER: &'static str = "3.007";
    const BYTE_LENGTH: usize = 1;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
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
        let value = Self { data: [bytes[0]] };
        value.validate()?;
        Ok(value)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        validate_control_byte(self.data[0], || Self::DPT_NUMBER.to_owned())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=15.0
    }
}

/// DPT 3.008 - Control Blinds
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ControlBlinds {
    data: [u8; 1],
}

impl ControlBlinds {
    /// Create a relative control value. A step code of zero stops movement;
    /// codes 1 through 7 select progressively finer relative steps.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `step_code > 7`.
    pub fn try_new(direction: BlindsDirection, step_code: u8) -> Result<Self> {
        if step_code > 7 {
            return Err(ProtocolError::DptError {
                dpt_type: "3.008".to_string(),
                details: format!("Step code {step_code} out of range [0-7]"),
            }
            .into());
        }
        let control_bit = if direction == BlindsDirection::Down {
            0x08
        } else {
            0x00
        };
        let step_code = step_code & 0x07;
        Ok(Self {
            data: [control_bit | step_code],
        })
    }

    /// Return the direction bit: `true` means down, `false` means up.
    #[must_use]
    pub fn control(&self) -> bool {
        (self.data[0] & 0x08) != 0
    }

    /// Return the direction represented by the control bit.
    #[must_use]
    pub fn direction(&self) -> BlindsDirection {
        if self.control() {
            BlindsDirection::Down
        } else {
            BlindsDirection::Up
        }
    }

    /// Return the encoded step code; zero stops and 1–7 select a relative step.
    #[must_use]
    pub fn step_code(&self) -> u8 {
        self.data[0] & 0x07
    }
}

impl DptValue for ControlBlinds {
    const DPT_NUMBER: &'static str = "3.008";
    const BYTE_LENGTH: usize = 1;

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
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
        let value = Self { data: [bytes[0]] };
        value.validate()?;
        Ok(value)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        validate_control_byte(self.data[0], || Self::DPT_NUMBER.to_owned())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=15.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    validate_control_byte(bytes[0], || dpt.number_str())?;
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: step={} step_code={} raw=[{:02X}]",
        dpt.number_str(),
        (bytes[0] & 0x08) != 0,
        bytes[0] & 0x07,
        bytes[0]
    );
    Ok(DptView::Control(ControlView(bytes)))
}

fn validate_control_byte(value: u8, dpt_type: impl FnOnce() -> String) -> Result<()> {
    if value > 0x0F {
        return Err(ProtocolError::DptError {
            dpt_type: dpt_type(),
            details: format!("Invalid 4-bit control value: expected 0-15, got {value}"),
        }
        .into());
    }
    Ok(())
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Control { step, step_code } => {
            if *step_code > 7 {
                return Err(
                    crate::protocol::dpt::dpt_type::invalid_numeric_value(dpt, *step_code).into(),
                );
            }
            Ok(vec![(if *step { 0x08 } else { 0 }) | *step_code])
        }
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
    match dpt.main() {
            3 => parse_control3(s).ok_or_else(|| {
                bad(format!(
                    "cannot parse {s:?} as a control step (try \"increase 3\", \"decrease 3\", or \"stop\")"
                ))
            }),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

/// Parse a DPT 3.xxx control value: "stop"/"break", "increase N"/"decrease
/// N" (also "up"/"down"), or signed shorthand like "+3"/"-3".
pub(in crate::protocol::dpt) fn parse_control3(s: &str) -> Option<DptPayload> {
    let lower = s.trim().to_ascii_lowercase();
    if lower == "stop" || lower == "break" {
        return Some(DptPayload::Control {
            step: false,
            step_code: 0,
        });
    }
    if let Some((word, rest)) = lower.split_once(char::is_whitespace) {
        let step = match word {
            "increase" | "up" => true,
            "decrease" | "down" => false,
            _ => return None,
        };
        let step_code: u8 = rest.trim().parse().ok()?;
        return (step_code <= 7).then_some(DptPayload::Control { step, step_code });
    }
    let n: i8 = lower.parse().ok()?;
    let step_code = n.unsigned_abs();
    (step_code <= 7).then_some(DptPayload::Control {
        step: n >= 0,
        step_code,
    })
}

/// A borrowed view of a DPT 3 control bit and step code.
#[derive(Debug, Clone, Copy)]
pub struct ControlView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> ControlView<'payload> {
    /// Returns the direction bit; its meaning depends on the DPT subtype.
    #[must_use]
    pub fn step(&self) -> bool {
        (self.0[0] & 0x08) != 0
    }
    /// Returns the encoded step size in the range 0–7.
    #[must_use]
    pub fn step_code(&self) -> u8 {
        self.0[0] & 0x07
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
