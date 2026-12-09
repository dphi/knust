use super::dpt_payload::DptPayload;
use super::dpt246::BatteryInfoView;
use super::unit::Unit;
use super::{
    AccessDataView, ActuatorView, AlarmInfoView, BoolView, ChannelActivation8View,
    ChannelActivation16View, ChannelActivation24View, CharacterView, CodeView,
    ColorTemperatureTransitionView, CombinedInfoOnOffView, CombinedPositionView, Control2View,
    ControlView, ConverterInfoFixView, ConverterInfoView, ConverterStatusView,
    ConverterTestInfoView, ConverterTestResultView, DALIControlGearDiagnosticView,
    DALIDiagnosticsView, DHWControllerStatusView, DateTimeView, DateView, DeviceControlView,
    DoubleNibbleView, DptView, EnumView, Float2ByteView, Float4ByteView, ForcingSignalCoolView,
    ForcingSignalView, ForecastView, FuelTypeSetView, GeneralStatusView, GeographicalLocationView,
    I8View, I16View, I32View, I64View, LightActuatorErrorInfoView, MBusAddressView,
    MeteringValueView, ModeNextView, PhasesStatusView, PrioritisedModeControlView,
    RFFilterInfoView, RFModeInfoView, RelativeColorView, RgbView, RgbwView,
    RoomCoolingControllerStatusView, RoomHeatingControllerStatusView,
    RoomHeatingCoolingControllerStatusView, ScalingSpeedView, ScalingStepTimeView, SceneConfigView,
    SceneInfoView, SceneView, SecurityReportView, SetpointShifts3View, SetpointShifts4View,
    Setpoints3View, Setpoints4View, SolarDHWControllerStatusView, StatusHVAView, StatusRTCView,
    StatusRTSMView, StatusSABView, StrView, SupportedMediaView, TimeView, U8View, U16View, U32View,
    VentilationControllerStatusView, VersionView, VirtualDryContactView, XYYColorTransitionView,
    XyyView,
};
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use std::fmt::Formatter;

/// Runtime DPT type identity. Discriminant = main * `100_000` + sub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::FromRepr)]
#[repr(u32)]
#[non_exhaustive]
pub enum DptType {
    // DPT 1.xxx - Boolean
    Switch = 100_001,
    Bool = 100_002,
    Enable = 100_003,
    Ramp = 100_004,
    Alarm = 100_005,
    BinaryValue = 100_006,
    Step = 100_007,
    UpDown = 100_008,
    OpenClose = 100_009,
    Start = 100_010,
    State = 100_011,
    Invert = 100_012,
    DimSendStyle = 100_013,
    InputSource = 100_014,
    Reset = 100_015,
    Ack = 100_016,
    Trigger = 100_017,
    Occupancy = 100_018,
    WindowDoor = 100_019,
    LogicalFunction = 100_021,
    SceneAB = 100_022,
    ShutterBlindsMode = 100_023,
    DayNight = 100_024,
    HeatCool = 100_100,
    ConsumerProducer = 101_200,
    EnergyDirection = 101_201,

    // DPT 2.xxx - 2-bit control (control bit + value bit)
    SwitchControl = 200_001,
    BoolControl = 200_002,
    EnableControl = 200_003,
    RampControl = 200_004,
    AlarmControl = 200_005,
    BinaryValueControl = 200_006,
    StepControl = 200_007,
    Direction1Control = 200_008,
    Direction2Control = 200_009,
    StartControl = 200_010,
    StateControl = 200_011,
    InvertControl = 200_012,

    // DPT 3.xxx - Control
    ControlDimming = 300_007,
    ControlBlinds = 300_008,

    // DPT 4.xxx - Character
    Character = 400_001,
    CharacterLatin1 = 400_002,

    // DPT 5.xxx - Unsigned 8-bit
    Scaling = 500_001,
    Angle = 500_003,
    PercentU8 = 500_004,
    DecimalFactor = 500_005,
    Tariff = 500_006,
    /// One-byte unsigned count (DPT 5.010).
    Value1Ucount = 500_010,
    FanStage = 500_100,

    // DPT 6.xxx - Signed 8-bit
    /// Signed one-byte percentage value (DPT 6.001).
    PercentV8 = 600_001,
    /// One-byte signed count (DPT 6.010).
    Value1Count = 600_010,

    // DPT 7.xxx - Unsigned 16-bit
    /// Two-byte unsigned count (DPT 7.001).
    Value2Ucount = 700_001,
    TimePeriodMsec = 700_002,
    TimePeriod10Msec = 700_003,
    TimePeriod100Msec = 700_004,
    TimePeriodSec = 700_005,
    TimePeriodMin = 700_006,
    TimePeriodHrs = 700_007,
    /// KNX property-data-type identifier (DPT 7.010).
    PropDataType = 700_010,
    LengthMm = 700_011,
    /// Unsigned electric current in milliamperes (DPT 7.012).
    UElCurrentmA = 700_012,
    Brightness = 700_013,
    ColorTemperature = 700_600,

    // DPT 8.xxx - Signed 16-bit
    /// Two-byte signed count (DPT 8.001).
    Value2Count = 800_001,
    DeltaTimeMsec = 800_002,
    DeltaTime10Msec = 800_003,
    DeltaTime100Msec = 800_004,
    DeltaTimeSec = 800_005,
    DeltaTimeMin = 800_006,
    DeltaTimeHrs = 800_007,
    PercentV16 = 800_010,
    RotationAngle = 800_011,
    LengthM = 800_012,

    // DPT 9.xxx - 2-byte float
    Temperature = 900_001,
    TemperatureDifference2Byte = 900_002,
    /// Temperature change per hour, in kelvins per hour (DPT 9.003).
    TemperatureA = 900_003,
    Lux = 900_004,
    /// Wind speed in metres per second (DPT 9.005).
    Wsp = 900_005,
    Pressure2Byte = 900_006,
    Humidity = 900_007,
    PartsPerMillion = 900_008,
    AirFlow = 900_009,
    /// Time interval in seconds (DPT 9.010).
    Time1 = 900_010,
    /// Time interval in milliseconds (DPT 9.011).
    Time2 = 900_011,
    Voltage = 900_020,
    Current = 900_021,
    PowerDensity = 900_022,
    KelvinPerPercent = 900_023,
    Power2Byte = 900_024,
    VolumeFlow = 900_025,
    RainAmount = 900_026,
    TemperatureF = 900_027,
    /// Wind speed in kilometres per hour (DPT 9.028).
    WspKmh = 900_028,
    AbsoluteHumidity = 900_029,
    ConcentrationUGM3 = 900_030,
    Enthalpy = 960_000,

