//! DPT 222 and 275 room temperature setpoints and shifts.
//!
//! The value types format and parse comma-separated fields in comfort,
//! standby, economy, then building-protection order. The lowercase string
//! `none` represents an invalid or unavailable field. Parsing accepts numbers
//! without validating their wire range; the encoded types' constructors
//! perform that validation.
use super::{DptType, DptValue, WriteValue};
use crate::error::{ProtocolError, Result};
use std::ops::RangeInclusive;

/// Absolute comfort, standby, and economy setpoints for DPT 222.100.
///
/// Values are in degrees Celsius. Each must be finite and between -273 and
/// 670,433.28 inclusive when encoded. `None` represents the KNX invalid-data
/// marker `0x7fff` for that field. Encoded values may be rounded to the
/// nearest representable two-byte float.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomTemperatureSetpoints3 {
    pub comfort: Option<f64>,
    pub standby: Option<f64>,
    pub economy: Option<f64>,
}
/// Absolute setpoints including building protection for DPT 275.100.
///
/// Units, ranges, and invalid-data markers are the same as for
/// [`RoomTemperatureSetpoints3`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomTemperatureSetpoints4 {
    pub comfort: Option<f64>,
    pub standby: Option<f64>,
    pub economy: Option<f64>,
    pub building_protection: Option<f64>,
}

/// Temperature shifts for comfort, standby and economy.
///
/// This is distinct from absolute [`RoomTemperatureSetpoints3`]. `None`
/// represents the KNX invalid-data marker `0x7fff`. Shifts are in kelvin;
/// each must be finite and between -671,088.64 and 670,433.28 inclusive when
/// encoded. Encoding can round to the nearest representable two-byte float.
///
/// ```compile_fail
/// use knust::protocol::dpt::{DPTRoomTemperatureSetpointShifts3, RoomTemperatureSetpoints3};
/// let absolute = RoomTemperatureSetpoints3 { comfort: None, standby: None, economy: None };
/// let _ = DPTRoomTemperatureSetpointShifts3::try_new(absolute);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomTemperatureSetpointShifts3 {
    pub comfort: Option<f64>,
    pub standby: Option<f64>,
    pub economy: Option<f64>,
}

/// Temperature shifts including building protection for DPT 275.101.
///
/// Units, ranges, and invalid-data markers are the same as for
/// [`RoomTemperatureSetpointShifts3`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomTemperatureSetpointShifts4 {
    pub comfort: Option<f64>,
    pub standby: Option<f64>,
    pub economy: Option<f64>,
    pub building_protection: Option<f64>,
}

fn bad() -> crate::error::KnxError {
    ProtocolError::DptError {
        dpt_type: "setpoints".into(),
        details: "Expected comma-separated numbers or none".into(),
    }
    .into()
}
pub(super) fn pack(value: Option<f64>, sub: u16) -> Result<[u8; 2]> {
    let Some(value) = value else {
        return Ok([0x7f, 0xff]);
    };
    super::dpt9::validate_subtype(sub, value)?;
    let mut raw = [0; 2];
    super::dpt9::encode_2byte_float_to_bytes(value, &mut raw)?;
    super::dpt9::validate_subtype(sub, super::dpt9::decode_wire_f64(&raw))?;
    Ok(raw)
}
pub(super) fn unpack(raw: &[u8], sub: u16) -> Result<Option<f64>> {
    if raw == [0x7f, 0xff] {
        return Ok(None);
    }
    let value = super::dpt9::decode_wire_f64(raw);
    super::dpt9::validate_subtype(sub, value)?;
    Ok(Some(value))
}
fn parse_field(text: &str) -> Result<Option<f64>> {
    if text.trim() == "none" {
        Ok(None)
    } else {
        Ok(Some(text.trim().parse().map_err(|_| bad())?))
    }
}
fn print_field(value: Option<f64>) -> String {
    value.map_or_else(|| "none".into(), |v| v.to_string())
}
macro_rules! setpoints {
    ($type:ident, $count:expr, $($field:ident),+) => {
        impl $type {
            pub(super) fn encode(self, shift: bool) -> Result<Vec<u8>> {
                let mut raw = Vec::with_capacity($count * 2);
                $(raw.extend(pack(self.$field, if shift { 2 } else { 1 })?);)+
                Ok(raw)
            }
            pub(super) fn decode(raw: &[u8], shift: bool) -> Result<Self> {
                let mut fields = raw.chunks_exact(2);
                Ok(Self { $($field: unpack(fields.next().expect("validated length"), if shift { 2 } else { 1 })?,)+ })
            }
        }
        impl std::fmt::Display for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let parts = [$(print_field(self.$field)),+]; write!(f, "{}", parts.join(","))
            }
        }
        impl std::str::FromStr for $type {
            type Err = crate::error::KnxError;
            fn from_str(s: &str) -> Result<Self> {
                let mut parts = s.split(',');
                let value = Self { $($field: parse_field(parts.next().ok_or_else(bad)?)?,)+ };
                if parts.next().is_some() { return Err(bad()); } Ok(value)
            }
        }
    };
}
setpoints!(RoomTemperatureSetpoints3, 3, comfort, standby, economy);
setpoints!(RoomTemperatureSetpointShifts3, 3, comfort, standby, economy);
setpoints!(
    RoomTemperatureSetpoints4,
    4,
    comfort,
    standby,
    economy,
    building_protection
);

