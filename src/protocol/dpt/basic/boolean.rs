//! DPT 1.xxx - Boolean values (true zero-copy)

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 1.001 - Switch (Boolean) - stores raw byte
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Switch([u8; 1]);

impl Switch {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: bool) -> Self {
        Self([u8::from(value)])
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> bool {
        (self.0[0] & 0x01) != 0
    }
}

impl From<bool> for Switch {
    fn from(value: bool) -> Self {
        Self::new(value)
    }
}

impl DptValue for Switch {
    const DPT_NUMBER: &'static str = "1.001";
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
        let value = Switch([bytes[0]]);
        value.validate()?;
        Ok(value)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn validate(&self) -> Result<()> {
        if self.0[0] > 1 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Invalid binary value: expected 0 or 1, got {}", self.0[0]),
            }
            .into());
        }
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=1.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Switch {
    type InnerType = bool;
    fn try_new(value: bool) -> Result<Self> {
        Ok(Switch::new(value))
    }
    fn into_inner(self) -> bool {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::error::KnxError;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTSwitch, 1, 001, Switch, None, None);
dpt_alias!(DPTBool, 1, 002, Switch, None, None);
dpt_alias!(DPTEnable, 1, 003, Switch, None, None);
dpt_alias!(DPTRamp, 1, 004, Switch, None, None);
dpt_alias!(DPTAlarm, 1, 005, Switch, None, None);
dpt_alias!(DPTBinaryValue, 1, 006, Switch, None, None);
dpt_alias!(DPTStep, 1, 007, Switch, None, None);
dpt_alias!(DPTUpDown, 1, 008, Switch, None, None);
dpt_alias!(DPTOpenClose, 1, 009, Switch, None, None);
dpt_alias!(DPTStart, 1, 010, Switch, None, None);
dpt_alias!(DPTState, 1, 011, Switch, None, None);
dpt_alias!(DPTInvert, 1, 012, Switch, None, None);
dpt_alias!(DPTDimSendStyle, 1, 013, Switch, None, None);
dpt_alias!(DPTInputSource, 1, 014, Switch, None, None);
dpt_alias!(DPTReset, 1, 015, Switch, None, None);
dpt_alias!(DPTAck, 1, 016, Switch, None, None);
dpt_alias!(DPTTrigger, 1, 017, Switch, None, None);
dpt_alias!(DPTOccupancy, 1, 018, Switch, None, None);
dpt_alias!(DPTWindowDoor, 1, 019, Switch, None, None);
dpt_alias!(DPTLogicalFunction, 1, 021, Switch, None, None);
dpt_alias!(DPTSceneAB, 1, 022, Switch, None, None);
dpt_alias!(DPTShutterBlindsMode, 1, 023, Switch, None, None);
dpt_alias!(DPTDayNight, 1, 024, Switch, None, None);
dpt_alias!(DPTHeatCool, 1, 100, Switch, None, None);
dpt_alias!(DPTConsumerProducer, 1, 1200, Switch, None, None);
dpt_alias!(DPTEnergyDirection, 1, 1201, Switch, None, None);

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    if bytes[0] > 1 {
        return Err(ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details: format!("Invalid binary value: expected 0 or 1, got {}", bytes[0]),
        }
        .into());
    }
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: bit={} raw=[{:02X}]",
        dpt.number_str(),
        bytes[0] & 0x01,
        bytes[0]
    );
    Ok(DptView::Bool(BoolView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Bool(v) => Ok(vec![u8::from(*v)]),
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
    crate::protocol::dpt::parse::parse_bool(s, dpt)
        .map(DptPayload::Bool)
        .ok_or_else(|| bad(format!("cannot parse {s:?} as a boolean")))
}

/// A borrowed view of the low-bit boolean used by DPT 1.
#[derive(Debug, Clone, Copy)]
pub struct BoolView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> BoolView<'payload> {
    /// Return the value encoded in the low bit.
    #[must_use]
    pub fn value(&self) -> bool {
        (self.0[0] & 0x01) != 0
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