    // DPT 10.xxx - Time
    TimeOfDay = 1_000_001,

    // DPT 11.xxx - Date
    Date = 1_100_001,

    // DPT 12.xxx - Unsigned 32-bit
    /// Four-byte unsigned count (DPT 12.001).
    Value4Ucount = 1_200_001,
    LongTimePeriodSec = 1_200_100,
    LongTimePeriodMin = 1_200_101,
    LongTimePeriodHrs = 1_200_102,
    VolumeLiquidLitre = 1_201_200,
    VolumeM3 = 1_201_201,

    // DPT 13.xxx - Signed 32-bit
    /// Four-byte signed count (DPT 13.001).
    Value4Count = 1_300_001,
    FlowRateM3H = 1_300_002,
    ActiveEnergy = 1_300_010,
    ApparantEnergy = 1_300_011,
    ReactiveEnergy = 1_300_012,
    ActiveEnergykWh = 1_300_013,
    ApparantEnergykVAh = 1_300_014,
    ReactiveEnergykVARh = 1_300_015,
    ActiveEnergyMWh = 1_300_016,
    LongDeltaTimeSec = 1_300_100,
    DeltaVolumeLiquidLitre = 1_301_200,
    DeltaVolumeM3 = 1_301_201,

    // DPT 14.xxx - 4-byte float
    Acceleration = 1_400_000,
    AccelerationAngular = 1_400_001,
    ActivationEnergy = 1_400_002,
    Activity = 1_400_003,
    Mol = 1_400_004,
    Amplitude = 1_400_005,
    AngleRad = 1_400_006,
    AngleDeg = 1_400_007,
    AngularMomentum = 1_400_008,
    AngularVelocity = 1_400_009,
    Area = 1_400_010,
    Capacitance = 1_400_011,
    ChargeDensitySurface = 1_400_012,
    ChargeDensityVolume = 1_400_013,
    Compressibility = 1_400_014,
    Conductance = 1_400_015,
    ElectricalConductivity = 1_400_016,
    Density = 1_400_017,
    ElectricCharge = 1_400_018,
    ElectricCurrent = 1_400_019,
    ElectricCurrentDensity = 1_400_020,
    ElectricDipoleMoment = 1_400_021,
    ElectricDisplacement = 1_400_022,
    ElectricFieldStrength = 1_400_023,
    ElectricFlux = 1_400_024,
    ElectricFluxDensity = 1_400_025,
    ElectricPolarization = 1_400_026,
    ElectricPotential = 1_400_027,
    ElectricPotentialDifference = 1_400_028,
    ElectromagneticMoment = 1_400_029,
    ElectromotiveForce = 1_400_030,
    Energy = 1_400_031,
    Force = 1_400_032,
    Frequency = 1_400_033,
    AngularFrequency = 1_400_034,
    HeatCapacity = 1_400_035,
    HeatFlowRate = 1_400_036,
    HeatQuantity = 1_400_037,
    Impedance = 1_400_038,
    Length = 1_400_039,
    LightQuantity = 1_400_040,
    Luminance = 1_400_041,
    LuminousFlux = 1_400_042,
    LuminousIntensity = 1_400_043,
    MagneticFieldStrength = 1_400_044,
    MagneticFlux = 1_400_045,
    MagneticFluxDensity = 1_400_046,
    MagneticMoment = 1_400_047,
    MagneticPolarization = 1_400_048,
    Magnetization = 1_400_049,
    MagnetomotiveForce = 1_400_050,
    Mass = 1_400_051,
    MassFlux = 1_400_052,
    Momentum = 1_400_053,
    PhaseAngleRad = 1_400_054,
    PhaseAngleDeg = 1_400_055,
    Power = 1_400_056,
    PowerFactor = 1_400_057,
    Pressure = 1_400_058,
    Reactance = 1_400_059,
    Resistance = 1_400_060,
    Resistivity = 1_400_061,
    SelfInductance = 1_400_062,
    SolidAngle = 1_400_063,
    SoundIntensity = 1_400_064,
    Speed = 1_400_065,
    Stress = 1_400_066,
    SurfaceTension = 1_400_067,
    CommonTemperature = 1_400_068,
    AbsoluteTemperature = 1_400_069,
    TemperatureDifference = 1_400_070,
    ThermalCapacity = 1_400_071,
    ThermalConductivity = 1_400_072,
    ThermoelectricPower = 1_400_073,
    TimeSeconds = 1_400_074,
    Torque = 1_400_075,
    Volume = 1_400_076,
    VolumeFlux = 1_400_077,
    Weight = 1_400_078,
    Work = 1_400_079,
    ApparentPower = 1_400_080,
    VolumeFluxMeter = 1_401_200,
    VolumeFluxLs = 1_401_201,

