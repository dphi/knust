use super::DptView;
use super::dpt_payload::DptPayload;
use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use std::fmt::{Display, Formatter};

// Subtype numbers are u16, so this value identifies a generic type without
// colliding with a real subtype, including 14.000.
const GENERIC_SUBTYPE: u32 = u16::MAX as u32 + 1;

/// Runtime DPT type identity.
///
/// Generic types have a main number but no subtype.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, strum::FromRepr, strum::EnumProperty, strum::EnumIter,
)]
#[repr(u32)]
#[non_exhaustive]
pub enum DptType {
    /// Generic one-bit boolean, without a subtype.
    #[strum(props(value_type = "1bit"))]
    GenericBoolean = 165_536,
    /// Generic two-bit control, without a subtype.
    #[strum(props(value_type = "2bit"))]
    GenericBinaryControl = 265_536,
    /// Generic unsigned one-byte integer, without a subtype.
    #[strum(props(value_type = "1byte_unsigned"))]
    GenericUnsigned8 = 565_536,
    /// Generic signed one-byte integer, without a subtype.
    #[strum(props(value_type = "1byte_signed"))]
    GenericSigned8 = 665_536,
    /// Generic unsigned two-byte integer, without a subtype.
    #[strum(props(value_type = "2byte_unsigned"))]
    GenericUnsigned16 = 765_536,
    /// Generic signed two-byte integer, without a subtype.
    #[strum(props(value_type = "2byte_signed"))]
    GenericSigned16 = 865_536,
    /// Generic KNX two-byte float, without a subtype.
    #[strum(props(value_type = "2byte_float"))]
    GenericFloat16 = 965_536,
    /// Generic unsigned four-byte integer, without a subtype.
    #[strum(props(value_type = "4byte_unsigned"))]
    GenericUnsigned32 = 1_265_536,
    /// Generic signed four-byte integer, without a subtype.
    #[strum(props(value_type = "4byte_signed"))]
    GenericSigned32 = 1_365_536,
    /// Generic four-byte float, without a subtype.
    #[strum(props(value_type = "4byte_float"))]
    GenericFloat32 = 1_465_536,
    /// Generic signed eight-byte integer, without a subtype.
    #[strum(props(value_type = "8byte_signed"))]
    GenericSigned64 = 2_965_536,

    // DPT 1.xxx - Boolean
    /// KNX datapoint type 1.001.
    #[strum(props(value_type = "switch"))]
    Switch = 100_001,
    /// KNX datapoint type 1.002.
    #[strum(props(value_type = "bool"))]
    Bool = 100_002,
    /// KNX datapoint type 1.003.
    #[strum(props(value_type = "enable"))]
    Enable = 100_003,
    /// KNX datapoint type 1.004.
    #[strum(props(value_type = "ramp"))]
    Ramp = 100_004,
    /// KNX datapoint type 1.005.
    #[strum(props(value_type = "alarm"))]
    Alarm = 100_005,
    /// KNX datapoint type 1.006.
    #[strum(props(value_type = "binary_value"))]
    BinaryValue = 100_006,
    /// KNX datapoint type 1.007.
    #[strum(props(value_type = "step"))]
    Step = 100_007,
    /// KNX datapoint type 1.008.
    #[strum(props(value_type = "up_down"))]
    UpDown = 100_008,
    /// KNX datapoint type 1.009.
    #[strum(props(value_type = "open_close"))]
    OpenClose = 100_009,
    /// KNX datapoint type 1.010.
    #[strum(props(value_type = "start"))]
    Start = 100_010,
    /// KNX datapoint type 1.011.
    #[strum(props(value_type = "state"))]
    State = 100_011,
    /// KNX datapoint type 1.012.
    #[strum(props(value_type = "invert"))]
    Invert = 100_012,
    /// KNX datapoint type 1.013.
    #[strum(props(value_type = "dim_send_style"))]
    DimSendStyle = 100_013,
    /// KNX datapoint type 1.014.
    #[strum(props(value_type = "input_source"))]
    InputSource = 100_014,
    /// KNX datapoint type 1.015.
    #[strum(props(value_type = "reset"))]
    Reset = 100_015,
    /// KNX datapoint type 1.016.
    #[strum(props(value_type = "ack"))]
    Ack = 100_016,
    /// KNX datapoint type 1.017.
    #[strum(props(value_type = "trigger"))]
    Trigger = 100_017,
    /// KNX datapoint type 1.018.
    #[strum(props(value_type = "occupancy"))]
    Occupancy = 100_018,
    /// KNX datapoint type 1.019.
    #[strum(props(value_type = "window_door"))]
    WindowDoor = 100_019,
    /// KNX datapoint type 1.021.
    #[strum(props(value_type = "logical_function"))]
    LogicalFunction = 100_021,
    /// KNX datapoint type 1.022.
    #[strum(props(value_type = "scene_ab"))]
    SceneAB = 100_022,
    /// KNX datapoint type 1.023.
    #[strum(props(value_type = "shutter_blinds_mode"))]
    ShutterBlindsMode = 100_023,
    /// KNX datapoint type 1.024.
    #[strum(props(value_type = "day_night"))]
    DayNight = 100_024,
    /// KNX datapoint type 1.100.
    #[strum(props(value_type = "heat_cool"))]
    HeatCool = 100_100,
    /// KNX datapoint type 1.1200.
    #[strum(props(value_type = "consumer_producer"))]
    ConsumerProducer = 101_200,
    /// KNX datapoint type 1.1201.
    #[strum(props(value_type = "energy_direction"))]
    EnergyDirection = 101_201,

