//! Relative colour controls built from DPT 3 dimming steps.
use super::{ControlDimming, DimmingDirection, DptType, DptValue, WriteValue};
use crate::error::{KnxError, ProtocolError, Result};
use std::ops::RangeInclusive;

fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "relative color".into(),
        details: "Invalid relative colour control".into(),
    }
    .into()
}
trait Component: Sized {
    fn raw(&self) -> (u8, bool);
    fn decode(raw: u8, valid: bool) -> Result<Self>;
    fn parse(value: u8) -> Result<Self>;
    fn display(&self) -> char;
}
impl Component for ControlDimming {
    fn raw(&self) -> (u8, bool) {
        ((u8::from(self.control()) << 3) | self.step_code(), true)
    }
    fn decode(raw: u8, _: bool) -> Result<Self> {
        let direction = if raw & 8 == 0 {
            DimmingDirection::Decrease
        } else {
            DimmingDirection::Increase
        };
        ControlDimming::try_new(direction, raw & 7)
    }
    fn parse(value: u8) -> Result<Self> {
        let raw = char::from(value).to_digit(16).ok_or_else(bad)? as u8;
        <Self as Component>::decode(raw, true)
    }
    fn display(&self) -> char {
        char::from_digit(u32::from(self.raw().0), 16).expect("nibble")
    }
}
impl Component for Option<ControlDimming> {
    fn raw(&self) -> (u8, bool) {
        self.as_ref().map_or((0, false), Component::raw)
    }
    fn decode(raw: u8, valid: bool) -> Result<Self> {
        if valid {
            Ok(Some(<ControlDimming as Component>::decode(raw, true)?))
        } else {
            Ok(None)
        }
    }
    fn parse(value: u8) -> Result<Self> {
        if value == b'-' {
            Ok(None)
        } else {
            Ok(Some(ControlDimming::parse(value)?))
        }
    }
    fn display(&self) -> char {
        self.as_ref().map_or('-', Component::display)
    }
}
macro_rules! relative {
    ($value:ident, $dpt:ident, $length:expr, $number:literal, $kind:literal, $masked:expr,
     $($field:ident: $ft:ty => $index:expr => $bit:expr),+) => {
        #[doc = concat!("Decoded channel controls for KNX datapoint ", $number, " (", $kind, ").")]
        ///
        /// The text representation lists channels in field order without separators.
        /// Each present control is one hexadecimal digit; `-` denotes an absent
        /// optional channel.
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $value {
            $(pub $field: $ft,)+
        }

        impl $value {
            pub(super) fn encode(&self) -> [u8; $length] {
                let mut raw = [0; $length];
                $(
                    let (v, valid) = self.$field.raw();
                    raw[$index] = v;
                    if $masked && valid {
                        raw[$length - 1] |= 1 << $bit;
                    }
                )+
                raw
            }

            pub(super) fn decode(raw: &[u8]) -> Result<Self> {
                Ok(Self {
                    $($field: <$ft as Component>::decode(
                        raw[$index],
                        !$masked || raw[$length - 1] & (1 << $bit) != 0,
                    )?,)+
                })
            }
        }

        impl std::fmt::Display for $value {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                $(write!(f, "{}", self.$field.display())?;)+
                Ok(())
            }
        }

        impl std::str::FromStr for $value {
            type Err = crate::error::KnxError;

            fn from_str(s: &str) -> Result<Self> {
                let mut bytes = s.bytes();
                let value = Self {
                    $($field: <$ft as Component>::parse(bytes.next().ok_or_else(bad)?)?,)+
                };
                if bytes.next().is_some() {
                    return Err(bad());
                }
                Ok(value)
            }
        }

        #[doc = concat!("Encoded KNX datapoint ", $number, " (", $kind, ").")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $dpt([u8; $length]);

        impl $dpt {
            /// Encode the channel controls.
            ///
            /// Only the low four bits of each control are encoded. Any higher
            /// bits retained by a control decoded from raw bytes are discarded.
            #[must_use]
            pub fn new(value: $value) -> Self {
                Self(value.encode())
            }

            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> $value {
                $value::decode(&self.0).expect("validated length")
            }
        }

        impl DptValue for $dpt {
            const DPT_NUMBER: &'static str = $number;
            const VALUE_TYPE: &'static str = $kind;
            const BYTE_LENGTH: usize = $length;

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

        impl WriteValue<$dpt> for $value {
            fn resolve(self, _: DptType) -> Result<$dpt> {
                Ok($dpt::new(self))
            }
        }
    };
}