    // DPT 217.001 - Version
    Version = 21_700_001,
    DoubleNibble = 2_501_000,
    SceneInfo = 2_600_001,
    CombinedInfoOnOff = 2_700_001,
    ChannelActivation24 = 3_001_010,
    MBusAddress = 23_001_000,
    PrioritisedModeControl = 23_600_001,
    SceneConfig = 23_800_001,
    DALIDiagnostics = 23_800_600,
    DALIControlGearDiagnostic = 23_700_600,
    GeographicalLocation = 25_500_001,
    CombinedPosition = 24_000_800,
    /// Combined sunblind and shutter actuator status (DPT 241.800).
    StatusSAB = 24_100_800,
    AccessData = 1_500_000,
    HVACModeNext = 20_600_100,
    DHWModeNext = 20_600_102,
    OccupancyModeNext = 20_600_104,
    BuildingModeNext = 20_600_105,
    BurnerControllerStatus = 20_700_100,
    LockingSignal = 20_700_101,
    BoilerControllerDemand = 20_700_102,
    ActuatorPositionDemand = 20_700_104,
    ActuatorPositionStatus = 20_700_105,
    LightingActuatorStatus = 20_700_600,
    ScalingSpeed = 22_500_001,
    ScalingStepTime = 22_500_002,
    MeteringValue = 22_900_001,
    AlarmInfo = 21_900_001,
    BatteryInfo = 24_600_600,
    ConverterStatus = 24_400_600,
    ConverterInfoFix = 24_800_600,
    ConverterInfo = 27_200_600,
    ConverterTestResult = 24_500_600,
    ConverterTestInfo = 24_700_600,
    ColorTemperatureTransition = 24_900_600,
    XYYColorTransition = 24_300_600,
    ColorTemperatureControl = 25_000_600,
    RelativeControlRGBW = 25_200_600,
    RelativeControlXYY = 25_300_600,
    RelativeControlRGB = 25_400_600,
    ForcingSignal = 2_100_100,
    ForcingSignalCool = 2_100_101,
    RoomHeatingControllerStatus = 2_100_102,
    SolarDHWControllerStatus = 2_100_103,
    FuelTypeSet = 2_100_104,
    RoomCoolingControllerStatus = 2_100_105,
    VentilationControllerStatus = 2_100_106,
    LightActuatorErrorInfo = 2_100_601,
    RFFilterInfo = 2_101_001,
    SecurityReport = 2_101_002,
    ChannelActivation8 = 2_101_010,
    VirtualDryContact = 2_101_200,
    PhasesStatus = 2_101_201,
    RFModeInfo = 2_101_000,
    CombinedStatusRTSM = 2_100_107,
    GeneralStatus = 2_100_001,
    DeviceControl = 2_100_002,
    DHWControllerStatus = 2_200_100,
    SupportedMedia = 2_201_000,
    ChannelActivation16 = 2_201_010,
    RoomHeatingCoolingControllerStatus = 2_200_101,
    CombinedStatusHVA = 2_200_102,
    CombinedStatusRTC = 2_200_103,
    ForecastTemperature = 27_300_001,
    ForecastWindSpeed = 27_300_002,
    ForecastRelativeHumidity = 27_300_003,
    ForecastAbsoluteHumidity = 27_300_004,
    ForecastCO2 = 27_300_005,
    ForecastAirPollutants = 27_300_006,
    ForecastSunIntensity = 27_300_007,
    RoomTemperatureSetpoints3 = 22_200_100,
    RoomTemperatureSetpointShifts3 = 22_200_101,
    RoomTemperatureSetpoints4 = 27_500_100,
    RoomTemperatureSetpointShifts4 = 27_500_101,
    LanguageCodeAlpha2 = 23_400_001,
    RegionCodeAlpha2 = 23_400_002,

    // DPT 16.xxx - String
    StringAscii = 1_600_000,
    StringLatin1 = 1_600_001,

    // DPT 17.xxx - Scene Number
    SceneNumber = 1_700_001,

    // DPT 18.xxx - Scene Control
    SceneControl = 1_800_001,

    // DPT 19.xxx - Date and Time
    DateTime = 1_900_001,

    // DPT 20.xxx - HVAC
    ErrorClassSystem = 2_000_011,
    HVACMode = 2_000_102,
    HVACContrMode = 2_000_105,
    HVACStatus = 2_060_102,
    ChangeoverMode = 2_000_107,
    EnableHCStage = 2_000_116,

    // DPT 29.xxx - Signed 64-bit
    ActiveEnergy8Byte = 2_900_010,
    ApparantEnergy8Byte = 2_900_011,
    ReactiveEnergy8Byte = 2_900_012,

    // DPT 232.xxx - RGB Color
    ColorRGB = 23_200_600,

    // DPT 235.xxx - Tariff Active Energy
    TariffActiveEnergy = 23_500_001,

    // DPT 242.xxx - XYY Color
    ColorXYY = 24_200_600,

    // DPT 251.xxx - RGBW Color
    ColorRGBW = 25_100_600,
}

fn invalid_numeric_value(dpt: DptType, value: impl std::fmt::Display) -> ProtocolError {
    ProtocolError::DptError {
        dpt_type: dpt.number_str(),
        details: format!("Value {value} is outside the wire range"),
    }
}

impl DptType {
    /// Get the main DPT number (e.g., 9 for DPT 9.001).
    #[must_use]
    pub const fn main(&self) -> u16 {
        (*self as u32 / 100_000) as u16
    }

    /// Get the sub DPT number (e.g., 1 for DPT 9.001).
    #[must_use]
    pub const fn sub(&self) -> u16 {
        (*self as u32 % 100_000) as u16
    }

    /// Format as "main.sub" string (e.g., "9.001").
    #[must_use]
    pub fn number_str(&self) -> String {
        self.to_string()
    }

    /// Look up a `DptType` by main and sub numbers.
    #[must_use]
    pub fn from_number(main: u16, sub: u16) -> Option<Self> {
        let repr = u32::from(main)
            .checked_mul(100_000)?
            .checked_add(u32::from(sub))?;
        Self::from_repr(repr)
    }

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

    /// Get the byte length for the encoded payload.
    #[must_use]
    pub fn byte_length(&self) -> usize {
        match self.main() {
            1..=6 | 17 | 18 | 20 | 21 | 25 | 26 | 236 | 238 => 1,
            7..=9 | 22 | 207 | 217 | 234 | 237 | 244 | 246 => 2,
            10 | 11 | 30 | 206 | 225 | 232 | 240 | 250 | 254 => 3,
            248 | 252 => 5,
            272 => 7,
            247 => 12,
            12..=15 | 27 | 241 | 253 => 4,
            16 => 14,
            19 | 29 | 230 | 243 | 255 | 273 | 275 => 8,
            219 | 222 | 229 | 235 | 242 | 245 | 249 | 251 => 6,
            _ => 0,
        }
    }

    fn validate_mode(self, value: u8) -> Result<()> {
        let max = match self {
            Self::ErrorClassSystem => 18,
            Self::ChangeoverMode => 2,
            Self::EnableHCStage => 3,
            _ => return Ok(()),
        };
        if value > max {
            return Err(ProtocolError::DptError {
                dpt_type: self.number_str(),
                details: format!("Reserved enum value {value}"),
            }
            .into());
        }
        Ok(())
    }
}

impl std::fmt::Display for DptType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{:03}", self.main(), self.sub())
    }
}

impl std::str::FromStr for DptType {
    type Err = crate::error::KnxError;

