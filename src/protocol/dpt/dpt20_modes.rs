//! KNX heating/cooling mode datapoints.

use super::{DptType, DptValue, WriteValue};
use crate::error::{ProtocolError, Result};
use std::ops::RangeInclusive;

macro_rules! mode {
    ($name:ident, $number:literal, $kind:literal, $max:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, " (", $kind, ").")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 1]);

        impl $name {
            /// Construct a mode from its KNX value.
            ///
            /// # Errors
            ///
            /// Returns an error if the mode value is reserved for this datapoint subtype.
            pub fn try_new(value: u8) -> Result<Self> {
                if value > $max {
                    return Err(ProtocolError::DptError {
                        dpt_type: $number.to_string(),
                        details: format!("Reserved mode value {value}"),
                    }
                    .into());
                }
                Ok(Self([value]))
            }

            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> u8 {
                self.0[0]
            }
        }

        impl TryFrom<u8> for $name {
            type Error = crate::error::KnxError;

            fn try_from(value: u8) -> Result<Self> {
                Self::try_new(value)
            }
        }

        impl DptValue for $name {
            const DPT_NUMBER: &'static str = $number;
            const VALUE_TYPE: &'static str = $kind;
            const BYTE_LENGTH: usize = 1;

            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let [value] = bytes else {
                    return Err(ProtocolError::DptError {
                        dpt_type: $number.to_string(),
                        details: format!("Expected one byte, got {}", bytes.len()),
                    }
                    .into());
                };
                Self::try_new(*value)
            }
            fn as_bytes(&self) -> &[u8] {
                &self.0
            }
            fn validate(&self) -> Result<()> {
                Self::try_new(self.0[0]).map(|_| ())
            }
            fn value_range() -> RangeInclusive<f64> {
                0.0..=f64::from($max)
            }
        }

        impl WriteValue<$name> for u8 {
            fn resolve(self, _dpt: DptType) -> Result<$name> {
                $name::try_new(self)
            }
        }
    };
}

mode!(DPTChangeoverMode, "20.107", "changeover_mode", 2);
mode!(DPTEnableHCStage, "20.116", "enable_hc_stage", 3);
