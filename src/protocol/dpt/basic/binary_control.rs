//! DPT 2.xxx - 2-bit control values (control bit + value bit)

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// Whether the control bit in a two-bit DPT is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ControlBit {
    /// The control bit is clear.
    Inactive,
    /// The control bit is set.
    Active,
}

/// The control and value bits of a two-bit datapoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BinaryControlValue {
    /// Whether the control bit is set.
    pub control: ControlBit,
    /// The datapoint's value bit.
    pub value: bool,
}

/// DPT 2.001 - Switch Control (base type; other DPT 2.xxx numbers alias this)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BinaryControl([u8; 1]);

impl BinaryControl {
    /// Create a datapoint from its control bit and value.
    #[must_use]
    pub fn new(control: ControlBit, value: bool) -> Self {
        let control = matches!(control, ControlBit::Active);
        Self([(u8::from(control) << 1) | u8::from(value)])
    }

    /// Return whether the control bit is active.
    #[must_use]
    pub fn control(&self) -> ControlBit {
        if self.0[0] & 0x02 == 0 {
            ControlBit::Inactive
        } else {
            ControlBit::Active
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> bool {
        (self.0[0] & 0x01) != 0
    }
}

impl DptValue for BinaryControl {
    const DPT_NUMBER: &'static str = "2.001";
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
        let value = Self([bytes[0]]);
        value.validate()?;
        Ok(value)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn validate(&self) -> Result<()> {
        if self.0[0] > 0x03 {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!(
                    "Invalid 2-bit control value: expected 0-3, got {}",
                    self.0[0]
                ),
            }
            .into());
        }
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        0.0..=3.0
    }
}

use crate::protocol::dpt::DptInnerType;

impl DptInnerType for BinaryControl {
    type InnerType = BinaryControlValue;
    fn try_new(value: BinaryControlValue) -> Result<Self> {
        Ok(BinaryControl::new(value.control, value.value))
    }
    fn into_inner(self) -> BinaryControlValue {
        BinaryControlValue {
            control: self.control(),
            value: self.value(),
        }
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::error::KnxError;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(DPTSwitchControl, 2, 001, BinaryControl, None, None);
dpt_alias!(DPTBoolControl, 2, 002, BinaryControl, None, None);
dpt_alias!(DPTEnableControl, 2, 003, BinaryControl, None, None);
dpt_alias!(DPTRampControl, 2, 004, BinaryControl, None, None);
dpt_alias!(DPTAlarmControl, 2, 005, BinaryControl, None, None);
dpt_alias!(DPTBinaryValueControl, 2, 006, BinaryControl, None, None);
dpt_alias!(DPTStepControl, 2, 007, BinaryControl, None, None);
dpt_alias!(DPTDirection1Control, 2, 008, BinaryControl, None, None);
dpt_alias!(DPTDirection2Control, 2, 009, BinaryControl, None, None);
dpt_alias!(DPTStartControl, 2, 010, BinaryControl, None, None);
dpt_alias!(DPTStateControl, 2, 011, BinaryControl, None, None);
dpt_alias!(DPTInvertControl, 2, 012, BinaryControl, None, None);

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    if bytes[0] > 3 {
        return Err(ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details: format!(
                "Invalid 2-bit control value: expected 0-3, got {}",
                bytes[0]
            ),
        }
        .into());
    }
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: control={} value={} raw=[{:02X}]",
        dpt.number_str(),
        (bytes[0] & 0x02) != 0,
        bytes[0] & 0x01,
        bytes[0]
    );
    Ok(DptView::Control2(Control2View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::BinaryControl { control, value } => {
            Ok(vec![(if *control { 0x02 } else { 0 }) | u8::from(*value)])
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
    let value = crate::protocol::dpt::parse::parse_bool(
        s,
        crate::protocol::dpt::view::control2_underlying(dpt),
    )
    .ok_or_else(|| bad(format!("cannot parse {s:?} as a boolean")))?;
    Ok(DptPayload::BinaryControl {
        control: true,
        value,
    })
}

/// A borrowed view of the control and value bits used by DPT 2.
#[derive(Debug, Clone, Copy)]
pub struct Control2View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> Control2View<'payload> {
    /// Return the control bit.
    #[must_use]
    pub fn control(&self) -> bool {
        (self.0[0] & 0x02) != 0
    }
    /// Return the value bit.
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