    /// Parse a DPT number such as `"9.001"` or `"9.1"`.
    fn from_str(s: &str) -> Result<Self> {
        let dpt = s
            .split_once('.')
            .and_then(|(main, sub)| Self::from_number(main.parse().ok()?, sub.parse().ok()?));
        dpt.ok_or_else(|| {
            ProtocolError::DptError {
                dpt_type: s.to_owned(),
                details: "Unknown or invalid DPT number".to_owned(),
            }
            .into()
        })
    }
}

impl DptType {
    /// Zero-copy decode into the appropriate borrowed view.
    ///
    /// Checks the byte length and some type-specific encodings. It does not
    /// validate every field; for example, calendar ranges are not checked.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if the payload length is wrong or
    /// a checked encoding is invalid for this datapoint type.
    ///
    /// # Panics
    ///
    /// Panics if the internal DPT byte-length invariant is violated.
    pub fn decode_ref<'payload>(&self, bytes: &'payload [u8]) -> Result<DptView<'payload>> {
        let expected_len = self.byte_length();
        if expected_len > 0 && bytes.len() != expected_len {
            log_protocol!(
                LogLevel::Warn,
                "DPT {} decode failed: expected {} bytes, got {}",
                self.number_str(),
                expected_len,
                bytes.len()
            );
            return Err(ProtocolError::DptError {
                dpt_type: self.number_str(),
                details: format!("expected {} bytes, got {}", expected_len, bytes.len()),
            }
            .into());
        }

        match self.main() {
            1 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: bit={} raw=[{:02X}]",
                    self.number_str(),
                    bytes[0] & 0x01,
                    bytes[0]
                );
                Ok(DptView::Bool(BoolView(bytes)))
            }
            2 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: control={} value={} raw=[{:02X}]",
                    self.number_str(),
                    (bytes[0] & 0x02) != 0,
                    bytes[0] & 0x01,
                    bytes[0]
                );
                Ok(DptView::Control2(Control2View(bytes)))
            }
            3 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: step={} step_code={} raw=[{:02X}]",
                    self.number_str(),
                    (bytes[0] & 0x08) != 0,
                    bytes[0] & 0x07,
                    bytes[0]
                );
                Ok(DptView::Control(ControlView(bytes)))
            }
            4 => Ok(DptView::Character(CharacterView {
                data: bytes,
                latin1: self.sub() == 2,
            })),
            5 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[0]
                );
                Ok(DptView::U8(U8View(bytes)))
            }
            6 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X}]",
                    self.number_str(),
                    bytes[0] as i8,
                    bytes[0]
                );
                Ok(DptView::I8(I8View(bytes)))
            }
            7 => {
                let val = u16::from_be_bytes([bytes[0], bytes[1]]);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X},{:02X}]",
                    self.number_str(),
                    val,
                    bytes[0],
                    bytes[1]
                );
                Ok(DptView::U16(U16View(bytes)))
            }
            8 => {
                let val = i16::from_be_bytes([bytes[0], bytes[1]]);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X},{:02X}]",
                    self.number_str(),
                    val,
                    bytes[0],
                    bytes[1]
                );
                Ok(DptView::I16(I16View(bytes)))
            }
            9 => {
                if bytes == [0x7F, 0xFF] {
                    return Err(ProtocolError::DptError {
                        dpt_type: self.number_str(),
                        details: "Reserved invalid-data value 0x7FFF".to_string(),
                    }
                    .into());
                }
                super::dpt9::validate_subtype(self.sub(), super::dpt9::decode_wire_f64(bytes))?;
                let raw = (u16::from(bytes[0]) << 8) | u16::from(bytes[1]);
                let m = raw & 0x07FF;
                let sign = raw & 0x8000 != 0;
                let e = (raw >> 11) & 0x0F;
                let view = Float2ByteView(bytes);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: mantissa={}, exp={}, sign={}, value={:.2} raw=[{:02X},{:02X}]",
                    self.number_str(),
                    m,
                    e,
                    if sign { "-" } else { "+" },
                    view.as_f64(),
                    bytes[0],
                    bytes[1]
                );
                Ok(DptView::Float2Byte(view))
            }
            10 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: day={} hour={} min={} sec={} raw=[{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    (bytes[0] >> 5) & 0x07,
                    bytes[0] & 0x1F,
                    bytes[1] & 0x3F,
                    bytes[2] & 0x3F,
                    bytes[0],
                    bytes[1],
                    bytes[2]
                );
                Ok(DptView::Time(TimeView(bytes)))
            }
            11 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: day={} month={} year={} raw=[{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    bytes[0] & 0x1F,
                    bytes[1] & 0x0F,
                    bytes[2] & 0x7F,
                    bytes[0],
                    bytes[1],
                    bytes[2]
                );
                Ok(DptView::Date(DateView(bytes)))
            }
            12 => {
                let val = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    val,
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3]
                );
                Ok(DptView::U32(U32View(bytes)))
            }
            13 => {
                let val = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    val,
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3]
                );
                Ok(DptView::I32(I32View(bytes)))
            }
            14 => {
                let view = Float4ByteView(bytes);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: ieee754={:.6} raw=[{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    view.as_f64(),
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3]
                );
                Ok(DptView::Float4Byte(view))
            }
            217 => Ok(DptView::Version(VersionView(bytes))),
            26 => Ok(DptView::SceneInfo(SceneInfoView(bytes))),
            27 => Ok(DptView::CombinedInfoOnOff(CombinedInfoOnOffView(bytes))),
            30 => Ok(DptView::ChannelActivation24(ChannelActivation24View(bytes))),
            230 => Ok(DptView::MBusAddress(MBusAddressView(bytes))),
            247 => {
                super::dpt247::ConverterTestInfo::decode(bytes)?;
                Ok(DptView::ConverterTestInfo(ConverterTestInfoView(bytes)))
            }
            245 => {
                super::dpt245::ConverterTestResult::decode(
                    bytes.try_into().expect("validated length"),
                )?;
                Ok(DptView::ConverterTestResult(ConverterTestResultView(bytes)))
            }
            272 => {
                super::dpt272::ConverterInfo::decode(bytes.try_into().expect("validated length"))?;
                Ok(DptView::ConverterInfo(ConverterInfoView(bytes)))
            }
            248 => {
                super::dpt248::ConverterInfoFix::decode(
                    bytes.try_into().expect("validated length"),
                )?;
                Ok(DptView::ConverterInfoFix(ConverterInfoFixView(bytes)))
            }
            246 => BatteryInfoView::from_bytes(bytes).map(DptView::BatteryInfo),
            244 => {
                super::dpt244::ConverterStatus::decode([bytes[0], bytes[1]])?;
                Ok(DptView::ConverterStatus(ConverterStatusView(bytes)))
            }
            250 | 252..=254 => Ok(DptView::RelativeColor(RelativeColorView {
                data: bytes,
                main_type: self.main(),
            })),
            243 => Ok(DptView::XYYColorTransition(XYYColorTransitionView(bytes))),
            249 => Ok(DptView::ColorTemperatureTransition(
                ColorTemperatureTransitionView(bytes),
            )),
            219 => {
                super::dpt219::AlarmInfo::decode(bytes.try_into().expect("validated length"))?;
                Ok(DptView::AlarmInfo(AlarmInfoView(bytes)))
            }
            207 => {
                super::dpt207::decode_payload([bytes[0], bytes[1]], self.sub())?;
                Ok(DptView::Actuator(ActuatorView {
                    data: bytes,
                    subtype: self.sub(),
                }))
            }
            229 => {
                super::dpt229::MeteringValue::decode(bytes.try_into().expect("validated length"))?;
                Ok(DptView::MeteringValue(MeteringValueView(bytes)))
            }
            21 if self.sub() == 1000 => Ok(DptView::RFModeInfo(RFModeInfoView(bytes))),
            21 if self.sub() == 1 => Ok(DptView::GeneralStatus(GeneralStatusView(bytes))),
            21 if self.sub() == 1200 => {
                Ok(DptView::VirtualDryContact(VirtualDryContactView(bytes)))
            }
            21 if self.sub() == 1201 => Ok(DptView::PhasesStatus(PhasesStatusView(bytes))),
            21 if self.sub() == 1001 => Ok(DptView::RFFilterInfo(RFFilterInfoView(bytes))),
            21 if self.sub() == 1002 => Ok(DptView::SecurityReport(SecurityReportView(bytes))),
            21 if self.sub() == 1010 => {
                Ok(DptView::ChannelActivation8(ChannelActivation8View(bytes)))
            }
            21 if self.sub() == 601 => Ok(DptView::LightActuatorErrorInfo(
                LightActuatorErrorInfoView(bytes),
            )),
            21 if self.sub() == 100 => Ok(DptView::ForcingSignal(ForcingSignalView(bytes))),
            21 if self.sub() == 101 => Ok(DptView::ForcingSignalCool(ForcingSignalCoolView(bytes))),
            21 if self.sub() == 102 => Ok(DptView::RoomHeatingControllerStatus(
                RoomHeatingControllerStatusView(bytes),
            )),
            21 if self.sub() == 103 => Ok(DptView::SolarDHWControllerStatus(
                SolarDHWControllerStatusView(bytes),
            )),
            21 if self.sub() == 104 => Ok(DptView::FuelTypeSet(FuelTypeSetView(bytes))),
            21 if self.sub() == 105 => Ok(DptView::RoomCoolingControllerStatus(
                RoomCoolingControllerStatusView(bytes),
            )),
            21 if self.sub() == 106 => Ok(DptView::VentilationControllerStatus(
                VentilationControllerStatusView(bytes),
            )),
            21 if self.sub() == 2 => Ok(DptView::DeviceControl(DeviceControlView(bytes))),
            21 => Ok(DptView::StatusRTSM(StatusRTSMView(bytes))),
            22 if self.sub() == 100 => {
                Ok(DptView::DHWControllerStatus(DHWControllerStatusView(bytes)))
            }
            22 if self.sub() == 1000 => Ok(DptView::SupportedMedia(SupportedMediaView(bytes))),
            22 if self.sub() == 1010 => {
                Ok(DptView::ChannelActivation16(ChannelActivation16View(bytes)))
            }
            22 if self.sub() == 101 => Ok(DptView::RoomHeatingCoolingControllerStatus(
                RoomHeatingCoolingControllerStatusView(bytes),
            )),
            22 if self.sub() == 102 => Ok(DptView::StatusHVA(StatusHVAView(bytes))),
            22 => Ok(DptView::StatusRTC(StatusRTCView(bytes))),
            225 if self.sub() == 1 => Ok(DptView::ScalingSpeed(ScalingSpeedView { data: bytes })),
            225 => Ok(DptView::ScalingStepTime(ScalingStepTimeView {
                data: bytes,
            })),
            206 => {
                super::dpt206::ModeNext::decode([bytes[0], bytes[1], bytes[2]], self.sub())?;
                Ok(DptView::ModeNext(ModeNextView {
                    data: bytes,
                    subtype: self.sub(),
                }))
            }
            240 => Ok(DptView::CombinedPosition(CombinedPositionView(bytes))),
            241 => Ok(DptView::StatusSAB(StatusSABView(bytes))),
            15 => {
                super::dpt15::AccessData::decode(bytes.try_into().expect("validated length"))?;
                Ok(DptView::AccessData(AccessDataView(bytes)))
            }
            273 => {
                super::dpt273::Forecast::decode(bytes, self.sub())?;
                Ok(DptView::Forecast(ForecastView {
                    data: bytes,
                    subtype: self.sub(),
                }))
            }
            222 if self.sub() == 101 => {
                super::dpt_setpoints::RoomTemperatureSetpointShifts3::decode(bytes, true)?;
                Ok(DptView::SetpointShifts3(SetpointShifts3View {
                    data: bytes,
                }))
            }
            222 => {
                super::dpt_setpoints::RoomTemperatureSetpoints3::decode(bytes, false)?;
                Ok(DptView::Setpoints3(Setpoints3View { data: bytes }))
            }
            275 if self.sub() == 101 => {
                super::dpt_setpoints::RoomTemperatureSetpointShifts4::decode(bytes, true)?;
                Ok(DptView::SetpointShifts4(SetpointShifts4View {
                    data: bytes,
                }))
            }
            275 => {
                super::dpt_setpoints::RoomTemperatureSetpoints4::decode(bytes, false)?;
                Ok(DptView::Setpoints4(Setpoints4View { data: bytes }))
            }
            255 => {
                super::dpt255::GeographicalLocation::decode(
                    bytes.try_into().expect("validated length"),
                )?;
                Ok(DptView::GeographicalLocation(GeographicalLocationView(
                    bytes,
                )))
            }
            237 => {
                super::dpt237::DALIControlGearDiagnostic::decode([bytes[0], bytes[1]])?;
                Ok(DptView::DALIControlGearDiagnostic(
                    DALIControlGearDiagnosticView(bytes),
                ))
            }
            238 if self.sub() == 1 => Ok(DptView::SceneConfig(SceneConfigView(bytes))),
            238 => Ok(DptView::DALIDiagnostics(DALIDiagnosticsView(bytes))),
            236 => Ok(DptView::PrioritisedModeControl(PrioritisedModeControlView(
                bytes,
            ))),
            234 => {
                super::dpt234::decode_code(bytes, /* uppercase */ self.sub() == 2)?;
                Ok(DptView::Code(CodeView {
                    data: bytes,
                    uppercase: self.sub() == 2,
                }))
            }
            25 => {
                super::dpt25::DoubleNibble::decode(bytes[0])?;
                Ok(DptView::DoubleNibble(DoubleNibbleView(bytes)))
            }
            16 => {
                let view = StrView {
                    data: bytes,
                    latin1: self.sub() == 1,
                };
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: str={:?} len={}",
                    self.number_str(),
                    view.as_str(),
                    bytes.len()
                );
                Ok(DptView::Str(view))
            }
            17 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: scene={} raw=[{:02X}]",
                    self.number_str(),
                    (bytes[0] & 0x3F) + 1,
                    bytes[0]
                );
                Ok(DptView::Scene(SceneView(bytes)))
            }
            18 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: scene={} learn={} raw=[{:02X}]",
                    self.number_str(),
                    (bytes[0] & 0x3F) + 1,
                    bytes[0] & 0x80 != 0,
                    bytes[0]
                );
                Ok(DptView::Scene(SceneView(bytes)))
            }
            19 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: datetime raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3],
                    bytes[4],
                    bytes[5],
                    bytes[6],
                    bytes[7]
                );
                Ok(DptView::DateTime(DateTimeView(bytes)))
            }
            20 if self.sub() == 60_102 => Ok(DptView::U8(U8View(bytes))),
            20 => {
                self.validate_mode(bytes[0])?;
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: enum_value={} raw=[{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[0]
                );
                Ok(DptView::Enum(EnumView(bytes)))
            }
            29 => {
                let val = i64::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ]);
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: value={} raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    val,
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3],
                    bytes[4],
                    bytes[5],
                    bytes[6],
                    bytes[7]
                );
                Ok(DptView::I64(I64View(bytes)))
            }
            232 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: r={} g={} b={} raw=[{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[0],
                    bytes[1],
                    bytes[2]
                );
                Ok(DptView::Rgb(RgbView(bytes)))
            }
            235 => {
                if bytes.len() >= 8 {
                    let val = i64::from_be_bytes([
                        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6],
                        bytes[7],
                    ]);
                    log_protocol!(
                        LogLevel::Trace,
                        "DPT {} decode: value={} raw_len={}",
                        self.number_str(),
                        val,
                        bytes.len()
                    );
                    Ok(DptView::I64(I64View(&bytes[..8])))
                } else {
                    log_protocol!(
                        LogLevel::Warn,
                        "DPT {} decode failed: insufficient bytes for DPT 235 (got {})",
                        self.number_str(),
                        bytes.len()
                    );
                    Err(ProtocolError::DptError {
                        dpt_type: self.number_str(),
                        details: "insufficient bytes for DPT 235".to_string(),
                    }
                    .into())
                }
            }
            242 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: xyy raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3],
                    bytes[4],
                    bytes[5]
                );
                Ok(DptView::Xyy(XyyView(bytes)))
            }
            251 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} decode: rgbw raw=[{:02X},{:02X},{:02X},{:02X},{:02X},{:02X}]",
                    self.number_str(),
                    bytes[0],
                    bytes[1],
                    bytes[2],
                    bytes[3],
                    bytes[4],
                    bytes[5]
                );
                Ok(DptView::Rgbw(RgbwView(bytes)))
            }
            _ => {
                log_protocol!(
                    LogLevel::Warn,
                    "DPT {} decode failed: unsupported main number {}",
                    self.number_str(),
                    self.main()
                );
                Err(ProtocolError::DptError {
                    dpt_type: self.number_str(),
                    details: "unsupported DPT main number".to_string(),
                }
                .into())
            }
        }
    }
}