    // DPT 2.xxx - 2-bit control (control bit + value bit)
    /// KNX datapoint type 2.001.
    #[strum(props(value_type = "switch_control"))]
    SwitchControl = 200_001,
    /// KNX datapoint type 2.002.
    #[strum(props(value_type = "bool_control"))]
    BoolControl = 200_002,
    /// KNX datapoint type 2.003.
    #[strum(props(value_type = "enable_control"))]
    EnableControl = 200_003,
    /// KNX datapoint type 2.004.
    #[strum(props(value_type = "ramp_control"))]
    RampControl = 200_004,
    /// KNX datapoint type 2.005.
    #[strum(props(value_type = "alarm_control"))]
    AlarmControl = 200_005,
    /// KNX datapoint type 2.006.
    #[strum(props(value_type = "binary_value_control"))]
    BinaryValueControl = 200_006,
    /// KNX datapoint type 2.007.
    #[strum(props(value_type = "step_control"))]
    StepControl = 200_007,
    /// KNX datapoint type 2.008.
    #[strum(props(value_type = "direction1_control"))]
    Direction1Control = 200_008,
    /// KNX datapoint type 2.009.
    #[strum(props(value_type = "direction2_control"))]
    Direction2Control = 200_009,
    /// KNX datapoint type 2.010.
    #[strum(props(value_type = "start_control"))]
    StartControl = 200_010,
    /// KNX datapoint type 2.011.
    #[strum(props(value_type = "state_control"))]
    StateControl = 200_011,
    /// KNX datapoint type 2.012.
    #[strum(props(value_type = "invert_control"))]
    InvertControl = 200_012,

    // DPT 3.xxx - Control
    /// KNX datapoint type 3.007.
    #[strum(props(value_type = "control_dimming"))]
    ControlDimming = 300_007,
    /// KNX datapoint type 3.008.
    #[strum(props(value_type = "control_blinds"))]
    ControlBlinds = 300_008,

    // DPT 4.xxx - Character
    /// KNX datapoint type 4.001.
    #[strum(props(value_type = "character"))]
    Character = 400_001,
    /// KNX datapoint type 4.002.
    #[strum(props(value_type = "character_latin_1"))]
    CharacterLatin1 = 400_002,

    // DPT 5.xxx - Unsigned 8-bit
    /// KNX datapoint type 5.001.
    #[strum(props(value_type = "percent"))]
    Scaling = 500_001,
    /// KNX datapoint type 5.003.
    #[strum(props(value_type = "angle"))]
    Angle = 500_003,
    /// KNX datapoint type 5.004.
    #[strum(props(value_type = "percentU8"))]
    PercentU8 = 500_004,
    /// KNX datapoint type 5.005.
    #[strum(props(value_type = "decimal_factor"))]
    DecimalFactor = 500_005,
    /// KNX datapoint type 5.006.
    #[strum(props(value_type = "tariff"))]
    Tariff = 500_006,
    /// One-byte unsigned count (DPT 5.010).
    /// KNX datapoint type 5.010.
    #[strum(props(value_type = "pulse"))]
    Value1Ucount = 500_010,
    /// KNX datapoint type 5.100.
    #[strum(props(value_type = "fan_stage"))]
    FanStage = 500_100,

    // DPT 6.xxx - Signed 8-bit
    /// Signed one-byte percentage value (DPT 6.001).
    /// KNX datapoint type 6.001.
    #[strum(props(value_type = "percentV8"))]
    PercentV8 = 600_001,
    /// One-byte signed count (DPT 6.010).
    /// KNX datapoint type 6.010.
    #[strum(props(value_type = "counter_pulses"))]
    Value1Count = 600_010,

    // DPT 7.xxx - Unsigned 16-bit
    /// Two-byte unsigned count (DPT 7.001).
    /// KNX datapoint type 7.001.
    #[strum(props(value_type = "pulse_2byte"))]
    Value2Ucount = 700_001,
    /// KNX datapoint type 7.002.
    #[strum(props(value_type = "time_period_msec"))]
    TimePeriodMsec = 700_002,
    /// KNX datapoint type 7.003.
    #[strum(props(value_type = "time_period_10msec"))]
    TimePeriod10Msec = 700_003,
    /// KNX datapoint type 7.004.
    #[strum(props(value_type = "time_period_100msec"))]
    TimePeriod100Msec = 700_004,
    /// KNX datapoint type 7.005.
    #[strum(props(value_type = "time_period_sec"))]
    TimePeriodSec = 700_005,
    /// KNX datapoint type 7.006.
    #[strum(props(value_type = "time_period_min"))]
    TimePeriodMin = 700_006,
    /// KNX datapoint type 7.007.
    #[strum(props(value_type = "time_period_hrs"))]
    TimePeriodHrs = 700_007,
    /// KNX property-data-type identifier (DPT 7.010).
    /// KNX datapoint type 7.010.
    #[strum(props(value_type = "prop_data_type"))]
    PropDataType = 700_010,
    /// KNX datapoint type 7.011.
    #[strum(props(value_type = "length_mm"))]
    LengthMm = 700_011,
    /// Unsigned electric current in milliamperes (DPT 7.012).
    /// KNX datapoint type 7.012.
    #[strum(props(value_type = "current"))]
    UElCurrentmA = 700_012,
    /// KNX datapoint type 7.013.
    #[strum(props(value_type = "brightness"))]
    Brightness = 700_013,
    /// KNX datapoint type 7.600.
    #[strum(props(value_type = "color_temperature"))]
    ColorTemperature = 700_600,

    // DPT 8.xxx - Signed 16-bit
    /// Two-byte signed count (DPT 8.001).
    /// KNX datapoint type 8.001.
    #[strum(props(value_type = "pulse_2byte_signed"))]
    Value2Count = 800_001,
    /// KNX datapoint type 8.002.
    #[strum(props(value_type = "delta_time_ms"))]
    DeltaTimeMsec = 800_002,
    /// KNX datapoint type 8.003.
    #[strum(props(value_type = "delta_time_10ms"))]
    DeltaTime10Msec = 800_003,
    /// KNX datapoint type 8.004.
    #[strum(props(value_type = "delta_time_100ms"))]
    DeltaTime100Msec = 800_004,
    /// KNX datapoint type 8.005.
    #[strum(props(value_type = "delta_time_sec"))]
    DeltaTimeSec = 800_005,
    /// KNX datapoint type 8.006.
    #[strum(props(value_type = "delta_time_min"))]
    DeltaTimeMin = 800_006,
    /// KNX datapoint type 8.007.
    #[strum(props(value_type = "delta_time_hrs"))]
    DeltaTimeHrs = 800_007,
    /// KNX datapoint type 8.010.
    #[strum(props(value_type = "percentV16"))]
    PercentV16 = 800_010,
    /// KNX datapoint type 8.011.
    #[strum(props(value_type = "rotation_angle"))]
    RotationAngle = 800_011,
    /// KNX datapoint type 8.012.
    #[strum(props(value_type = "length_m"))]
    LengthM = 800_012,

