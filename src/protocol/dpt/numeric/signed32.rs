//! DPT 13.xxx - Signed 32-bit values

use crate::error::{ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 13.001 - Value 4 Byte Signed
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Value4ByteSigned {
    data: [u8; 4],
}

impl Value4ByteSigned {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i32) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i32 {
        i32::from_be_bytes(self.data)
    }
}

impl From<i32> for Value4ByteSigned {
    fn from(value: i32) -> Self {
        Self::new(value)
    }
}

impl DptValue for Value4ByteSigned {
    const DPT_NUMBER: &'static str = "13.001";
    const BYTE_LENGTH: usize = 4;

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
        Ok(Self {
            data: [bytes[0], bytes[1], bytes[2], bytes[3]],
        })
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
        -2_147_483_648.0..=2_147_483_647.0
    }
}

/// DPT 13.010 - Active Energy (Wh)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActiveEnergy {
    data: [u8; 4],
}

impl ActiveEnergy {
    /// Create a datapoint from its value.
    #[must_use]
    pub fn new(value: i32) -> Self {
        Self {
            data: value.to_be_bytes(),
        }
    }

    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> i32 {
        i32::from_be_bytes(self.data)
    }
}

impl From<i32> for ActiveEnergy {
    fn from(value: i32) -> Self {
        Self::new(value)
    }
}

impl DptValue for ActiveEnergy {
    const DPT_NUMBER: &'static str = "13.010";
    const UNIT: Option<&'static str> = Some("Wh");
    const HA_DEVICE_CLASS: Option<&'static str> = Some("energy");
    const BYTE_LENGTH: usize = 4;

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
        Ok(Self {
            data: [bytes[0], bytes[1], bytes[2], bytes[3]],
        })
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
        -2_147_483_648.0..=2_147_483_647.0
    }
}

// Helper trait for aliases
use crate::protocol::dpt::DptInnerType;

impl DptInnerType for Value4ByteSigned {
    type InnerType = i32;
    fn try_new(value: i32) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> i32 {
        self.value()
    }
}

impl DptInnerType for ActiveEnergy {
    type InnerType = i32;
    fn try_new(value: i32) -> Result<Self> {
        Ok(Self::new(value))
    }
    fn into_inner(self) -> i32 {
        self.value()
    }
}

// Python-style aliases
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

dpt_alias!(
    DPTValue4Count,
    13,
    001,
    Value4ByteSigned,
    Some("counter pulses"),
    None
);
dpt_alias!(
    DPTFlowRateM3H,
    13,
    002,
    Value4ByteSigned,
    Some("m³/h"),
    None
);
dpt_alias!(
    DPTActiveEnergy,
    13,
    010,
    ActiveEnergy,
    Some("Wh"),
    Some("energy")
);
dpt_alias!(
    DPTApparantEnergy,
    13,
    011,
    Value4ByteSigned,
    Some("VAh"),
    None
);
dpt_alias!(
    DPTReactiveEnergy,
    13,
    012,
    Value4ByteSigned,
    Some("VARh"),
    None
);
dpt_alias!(
    DPTActiveEnergykWh,
    13,
    013,
    Value4ByteSigned,
    Some("kWh"),
    Some("energy")
);
dpt_alias!(
    DPTApparantEnergykVAh,
    13,
    014,
    Value4ByteSigned,
    Some("kVAh"),
    None
);
dpt_alias!(
    DPTReactiveEnergykVARh,
    13,
    015,
    Value4ByteSigned,
    Some("kVARh"),
    None
);
dpt_alias!(
    DPTActiveEnergyMWh,
    13,
    016,
    Value4ByteSigned,
    Some("MWh"),
    Some("energy")
);
dpt_alias!(
    DPTLongDeltaTimeSec,
    13,
    100,
    Value4ByteSigned,
    Some("s"),
    None
);
dpt_alias!(
    DPTDeltaVolumeLiquidLitre,
    13,
    1200,
    Value4ByteSigned,
    Some("L"),
    None
);
dpt_alias!(
    DPTDeltaVolumeM3,
    13,
    1201,
    Value4ByteSigned,
    Some("m³"),
    None
);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let val = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        val,
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3]
    );
    Ok(DptView::I32(I32View(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::SignedInt(v) => Ok(i32::try_from(*v)
            .map_err(|_| crate::protocol::dpt::dpt_type::invalid_numeric_value(dpt, *v))?
            .to_be_bytes()
            .to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form; numeric types share one parser.
pub(in crate::protocol::dpt) fn parse(
    dpt: crate::protocol::dpt::DptType,
    s: &str,
) -> crate::error::Result<crate::protocol::dpt::DptPayload> {
    super::parse(dpt, s)
}

/// A borrowed view of a signed, big-endian four-byte value.
#[derive(Debug, Clone, Copy)]
pub struct I32View<'payload>(pub(crate) &'payload [u8]);
impl<'payload> I32View<'payload> {
    /// Return the decoded integer.
    #[must_use]
    pub fn value(&self) -> i32 {
        i32::from_be_bytes([self.0[0], self.0[1], self.0[2], self.0[3]])
    }
    /// Return the decoded integer as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        f64::from(self.value())
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
