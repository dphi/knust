use std::fmt;
use std::str::FromStr;

/// All distinct unit types used in KNX datapoint types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Unit {
    // Electrical
    /// Display symbol: `A`.
    Ampere,
    /// Display symbol: `mA`.
    Milliampere,
    /// Display symbol: `mV`.
    Millivolt,
    /// Display symbol: `V`.
    Volt,
    /// Display symbol: `V/K`.
    VoltPerKelvin,
    /// Display symbol: `V/m`.
    VoltPerMeter,
    /// Display symbol: `VA`.
    VoltAmpere,
    /// Display symbol: `VAh`.
    VoltAmpereHour,
    /// Display symbol: `VARh`.
    VoltAmpereReactiveHour,
    /// Display symbol: `W`.
    Watt,
    /// Display symbol: `W/m²`.
    WattPerSquareMeter,
    /// Display symbol: `W/mK`.
    WattPerMeterKelvin,
    /// Display symbol: `Wh`.
    WattHour,
    /// Display symbol: `kW`.
    Kilowatt,
    /// Display symbol: `kWh`.
    KilowattHour,
    /// Display symbol: `kVAh`.
    KilovoltAmpereHour,
    /// Display symbol: `kVARh`.
    KilovoltAmpereReactiveHour,
    /// Display symbol: `MWh`.
    MegawattHour,
    /// Display symbol: `Ω`.
    Ohm,
    /// Display symbol: `Ωm`.
    OhmMeter,
    /// Display symbol: `S`.
    Siemens,
    /// Display symbol: `S/m`.
    SiemensPerMeter,
    /// Display symbol: `Wb`.
    Weber,
    /// Display symbol: `T`.
    Tesla,
    /// Display symbol: `H`.
    Henry,
    /// Display symbol: `F`.
    Farad,

    // Thermal / Temperature
    /// Display symbol: `°C`.
    DegreeCelsius,
    /// Display symbol: `°F`.
    DegreeFahrenheit,
    /// Display symbol: `K`.
    Kelvin,
    /// Display symbol: `K/%`.
    KelvinPerPercent,
    /// Display symbol: `K/h`.
    KelvinPerHour,

    // Mechanical / Force / Pressure
    /// Display symbol: `N`.
    Newton,
    /// Display symbol: `N/m`.
    NewtonPerMeter,
    /// Display symbol: `N/s`.
    NewtonPerSecond,
    /// Display symbol: `Nm`.
    NewtonMeter,
    /// Display symbol: `Pa`.
    Pascal,
    /// Display symbol: `J`.
    Joule,
    /// Display symbol: `J/K`.
    JoulePerKelvin,
    /// Display symbol: `J/mol`.
    JoulePerMol,
    /// Display symbol: `J s`.
    JouleSecond,

    // Motion / Speed
    /// Display symbol: `m/s`.
    MeterPerSecond,
    /// Display symbol: `m/s²`.
    MeterPerSecondSquared,
    /// Display symbol: `km/h`.
    KilometerPerHour,
    /// Display symbol: `rad/s`.
    RadianPerSecond,
    /// Display symbol: `rad/s²`.
    RadianPerSecondSquared,

    // Length / Area / Volume
    /// Display symbol: `m`.
    Meter,
    /// Display symbol: `mm`.
    Millimeter,
    /// Display symbol: `m²`.
    SquareMeter,
    /// Display symbol: `m²/N`.
    SquareMeterPerNewton,
    /// Display symbol: `m³`.
    CubicMeter,
    /// Display symbol: `m³/h`.
    CubicMeterPerHour,
    /// Display symbol: `m³/s`.
    CubicMeterPerSecond,
    /// Display symbol: `L`.
    Liter,
    /// Display symbol: `L/h`.
    LiterPerHour,
    /// Display symbol: `L/m²`.
    LiterPerSquareMeter,
    /// Display symbol: `L/s`.
    LiterPerSecond,

    // Mass / Density
    /// Display symbol: `kg`.
    Kilogram,
    /// Display symbol: `kg/m³`.
    KilogramPerCubicMeter,
    /// Display symbol: `kg/s`.
    KilogramPerSecond,
    /// Display symbol: `g/m³`.
    GramPerCubicMeter,
    /// Display symbol: `μg/m³`.
    MicrogramPerCubicMeter,

    // Light
    /// Display symbol: `lx`.
    Lux,
    /// Display symbol: `lm`.
    Lumen,
    /// Display symbol: `lm s`.
    LumenSecond,
    /// Display symbol: `cd`.
    Candela,
    /// Display symbol: `cd/m²`.
    CandelaPerSquareMeter,

    // Time
    /// Display symbol: `s`.
    Second,
    /// Display symbol: `ms`.
    Millisecond,
    /// Display symbol: `min`.
    Minute,
    /// Display symbol: `h`.
    Hour,

    // Frequency
    /// Display symbol: `Hz`.
    Hertz,
    /// Display symbol: `s⁻¹`.
    InverseSecond,

    // Angular
    /// Display symbol: `°`.
    Degree,
    /// Display symbol: `rad`.
    Radian,
    /// Display symbol: `sr`.
    Steradian,

    // Magnetic
    /// Display symbol: `A/m`.
    AmperePerMeter,
    /// Display symbol: `A/m²`.
    AmperePerSquareMeter,
    /// Display symbol: `A m²`.
    AmpereSquareMeter,

    // Electric field / Charge
    /// Display symbol: `C`.
    Coulomb,
    /// Display symbol: `C/m²`.
    CoulombPerSquareMeter,
    /// Display symbol: `C/m³`.
    CoulombPerCubicMeter,
    /// Display symbol: `C m`.
    CoulombMeter,

    // Chemical / Environmental
    /// Display symbol: `mol`.
    Mol,
    /// Display symbol: `ppm`.
    PartsPerMillion,
    /// Display symbol: `%`.
    Percent,

    // Misc / Dimensionless
    /// Display symbol: `c`.
    SpeedOfLight,
    /// Display symbol: `counter pulses`.
    CounterPulses,
    /// Display symbol: `pulses`.
    Pulses,
}