    // DPT 9.xxx - 2-byte float
    /// KNX datapoint type 9.001.
    #[strum(props(value_type = "temperature"))]
    Temperature = 900_001,
    /// KNX datapoint type 9.002.
    #[strum(props(value_type = "temperature_difference_2byte"))]
    TemperatureDifference2Byte = 900_002,
    /// Temperature change per hour, in kelvins per hour (DPT 9.003).
    /// KNX datapoint type 9.003.
    #[strum(props(value_type = "temperature_a"))]
    TemperatureA = 900_003,
    /// KNX datapoint type 9.004.
    #[strum(props(value_type = "illuminance"))]
    Lux = 900_004,
    /// Wind speed in metres per second (DPT 9.005).
    /// KNX datapoint type 9.005.
    #[strum(props(value_type = "wind_speed_ms"))]
    Wsp = 900_005,
    /// KNX datapoint type 9.006.
    #[strum(props(value_type = "pressure_2byte"))]
    Pressure2Byte = 900_006,
    /// KNX datapoint type 9.007.
    #[strum(props(value_type = "humidity"))]
    Humidity = 900_007,
    /// KNX datapoint type 9.008.
    #[strum(props(value_type = "ppm"))]
    PartsPerMillion = 900_008,
    /// KNX datapoint type 9.009.
    #[strum(props(value_type = "air_flow"))]
    AirFlow = 900_009,
    /// Time interval in seconds (DPT 9.010).
    /// KNX datapoint type 9.010.
    #[strum(props(value_type = "time_1"))]
    Time1 = 900_010,
    /// Time interval in milliseconds (DPT 9.011).
    /// KNX datapoint type 9.011.
    #[strum(props(value_type = "time_2"))]
    Time2 = 900_011,
    /// KNX datapoint type 9.020.
    #[strum(props(value_type = "voltage"))]
    Voltage = 900_020,
    /// KNX datapoint type 9.021.
    #[strum(props(value_type = "curr"))]
    Current = 900_021,
    /// KNX datapoint type 9.022.
    #[strum(props(value_type = "power_density"))]
    PowerDensity = 900_022,
    /// KNX datapoint type 9.023.
    #[strum(props(value_type = "kelvin_per_percent"))]
    KelvinPerPercent = 900_023,
    /// KNX datapoint type 9.024.
    #[strum(props(value_type = "power_2byte"))]
    Power2Byte = 900_024,
    /// KNX datapoint type 9.025.
    #[strum(props(value_type = "volume_flow"))]
    VolumeFlow = 900_025,
    /// KNX datapoint type 9.026.
    #[strum(props(value_type = "rain_amount"))]
    RainAmount = 900_026,
    /// KNX datapoint type 9.027.
    #[strum(props(value_type = "temperature_f"))]
    TemperatureF = 900_027,
    /// Wind speed in kilometres per hour (DPT 9.028).
    /// KNX datapoint type 9.028.
    #[strum(props(value_type = "wind_speed_kmh"))]
    WspKmh = 900_028,
    /// KNX datapoint type 9.029.
    #[strum(props(value_type = "absolute_humidity"))]
    AbsoluteHumidity = 900_029,
    /// KNX datapoint type 9.030.
    #[strum(props(value_type = "concentration_ugm3"))]
    ConcentrationUGM3 = 900_030,
    /// KNX datapoint type 9.60000.
    #[strum(props(value_type = "enthalpy"))]
    Enthalpy = 960_000,

    // DPT 10.xxx - Time
    /// KNX datapoint type 10.001.
    #[strum(props(value_type = "time"))]
    TimeOfDay = 1_000_001,

    // DPT 11.xxx - Date
    /// KNX datapoint type 11.001.
    #[strum(props(value_type = "date"))]
    Date = 1_100_001,

    // DPT 12.xxx - Unsigned 32-bit
    /// Four-byte unsigned count (DPT 12.001).
    /// KNX datapoint type 12.001.
    #[strum(props(value_type = "pulse_4_ucount"))]
    Value4Ucount = 1_200_001,
    /// KNX datapoint type 12.100.
    #[strum(props(value_type = "long_time_period_sec"))]
    LongTimePeriodSec = 1_200_100,
    /// KNX datapoint type 12.101.
    #[strum(props(value_type = "long_time_period_min"))]
    LongTimePeriodMin = 1_200_101,
    /// KNX datapoint type 12.102.
    #[strum(props(value_type = "long_time_period_hrs"))]
    LongTimePeriodHrs = 1_200_102,
    /// KNX datapoint type 12.1200.
    #[strum(props(value_type = "volume_liquid_litre"))]
    VolumeLiquidLitre = 1_201_200,
    /// KNX datapoint type 12.1201.
    #[strum(props(value_type = "volume_m3"))]
    VolumeM3 = 1_201_201,

    // DPT 13.xxx - Signed 32-bit
    /// Four-byte signed count (DPT 13.001).
    /// KNX datapoint type 13.001.
    #[strum(props(value_type = "pulse_4byte"))]
    Value4Count = 1_300_001,
    /// KNX datapoint type 13.002.
    #[strum(props(value_type = "flow_rate_m3h"))]
    FlowRateM3H = 1_300_002,
    /// KNX datapoint type 13.010.
    #[strum(props(value_type = "active_energy"))]
    ActiveEnergy = 1_300_010,
    /// KNX datapoint type 13.011.
    #[strum(props(value_type = "apparant_energy"))]
    ApparantEnergy = 1_300_011,
    /// KNX datapoint type 13.012.
    #[strum(props(value_type = "reactive_energy"))]
    ReactiveEnergy = 1_300_012,
    /// KNX datapoint type 13.013.
    #[strum(props(value_type = "active_energy_kwh"))]
    ActiveEnergykWh = 1_300_013,
    /// KNX datapoint type 13.014.
    #[strum(props(value_type = "apparant_energy_kvah"))]
    ApparantEnergykVAh = 1_300_014,
    /// KNX datapoint type 13.015.
    #[strum(props(value_type = "reactive_energy_kvarh"))]
    ReactiveEnergykVARh = 1_300_015,
    /// KNX datapoint type 13.016.
    #[strum(props(value_type = "active_energy_mwh"))]
    ActiveEnergyMWh = 1_300_016,
    /// KNX datapoint type 13.100.
    #[strum(props(value_type = "long_delta_timesec"))]
    LongDeltaTimeSec = 1_300_100,
    /// KNX datapoint type 13.1200.
    #[strum(props(value_type = "delta_volume_liquid_litre"))]
    DeltaVolumeLiquidLitre = 1_301_200,
    /// KNX datapoint type 13.1201.
    #[strum(props(value_type = "delta_volume_m3"))]
    DeltaVolumeM3 = 1_301_201,

