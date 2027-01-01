//! DPT 238 scene configuration and DALI diagnostics.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::ops::RangeInclusive;

/// Scene number and enable flags for DPT 238.001.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SceneConfig {
    /// Scene number from 1 through 64.
    pub scene_number: u8,
    /// Whether the scene is active.
    pub scene_active: bool,
    /// Whether scene storage is enabled.
    pub storage_enabled: bool,
}
/// DALI device address and diagnostic flags for DPT 238.600.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DALIDiagnostics {
    /// DALI address from 0 through 63.
    pub address: u8,
    /// Lamp failure flag.
    pub lamp_failure: bool,
    /// Ballast failure flag.
    pub ballast_failure: bool,
}

fn error(number: &str, details: &str) -> KnxError {
    ProtocolError::DptError {
        dpt_type: number.into(),
        details: details.into(),
    }
    .into()
}
impl SceneConfig {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<u8> {
        if !(1..=64).contains(&self.scene_number) {
            return Err(error("238.001", "Scene number must be 1..=64"));
        }
        Ok((self.scene_number - 1)
            | (u8::from(!self.scene_active) << 6)
            | (u8::from(!self.storage_enabled) << 7))
    }
    pub(in crate::protocol::dpt) fn decode(raw: u8) -> Self {
        Self {
            scene_number: (raw & 63) + 1,
            scene_active: raw & 64 == 0,
            storage_enabled: raw & 128 == 0,
        }
    }
}
impl DALIDiagnostics {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<u8> {
        if self.address > 63 {
            return Err(error("238.600", "DALI address must be 0..=63"));
        }
        Ok(self.address
            | (u8::from(self.lamp_failure) << 6)
            | (u8::from(self.ballast_failure) << 7))
    }
    pub(in crate::protocol::dpt) fn decode(raw: u8) -> Self {
        Self {
            address: raw & 63,
            lamp_failure: raw & 64 != 0,
            ballast_failure: raw & 128 != 0,
        }
    }
}
macro_rules! text_value {
    ($type:ident, $number:literal, $a:ident, $b:ident, $c:ident) => {
        impl std::fmt::Display for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{},{},{}", self.$a, self.$b, self.$c)
            }
        }
        impl std::str::FromStr for $type {
            type Err = crate::error::KnxError;
            fn from_str(s: &str) -> Result<Self> {
                let bad = || error($number, "Expected number,flag,flag");
                let mut p = s.split(',').map(str::trim);
                let value = Self {
                    $a: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
                    $b: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
                    $c: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
                };
                if p.next().is_some() {
                    return Err(bad());
                }
                value.encode()?;
                Ok(value)
            }
        }
    };
}
text_value!(
    SceneConfig,
    "238.001",
    scene_number,
    scene_active,
    storage_enabled
);
text_value!(
    DALIDiagnostics,
    "238.600",
    address,
    lamp_failure,
    ballast_failure
);
macro_rules! datapoint {
    ($name:ident, $value:ty, $number:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, ".")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 1]);
        impl $name {
            ///
            /// # Errors
            ///
            /// Returns an error if the scene number or DALI address is outside the range for this subtype.
            pub fn try_new(value: $value) -> Result<Self> {
                Ok(Self([value.encode()?]))
            }
            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> $value {
                <$value>::decode(self.0[0])
            }
        }
        impl TryFrom<$value> for $name {
            type Error = crate::error::KnxError;

            fn try_from(value: $value) -> Result<Self> {
                Self::try_new(value)
            }
        }
        impl DptValue for $name {
            const DPT_NUMBER: &'static str = $number;
            const BYTE_LENGTH: usize = 1;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let [raw] = bytes else {
                    return Err(error($number, "Expected one byte"));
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
        impl WriteValue<$name> for $value {
            fn resolve(self, _: DptType) -> Result<$name> {
                $name::try_new(self)
            }
        }
    };
}
datapoint!(DPTSceneConfig, SceneConfig, "238.001");
datapoint!(DPTDALIDiagnostics, DALIDiagnostics, "238.600");

/// Borrowed view of a DPT 238.001 scene configuration payload.
#[derive(Debug, Clone, Copy)]
pub struct SceneConfigView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> SceneConfigView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> SceneConfig {
        SceneConfig::decode(self.0[0])
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Borrowed view of a DPT 238.600 DALI diagnostics payload.
#[derive(Debug, Clone, Copy)]
pub struct DALIDiagnosticsView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> DALIDiagnosticsView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> DALIDiagnostics {
        DALIDiagnostics::decode(self.0[0])
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    match dpt.main() {
        238 if dpt.sub_or_zero() == 1 => Ok(DptView::SceneConfig(SceneConfigView(bytes))),
        238 => Ok(DptView::DALIDiagnostics(DALIDiagnosticsView(bytes))),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match (dpt.main(), payload) {
        (238, DptPayload::SceneConfig(value)) if dpt.sub_or_zero() == 1 => {
            Ok(vec![value.encode()?])
        }
        (238, DptPayload::DALIDiagnostics(value)) if dpt.sub_or_zero() == 600 => {
            Ok(vec![value.encode()?])
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    match dpt.main() {
        238 if dpt.sub_or_zero() == 1 => s.parse().map(DptPayload::SceneConfig),
        238 => s.parse().map(DptPayload::DALIDiagnostics),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}