impl Unit {
    /// Return the display symbol used by [`std::fmt::Display`].
    #[must_use]
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Percent => "%",
            Self::Ampere => "A",
            Self::AmperePerMeter => "A/m",
            Self::AmperePerSquareMeter => "A/m²",
            Self::AmpereSquareMeter => "A m²",
            Self::Coulomb => "C",
            Self::CoulombPerSquareMeter => "C/m²",
            Self::CoulombPerCubicMeter => "C/m³",
            Self::CoulombMeter => "C m",
            Self::Farad => "F",
            Self::Henry => "H",
            Self::Hertz => "Hz",
            Self::Joule => "J",
            Self::JoulePerKelvin => "J/K",
            Self::JoulePerMol => "J/mol",
            Self::JouleSecond => "J s",
            Self::Kelvin => "K",
            Self::KelvinPerPercent => "K/%",
            Self::KelvinPerHour => "K/h",
            Self::Liter => "L",
            Self::LiterPerHour => "L/h",
            Self::LiterPerSquareMeter => "L/m²",
            Self::LiterPerSecond => "L/s",
            Self::MegawattHour => "MWh",
            Self::Newton => "N",
            Self::NewtonPerMeter => "N/m",
            Self::NewtonPerSecond => "N/s",
            Self::NewtonMeter => "Nm",
            Self::Pascal => "Pa",
            Self::Siemens => "S",
            Self::SiemensPerMeter => "S/m",
            Self::Tesla => "T",
            Self::Volt => "V",
            Self::VoltPerKelvin => "V/K",
            Self::VoltPerMeter => "V/m",
            Self::VoltAmpere => "VA",
            Self::VoltAmpereHour => "VAh",
            Self::VoltAmpereReactiveHour => "VARh",
            Self::Watt => "W",
            Self::WattPerSquareMeter => "W/m²",
            Self::WattPerMeterKelvin => "W/mK",
            Self::Weber => "Wb",
            Self::WattHour => "Wh",
            Self::SpeedOfLight => "c",
            Self::Candela => "cd",
            Self::CandelaPerSquareMeter => "cd/m²",
            Self::CounterPulses => "counter pulses",
            Self::GramPerCubicMeter => "g/m³",
            Self::Hour => "h",
            Self::KilovoltAmpereHour => "kVAh",
            Self::KilovoltAmpereReactiveHour => "kVARh",
            Self::Kilowatt => "kW",
            Self::KilowattHour => "kWh",
            Self::Kilogram => "kg",
            Self::KilogramPerCubicMeter => "kg/m³",
            Self::KilogramPerSecond => "kg/s",
            Self::KilometerPerHour => "km/h",
            Self::Lumen => "lm",
            Self::LumenSecond => "lm s",
            Self::Lux => "lx",
            Self::Meter => "m",
            Self::MeterPerSecond => "m/s",
            Self::MeterPerSecondSquared => "m/s²",
            Self::Milliampere => "mA",
            Self::Millivolt => "mV",
            Self::Minute => "min",
            Self::Millimeter => "mm",
            Self::Mol => "mol",
            Self::Millisecond => "ms",
            Self::SquareMeter => "m²",
            Self::SquareMeterPerNewton => "m²/N",
            Self::CubicMeter => "m³",
            Self::CubicMeterPerHour => "m³/h",
            Self::CubicMeterPerSecond => "m³/s",
            Self::PartsPerMillion => "ppm",
            Self::Pulses => "pulses",
            Self::Radian => "rad",
            Self::RadianPerSecond => "rad/s",
            Self::RadianPerSecondSquared => "rad/s²",
            Self::Second => "s",
            Self::Steradian => "sr",
            Self::InverseSecond => "s⁻¹",
            Self::Degree => "°",
            Self::DegreeCelsius => "°C",
            Self::DegreeFahrenheit => "°F",
            Self::Ohm => "Ω",
            Self::OhmMeter => "Ωm",
            Self::MicrogramPerCubicMeter => "μg/m³",
        }
    }

    /// Return the textual identifier for this unit.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Ampere => "ampere",
            Self::AmperePerMeter => "ampere_per_meter",
            Self::AmperePerSquareMeter => "ampere_per_square_meter",
            Self::AmpereSquareMeter => "ampere_square_meter",
            Self::Coulomb => "coulomb",
            Self::CoulombPerSquareMeter => "coulomb_per_square_meter",
            Self::CoulombPerCubicMeter => "coulomb_per_cubic_meter",
            Self::CoulombMeter => "coulomb_meter",
            Self::Farad => "farad",
            Self::Henry => "henry",
            Self::Hertz => "hertz",
            Self::Joule => "joule",
            Self::JoulePerKelvin => "joule_per_kelvin",
            Self::JoulePerMol => "joule_per_mol",
            Self::JouleSecond => "joule_second",
            Self::Kelvin => "kelvin",
            Self::KelvinPerPercent => "kelvin_per_percent",
            Self::KelvinPerHour => "kelvin_per_hour",
            Self::Liter => "liter",
            Self::LiterPerHour => "liter_per_hour",
            Self::LiterPerSquareMeter => "liter_per_square_meter",
            Self::LiterPerSecond => "liter_per_second",
            Self::MegawattHour => "megawatt_hour",
            Self::Newton => "newton",
            Self::NewtonPerMeter => "newton_per_meter",
            Self::NewtonPerSecond => "newton_per_second",
            Self::NewtonMeter => "newton_meter",
            Self::Pascal => "pascal",
            Self::Siemens => "siemens",
            Self::SiemensPerMeter => "siemens_per_meter",
            Self::Tesla => "tesla",
            Self::Volt => "volt",
            Self::VoltPerKelvin => "volt_per_kelvin",
            Self::VoltPerMeter => "volt_per_meter",
            Self::VoltAmpere => "volt_ampere",
            Self::VoltAmpereHour => "volt_ampere_hour",
            Self::VoltAmpereReactiveHour => "volt_ampere_reactive_hour",
            Self::Watt => "watt",
            Self::WattPerSquareMeter => "watt_per_square_meter",
            Self::WattPerMeterKelvin => "watt_per_meter_kelvin",
            Self::Weber => "weber",
            Self::WattHour => "watt_hour",
            Self::SpeedOfLight => "speed_of_light",
            Self::Candela => "candela",
            Self::CandelaPerSquareMeter => "candela_per_square_meter",
            Self::CounterPulses => "counter_pulses",
            Self::GramPerCubicMeter => "gram_per_cubic_meter",
            Self::Hour => "hour",
            Self::KilovoltAmpereHour => "kilovolt_ampere_hour",
            Self::KilovoltAmpereReactiveHour => "kilovolt_ampere_reactive_hour",
            Self::Kilowatt => "kilowatt",
            Self::KilowattHour => "kilowatt_hour",
            Self::Kilogram => "kilogram",
            Self::KilogramPerCubicMeter => "kilogram_per_cubic_meter",
            Self::KilogramPerSecond => "kilogram_per_second",
            Self::KilometerPerHour => "kilometer_per_hour",
            Self::Lumen => "lumen",
            Self::LumenSecond => "lumen_second",
            Self::Lux => "lux",
            Self::Meter => "meter",
            Self::MeterPerSecond => "meter_per_second",
            Self::MeterPerSecondSquared => "meter_per_second_squared",
            Self::Milliampere => "milliampere",
            Self::Millivolt => "millivolt",
            Self::Minute => "minute",
            Self::Millimeter => "millimeter",
            Self::Mol => "mol",
            Self::Millisecond => "millisecond",
            Self::SquareMeter => "square_meter",
            Self::SquareMeterPerNewton => "square_meter_per_newton",
            Self::CubicMeter => "cubic_meter",
            Self::CubicMeterPerHour => "cubic_meter_per_hour",
            Self::CubicMeterPerSecond => "cubic_meter_per_second",
            Self::PartsPerMillion => "parts_per_million",
            Self::Pulses => "pulses",
            Self::Radian => "radian",
            Self::RadianPerSecond => "radian_per_second",
            Self::RadianPerSecondSquared => "radian_per_second_squared",
            Self::Second => "second",
            Self::Steradian => "steradian",
            Self::InverseSecond => "inverse_second",
            Self::Degree => "degree",
            Self::DegreeCelsius => "degree_celsius",
            Self::DegreeFahrenheit => "degree_fahrenheit",
            Self::Ohm => "ohm",
            Self::OhmMeter => "ohm_meter",
            Self::MicrogramPerCubicMeter => "microgram_per_cubic_meter",
        }
    }

    /// Look up an exact, case-sensitive display symbol; unknown symbols return `None`.
    #[must_use]
    pub fn from_symbol(s: &str) -> Option<Self> {
        match s {
            "%" => Some(Self::Percent),
            "A" => Some(Self::Ampere),
            "A/m" => Some(Self::AmperePerMeter),
            "A/m²" => Some(Self::AmperePerSquareMeter),
            "A m²" => Some(Self::AmpereSquareMeter),
            "C" => Some(Self::Coulomb),
            "C/m²" => Some(Self::CoulombPerSquareMeter),
            "C/m³" => Some(Self::CoulombPerCubicMeter),
            "C m" => Some(Self::CoulombMeter),
            "F" => Some(Self::Farad),
            "H" => Some(Self::Henry),
            "Hz" => Some(Self::Hertz),
            "J" => Some(Self::Joule),
            "J/K" => Some(Self::JoulePerKelvin),
            "J/mol" => Some(Self::JoulePerMol),
            "J s" => Some(Self::JouleSecond),
            "K" => Some(Self::Kelvin),
            "K/%" => Some(Self::KelvinPerPercent),
            "K/h" => Some(Self::KelvinPerHour),
            "L" => Some(Self::Liter),
            "L/h" => Some(Self::LiterPerHour),
            "L/m²" => Some(Self::LiterPerSquareMeter),
            "L/s" => Some(Self::LiterPerSecond),
            "MWh" => Some(Self::MegawattHour),
            "N" => Some(Self::Newton),
            "N/m" => Some(Self::NewtonPerMeter),
            "N/s" => Some(Self::NewtonPerSecond),
            "Nm" => Some(Self::NewtonMeter),
            "Pa" => Some(Self::Pascal),
            "S" => Some(Self::Siemens),
            "S/m" => Some(Self::SiemensPerMeter),
            "T" => Some(Self::Tesla),
            "V" => Some(Self::Volt),
            "V/K" => Some(Self::VoltPerKelvin),
            "V/m" => Some(Self::VoltPerMeter),
            "VA" => Some(Self::VoltAmpere),
            "VAh" => Some(Self::VoltAmpereHour),
            "VARh" => Some(Self::VoltAmpereReactiveHour),
            "W" => Some(Self::Watt),
            "W/m²" => Some(Self::WattPerSquareMeter),
            "W/mK" => Some(Self::WattPerMeterKelvin),
            "Wb" => Some(Self::Weber),
            "Wh" => Some(Self::WattHour),
            "c" => Some(Self::SpeedOfLight),
            "cd" => Some(Self::Candela),
            "cd/m²" => Some(Self::CandelaPerSquareMeter),
            "counter pulses" => Some(Self::CounterPulses),
            "g/m³" => Some(Self::GramPerCubicMeter),
            "h" => Some(Self::Hour),
            "kVAh" => Some(Self::KilovoltAmpereHour),
            "kVARh" => Some(Self::KilovoltAmpereReactiveHour),
            "kW" => Some(Self::Kilowatt),
            "kWh" => Some(Self::KilowattHour),
            "kg" => Some(Self::Kilogram),
            "kg/m³" => Some(Self::KilogramPerCubicMeter),
            "kg/s" => Some(Self::KilogramPerSecond),
            "km/h" => Some(Self::KilometerPerHour),
            "lm" => Some(Self::Lumen),
            "lm s" => Some(Self::LumenSecond),
            "lx" => Some(Self::Lux),
            "m" => Some(Self::Meter),
            "m/s" => Some(Self::MeterPerSecond),
            "m/s²" => Some(Self::MeterPerSecondSquared),
            "mA" => Some(Self::Milliampere),
            "mV" => Some(Self::Millivolt),
            "min" => Some(Self::Minute),
            "mm" => Some(Self::Millimeter),
            "mol" => Some(Self::Mol),
            "ms" => Some(Self::Millisecond),
            "m²" => Some(Self::SquareMeter),
            "m²/N" => Some(Self::SquareMeterPerNewton),
            "m³" => Some(Self::CubicMeter),
            "m³/h" => Some(Self::CubicMeterPerHour),
            "m³/s" => Some(Self::CubicMeterPerSecond),
            "ppm" => Some(Self::PartsPerMillion),
            "pulses" => Some(Self::Pulses),
            "rad" => Some(Self::Radian),
            "rad/s" => Some(Self::RadianPerSecond),
            "rad/s²" => Some(Self::RadianPerSecondSquared),
            "s" => Some(Self::Second),
            "sr" => Some(Self::Steradian),
            "s⁻¹" => Some(Self::InverseSecond),
            "°" => Some(Self::Degree),
            "°C" => Some(Self::DegreeCelsius),
            "°F" => Some(Self::DegreeFahrenheit),
            "Ω" => Some(Self::Ohm),
            "Ωm" => Some(Self::OhmMeter),
            "μg/m³" => Some(Self::MicrogramPerCubicMeter),
            _ => None,
        }
    }
}