    // DPT 14.xxx - 4-byte float
    /// KNX datapoint type 14.000.
    #[strum(props(value_type = "acceleration"))]
    Acceleration = 1_400_000,
    /// KNX datapoint type 14.001.
    #[strum(props(value_type = "acceleration_angular"))]
    AccelerationAngular = 1_400_001,
    /// KNX datapoint type 14.002.
    #[strum(props(value_type = "activation_energy"))]
    ActivationEnergy = 1_400_002,
    /// KNX datapoint type 14.003.
    #[strum(props(value_type = "activity"))]
    Activity = 1_400_003,
    /// KNX datapoint type 14.004.
    #[strum(props(value_type = "mol"))]
    Mol = 1_400_004,
    /// KNX datapoint type 14.005.
    #[strum(props(value_type = "amplitude"))]
    Amplitude = 1_400_005,
    /// KNX datapoint type 14.006.
    #[strum(props(value_type = "angle_rad"))]
    AngleRad = 1_400_006,
    /// KNX datapoint type 14.007.
    #[strum(props(value_type = "angle_deg"))]
    AngleDeg = 1_400_007,
    /// KNX datapoint type 14.008.
    #[strum(props(value_type = "angular_momentum"))]
    AngularMomentum = 1_400_008,
    /// KNX datapoint type 14.009.
    #[strum(props(value_type = "angular_velocity"))]
    AngularVelocity = 1_400_009,
    /// KNX datapoint type 14.010.
    #[strum(props(value_type = "area"))]
    Area = 1_400_010,
    /// KNX datapoint type 14.011.
    #[strum(props(value_type = "capacitance"))]
    Capacitance = 1_400_011,
    /// KNX datapoint type 14.012.
    #[strum(props(value_type = "charge_density_surface"))]
    ChargeDensitySurface = 1_400_012,
    /// KNX datapoint type 14.013.
    #[strum(props(value_type = "charge_density_volume"))]
    ChargeDensityVolume = 1_400_013,
    /// KNX datapoint type 14.014.
    #[strum(props(value_type = "compressibility"))]
    Compressibility = 1_400_014,
    /// KNX datapoint type 14.015.
    #[strum(props(value_type = "conductance"))]
    Conductance = 1_400_015,
    /// KNX datapoint type 14.016.
    #[strum(props(value_type = "electrical_conductivity"))]
    ElectricalConductivity = 1_400_016,
    /// KNX datapoint type 14.017.
    #[strum(props(value_type = "density"))]
    Density = 1_400_017,
    /// KNX datapoint type 14.018.
    #[strum(props(value_type = "electric_charge"))]
    ElectricCharge = 1_400_018,
    /// KNX datapoint type 14.019.
    #[strum(props(value_type = "electric_current"))]
    ElectricCurrent = 1_400_019,
    /// KNX datapoint type 14.020.
    #[strum(props(value_type = "electric_current_density"))]
    ElectricCurrentDensity = 1_400_020,
    /// KNX datapoint type 14.021.
    #[strum(props(value_type = "electric_dipole_moment"))]
    ElectricDipoleMoment = 1_400_021,
    /// KNX datapoint type 14.022.
    #[strum(props(value_type = "electric_displacement"))]
    ElectricDisplacement = 1_400_022,
    /// KNX datapoint type 14.023.
    #[strum(props(value_type = "electric_field_strength"))]
    ElectricFieldStrength = 1_400_023,
    /// KNX datapoint type 14.024.
    #[strum(props(value_type = "electric_flux"))]
    ElectricFlux = 1_400_024,
    /// KNX datapoint type 14.025.
    #[strum(props(value_type = "electric_flux_density"))]
    ElectricFluxDensity = 1_400_025,
    /// KNX datapoint type 14.026.
    #[strum(props(value_type = "electric_polarization"))]
    ElectricPolarization = 1_400_026,
    /// KNX datapoint type 14.027.
    #[strum(props(value_type = "electric_potential"))]
    ElectricPotential = 1_400_027,
    /// KNX datapoint type 14.028.
    #[strum(props(value_type = "electric_potential_difference"))]
    ElectricPotentialDifference = 1_400_028,
    /// KNX datapoint type 14.029.
    #[strum(props(value_type = "electromagnetic_moment"))]
    ElectromagneticMoment = 1_400_029,
    /// KNX datapoint type 14.030.
    #[strum(props(value_type = "electromotive_force"))]
    ElectromotiveForce = 1_400_030,
    /// KNX datapoint type 14.031.
    #[strum(props(value_type = "energy"))]
    Energy = 1_400_031,
    /// KNX datapoint type 14.032.
    #[strum(props(value_type = "force"))]
    Force = 1_400_032,
    /// KNX datapoint type 14.033.
    #[strum(props(value_type = "frequency"))]
    Frequency = 1_400_033,
    /// KNX datapoint type 14.034.
    #[strum(props(value_type = "angular_frequency"))]
    AngularFrequency = 1_400_034,
    /// KNX datapoint type 14.035.
    #[strum(props(value_type = "heatcapacity"))]
    HeatCapacity = 1_400_035,
    /// KNX datapoint type 14.036.
    #[strum(props(value_type = "heatflowrate"))]
    HeatFlowRate = 1_400_036,
    /// KNX datapoint type 14.037.
    #[strum(props(value_type = "heat_quantity"))]
    HeatQuantity = 1_400_037,
    /// KNX datapoint type 14.038.
    #[strum(props(value_type = "impedance"))]
    Impedance = 1_400_038,
    /// KNX datapoint type 14.039.
    #[strum(props(value_type = "length"))]
    Length = 1_400_039,
    /// KNX datapoint type 14.040.
    #[strum(props(value_type = "light_quantity"))]
    LightQuantity = 1_400_040,
    /// KNX datapoint type 14.041.
    #[strum(props(value_type = "luminance"))]
    Luminance = 1_400_041,
    /// KNX datapoint type 14.042.
    #[strum(props(value_type = "luminous_flux"))]
    LuminousFlux = 1_400_042,
    /// KNX datapoint type 14.043.
    #[strum(props(value_type = "luminous_intensity"))]
    LuminousIntensity = 1_400_043,
    /// KNX datapoint type 14.044.
    #[strum(props(value_type = "magnetic_field_strength"))]
    MagneticFieldStrength = 1_400_044,
    /// KNX datapoint type 14.045.
    #[strum(props(value_type = "magnetic_flux"))]
    MagneticFlux = 1_400_045,
    /// KNX datapoint type 14.046.
    #[strum(props(value_type = "magnetic_flux_density"))]
    MagneticFluxDensity = 1_400_046,
    /// KNX datapoint type 14.047.
    #[strum(props(value_type = "magnetic_moment"))]
    MagneticMoment = 1_400_047,
    /// KNX datapoint type 14.048.
    #[strum(props(value_type = "magnetic_polarization"))]
    MagneticPolarization = 1_400_048,
    /// KNX datapoint type 14.049.
    #[strum(props(value_type = "magnetization"))]
    Magnetization = 1_400_049,
    /// KNX datapoint type 14.050.
    #[strum(props(value_type = "magnetomotive_force"))]
    MagnetomotiveForce = 1_400_050,
    /// KNX datapoint type 14.051.
    #[strum(props(value_type = "mass"))]
    Mass = 1_400_051,
    /// KNX datapoint type 14.052.
    #[strum(props(value_type = "mass_flux"))]
    MassFlux = 1_400_052,
    /// KNX datapoint type 14.053.
    #[strum(props(value_type = "momentum"))]
    Momentum = 1_400_053,
    /// KNX datapoint type 14.054.
    #[strum(props(value_type = "phaseanglerad"))]
    PhaseAngleRad = 1_400_054,
    /// KNX datapoint type 14.055.
    #[strum(props(value_type = "phaseangledeg"))]
    PhaseAngleDeg = 1_400_055,
    /// KNX datapoint type 14.056.
    #[strum(props(value_type = "power"))]
    Power = 1_400_056,
    /// KNX datapoint type 14.057.
    #[strum(props(value_type = "powerfactor"))]
    PowerFactor = 1_400_057,
    /// KNX datapoint type 14.058.
    #[strum(props(value_type = "pressure"))]
    Pressure = 1_400_058,
    /// KNX datapoint type 14.059.
    #[strum(props(value_type = "reactance"))]
    Reactance = 1_400_059,
    /// KNX datapoint type 14.060.
    #[strum(props(value_type = "resistance"))]
    Resistance = 1_400_060,
    /// KNX datapoint type 14.061.
    #[strum(props(value_type = "resistivity"))]
    Resistivity = 1_400_061,
    /// KNX datapoint type 14.062.
    #[strum(props(value_type = "self_inductance"))]
    SelfInductance = 1_400_062,
    /// KNX datapoint type 14.063.
    #[strum(props(value_type = "solid_angle"))]
    SolidAngle = 1_400_063,
    /// KNX datapoint type 14.064.
    #[strum(props(value_type = "sound_intensity"))]
    SoundIntensity = 1_400_064,
    /// KNX datapoint type 14.065.
    #[strum(props(value_type = "speed"))]
    Speed = 1_400_065,
    /// KNX datapoint type 14.066.
    #[strum(props(value_type = "stress"))]
    Stress = 1_400_066,
    /// KNX datapoint type 14.067.
    #[strum(props(value_type = "surface_tension"))]
    SurfaceTension = 1_400_067,
    /// KNX datapoint type 14.068.
    #[strum(props(value_type = "common_temperature"))]
    CommonTemperature = 1_400_068,
    /// KNX datapoint type 14.069.
    #[strum(props(value_type = "absolute_temperature"))]
    AbsoluteTemperature = 1_400_069,
    /// KNX datapoint type 14.070.
    #[strum(props(value_type = "temperature_difference"))]
    TemperatureDifference = 1_400_070,
    /// KNX datapoint type 14.071.
    #[strum(props(value_type = "thermal_capacity"))]
    ThermalCapacity = 1_400_071,
    /// KNX datapoint type 14.072.
    #[strum(props(value_type = "thermal_conductivity"))]
    ThermalConductivity = 1_400_072,
    /// KNX datapoint type 14.073.
    #[strum(props(value_type = "thermoelectric_power"))]
    ThermoelectricPower = 1_400_073,
    /// KNX datapoint type 14.074.
    #[strum(props(value_type = "time_seconds"))]
    TimeSeconds = 1_400_074,
    /// KNX datapoint type 14.075.
    #[strum(props(value_type = "torque"))]
    Torque = 1_400_075,
    /// KNX datapoint type 14.076.
    #[strum(props(value_type = "volume"))]
    Volume = 1_400_076,
    /// KNX datapoint type 14.077.
    #[strum(props(value_type = "volume_flux"))]
    VolumeFlux = 1_400_077,
    /// KNX datapoint type 14.078.
    #[strum(props(value_type = "weight"))]
    Weight = 1_400_078,
    /// KNX datapoint type 14.079.
    #[strum(props(value_type = "work"))]
    Work = 1_400_079,
    /// KNX datapoint type 14.080.
    #[strum(props(value_type = "apparent_power"))]
    ApparentPower = 1_400_080,
    /// KNX datapoint type 14.1200.
    #[strum(props(value_type = "volume_flux_meter"))]
    VolumeFluxMeter = 1_401_200,
    /// KNX datapoint type 14.1201.
    #[strum(props(value_type = "volume_flux_ls"))]
    VolumeFluxLs = 1_401_201,

