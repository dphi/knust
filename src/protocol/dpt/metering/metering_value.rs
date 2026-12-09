//! DPT 229.001 metering value.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Base units encoded by KNX datapoint type 229.
///
/// The exponent in [`MeteringValue`] supplies the decimal scaling factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
#[non_exhaustive]
pub enum MeteringValueUnit {
    /// Energy in watt-hours.
    EnergyWh = 0,
    /// Energy in joules.
    EnergyJ = 8,
    /// Volume in cubic meters.
    VolumeM3 = 16,
    /// Mass in kilograms.
    MassKg = 24,
    /// Power in watts.
    PowerW = 40,
    /// Power in joules per hour.
    PowerJPerHour = 48,
    /// Volume flow in cubic meters per hour.
    VolumeFlowM3PerHour = 56,
    /// Volume flow in cubic meters per minute.
    VolumeFlowM3PerMin = 64,
    /// Volume flow in cubic meters per second.
    VolumeFlowM3PerSec = 72,
    /// Mass flow in kilograms per hour.
    MassFlowKgPerHour = 80,
    /// Meter readings expressed in HCA units.
    HcaUnits = 110,
    /// A counter without a physical unit.
    DimensionlessCounter = 186,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "229.001".into(),
        details: "Invalid metering value or unit exponent".into(),
    }
    .into()
}
fn unit(code: u8) -> Result<MeteringValueUnit> {
    use MeteringValueUnit::{
        DimensionlessCounter, EnergyJ, EnergyWh, HcaUnits, MassFlowKgPerHour, MassKg,
        PowerJPerHour, PowerW, VolumeFlowM3PerHour, VolumeFlowM3PerMin, VolumeFlowM3PerSec,
        VolumeM3,
    };
    Ok(match code {
        0 => EnergyWh,
        8 => EnergyJ,
        16 => VolumeM3,
        24 => MassKg,
        40 => PowerW,
        48 => PowerJPerHour,
        56 => VolumeFlowM3PerHour,
        64 => VolumeFlowM3PerMin,
        72 => VolumeFlowM3PerSec,
        80 => MassFlowKgPerHour,
        110 => HcaUnits,
        186 => DimensionlessCounter,
        _ => return Err(bad()),
    })
}
fn classify(code: u8) -> Result<(MeteringValueUnit, i8)> {
    use MeteringValueUnit::{
        DimensionlessCounter, EnergyJ, EnergyWh, HcaUnits, MassFlowKgPerHour, MassKg,
        PowerJPerHour, PowerW, VolumeFlowM3PerHour, VolumeFlowM3PerMin, VolumeFlowM3PerSec,
        VolumeM3,
    };
    let (first, exponent, kind) = match code {
        0x00..=0x07 => (0x00, -3, EnergyWh),
        0x08..=0x0f => (0x08, 0, EnergyJ),
        0x10..=0x17 => (0x10, -6, VolumeM3),
        0x18..=0x1f => (0x18, -3, MassKg),
        0x28..=0x2f => (0x28, -3, PowerW),
        0x30..=0x37 => (0x30, 0, PowerJPerHour),
        0x38..=0x3f => (0x38, -6, VolumeFlowM3PerHour),
        0x40..=0x47 => (0x40, -7, VolumeFlowM3PerMin),
        0x48..=0x4f => (0x48, -9, VolumeFlowM3PerSec),
        0x50..=0x57 => (0x50, -3, MassFlowKgPerHour),
        0x80..=0x81 => (0x80, 5, EnergyWh),
        0x88..=0x89 => (0x88, 8, EnergyJ),
        0xa8..=0xa9 => (0xa8, 5, PowerW),
        0xb0..=0xb1 => (0xb0, 8, PowerJPerHour),
        0x6e => (0x6e, 0, HcaUnits),
        0xba => (0xba, 0, DimensionlessCounter),
        _ => return Err(bad()),
    };
    Ok((kind, exponent + (code - first) as i8))
}
/// A DPT 229 counter value, its decimal scale, and its status flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MeteringValue {
    /// Signed counter value before applying the decimal exponent.
    pub counter_value: i32,
    /// Base unit of the counter value.
    pub unit: MeteringValueUnit,
    /// Power of ten by which the counter value is multiplied.
    pub exponent: i8,
    /// The metering function is out of service.
    pub out_of_service: bool,
    /// The device reports a fault.
    pub fault: bool,
    /// The value has been overridden.
    pub overridden: bool,
    /// The device reports an alarm.
    pub in_alarm: bool,
    /// An alarm has not been acknowledged.
    pub alarm_un_ack: bool,
}
impl MeteringValue {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 6]> {
        let code = (0..=u8::MAX)
            .find(|v| classify(*v).is_ok_and(|pair| pair == (self.unit, self.exponent)))
            .ok_or_else(bad)?;
        let b = self.counter_value.to_be_bytes();
        let flags = u8::from(self.out_of_service)
            | u8::from(self.fault) << 1
            | u8::from(self.overridden) << 2
            | u8::from(self.in_alarm) << 3
            | u8::from(self.alarm_un_ack) << 4;
        Ok([b[0], b[1], b[2], b[3], code, flags])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 6]) -> Result<Self> {
        let (unit, exponent) = classify(raw[4])?;
        let flags = raw[5];
        Ok(Self {
            counter_value: i32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]),
            unit,
            exponent,
            out_of_service: flags & 1 != 0,
            fault: flags & 2 != 0,
            overridden: flags & 4 != 0,
            in_alarm: flags & 8 != 0,
            alarm_un_ack: flags & 16 != 0,
        })
    }
}
impl Display for MeteringValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{},{},{},{},{},{},{},{}",
            self.counter_value,
            self.unit as u8,
            self.exponent,
            self.out_of_service,
            self.fault,
            self.overridden,
            self.in_alarm,
            self.alarm_un_ack
        )
    }
}
impl std::str::FromStr for MeteringValue {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split(',').map(str::trim);
        let value = Self {
            counter_value: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            unit: unit(p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?)?,
            exponent: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            out_of_service: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            fault: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            overridden: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            in_alarm: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
            alarm_un_ack: p.next().ok_or_else(bad)?.parse().map_err(|_| bad())?,
        };
        if p.next().is_some() {
            return Err(bad());
        }
        value.encode()?;
        Ok(value)
    }
}
/// Validated six-byte DPT 229.001 metering value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTMeteringValue([u8; 6]);
impl DPTMeteringValue {
    ///
    /// # Errors
    ///
    /// Returns an error if the unit and exponent do not correspond to a defined metering code.
    pub fn try_new(value: MeteringValue) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> MeteringValue {
        MeteringValue::decode(self.0).expect("validated unit")
    }
}
impl TryFrom<MeteringValue> for DPTMeteringValue {
    type Error = KnxError;

    fn try_from(value: MeteringValue) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTMeteringValue {
    const DPT_NUMBER: &'static str = "229.001";
    const BYTE_LENGTH: usize = 6;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad())?;
        MeteringValue::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        MeteringValue::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTMeteringValue> for MeteringValue {
    fn resolve(self, _: DptType) -> Result<DPTMeteringValue> {
        DPTMeteringValue::try_new(self)
    }
}

/// Borrowed view of a validated DPT 229.001 payload.
#[derive(Debug, Clone, Copy)]
pub struct MeteringValueView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> MeteringValueView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> MeteringValue {
        MeteringValue::decode(self.0.try_into().expect("validated length")).expect("validated unit")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::metering::metering_value::MeteringValue::decode(
        bytes.try_into().expect("validated length"),
    )?;
    Ok(DptView::MeteringValue(MeteringValueView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::MeteringValue(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::MeteringValue)
}
