//! DPT 9.xxx - 2-byte float values (true zero-copy)

use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::ops::RangeInclusive;

/// DPT 9.001 - Temperature (°C) - stores raw 2-byte representation
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Temperature([u8; 2]);

impl Temperature {
    /// Encode a value in the DPT 9 wire format.
    ///
    /// Encoding rounds to the nearest representable value. This constructor
    /// checks the wire range; call [`DptValue::validate`] to check the narrower
    /// DPT 9.001 temperature range as well.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value` is not finite or outside the DPT 9 wire range.
    pub fn try_new(value: f32) -> Result<Self> {
        let mut temp = Temperature([0, 0]);
        let value = if value.to_bits() == 670_433.28_f32.to_bits() {
            670_433.28
        } else if value.to_bits() == (-671_088.6_f32).to_bits() {
            -671_088.64
        } else {
            f64::from(value)
        };
        encode_2byte_float_to_bytes(value, &mut temp.0)?;
        Ok(temp)
    }

    /// Decode the stored wire value, which may differ from the input due to rounding.
    #[must_use]
    pub fn value(&self) -> f32 {
        decode_2byte_float_from_bytes(self.0)
    }
}

impl TryFrom<f32> for Temperature {
    type Error = KnxError;

    fn try_from(value: f32) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for Temperature {
    const DPT_NUMBER: &'static str = "9.001";
    const UNIT: Option<&'static str> = Some("°C");
    const HA_DEVICE_CLASS: Option<&'static str> = Some("temperature");
    const BYTE_LENGTH: usize = 2;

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
        if bytes == [0x7F, 0xFF] {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: "Reserved invalid-data value 0x7FFF".to_string(),
            }
            .into());
        }
        Ok(Temperature([bytes[0], bytes[1]]))
    }

    fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    fn validate(&self) -> Result<()> {
        let value = self.value();
        if !(-273.0..=670_433.28).contains(&value) {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!("Temperature {value} out of range [-273.0, 670433.28]"),
            }
            .into());
        }
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        -273.0..=670_433.28
    }
}

/// Encode a float as 2-byte KNX format directly to byte array
pub(in crate::protocol::dpt) fn encode_2byte_float_to_bytes(
    value: f64,
    bytes: &mut [u8; 2],
) -> Result<()> {
    if !(-671_088.64..=670_433.28).contains(&value) {
        return Err(ProtocolError::DptError {
            dpt_type: "9.xxx".to_string(),
            details: "Value outside finite DPT 9 range [-671088.64, 670433.28]".to_string(),
        }
        .into());
    }
    let mut mantissa = value * 100.0;
    let mut exponent = 0u16;
    while !(-2048.0..=2047.0).contains(&mantissa) {
        mantissa /= 2.0;
        exponent += 1;
    }
    let mantissa = mantissa.round_ties_even() as i16;
    let encoded = (u16::from(mantissa < 0) << 15) | (exponent << 11) | ((mantissa as u16) & 0x07FF);
    *bytes = encoded.to_be_bytes();
    Ok(())
}

/// Decode 2-byte KNX float format directly from byte array
fn decode_2byte_float_from_bytes(bytes: [u8; 2]) -> f32 {
    let raw = u16::from_be_bytes(bytes);

    let sign = (raw >> 15) & 1;
    let exponent = (raw >> 11) & 0x0F;
    let mut mantissa = i32::from(raw & 0x07FF);
    if sign == 1 {
        mantissa -= 2048;
    }

    ((mantissa << exponent) as f32) / 100.0
}

// Helper trait for aliases

// Python-style aliases

pub(in crate::protocol::dpt) fn subtype_min(sub: u16) -> f64 {
    match sub {
        1 => -273.0,
        4..=8 | 28..=30 => 0.0,
        27 => -459.6,
        _ => -671_088.64,
    }
}

pub(in crate::protocol::dpt) fn decode_wire_f64(bytes: &[u8]) -> f64 {
    let raw = u16::from_be_bytes([bytes[0], bytes[1]]);
    let mantissa = i32::from(raw & 0x07ff) - if raw & 0x8000 != 0 { 2048 } else { 0 };
    f64::from(mantissa << ((raw >> 11) & 15)) * 0.01
}