impl DptType {
    /// Encode a `DptPayload` into raw bytes for this DPT type.
    ///
    /// DPT 14 values are converted from `f64` to `f32`, so finite values may
    /// lose precision or underflow to zero.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if the payload variant does not
    /// match this datapoint type, or its value cannot be encoded for it.
    pub fn encode(&self, payload: &DptPayload) -> Result<Vec<u8>> {
        use super::DptValue as _;

        let result: Result<Vec<u8>> = match (self.main(), payload) {
            (1, DptPayload::Bool(v)) => Ok(vec![u8::from(*v)]),
            (2, DptPayload::BinaryControl { control, value }) => {
                Ok(vec![(if *control { 0x02 } else { 0 }) | u8::from(*value)])
            }
            (3, DptPayload::Control { step, step_code }) => {
                if *step_code > 7 {
                    return Err(invalid_numeric_value(*self, *step_code).into());
                }
                Ok(vec![(if *step { 0x08 } else { 0 }) | *step_code])
            }
            (4, DptPayload::String(value)) => {
                Ok(super::dpt4::encode_character(value, /* latin1 */ self.sub() == 2)?.to_vec())
            }
            (5, DptPayload::UnsignedInt(v)) => Ok(vec![
                u8::try_from(*v).map_err(|_| invalid_numeric_value(*self, *v))?,
            ]),
            (6, DptPayload::SignedInt(v)) => Ok(i8::try_from(*v)
                .map_err(|_| invalid_numeric_value(*self, *v))?
                .to_be_bytes()
                .to_vec()),
            (7, DptPayload::UnsignedInt(v)) => Ok(u16::try_from(*v)
                .map_err(|_| invalid_numeric_value(*self, *v))?
                .to_be_bytes()
                .to_vec()),
            (8, DptPayload::SignedInt(v)) => Ok(i16::try_from(*v)
                .map_err(|_| invalid_numeric_value(*self, *v))?
                .to_be_bytes()
                .to_vec()),
            (9, DptPayload::Float(v)) => {
                super::dpt9::validate_subtype(self.sub(), *v)?;
                let mut bytes = [0; 2];
                super::dpt9::encode_2byte_float_to_bytes(*v, &mut bytes)?;
                super::dpt9::validate_subtype(self.sub(), super::dpt9::decode_wire_f64(&bytes))?;
                Ok(bytes.to_vec())
            }
            (
                10,
                DptPayload::Time {
                    day,
                    hour,
                    minute,
                    second,
                },
            ) => Ok(
                super::dpt10::TimeOfDay::try_new(*day, *hour, *minute, *second)?
                    .as_bytes()
                    .to_vec(),
            ),
            (11, DptPayload::Date { day, month, year }) => {
                if (1990..=2089).contains(year) {
                    let y = if *year >= 2000 {
                        (*year - 2000) as u8
                    } else {
                        (*year - 1900) as u8
                    };
                    Ok(super::dpt11::Date::try_new(*day, *month, y)?
                        .as_bytes()
                        .to_vec())
                } else {
                    Err(ProtocolError::DptError {
                        dpt_type: self.number_str(),
                        details: format!("year {year} out of range 1990-2089 for DPT 11"),
                    }
                    .into())
                }
            }
            (
                19,
                DptPayload::DateTime {
                    year,
                    month,
                    day,
                    day_of_week,
                    hour,
                    minute,
                    second,
                },
            ) => {
                if (1900..=2155).contains(year) {
                    Ok(super::dpt19::DateTime::try_new(
                        (*year - 1900) as u8,
                        *month,
                        *day,
                        *day_of_week,
                        *hour,
                        *minute,
                        *second,
                    )?
                    .as_bytes()
                    .to_vec())
                } else {
                    Err(ProtocolError::DptError {
                        dpt_type: self.number_str(),
                        details: format!("year {year} out of range 1900-2155 for DPT 19"),
                    }
                    .into())
                }
            }
            (12, DptPayload::UnsignedInt(v)) => Ok(u32::try_from(*v)
                .map_err(|_| invalid_numeric_value(*self, *v))?
                .to_be_bytes()
                .to_vec()),
            (13, DptPayload::SignedInt(v)) => Ok(i32::try_from(*v)
                .map_err(|_| invalid_numeric_value(*self, *v))?
                .to_be_bytes()
                .to_vec()),
            (14, DptPayload::Float(v)) => {
                if !v.is_finite() || !(f64::from(f32::MIN)..=f64::from(f32::MAX)).contains(v) {
                    return Err(invalid_numeric_value(*self, *v).into());
                }
                Ok((*v as f32).to_be_bytes().to_vec())
            }
            (16, DptPayload::String(s)) => {
                let bytes = if self.sub() == 1 {
                    super::dpt16::encode_latin1_payload(s)?
                } else {
                    super::dpt16::encode_ascii_payload(s)?
                };
                Ok(bytes.to_vec())
            }
            (17, DptPayload::Scene(n)) => {
                Ok(super::dpt17::SceneNumber::try_new(*n)?.as_bytes().to_vec())
            }
            (18, DptPayload::SceneControl { scene, learn }) => {
                let command = if *learn {
                    super::dpt18::SceneCommand::Learn
                } else {
                    super::dpt18::SceneCommand::Activate
                };
                Ok(super::dpt18::SceneControl::try_new(*scene, command)?
                    .as_bytes()
                    .to_vec())
            }
            (20, DptPayload::UnsignedInt(v)) if self.sub() == 60_102 && *v <= 255 => {
                Ok(vec![*v as u8])
            }
            (20, DptPayload::Enum(v)) => {
                self.validate_mode(*v)?;
                Ok(vec![*v])
            }
            (29, DptPayload::SignedInt(v)) => Ok(v.to_be_bytes().to_vec()),
            (217, DptPayload::Version(value)) => Ok(value.encode()?.to_vec()),
            (25, DptPayload::DoubleNibble(value)) => Ok(vec![value.encode()?]),
            (26, DptPayload::SceneInfo(value)) => Ok(vec![value.encode()?]),
            (27, DptPayload::CombinedInfoOnOff(value)) => Ok(value.encode().to_vec()),
            (30, DptPayload::ChannelActivation24(value)) => Ok(value.encode().to_vec()),
            (230, DptPayload::MBusAddress(value)) => Ok(value.encode().to_vec()),
            (247, DptPayload::ConverterTestInfo(value)) => Ok(value.encode()?.to_vec()),
            (245, DptPayload::ConverterTestResult(value)) => Ok(value.encode()?.to_vec()),
            (272, DptPayload::ConverterInfo(value)) => Ok(value.encode()?.to_vec()),
            (248, DptPayload::ConverterInfoFix(value)) => Ok(value.encode()?.to_vec()),
            (246, DptPayload::BatteryInfo(value)) => Ok(value.encode()?.to_vec()),
            (244, DptPayload::ConverterStatus(value)) => Ok(value.encode()?.to_vec()),
            (250, DptPayload::ColorTemperatureControl(value)) => Ok(value.encode().to_vec()),
            (252, DptPayload::RelativeControlRGBW(value)) => Ok(value.encode().to_vec()),
            (253, DptPayload::RelativeControlXYY(value)) => Ok(value.encode().to_vec()),
            (254, DptPayload::RelativeControlRGB(value)) => Ok(value.encode().to_vec()),
            (243, DptPayload::XYYColorTransition(value)) => Ok(value.encode()?.to_vec()),
            (249, DptPayload::ColorTemperatureTransition(value)) => Ok(value.encode()?.to_vec()),
            (219, DptPayload::AlarmInfo(value)) => Ok(value.encode()?.to_vec()),
            (207, DptPayload::BurnerControllerStatus(value)) if self.sub() == 100 => {
                Ok(value.encode()?.to_vec())
            }
            (207, DptPayload::LockingSignal(value)) if self.sub() == 101 => {
                Ok(value.encode()?.to_vec())
            }
            (207, DptPayload::BoilerControllerDemand(value)) if self.sub() == 102 => {
                Ok(value.encode()?.to_vec())
            }
            (207, DptPayload::ActuatorPositionDemand(value)) if self.sub() == 104 => {
                Ok(value.encode()?.to_vec())
            }
            (207, DptPayload::ActuatorPositionStatus(value)) if self.sub() == 105 => {
                Ok(value.encode()?.to_vec())
            }
            (207, DptPayload::LightingActuatorStatus(value)) if self.sub() == 600 => {
                Ok(value.encode()?.to_vec())
            }
            (229, DptPayload::MeteringValue(value)) => Ok(value.encode()?.to_vec()),
            (21, DptPayload::LightActuatorErrorInfo(value)) if self.sub() == 601 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::RFFilterInfo(value)) if self.sub() == 1001 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::SecurityReport(value)) if self.sub() == 1002 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::ChannelActivation8(value)) if self.sub() == 1010 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::VirtualDryContact(value)) if self.sub() == 1200 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::PhasesStatus(value)) if self.sub() == 1201 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::RFModeInfo(value)) if self.sub() == 1000 => {
                Ok(value.encode()?.to_vec())
            }
            (21, DptPayload::StatusRTSM(value)) if self.sub() == 107 => Ok(value.encode().to_vec()),
            (21, DptPayload::ForcingSignal(value)) if self.sub() == 100 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::ForcingSignalCool(value)) if self.sub() == 101 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::RoomHeatingControllerStatus(value)) if self.sub() == 102 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::SolarDHWControllerStatus(value)) if self.sub() == 103 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::FuelTypeSet(value)) if self.sub() == 104 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::RoomCoolingControllerStatus(value)) if self.sub() == 105 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::VentilationControllerStatus(value)) if self.sub() == 106 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::GeneralStatus(value)) if self.sub() == 1 => {
                Ok(value.encode().to_vec())
            }
            (21, DptPayload::DeviceControl(value)) if self.sub() == 2 => {
                Ok(value.encode().to_vec())
            }
            (22, DptPayload::DHWControllerStatus(value)) if self.sub() == 100 => {
                Ok(value.encode().to_vec())
            }
            (22, DptPayload::SupportedMedia(value)) if self.sub() == 1000 => {
                Ok(value.encode().to_vec())
            }
            (22, DptPayload::ChannelActivation16(value)) if self.sub() == 1010 => {
                Ok(value.encode().to_vec())
            }
            (22, DptPayload::RoomHeatingCoolingControllerStatus(value)) if self.sub() == 101 => {
                Ok(value.encode().to_vec())
            }
            (22, DptPayload::StatusHVA(value)) if self.sub() == 102 => Ok(value.encode().to_vec()),
            (22, DptPayload::StatusRTC(value)) if self.sub() == 103 => Ok(value.encode().to_vec()),
            (225, DptPayload::ScalingSpeed(value)) if self.sub() == 1 => {
                Ok(value.encode()?.to_vec())
            }
            (225, DptPayload::ScalingStepTime(value)) if self.sub() == 2 => {
                Ok(value.encode()?.to_vec())
            }
            (206, DptPayload::ModeNext(value)) => Ok(value.encode(self.sub())?.to_vec()),
            (240, DptPayload::CombinedPosition(value)) => Ok(value.encode()?.to_vec()),
            (241, DptPayload::StatusSAB(value)) => Ok(value.encode()?.to_vec()),
            (15, DptPayload::AccessData(value)) => Ok(value.encode()?.to_vec()),
            (273, DptPayload::Forecast(value)) => Ok(value.encode(self.sub())?.to_vec()),
            (222, DptPayload::Setpoints3(value)) if self.sub() == 100 => value.encode(false),
            (222, DptPayload::SetpointShifts3(value)) if self.sub() == 101 => value.encode(true),
            (275, DptPayload::Setpoints4(value)) if self.sub() == 100 => value.encode(false),
            (275, DptPayload::SetpointShifts4(value)) if self.sub() == 101 => value.encode(true),
            (255, DptPayload::GeographicalLocation(value)) => Ok(value.encode()?.to_vec()),
            (237, DptPayload::DALIControlGearDiagnostic(value)) => Ok(value.encode()?.to_vec()),
            (236, DptPayload::PrioritisedModeControl(value)) => Ok(vec![value.encode()?]),
            (238, DptPayload::SceneConfig(value)) if self.sub() == 1 => Ok(vec![value.encode()?]),
            (238, DptPayload::DALIDiagnostics(value)) if self.sub() == 600 => {
                Ok(vec![value.encode()?])
            }
            (234, DptPayload::String(value)) => {
                Ok(super::dpt234::encode_code(value, /* uppercase */ self.sub() == 2)?.to_vec())
            }
            (232, DptPayload::ColorRGB { r, g, b }) => Ok(vec![*r, *g, *b]),
            (242, DptPayload::ColorXYY { x, y, brightness }) => {
                if !(0.0..=1.0).contains(x) || !(0.0..=1.0).contains(y) {
                    return Err(ProtocolError::DptError {
                        dpt_type: self.number_str(),
                        details: format!(
                            "Color coordinates must be finite and in 0..=1: x={x}, y={y}"
                        ),
                    }
                    .into());
                }
                let xr = (*x * 65535.0) as u16;
                let yr = (*y * 65535.0) as u16;
                let mut bytes = Vec::with_capacity(6);
                bytes.extend_from_slice(&xr.to_be_bytes());
                bytes.extend_from_slice(&yr.to_be_bytes());
                bytes.push(*brightness);
                bytes.push(0x03); // validity flags
                Ok(bytes)
            }
            (251, DptPayload::ColorRGBW { r, g, b, w }) => Ok(vec![*r, *g, *b, *w, 0x00, 0x0F]),
            _ => Err(ProtocolError::DptError {
                dpt_type: self.number_str(),
                details: format!(
                    "cannot encode {:?} for DPT {}",
                    std::mem::discriminant(payload),
                    self.number_str()
                ),
            }
            .into()),
        };
        match &result {
            Ok(_) if self.main() == 15 => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} encode: [redacted]",
                    self.number_str()
                );
            }
            Ok(bytes) => {
                log_protocol!(
                    LogLevel::Trace,
                    "DPT {} encode: {:?} → {:02X?}",
                    self.number_str(),
                    payload,
                    bytes
                );
            }
            Err(e) => {
                log_protocol!(
                    LogLevel::Warn,
                    "DPT {} encode failed: {}",
                    self.number_str(),
                    e
                );
            }
        }
        result
    }
}
