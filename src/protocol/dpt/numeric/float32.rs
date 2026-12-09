//! DPT 14.xxx - 4-byte float values

use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::DptValue;
use std::ops::RangeInclusive;

/// DPT 14.000 - 4-byte IEEE 754 float base type (m/s²).
///
/// [`Self::try_new`] rejects non-finite values, while decoding raw bytes
/// preserves their bit pattern, including NaN and infinity. Use
/// [`DptValue::validate`] to check a decoded value before sending it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dpt14Float {
    data: [u8; 4],
}

impl Dpt14Float {
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `value` is not finite (NaN or infinite).
    pub fn try_new(value: f32) -> Result<Self> {
        if !value.is_finite() {
            return Err(ProtocolError::DptError {
                dpt_type: "14.000".to_string(),
                details: "Value must be finite".to_string(),
            }
            .into());
        }
        Ok(Self {
            data: value.to_be_bytes(),
        })
    }

    /// Return the decoded IEEE 754 value, including any non-finite value.
    #[must_use]
    pub fn value(&self) -> f32 {
        f32::from_be_bytes(self.data)
    }
}

impl TryFrom<f32> for Dpt14Float {
    type Error = KnxError;

    fn try_from(value: f32) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for Dpt14Float {
    const DPT_NUMBER: &'static str = "14.000";
    const UNIT: Option<&'static str> = Some("m/s²");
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

    fn validate(&self) -> Result<()> {
        if !self.value().is_finite() {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: "Value must be finite".to_string(),
            }
            .into());
        }
        Ok(())
    }

    fn value_range() -> RangeInclusive<f64> {
        f64::from(f32::MIN)..=f64::from(f32::MAX)
    }
}

// Python-style aliases - Adding most commonly used DPT 14 types
use crate::dpt_alias;
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptInnerType;
use crate::protocol::dpt::{DptPayload, DptType, DptView};

impl DptInnerType for Dpt14Float {
    type InnerType = f32;
    fn try_new(value: f32) -> Result<Self> {
        Ok(Self {
            data: value.to_be_bytes(),
        })
    }
    fn into_inner(self) -> f32 {
        self.value()
    }
}