    // DPT 217.001 - Version
    /// KNX datapoint type 217.001.
    #[strum(props(value_type = "version"))]
    Version = 21_700_001,
    /// KNX datapoint type 25.1000.
    #[strum(props(value_type = "double_nibble"))]
    DoubleNibble = 2_501_000,
    /// KNX datapoint type 26.001.
    #[strum(props(value_type = "scene_info"))]
    SceneInfo = 2_600_001,
    /// KNX datapoint type 27.001.
    #[strum(props(value_type = "combined_info_on_off"))]
    CombinedInfoOnOff = 2_700_001,
    /// KNX datapoint type 30.1010.
    #[strum(props(value_type = "channel_activation_24"))]
    ChannelActivation24 = 3_001_010,
    /// KNX datapoint type 230.1000.
    #[strum(props(value_type = "mbus_address"))]
    MBusAddress = 23_001_000,
    /// KNX datapoint type 236.001.
    #[strum(props(value_type = "prioritised_mode_control"))]
    PrioritisedModeControl = 23_600_001,
    /// KNX datapoint type 238.001.
    #[strum(props(value_type = "scene_config"))]
    SceneConfig = 23_800_001,
    /// KNX datapoint type 238.600.
    #[strum(props(value_type = "dali_diagnostics"))]
    DALIDiagnostics = 23_800_600,
    /// KNX datapoint type 237.600.
    #[strum(props(value_type = "dali_control_gear_diagnostic"))]
    DALIControlGearDiagnostic = 23_700_600,
    /// KNX datapoint type 255.001.
    #[strum(props(value_type = "geographical_location"))]
    GeographicalLocation = 25_500_001,
    /// KNX datapoint type 240.800.
    #[strum(props(value_type = "combined_position"))]
    CombinedPosition = 24_000_800,
    /// Combined sunblind and shutter actuator status (DPT 241.800).
    /// KNX datapoint type 241.800.
    #[strum(props(value_type = "status_sab"))]
    StatusSAB = 24_100_800,
    /// KNX datapoint type 15.000.
    #[strum(props(value_type = "access_data"))]
    AccessData = 1_500_000,
    /// KNX datapoint type 206.100.
    #[strum(props(value_type = "hvac_mode_next"))]
    HVACModeNext = 20_600_100,
    /// KNX datapoint type 206.102.
    #[strum(props(value_type = "dhw_mode_next"))]
    DHWModeNext = 20_600_102,
    /// KNX datapoint type 206.104.
    #[strum(props(value_type = "occupancy_mode_next"))]
    OccupancyModeNext = 20_600_104,
    /// KNX datapoint type 206.105.
    #[strum(props(value_type = "building_mode_next"))]
    BuildingModeNext = 20_600_105,
    /// KNX datapoint type 207.100.
    #[strum(props(value_type = "burner_controller_status"))]
    BurnerControllerStatus = 20_700_100,
    /// KNX datapoint type 207.101.
    #[strum(props(value_type = "locking_signal"))]
    LockingSignal = 20_700_101,
    /// KNX datapoint type 207.102.
    #[strum(props(value_type = "boiler_controller_demand"))]
    BoilerControllerDemand = 20_700_102,
    /// KNX datapoint type 207.104.
    #[strum(props(value_type = "actuator_position_demand"))]
    ActuatorPositionDemand = 20_700_104,
    /// KNX datapoint type 207.105.
    #[strum(props(value_type = "actuator_position_status"))]
    ActuatorPositionStatus = 20_700_105,
    /// KNX datapoint type 207.600.
    #[strum(props(value_type = "lighting_actuator_status"))]
    LightingActuatorStatus = 20_700_600,
    /// KNX datapoint type 225.001.
    #[strum(props(value_type = "scaling_speed"))]
    ScalingSpeed = 22_500_001,
    /// KNX datapoint type 225.002.
    #[strum(props(value_type = "scaling_step_time"))]
    ScalingStepTime = 22_500_002,
    /// KNX datapoint type 229.001.
    #[strum(props(value_type = "metering_value"))]
    MeteringValue = 22_900_001,
    /// KNX datapoint type 219.001.
    #[strum(props(value_type = "alarm_info"))]
    AlarmInfo = 21_900_001,
    /// KNX datapoint type 246.600.
    #[strum(props(value_type = "battery_info"))]
    BatteryInfo = 24_600_600,
    /// KNX datapoint type 244.600.
    #[strum(props(value_type = "converter_status"))]
    ConverterStatus = 24_400_600,
    /// KNX datapoint type 248.600.
    #[strum(props(value_type = "converter_info_fix"))]
    ConverterInfoFix = 24_800_600,
    /// KNX datapoint type 272.600.
    #[strum(props(value_type = "converter_info"))]
    ConverterInfo = 27_200_600,
    /// KNX datapoint type 245.600.
    #[strum(props(value_type = "converter_test_result"))]
    ConverterTestResult = 24_500_600,
    /// KNX datapoint type 247.600.
    #[strum(props(value_type = "converter_test_info"))]
    ConverterTestInfo = 24_700_600,
    /// KNX datapoint type 249.600.
    #[strum(props(value_type = "color_temperature_transition"))]
    ColorTemperatureTransition = 24_900_600,
    /// KNX datapoint type 243.600.
    #[strum(props(value_type = "color_xyy_transition"))]
    XYYColorTransition = 24_300_600,
    /// KNX datapoint type 250.600.
    #[strum(props(value_type = "color_temperature_control"))]
    ColorTemperatureControl = 25_000_600,
    /// KNX datapoint type 252.600.
    #[strum(props(value_type = "relative_control_rgbw"))]
    RelativeControlRGBW = 25_200_600,
    /// KNX datapoint type 253.600.
    #[strum(props(value_type = "relative_control_xyy"))]
    RelativeControlXYY = 25_300_600,
    /// KNX datapoint type 254.600.
    #[strum(props(value_type = "relative_control_rgb"))]
    RelativeControlRGB = 25_400_600,
    /// KNX datapoint type 21.100.
    #[strum(props(value_type = "forcing_signal"))]
    ForcingSignal = 2_100_100,
    /// KNX datapoint type 21.101.
    #[strum(props(value_type = "forcing_signal_cool"))]
    ForcingSignalCool = 2_100_101,
    /// KNX datapoint type 21.102.
    #[strum(props(value_type = "room_heating_controller_status"))]
    RoomHeatingControllerStatus = 2_100_102,
    /// KNX datapoint type 21.103.
    #[strum(props(value_type = "solar_dhw_controller_status"))]
    SolarDHWControllerStatus = 2_100_103,
    /// KNX datapoint type 21.104.
    #[strum(props(value_type = "fuel_type_set"))]
    FuelTypeSet = 2_100_104,
    /// KNX datapoint type 21.105.
    #[strum(props(value_type = "room_cooling_controller_status"))]
    RoomCoolingControllerStatus = 2_100_105,
    /// KNX datapoint type 21.106.
    #[strum(props(value_type = "ventilation_controller_status"))]
    VentilationControllerStatus = 2_100_106,
    /// KNX datapoint type 21.601.
    #[strum(props(value_type = "light_actuator_error_info"))]
    LightActuatorErrorInfo = 2_100_601,
    /// KNX datapoint type 21.1001.
    #[strum(props(value_type = "rf_filter_info"))]
    RFFilterInfo = 2_101_001,
    /// KNX datapoint type 21.1002.
    #[strum(props(value_type = "security_report"))]
    SecurityReport = 2_101_002,
    /// KNX datapoint type 21.1010.
    #[strum(props(value_type = "channel_activation_8"))]
    ChannelActivation8 = 2_101_010,
    /// KNX datapoint type 21.1200.
    #[strum(props(value_type = "virtual_dry_contact"))]
    VirtualDryContact = 2_101_200,
    /// KNX datapoint type 21.1201.
    #[strum(props(value_type = "phases_status"))]
    PhasesStatus = 2_101_201,
    /// KNX datapoint type 21.1000.
    #[strum(props(value_type = "rf_mode_info"))]
    RFModeInfo = 2_101_000,
    /// KNX datapoint type 21.107.
    #[strum(props(value_type = "combined_status_rtsm"))]
    CombinedStatusRTSM = 2_100_107,
    /// KNX datapoint type 21.001.
    #[strum(props(value_type = "general_status"))]
    GeneralStatus = 2_100_001,
    /// KNX datapoint type 21.002.
    #[strum(props(value_type = "device_control"))]
    DeviceControl = 2_100_002,
    /// KNX datapoint type 22.100.
    #[strum(props(value_type = "dhw_controller_status"))]
    DHWControllerStatus = 2_200_100,
    /// KNX datapoint type 22.1000.
    #[strum(props(value_type = "supported_media"))]
    SupportedMedia = 2_201_000,
    /// KNX datapoint type 22.1010.
    #[strum(props(value_type = "channel_activation_16"))]
    ChannelActivation16 = 2_201_010,
    /// KNX datapoint type 22.101.
    #[strum(props(value_type = "room_heating_cooling_controller_status"))]
    RoomHeatingCoolingControllerStatus = 2_200_101,
    /// KNX datapoint type 22.102.
    #[strum(props(value_type = "combined_status_hva"))]
    CombinedStatusHVA = 2_200_102,
    /// KNX datapoint type 22.103.
    #[strum(props(value_type = "combined_status_rtc"))]
    CombinedStatusRTC = 2_200_103,
    /// KNX datapoint type 273.001.
    #[strum(props(value_type = "forecast_temperature"))]
    ForecastTemperature = 27_300_001,
    /// KNX datapoint type 273.002.
    #[strum(props(value_type = "forecast_wind_speed"))]
    ForecastWindSpeed = 27_300_002,
    /// KNX datapoint type 273.003.
    #[strum(props(value_type = "forecast_relative_humidity"))]
    ForecastRelativeHumidity = 27_300_003,
    /// KNX datapoint type 273.004.
    #[strum(props(value_type = "forecast_absolute_humidity"))]
    ForecastAbsoluteHumidity = 27_300_004,
    /// KNX datapoint type 273.005.
    #[strum(props(value_type = "forecast_co2"))]
    ForecastCO2 = 27_300_005,
    /// KNX datapoint type 273.006.
    #[strum(props(value_type = "forecast_air_pollutants"))]
    ForecastAirPollutants = 27_300_006,
    /// KNX datapoint type 273.007.
    #[strum(props(value_type = "forecast_sun_intensity"))]
    ForecastSunIntensity = 27_300_007,
    /// KNX datapoint type 222.100.
    #[strum(props(value_type = "room_temperature_setpoints_3"))]
    RoomTemperatureSetpoints3 = 22_200_100,
    /// KNX datapoint type 222.101.
    #[strum(props(value_type = "room_temperature_setpoint_shifts_3"))]
    RoomTemperatureSetpointShifts3 = 22_200_101,
    /// KNX datapoint type 275.100.
    #[strum(props(value_type = "room_temperature_setpoints_4"))]
    RoomTemperatureSetpoints4 = 27_500_100,
    /// KNX datapoint type 275.101.
    #[strum(props(value_type = "room_temperature_setpoint_shifts_4"))]
    RoomTemperatureSetpointShifts4 = 27_500_101,
    /// KNX datapoint type 234.001.
    #[strum(props(value_type = "language_code_alpha2"))]
    LanguageCodeAlpha2 = 23_400_001,
    /// KNX datapoint type 234.002.
    #[strum(props(value_type = "region_code_alpha2"))]
    RegionCodeAlpha2 = 23_400_002,