setpoints!(
    RoomTemperatureSetpointShifts4,
    4,
    comfort,
    standby,
    economy,
    building_protection
);

macro_rules! datapoint {
    ($name:ident, $value:ident, $length:expr, $shift:expr, $number:literal, $kind:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, " (", $kind, ").")]
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name([u8; $length]);
        impl $name {
            /// Encode the fields as KNX two-byte floats.
            ///
            /// Present values can be rounded; `None` becomes the invalid-data
            /// marker. Both input and rounded values must meet the subtype range.
            /// # Errors
            ///
            /// Returns an error if a specified setpoint is invalid for the datapoint subtype or cannot be
            /// represented as a KNX two-byte float.
            pub fn try_new(value: $value) -> Result<Self> {
                Ok(Self(value.encode($shift)?.try_into().expect("fixed size")))
            }
            /// Decode the stored wire values, including any rounding applied during encoding.
            #[must_use]
            pub fn value(&self) -> $value {
                $value::decode(&self.0, $shift).expect("validated fields")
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
            const VALUE_TYPE: &'static str = $kind;
            const BYTE_LENGTH: usize = $length;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let raw: [u8; $length] = bytes.try_into().map_err(|_| bad())?;
                $value::decode(&raw, $shift)?;
                Ok(Self(raw))
            }
            fn as_bytes(&self) -> &[u8] {
                &self.0
            }
            fn validate(&self) -> Result<()> {
                $value::decode(&self.0, $shift).map(|_| ())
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
datapoint!(
    DPTRoomTemperatureSetpoints3,
    RoomTemperatureSetpoints3,
    6,
    false,
    "222.100",
    "room_temperature_setpoints_3"
);
datapoint!(
    DPTRoomTemperatureSetpointShifts3,
    RoomTemperatureSetpointShifts3,
    6,
    true,
    "222.101",
    "room_temperature_setpoint_shifts_3"
);
datapoint!(
    DPTRoomTemperatureSetpoints4,
    RoomTemperatureSetpoints4,
    8,
    false,
    "275.100",
    "room_temperature_setpoints_4"
);
datapoint!(
    DPTRoomTemperatureSetpointShifts4,
    RoomTemperatureSetpointShifts4,
    8,
    true,
    "275.101",
    "room_temperature_setpoint_shifts_4"
);

macro_rules! setpoints_view {
    ($view:ident, $value:ident, $shift:literal) => {
        #[doc = concat!("Borrowed view of a ", stringify!($value), " payload.")]
        #[derive(Debug, Clone, Copy)]
        pub struct $view<'payload> {
            pub(super) data: &'payload [u8],
        }
        impl<'payload> $view<'payload> {
            /// Decode the validated payload.
            ///
            /// # Panics
            ///
            /// Panics if the stored bytes violate the view's validation invariant.
            #[must_use]
            pub fn value(&self) -> $value {
                $value::decode(self.data, $shift).expect("validated fields")
            }
            /// Return the original encoded payload without copying.
            #[must_use]
            pub fn raw(&self) -> &'payload [u8] {
                self.data
            }
        }
    };
}
setpoints_view!(Setpoints3View, RoomTemperatureSetpoints3, false);
setpoints_view!(Setpoints4View, RoomTemperatureSetpoints4, false);
setpoints_view!(SetpointShifts3View, RoomTemperatureSetpointShifts3, true);
setpoints_view!(SetpointShifts4View, RoomTemperatureSetpointShifts4, true);

#[cfg(test)]
mod conversion_tests {
    use super::{DPTRoomTemperatureSetpoints3, RoomTemperatureSetpoints3};

    #[test]
    fn setpoint_conversion_validates_fields() {
        let valid = RoomTemperatureSetpoints3 {
            comfort: Some(20.0),
            standby: None,
            economy: None,
        };
        assert_eq!(
            DPTRoomTemperatureSetpoints3::try_from(valid)
                .unwrap()
                .value(),
            valid
        );
        let invalid = RoomTemperatureSetpoints3 {
            comfort: Some(f64::NAN),
            ..valid
        };
        assert!(DPTRoomTemperatureSetpoints3::try_from(invalid).is_err());
    }
}