pub(in crate::protocol::dpt) fn validate_subtype(sub: u16, value: f64) -> Result<()> {
    let min = subtype_min(sub);
    if !(min..=670_433.28).contains(&value) {
        return Err(ProtocolError::DptError {
            dpt_type: format!("9.{sub:03}"),
            details: format!("Value {value} outside {min}..=670433.28"),
        }
        .into());
    }
    Ok(())
}

const fn subtype_number(text: &str) -> u16 {
    let bytes = text.as_bytes();
    let mut value = 0;
    let mut i = 0;
    while i < bytes.len() {
        value = value * 10 + (bytes[i] - b'0') as u16;
        i += 1;
    }
    value
}

macro_rules! dpt9_alias {
    (
        $name:ident, $main:literal, $sub:literal, $base:ty, $unit:expr, $ha_class:expr
    ) => {
        #[doc = concat!("DPT ", stringify!($main), ".", stringify!($sub), ".")]
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name($base);
        impl $name {
            /// Encode a subtype value as a two-byte KNX float.
            ///
            /// Values are rounded to the nearest representable wire value;
            /// the rounded value must also be within the subtype's range.
            ///
            /// # Errors
            ///
            /// Returns an error for non-finite or out-of-range values.
            pub fn try_new(value: f32) -> Result<Self> {
                let min = subtype_min(subtype_number(stringify!($sub)));
                if !value.is_finite() || value < min as f32 {
                    return Err(ProtocolError::DptError {
                        dpt_type: Self::DPT_NUMBER.into(),
                        details: "Value outside subtype range".into(),
                    }
                    .into());
                }
                let raw = <$base>::try_new(value)?;
                validate_subtype(
                    subtype_number(stringify!($sub)),
                    decode_wire_f64(raw.as_bytes()),
                )?;
                Ok(Self(raw))
            }
            /// Return the decoded wire value after rounding.
            #[must_use]
            pub fn value(&self) -> f32 {
                self.0.value()
            }
        }
        impl TryFrom<f32> for $name {
            type Error = crate::error::KnxError;
            fn try_from(value: f32) -> Result<Self> {
                Self::try_new(value)
            }
        }
        impl WriteValue<$name> for f32 {
            fn resolve(self, _: DptType) -> Result<$name> {
                $name::try_new(self)
            }
        }
        impl DptValue for $name {
            const DPT_NUMBER: &'static str = concat!(stringify!($main), ".", stringify!($sub));
            const UNIT: Option<&'static str> = $unit;
            const HA_DEVICE_CLASS: Option<&'static str> = $ha_class;
            const BYTE_LENGTH: usize = 2;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let value = <$base>::from_bytes(bytes)?;
                validate_subtype(
                    subtype_number(stringify!($sub)),
                    decode_wire_f64(value.as_bytes()),
                )?;
                Ok(Self(value))
            }
            fn as_bytes(&self) -> &[u8] {
                self.0.as_bytes()
            }
            fn validate(&self) -> Result<()> {
                validate_subtype(
                    subtype_number(stringify!($sub)),
                    decode_wire_f64(self.0.as_bytes()),
                )
            }
            fn value_range() -> RangeInclusive<f64> {
                subtype_min(subtype_number(stringify!($sub)))..=670_433.28
            }
        }
    };
}