    // DPT 16.xxx - String
    /// KNX datapoint type 16.000.
    #[strum(props(value_type = "string"))]
    StringAscii = 1_600_000,
    /// KNX datapoint type 16.001.
    #[strum(props(value_type = "latin_1"))]
    StringLatin1 = 1_600_001,

    // DPT 17.xxx - Scene Number
    /// KNX datapoint type 17.001.
    #[strum(props(value_type = "scene_number"))]
    SceneNumber = 1_700_001,

    // DPT 18.xxx - Scene Control
    /// KNX datapoint type 18.001.
    #[strum(props(value_type = "scene_control"))]
    SceneControl = 1_800_001,

    // DPT 19.xxx - Date and Time
    /// KNX datapoint type 19.001.
    #[strum(props(value_type = "datetime"))]
    DateTime = 1_900_001,

    // DPT 20.xxx - HVAC
    /// KNX datapoint type 20.011.
    #[strum(props(value_type = "error_class_system"))]
    ErrorClassSystem = 2_000_011,
    /// KNX datapoint type 20.102.
    #[strum(props(value_type = "hvac_mode"))]
    HVACMode = 2_000_102,
    /// KNX datapoint type 20.105.
    #[strum(props(value_type = "hvac_controller_mode"))]
    HVACContrMode = 2_000_105,
    /// KNX datapoint type 20.60102.
    #[strum(props(value_type = "hvac_status"))]
    HVACStatus = 2_060_102,
    /// KNX datapoint type 20.107.
    #[strum(props(value_type = "changeover_mode"))]
    ChangeoverMode = 2_000_107,
    /// KNX datapoint type 20.116.
    #[strum(props(value_type = "enable_hc_stage"))]
    EnableHCStage = 2_000_116,