dpt_alias!(DPTAcceleration, 14, 000, Dpt14Float, Some("m/s²"), None);
dpt_alias!(
    DPTAccelerationAngular,
    14,
    001,
    Dpt14Float,
    Some("rad/s²"),
    None
);
dpt_alias!(
    DPTActivationEnergy,
    14,
    002,
    Dpt14Float,
    Some("J/mol"),
    None
);
dpt_alias!(DPTActivity, 14, 003, Dpt14Float, Some("s⁻¹"), None);
dpt_alias!(DPTMol, 14, 004, Dpt14Float, Some("mol"), None);
dpt_alias!(DPTAmplitude, 14, 005, Dpt14Float, None, None);
dpt_alias!(DPTAngleRad, 14, 006, Dpt14Float, Some("rad"), None);
dpt_alias!(DPTAngleDeg, 14, 007, Dpt14Float, Some("°"), None);
dpt_alias!(DPTAngularMomentum, 14, 008, Dpt14Float, Some("J s"), None);
dpt_alias!(DPTAngularVelocity, 14, 009, Dpt14Float, Some("rad/s"), None);
dpt_alias!(DPTArea, 14, 010, Dpt14Float, Some("m²"), None);
dpt_alias!(DPTCapacitance, 14, 011, Dpt14Float, Some("F"), None);
dpt_alias!(
    DPTChargeDensitySurface,
    14,
    012,
    Dpt14Float,
    Some("C/m²"),
    None
);
dpt_alias!(
    DPTChargeDensityVolume,
    14,
    013,
    Dpt14Float,
    Some("C/m³"),
    None
);
dpt_alias!(DPTCompressibility, 14, 014, Dpt14Float, Some("m²/N"), None);
dpt_alias!(DPTConductance, 14, 015, Dpt14Float, Some("S"), None);
dpt_alias!(
    DPTElectricalConductivity,
    14,
    016,
    Dpt14Float,
    Some("S/m"),
    None
);
dpt_alias!(DPTDensity, 14, 017, Dpt14Float, Some("kg/m³"), None);
dpt_alias!(DPTElectricCharge, 14, 018, Dpt14Float, Some("C"), None);
dpt_alias!(
    DPTElectricCurrent,
    14,
    019,
    Dpt14Float,
    Some("A"),
    Some("current")
);
dpt_alias!(
    DPTElectricCurrentDensity,
    14,
    020,
    Dpt14Float,
    Some("A/m²"),
    None
);
dpt_alias!(
    DPTElectricDipoleMoment,
    14,
    021,
    Dpt14Float,
    Some("C m"),
    None
);
dpt_alias!(
    DPTElectricDisplacement,
    14,
    022,
    Dpt14Float,
    Some("C/m²"),
    None
);
dpt_alias!(
    DPTElectricFieldStrength,
    14,
    023,
    Dpt14Float,
    Some("V/m"),
    None
);
dpt_alias!(DPTElectricFlux, 14, 024, Dpt14Float, Some("c"), None);
dpt_alias!(
    DPTElectricFluxDensity,
    14,
    025,
    Dpt14Float,
    Some("C/m²"),
    None
);
dpt_alias!(
    DPTElectricPolarization,
    14,
    026,
    Dpt14Float,
    Some("C/m²"),
    None
);
dpt_alias!(DPTElectricPotential, 14, 027, Dpt14Float, Some("V"), None);
dpt_alias!(
    DPTElectricPotentialDifference,
    14,
    028,
    Dpt14Float,
    Some("V"),
    None
);
dpt_alias!(
    DPTElectromagneticMoment,
    14,
    029,
    Dpt14Float,
    Some("A m²"),
    None
);
dpt_alias!(DPTElectromotiveForce, 14, 030, Dpt14Float, Some("V"), None);
dpt_alias!(DPTEnergy, 14, 031, Dpt14Float, Some("J"), None);
dpt_alias!(DPTForce, 14, 032, Dpt14Float, Some("N"), None);
dpt_alias!(
    DPTFrequency,
    14,
    033,
    Dpt14Float,
    Some("Hz"),
    Some("frequency")
);
dpt_alias!(
    DPTAngularFrequency,
    14,
    034,
    Dpt14Float,
    Some("rad/s"),
    None
);
dpt_alias!(DPTHeatCapacity, 14, 035, Dpt14Float, Some("J/K"), None);
dpt_alias!(DPTHeatFlowRate, 14, 036, Dpt14Float, Some("W"), None);
dpt_alias!(DPTHeatQuantity, 14, 037, Dpt14Float, Some("J"), None);
dpt_alias!(DPTImpedance, 14, 038, Dpt14Float, Some("Ω"), None);
dpt_alias!(DPTLength, 14, 039, Dpt14Float, Some("m"), Some("distance"));
dpt_alias!(DPTLightQuantity, 14, 040, Dpt14Float, Some("lm s"), None);
dpt_alias!(DPTLuminance, 14, 041, Dpt14Float, Some("cd/m²"), None);
dpt_alias!(DPTLuminousFlux, 14, 042, Dpt14Float, Some("lm"), None);
dpt_alias!(DPTLuminousIntensity, 14, 043, Dpt14Float, Some("cd"), None);
dpt_alias!(
    DPTMagneticFieldStrength,
    14,
    044,
    Dpt14Float,
    Some("A/m"),
    None
);
dpt_alias!(DPTMagneticFlux, 14, 045, Dpt14Float, Some("Wb"), None);
dpt_alias!(DPTMagneticFluxDensity, 14, 046, Dpt14Float, Some("T"), None);
dpt_alias!(DPTMagneticMoment, 14, 047, Dpt14Float, Some("A m²"), None);
dpt_alias!(
    DPTMagneticPolarization,
    14,
    048,
    Dpt14Float,
    Some("T"),
    None
);
dpt_alias!(DPTMagnetization, 14, 049, Dpt14Float, Some("A/m"), None);
dpt_alias!(DPTMagnetomotiveForce, 14, 050, Dpt14Float, Some("A"), None);
dpt_alias!(DPTMass, 14, 051, Dpt14Float, Some("kg"), Some("weight"));
dpt_alias!(DPTMassFlux, 14, 052, Dpt14Float, Some("kg/s"), None);
dpt_alias!(DPTMomentum, 14, 053, Dpt14Float, Some("N/s"), None);
dpt_alias!(DPTPhaseAngleRad, 14, 054, Dpt14Float, Some("rad"), None);
dpt_alias!(DPTPhaseAngleDeg, 14, 055, Dpt14Float, Some("°"), None);
dpt_alias!(DPTPower, 14, 056, Dpt14Float, Some("W"), Some("power"));
dpt_alias!(
    DPTPowerFactor,
    14,
    057,
    Dpt14Float,
    None,
    Some("power_factor")
);
dpt_alias!(
    DPTPressure,
    14,
    058,
    Dpt14Float,
    Some("Pa"),
    Some("pressure")
);
dpt_alias!(DPTReactance, 14, 059, Dpt14Float, Some("Ω"), None);
dpt_alias!(DPTResistance, 14, 060, Dpt14Float, Some("Ω"), None);
dpt_alias!(DPTResistivity, 14, 061, Dpt14Float, Some("Ωm"), None);
dpt_alias!(DPTSelfInductance, 14, 062, Dpt14Float, Some("H"), None);
dpt_alias!(DPTSolidAngle, 14, 063, Dpt14Float, Some("sr"), None);
dpt_alias!(DPTSoundIntensity, 14, 064, Dpt14Float, Some("W/m²"), None);
dpt_alias!(DPTSpeed, 14, 065, Dpt14Float, Some("m/s"), Some("speed"));
dpt_alias!(DPTStress, 14, 066, Dpt14Float, Some("Pa"), None);
dpt_alias!(DPTSurfaceTension, 14, 067, Dpt14Float, Some("N/m"), None);
dpt_alias!(DPTCommonTemperature, 14, 068, Dpt14Float, Some("°C"), None);
dpt_alias!(DPTAbsoluteTemperature, 14, 069, Dpt14Float, Some("K"), None);
dpt_alias!(
    DPTTemperatureDifference,
    14,
    070,
    Dpt14Float,
    Some("K"),
    None
);
dpt_alias!(DPTThermalCapacity, 14, 071, Dpt14Float, Some("J/K"), None);
dpt_alias!(
    DPTThermalConductivity,
    14,
    072,
    Dpt14Float,
    Some("W/mK"),
    None
);
dpt_alias!(
    DPTThermoelectricPower,
    14,
    073,
    Dpt14Float,
    Some("V/K"),
    None
);
dpt_alias!(DPTTimeSeconds, 14, 074, Dpt14Float, Some("s"), None);
dpt_alias!(DPTTorque, 14, 075, Dpt14Float, Some("Nm"), None);
dpt_alias!(DPTVolume, 14, 076, Dpt14Float, Some("m³"), None);
dpt_alias!(DPTVolumeFlux, 14, 077, Dpt14Float, Some("m³/s"), None);
dpt_alias!(DPTWeight, 14, 078, Dpt14Float, Some("N"), None);
dpt_alias!(DPTWork, 14, 079, Dpt14Float, Some("J"), None);
dpt_alias!(
    DPTApparentPower,
    14,
    080,
    Dpt14Float,
    Some("VA"),
    Some("apparent_power")
);
dpt_alias!(DPTVolumeFluxMeter, 14, 1200, Dpt14Float, Some("m³/h"), None);
dpt_alias!(DPTVolumeFluxLs, 14, 1201, Dpt14Float, Some("L/s"), None);

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let view = Float4ByteView(bytes);
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: ieee754={:.6} raw=[{:02X},{:02X},{:02X},{:02X}]",
        dpt.number_str(),
        view.as_f64(),
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3]
    );
    Ok(DptView::Float4Byte(view))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Float(v) => {
            if !v.is_finite() || !(f64::from(f32::MIN)..=f64::from(f32::MAX)).contains(v) {
                return Err(crate::protocol::dpt::dpt_type::invalid_numeric_value(dpt, *v).into());
            }
            Ok((*v as f32).to_be_bytes().to_vec())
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
    let value = crate::protocol::dpt::parse::parse_number(s, dpt)
        .ok_or_else(|| bad(format!("cannot parse {s:?} as a number")))?;
    if value.is_finite() && !(value as f32).is_finite() {
        return Err(bad(format!("{value} out of range for a 4-byte float")));
    }
    Ok(DptPayload::Float(value))
}

/// A borrowed view of a big-endian IEEE 754 single-precision value.
#[derive(Debug, Clone, Copy)]
pub struct Float4ByteView<'payload>(pub(crate) &'payload [u8]);
impl<'payload> Float4ByteView<'payload> {
    /// Decode the floating-point value as an `f64`.
    #[must_use]
    pub fn as_f64(&self) -> f64 {
        let bytes = [self.0[0], self.0[1], self.0[2], self.0[3]];
        f64::from(f32::from_be_bytes(bytes))
    }
    /// Returns the original payload bytes without copying.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}
