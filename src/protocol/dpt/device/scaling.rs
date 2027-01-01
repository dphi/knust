//! DPT 225 scaling speed and step time.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::ops::RangeInclusive;

fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "225".into(),
        details: "Invalid time period or percentage".into(),
    }
    .into()
}

macro_rules! scaling_value {
    ($name:ident, $resolution:literal, $description:literal) => {
        #[doc = $description]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name {
            /// Time period; the wire resolution depends on the DPT subtype.
            pub time_period: u32,
            /// Scaling percentage; writes accept values from 1 through 100.
            pub percent: u8,
        }
        impl $name {
            pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 3]> {
                let ticks = self.time_period / $resolution;
                if ticks == 0 || ticks > u16::MAX.into() || !(1..=100).contains(&self.percent) {
                    return Err(bad());
                }
                let b = (ticks as u16).to_be_bytes();
                let percent = (f64::from(self.percent) / 100.0 * 255.0).round_ties_even() as u8;
                Ok([b[0], b[1], percent])
            }
            pub(in crate::protocol::dpt) fn decode(raw: [u8; 3]) -> Self {
                Self {
                    time_period: u32::from(u16::from_be_bytes([raw[0], raw[1]])) * $resolution,
                    percent: (f64::from(raw[2]) / 255.0 * 100.0).round_ties_even() as u8,
                }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{},{}", self.time_period, self.percent)
            }
        }
        impl std::str::FromStr for $name {
            type Err = crate::error::KnxError;
            fn from_str(s: &str) -> Result<Self> {
                let (time, percent) = s.split_once(',').ok_or_else(bad)?;
                Ok(Self {
                    time_period: time.trim().parse().map_err(|_| bad())?,
                    percent: percent.trim().parse().map_err(|_| bad())?,
                })
            }
        }
    };
}
scaling_value!(ScalingSpeed, 100, "Scaling-speed value for DPT 225.001.");
scaling_value!(
    ScalingStepTime,
    1,
    "Scaling-step-time value for DPT 225.002."
);

macro_rules! scaling_time {
    ($name:ident,$value:ident,$number:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, ".")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 3]);
        impl $name {
            ///
            /// # Errors
            ///
            /// Returns an error if the time period cannot be represented as a nonzero number of subtype
            /// ticks, or the percentage is outside 1..=100.
            pub fn try_new(value: $value) -> Result<Self> {
                Ok(Self(value.encode()?))
            }
            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> $value {
                $value::decode(self.0)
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
            const BYTE_LENGTH: usize = 3;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                Ok(Self(bytes.try_into().map_err(|_| bad())?))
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
scaling_time!(DPTScalingSpeed, ScalingSpeed, "225.001");
scaling_time!(DPTScalingStepTime, ScalingStepTime, "225.002");

macro_rules! scaling_view {
    ($name:ident, $value:ident) => {
        /// A borrowed, decoded DPT 225 payload.
        #[derive(Debug, Clone, Copy)]
        pub struct $name<'payload> {
            pub(in crate::protocol::dpt) data: &'payload [u8],
        }
        impl<'payload> $name<'payload> {
            /// Decode the payload into its subtype-specific value.
            #[must_use]
            pub fn value(&self) -> $value {
                $value::decode([self.data[0], self.data[1], self.data[2]])
            }
            /// Return the original encoded payload bytes.
            #[must_use]
            pub fn raw(&self) -> &'payload [u8] {
                self.data
            }
        }
    };
}
scaling_view!(ScalingSpeedView, ScalingSpeed);
scaling_view!(ScalingStepTimeView, ScalingStepTime);

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    match dpt.main() {
        225 if dpt.sub_or_zero() == 1 => {
            Ok(DptView::ScalingSpeed(ScalingSpeedView { data: bytes }))
        }
        225 => Ok(DptView::ScalingStepTime(ScalingStepTimeView {
            data: bytes,
        })),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match (dpt.main(), payload) {
        (225, DptPayload::ScalingSpeed(value)) if dpt.sub_or_zero() == 1 => {
            Ok(value.encode()?.to_vec())
        }
        (225, DptPayload::ScalingStepTime(value)) if dpt.sub_or_zero() == 2 => {
            Ok(value.encode()?.to_vec())
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    match dpt.main() {
        225 if dpt.sub_or_zero() == 1 => s.parse().map(DptPayload::ScalingSpeed),
        225 => s.parse().map(DptPayload::ScalingStepTime),
        _ => Err(crate::protocol::dpt::dpt_type::unsupported_main(dpt)),
    }
}