    // DPT 29.xxx - Signed 64-bit
    /// KNX datapoint type 29.010.
    #[strum(props(value_type = "active_energy_8byte"))]
    ActiveEnergy8Byte = 2_900_010,
    /// KNX datapoint type 29.011.
    #[strum(props(value_type = "apparant_energy_8byte"))]
    ApparantEnergy8Byte = 2_900_011,
    /// KNX datapoint type 29.012.
    #[strum(props(value_type = "reactive_energy_8byte"))]
    ReactiveEnergy8Byte = 2_900_012,

    // DPT 232.xxx - RGB Color
    /// KNX datapoint type 232.600.
    #[strum(props(value_type = "color_rgb"))]
    ColorRGB = 23_200_600,

    // DPT 235.xxx - Tariff Active Energy
    /// KNX datapoint type 235.001.
    #[strum(props(value_type = "tariff_active_energy"))]
    TariffActiveEnergy = 23_500_001,

    // DPT 242.xxx - XYY Color
    /// KNX datapoint type 242.600.
    #[strum(props(value_type = "color_xyy"))]
    ColorXYY = 24_200_600,

    // DPT 251.xxx - RGBW Color
    /// KNX datapoint type 251.600.
    #[strum(props(value_type = "color_rgbw"))]
    ColorRGBW = 25_100_600,
}