/// An unrecognized KNX unit symbol.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unrecognized KNX unit symbol: {symbol:?}")]
#[must_use]
pub struct ParseUnitError {
    symbol: String,
}

impl FromStr for Unit {
    type Err = ParseUnitError;

    fn from_str(symbol: &str) -> Result<Self, Self::Err> {
        Self::from_symbol(symbol).ok_or_else(|| ParseUnitError {
            symbol: symbol.to_owned(),
        })
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

impl super::DptType {
    /// Get the unit of measurement for this DPT, if any.
    // Spec mapping table: arms are grouped by DPT family, so identical bodies
    // across families stay separate for readability.
    #[allow(clippy::match_same_arms)]
    #[must_use]
    pub fn unit(&self) -> Option<Unit> {
        match self {
            // DPT 5
            Self::Scaling | Self::PercentU8 => Some(Unit::Percent),
            Self::Angle | Self::AngleDeg | Self::PhaseAngleDeg | Self::RotationAngle => {
                Some(Unit::Degree)
            }

            // DPT 7
            Self::TimePeriodMsec | Self::TimePeriod10Msec | Self::TimePeriod100Msec => {
                Some(Unit::Millisecond)
            }
            Self::TimePeriodSec => Some(Unit::Second),
            Self::TimePeriodMin => Some(Unit::Minute),
            Self::TimePeriodHrs => Some(Unit::Hour),
            Self::LengthMm => Some(Unit::Millimeter),
            Self::UElCurrentmA => Some(Unit::Milliampere),
            Self::Brightness => Some(Unit::Lux),
            Self::ColorTemperature => Some(Unit::Kelvin),

            // DPT 8
            Self::DeltaTimeMsec | Self::DeltaTime10Msec | Self::DeltaTime100Msec => {
                Some(Unit::Millisecond)
            }
            Self::DeltaTimeSec => Some(Unit::Second),
            Self::DeltaTimeMin => Some(Unit::Minute),
            Self::DeltaTimeHrs => Some(Unit::Hour),
            Self::PercentV16 | Self::PercentV8 => Some(Unit::Percent),
            Self::LengthM => Some(Unit::Meter),

            // DPT 9
            Self::Temperature | Self::CommonTemperature => Some(Unit::DegreeCelsius),
            Self::TemperatureDifference2Byte
            | Self::AbsoluteTemperature
            | Self::TemperatureDifference => Some(Unit::Kelvin),
            Self::TemperatureA => Some(Unit::KelvinPerHour),
            Self::Lux => Some(Unit::Lux),
            Self::Wsp | Self::Speed => Some(Unit::MeterPerSecond),
            Self::Pressure2Byte | Self::Pressure | Self::Stress => Some(Unit::Pascal),
            Self::Humidity => Some(Unit::Percent),
            Self::PartsPerMillion => Some(Unit::PartsPerMillion),
            Self::AirFlow | Self::VolumeFluxMeter => Some(Unit::CubicMeterPerHour),
            Self::Time1 | Self::TimeSeconds | Self::LongDeltaTimeSec | Self::LongTimePeriodSec => {
                Some(Unit::Second)
            }
            Self::Time2 => Some(Unit::Millisecond),
            Self::Voltage
            | Self::ElectricPotential
            | Self::ElectricPotentialDifference
            | Self::ElectromotiveForce => Some(Unit::Volt),
            Self::Current => Some(Unit::Milliampere),
            Self::PowerDensity | Self::SoundIntensity => Some(Unit::WattPerSquareMeter),
            Self::KelvinPerPercent => Some(Unit::KelvinPerPercent),
            Self::Power2Byte => Some(Unit::Kilowatt),
            Self::VolumeFlow => Some(Unit::LiterPerHour),
            Self::RainAmount => Some(Unit::LiterPerSquareMeter),
            Self::TemperatureF => Some(Unit::DegreeFahrenheit),
            Self::WspKmh => Some(Unit::KilometerPerHour),
            Self::AbsoluteHumidity => Some(Unit::GramPerCubicMeter),
            Self::ConcentrationUGM3 => Some(Unit::MicrogramPerCubicMeter),

            // DPT 12
            Self::LongTimePeriodMin => Some(Unit::Minute),
            Self::LongTimePeriodHrs => Some(Unit::Hour),
            Self::VolumeLiquidLitre | Self::DeltaVolumeLiquidLitre => Some(Unit::Liter),
            Self::VolumeM3 | Self::DeltaVolumeM3 | Self::Volume => Some(Unit::CubicMeter),

            // DPT 13
            Self::FlowRateM3H => Some(Unit::CubicMeterPerHour),
            Self::ActiveEnergy | Self::ActiveEnergy8Byte => Some(Unit::WattHour),
            Self::ApparantEnergy | Self::ApparantEnergy8Byte => Some(Unit::VoltAmpereHour),
            Self::ReactiveEnergy | Self::ReactiveEnergy8Byte => Some(Unit::VoltAmpereReactiveHour),
            Self::ActiveEnergykWh => Some(Unit::KilowattHour),
            Self::ApparantEnergykVAh => Some(Unit::KilovoltAmpereHour),
            Self::ReactiveEnergykVARh => Some(Unit::KilovoltAmpereReactiveHour),
            Self::ActiveEnergyMWh => Some(Unit::MegawattHour),

            // DPT 14
            Self::Acceleration => Some(Unit::MeterPerSecondSquared),
            Self::AccelerationAngular => Some(Unit::RadianPerSecondSquared),
            Self::ActivationEnergy => Some(Unit::JoulePerMol),
            Self::Activity => Some(Unit::InverseSecond),
            Self::Mol => Some(Unit::Mol),
            Self::AngleRad | Self::PhaseAngleRad => Some(Unit::Radian),
            Self::AngularMomentum => Some(Unit::JouleSecond),
            Self::AngularVelocity | Self::AngularFrequency => Some(Unit::RadianPerSecond),
            Self::Area => Some(Unit::SquareMeter),
            Self::Capacitance => Some(Unit::Farad),
            Self::ChargeDensitySurface
            | Self::ElectricFluxDensity
            | Self::ElectricPolarization
            | Self::ElectricDisplacement => Some(Unit::CoulombPerSquareMeter),
            Self::ChargeDensityVolume => Some(Unit::CoulombPerCubicMeter),
            Self::Compressibility => Some(Unit::SquareMeterPerNewton),
            Self::Conductance => Some(Unit::Siemens),
            Self::ElectricalConductivity => Some(Unit::SiemensPerMeter),
            Self::Density => Some(Unit::KilogramPerCubicMeter),
            Self::ElectricCharge | Self::ElectricFlux => Some(Unit::Coulomb),
            Self::ElectricCurrent | Self::MagnetomotiveForce => Some(Unit::Ampere),
            Self::ElectricCurrentDensity => Some(Unit::AmperePerSquareMeter),
            Self::ElectricDipoleMoment => Some(Unit::CoulombMeter),
            Self::ElectricFieldStrength => Some(Unit::VoltPerMeter),
            Self::ElectromagneticMoment | Self::MagneticMoment => Some(Unit::AmpereSquareMeter),
            Self::Energy | Self::HeatQuantity | Self::Work => Some(Unit::Joule),
            Self::Force | Self::Weight => Some(Unit::Newton),
            Self::Frequency => Some(Unit::Hertz),
            Self::HeatCapacity | Self::ThermalCapacity => Some(Unit::JoulePerKelvin),
            Self::HeatFlowRate | Self::Power | Self::ApparentPower => Some(Unit::Watt),
            Self::Impedance | Self::Reactance | Self::Resistance => Some(Unit::Ohm),
            Self::Length => Some(Unit::Meter),
            Self::LightQuantity => Some(Unit::LumenSecond),
            Self::Luminance => Some(Unit::CandelaPerSquareMeter),
            Self::LuminousFlux => Some(Unit::Lumen),
            Self::LuminousIntensity => Some(Unit::Candela),
            Self::MagneticFieldStrength | Self::Magnetization => Some(Unit::AmperePerMeter),
            Self::MagneticFlux => Some(Unit::Weber),
            Self::MagneticFluxDensity | Self::MagneticPolarization => Some(Unit::Tesla),
            Self::Mass => Some(Unit::Kilogram),
            Self::MassFlux => Some(Unit::KilogramPerSecond),
            Self::Momentum => Some(Unit::NewtonPerSecond),
            Self::PowerFactor => None,
            Self::Resistivity => Some(Unit::OhmMeter),
            Self::SelfInductance => Some(Unit::Henry),
            Self::SolidAngle => Some(Unit::Steradian),
            Self::SurfaceTension => Some(Unit::NewtonPerMeter),
            Self::ThermalConductivity => Some(Unit::WattPerMeterKelvin),
            Self::ThermoelectricPower => Some(Unit::VoltPerKelvin),
            Self::Torque => Some(Unit::NewtonMeter),
            Self::VolumeFlux => Some(Unit::CubicMeterPerSecond),
            Self::VolumeFluxLs => Some(Unit::LiterPerSecond),

            // DPT 235
            Self::TariffActiveEnergy => Some(Unit::WattHour),

            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Unit;

    #[test]
    fn unit_symbols_round_trip_and_reject_unknown_input() {
        for unit in [
            Unit::Percent,
            Unit::Ampere,
            Unit::DegreeCelsius,
            Unit::Ohm,
            Unit::MicrogramPerCubicMeter,
        ] {
            assert_eq!(unit.to_string().parse::<Unit>(), Ok(unit));
        }
        let error = "not-a-unit".parse::<Unit>().unwrap_err();
        assert!(error.to_string().contains("not-a-unit"));
        assert_eq!(Unit::from_symbol("not-a-unit"), None);
    }
}