pub(super) fn decode_payload(raw: &[u8], main: u16) -> Result<super::DptPayload> {
    use super::DptPayload;
    match main {
        250 => Ok(DptPayload::ColorTemperatureControl(
            ColorTemperatureControl::decode(raw)?,
        )),
        252 => Ok(DptPayload::RelativeControlRGBW(
            RelativeControlRGBW::decode(raw)?,
        )),
        253 => Ok(DptPayload::RelativeControlXYY(RelativeControlXYY::decode(
            raw,
        )?)),
        254 => Ok(DptPayload::RelativeControlRGB(RelativeControlRGB::decode(
            raw,
        )?)),
        _ => Err(bad()),
    }
}
pub(super) fn parse_payload(s: &str, main: u16) -> Result<super::DptPayload> {
    use super::DptPayload;
    match main {
        250 => s.parse().map(DptPayload::ColorTemperatureControl),
        252 => s.parse().map(DptPayload::RelativeControlRGBW),
        253 => s.parse().map(DptPayload::RelativeControlXYY),
        254 => s.parse().map(DptPayload::RelativeControlRGB),
        _ => Err(bad()),
    }
}
relative!(
    ColorTemperatureControl,
    DPTColorTemperatureControl,
    3,
    "250.600",
    "color_temperature_control",
    true,
    color_temperature:Option<ControlDimming> => 0 => 1,
    brightness:Option<ControlDimming> => 1 => 0
);
relative!(
    RelativeControlRGBW,
    DPTRelativeControlRGBW,
    5,
    "252.600",
    "relative_control_rgbw",
    true,
    red:Option<ControlDimming> => 0 => 3,
    green:Option<ControlDimming> => 1 => 2,
    blue:Option<ControlDimming> => 2 => 1,
    white:Option<ControlDimming> => 3 => 0
);
relative!(
    RelativeControlXYY,
    DPTRelativeControlXYY,
    4,
    "253.600",
    "relative_control_xyy",
    true,
    saturation:Option<ControlDimming> => 0 => 2,
    colour:Option<ControlDimming> => 1 => 1,
    brightness:Option<ControlDimming> => 2 => 0
);
relative!(
    RelativeControlRGB,
    DPTRelativeControlRGB,
    3,
    "254.600",
    "relative_control_rgb",
    false,
    red:ControlDimming => 0 => 0,
    green:ControlDimming => 1 => 0,
    blue:ControlDimming => 2 => 0
);

/// Borrowed view of a DPT 250, 252, 253, or 254 relative color payload.
#[derive(Debug, Clone, Copy)]
pub struct RelativeColorView<'payload> {
    pub(super) data: &'payload [u8],
    pub(super) main_type: u16,
}
impl<'payload> RelativeColorView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> super::DptPayload {
        decode_payload(self.data, self.main_type).expect("validated length")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::{ControlDimming, DPTRelativeControlRGBW, DptValue, RelativeControlRGBW};

    #[test]
    fn relative_color_constructor_encodes_channel_controls() {
        let value: RelativeControlRGBW = "a-1f".parse().unwrap();
        let encoded = DPTRelativeControlRGBW::new(value.clone());

        assert_eq!(encoded.value(), value);
        assert_eq!(encoded.as_bytes(), &[0x0a, 0, 0x01, 0x0f, 0x0b]);
    }

    #[test]
    fn relative_color_constructor_discards_reserved_control_bits() {
        let control = ControlDimming::from_bytes(&[0xf1]).unwrap();
        let value = RelativeControlRGBW {
            red: Some(control),
            green: None,
            blue: None,
            white: None,
        };

        let encoded = DPTRelativeControlRGBW::new(value);
        assert_eq!(encoded.value().red.unwrap().as_bytes(), &[0x01]);
    }
}