pub(in crate::protocol::dpt) fn invalid_numeric_value(
    dpt: DptType,
    value: impl std::fmt::Display,
) -> ProtocolError {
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

    /// Get the sub DPT number (e.g., 1 for DPT 9.001), if specified.
    #[must_use]
    pub const fn sub(&self) -> Option<u16> {
        let sub = *self as u32 % 100_000;
        if sub == GENERIC_SUBTYPE {
            None
        } else {
            Some(sub as u16)
        }
    }

    pub(in crate::protocol::dpt) const fn sub_or_zero(self) -> u16 {
        match self.sub() {
            Some(sub) => sub,
            None => 0,
        }
    }

    /// Format as "main.sub" (e.g., "9.001") or a generic main ("9").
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

    /// Look up a generic type by its main number.
    #[must_use]
    pub fn from_main(main: u16) -> Option<Self> {
        let repr = u32::from(main)
            .checked_mul(100_000)?
            .checked_add(GENERIC_SUBTYPE)?;
        Self::from_repr(repr)
    }

    /// The xknx-compatible value type name, such as `"temperature"`.
    ///
    /// # Panics
    ///
    /// Panics if a variant lacks its `value_type` property; a test checks all variants.
    #[must_use]
    pub fn value_type(&self) -> &'static str {
        use strum::EnumProperty as _;
        self.get_str("value_type")
            .expect("every DptType variant declares a value_type")
    }

    /// Look up a datapoint type by its value type name, such as `"temperature"`.
    #[must_use]
    pub fn from_value_type(name: &str) -> Option<Self> {
        use strum::IntoEnumIterator as _;
        Self::iter().find(|dpt| dpt.value_type() == name)
    }

    /// Get the byte length for the encoded payload.
    #[must_use]
    pub fn byte_length(&self) -> usize {
        super::table::byte_length(self.main())
    }

    pub(in crate::protocol::dpt) fn validate_mode(self, value: u8) -> Result<()> {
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

impl Display for DptType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if let Some(sub) = self.sub() {
            write!(f, "{}.{sub:03}", self.main())
        } else {
            write!(f, "{}", self.main())
        }
    }
}

impl std::str::FromStr for DptType {
    type Err = KnxError;

    /// Parse a DPT number such as `"9.001"`, `"9.1"`, or generic `"9"`.
    fn from_str(s: &str) -> Result<Self> {
        let dpt = if let Some((main, sub)) = s.split_once('.') {
            main.parse()
                .ok()
                .zip(sub.parse().ok())
                .and_then(|(main, sub)| Self::from_number(main, sub))
        } else {
            s.parse().ok().and_then(Self::from_main)
        };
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

        super::table::decode_ref(*self, bytes)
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
        let result = super::table::encode(*self, payload);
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

/// Error for a main number that no codec module handles.
pub(in crate::protocol::dpt) fn unsupported_main(dpt: DptType) -> KnxError {
    log_protocol!(
        LogLevel::Warn,
        "DPT {} decode failed: unsupported main number {}",
        dpt.number_str(),
        dpt.main()
    );
    ProtocolError::DptError {
        dpt_type: dpt.number_str(),
        details: "unsupported DPT main number".to_string(),
    }
    .into()
}

/// Error for a payload that does not match the datapoint type.
pub(in crate::protocol::dpt) fn cannot_encode(dpt: DptType, payload: &DptPayload) -> KnxError {
    ProtocolError::DptError {
        dpt_type: dpt.number_str(),
        details: format!(
            "cannot encode {:?} for DPT {}",
            std::mem::discriminant(payload),
            dpt.number_str()
        ),
    }
    .into()
}