dpt9_alias!(
    DPTTemperature,
    9,
    001,
    Temperature,
    Some("°C"),
    Some("temperature")
);
dpt9_alias!(
    DPTTemperatureDifference2Byte,
    9,
    002,
    Temperature,
    Some("K"),
    Some("temperature")
);
dpt9_alias!(DPTTemperatureA, 9, 003, Temperature, Some("K/h"), None);
dpt9_alias!(DPTLux, 9, 004, Temperature, Some("lx"), Some("illuminance"));
dpt9_alias!(DPTWsp, 9, 005, Temperature, Some("m/s"), Some("wind_speed"));
dpt9_alias!(
    DPTPressure2Byte,
    9,
    006,
    Temperature,
    Some("Pa"),
    Some("pressure")
);
dpt9_alias!(
    DPTHumidity,
    9,
    007,
    Temperature,
    Some("%"),
    Some("humidity")
);
dpt9_alias!(DPTPartsPerMillion, 9, 008, Temperature, Some("ppm"), None);
dpt9_alias!(DPTAirFlow, 9, 009, Temperature, Some("m³/h"), None);
dpt9_alias!(DPTTime1, 9, 010, Temperature, Some("s"), None);
dpt9_alias!(DPTTime2, 9, 011, Temperature, Some("ms"), None);
dpt9_alias!(DPTVoltage, 9, 020, Temperature, Some("mV"), Some("voltage"));
dpt9_alias!(DPTCurrent, 9, 021, Temperature, Some("mA"), Some("current"));
dpt9_alias!(DPTPowerDensity, 9, 022, Temperature, Some("W/m²"), None);
dpt9_alias!(DPTKelvinPerPercent, 9, 023, Temperature, Some("K/%"), None);
dpt9_alias!(
    DPTPower2Byte,
    9,
    024,
    Temperature,
    Some("kW"),
    Some("power")
);
dpt9_alias!(DPTVolumeFlow, 9, 025, Temperature, Some("L/h"), None);
dpt9_alias!(DPTRainAmount, 9, 026, Temperature, Some("L/m²"), None);
dpt9_alias!(
    DPTTemperatureF,
    9,
    027,
    Temperature,
    Some("°F"),
    Some("temperature")
);
dpt9_alias!(
    DPTWspKmh,
    9,
    028,
    Temperature,
    Some("km/h"),
    Some("wind_speed")
);
dpt9_alias!(DPTAbsoluteHumidity, 9, 029, Temperature, Some("g/m³"), None);
dpt9_alias!(
    DPTConcentrationUGM3,
    9,
    030,
    Temperature,
    Some("μg/m³"),
    None
);
dpt9_alias!(DPTEnthalpy, 9, 60000, Temperature, Some("H"), None);

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    if bytes == [0x7F, 0xFF] {
        return Err(ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details: "Reserved invalid-data value 0x7FFF".to_string(),
        }
        .into());
    }
    crate::protocol::dpt::numeric::float16::validate_subtype(
        dpt.sub_or_zero(),
        crate::protocol::dpt::numeric::float16::decode_wire_f64(bytes),
    )?;
    let raw = (u16::from(bytes[0]) << 8) | u16::from(bytes[1]);
    let m = raw & 0x07FF;
    let sign = raw & 0x8000 != 0;
    let e = (raw >> 11) & 0x0F;
    let view = Float2ByteView(bytes);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: mantissa={}, exp={}, sign={}, value={:.2} raw=[{:02X},{:02X}]",
        dpt.number_str(),
        m,
        e,
        if sign { "-" } else { "+" },
        view.as_f64(),
        bytes[0],
        bytes[1]
    );
    Ok(DptView::Float2Byte(view))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Float(v) => {
            crate::protocol::dpt::numeric::float16::validate_subtype(dpt.sub_or_zero(), *v)?;
            let mut bytes = [0; 2];
            crate::protocol::dpt::numeric::float16::encode_2byte_float_to_bytes(*v, &mut bytes)?;
            crate::protocol::dpt::numeric::float16::validate_subtype(
                dpt.sub_or_zero(),
                crate::protocol::dpt::numeric::float16::decode_wire_f64(&bytes),
            )?;
            Ok(bytes.to_vec())
        }
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(dpt: DptType, s: &str) -> Result<DptPayload> {
    const MIN: f64 = -671_088.64;
    const MAX: f64 = 670_433.28;
    let bad = |details: String| -> KnxError {
        ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details,
        }
        .into()
    };
    let value = crate::protocol::dpt::parse::parse_number(s, dpt)
        .ok_or_else(|| bad(format!("cannot parse {s:?} as a number")))?;
    if !(MIN..=MAX).contains(&value) {
        return Err(bad(format!("{value} out of range {MIN}..={MAX}")));
    }
    Ok(DptPayload::Float(value))
}

/// A borrowed view of a KNX two-byte floating-point value.
#[derive(Debug, Clone, Copy)]
pub struct Float2ByteView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> Float2ByteView<'payload> {
    /// Decode the floating-point value as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        let b = self.0;
        let raw = (u16::from(b[0]) << 8) | u16::from(b[1]);
        let m = raw & 0x07FF;
        let m = if raw & 0x8000 != 0 {
            (m as i16) - 2048
        } else {
            m as i16
        };
        let e = u32::from((raw >> 11) & 0x0F);
        0.01 * f64::from(m) * f64::from(1u32 << e)
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
