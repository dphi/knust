//! DPT 3.xxx - Control values (4-bit)

use super::DptValue;
use crate::error::{ProtocolError, Result};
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
    const VALUE_TYPE: &'static str = "control_dimming";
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
        Ok(Self { data: [bytes[0]] })
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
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
    const VALUE_TYPE: &'static str = "control_blinds";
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
        Ok(Self { data: [bytes[0]] })
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=15.0
    }
}
