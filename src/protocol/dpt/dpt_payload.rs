use super::unit::Unit;
use super::view::DptView;
use std::fmt::{Display, Formatter};

/// Owned decoded DPT value — for storage, serialization, or sending across threads.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DptPayload {
    /// A binary value.
    Bool(bool),
    /// DPT 2 value and its control bit.
    BinaryControl {
        /// Whether the control bit is set.
        control: bool,
        /// The binary value.
        value: bool,
    },
    /// DPT 3 relative-control direction and step code.
    Control {
        /// The direction bit; its meaning depends on the DPT subtype.
        step: bool,
        /// Encoded step size in the range 0–7.
        step_code: u8,
    },
    /// An unsigned integer value.
    UnsignedInt(u64),
    /// A signed integer value.
    SignedInt(i64),
    /// A floating-point value.
    Float(f64),
    /// A text value.
    String(String),
    /// An owned [`super::KnxVersion`] value.
    Version(super::device::knx_version::KnxVersion),
    /// An owned [`super::DoubleNibble`] value.
    DoubleNibble(super::device::double_nibble::DoubleNibble),
    /// An owned [`super::SceneInfo`] value.
    SceneInfo(super::scene::scene_info::SceneInfo),
    /// An owned [`super::CombinedInfoOnOff`] value.
    CombinedInfoOnOff(super::device::combined_info_on_off::CombinedInfoOnOff),
    /// An owned [`super::ChannelActivation24`] value.
    ChannelActivation24(super::device::channel_activation::ChannelActivation24),
    /// An owned [`super::MBusAddress`] value.
    MBusAddress(super::device::mbus_address::MBusAddress),
    /// An owned [`super::PrioritisedModeControl`] value.
    PrioritisedModeControl(super::device::prioritised_mode::PrioritisedModeControl),
    /// An owned [`super::SceneConfig`] value.
    SceneConfig(super::dali::scene_config::SceneConfig),
    /// An owned [`super::DALIDiagnostics`] value.
    DALIDiagnostics(super::dali::scene_config::DALIDiagnostics),
    /// An owned [`super::DALIControlGearDiagnostic`] value.
    DALIControlGearDiagnostic(super::dali::control_gear_diagnostic::DALIControlGearDiagnostic),
    /// An owned [`super::GeographicalLocation`] value.
    GeographicalLocation(super::device::geographical_location::GeographicalLocation),
    /// An owned [`super::CombinedPosition`] value.
    CombinedPosition(super::device::combined_position::CombinedPosition),
    /// An owned [`super::StatusSAB`] value.
    StatusSAB(super::device::shutter_status::StatusSAB),
    /// An owned [`super::AccessData`] value.
    AccessData(super::device::access_data::AccessData),
    /// An owned [`super::ModeNext`] value.
    ModeNext(super::hvac::mode_next::ModeNext),
    /// An owned [`super::ScalingSpeed`] value.
    ScalingSpeed(super::device::scaling::ScalingSpeed),
    /// An owned [`super::ScalingStepTime`] value.
    ScalingStepTime(super::device::scaling::ScalingStepTime),
    /// An owned [`super::BurnerControllerStatus`] value.
    BurnerControllerStatus(super::hvac::actuator_status::BurnerControllerStatus),
    /// An owned [`super::LockingSignal`] value.
    LockingSignal(super::hvac::actuator_status::LockingSignal),
    /// An owned [`super::BoilerControllerDemand`] value.
    BoilerControllerDemand(super::hvac::actuator_status::BoilerControllerDemand),
    /// An owned [`super::ActuatorPositionDemand`] value.
    ActuatorPositionDemand(super::hvac::actuator_status::ActuatorPositionDemand),
    /// An owned [`super::ActuatorPositionStatus`] value.
    ActuatorPositionStatus(super::hvac::actuator_status::ActuatorPositionStatus),
    /// An owned [`super::LightingActuatorStatus`] value.
    LightingActuatorStatus(super::hvac::actuator_status::LightingActuatorStatus),
    /// An owned [`super::MeteringValue`] value.
    MeteringValue(super::metering::metering_value::MeteringValue),
    /// An owned [`super::AlarmInfo`] value.
    AlarmInfo(super::device::alarm_info::AlarmInfo),
    /// An owned [`super::BatteryInfo`] value.
    BatteryInfo(super::dali::battery_info::BatteryInfo),
    /// An owned [`super::TariffActiveEnergy`] value.
    TariffActiveEnergy(super::metering::tariff_energy::TariffActiveEnergy),
    /// An owned [`super::ConverterStatus`] value.
    ConverterStatus(super::dali::converter_status::ConverterStatus),
    /// An owned [`super::ConverterInfoFix`] value.
    ConverterInfoFix(super::dali::converter_info_fix::ConverterInfoFix),
    /// An owned [`super::ConverterInfo`] value.
    ConverterInfo(super::dali::converter_info::ConverterInfo),
    /// An owned [`super::ConverterTestResult`] value.
    ConverterTestResult(super::dali::converter_test_result::ConverterTestResult),
    /// An owned [`super::ConverterTestInfo`] value.
    ConverterTestInfo(super::dali::converter_test_info::ConverterTestInfo),
    /// An owned [`super::ColorTemperatureTransition`] value.
    ColorTemperatureTransition(
        super::color::color_temperature_transition::ColorTemperatureTransition,
    ),
    /// An owned [`super::ColorTemperatureControl`] value.
    ColorTemperatureControl(super::color::relative_color::ColorTemperatureControl),
    /// An owned [`super::RelativeControlRGBW`] value.
    RelativeControlRGBW(super::color::relative_color::RelativeControlRGBW),
    /// An owned [`super::RelativeControlXYY`] value.
    RelativeControlXYY(super::color::relative_color::RelativeControlXYY),
    /// An owned [`super::RelativeControlRGB`] value.
    RelativeControlRGB(super::color::relative_color::RelativeControlRGB),
    /// An owned [`super::XYYColorTransition`] value.
    XYYColorTransition(super::color::xyy_transition::XYYColorTransition),
    /// An owned [`super::ForcingSignal`] value.
    ForcingSignal(super::hvac::controller_status::ForcingSignal),
    /// An owned [`super::ForcingSignalCool`] value.
    ForcingSignalCool(super::hvac::controller_status::ForcingSignalCool),
    /// An owned [`super::RoomHeatingControllerStatus`] value.
    RoomHeatingControllerStatus(super::hvac::controller_status::RoomHeatingControllerStatus),
    /// An owned [`super::SolarDHWControllerStatus`] value.
    SolarDHWControllerStatus(super::hvac::controller_status::SolarDHWControllerStatus),
    /// An owned [`super::FuelTypeSet`] value.
    FuelTypeSet(super::hvac::controller_status::FuelTypeSet),
    /// An owned [`super::RoomCoolingControllerStatus`] value.
    RoomCoolingControllerStatus(super::hvac::controller_status::RoomCoolingControllerStatus),
    /// An owned [`super::VentilationControllerStatus`] value.
    VentilationControllerStatus(super::hvac::controller_status::VentilationControllerStatus),
    /// An owned [`super::LightActuatorErrorInfo`] value.
    LightActuatorErrorInfo(super::hvac::controller_status::LightActuatorErrorInfo),
    /// An owned [`super::RFFilterInfo`] value.
    RFFilterInfo(super::hvac::controller_status::RFFilterInfo),
    /// An owned [`super::SecurityReport`] value.
    SecurityReport(super::hvac::controller_status::SecurityReport),
    /// An owned [`super::ChannelActivation8`] value.
    ChannelActivation8(super::hvac::controller_status::ChannelActivation8),
    /// An owned [`super::VirtualDryContact`] value.
    VirtualDryContact(super::hvac::controller_status::VirtualDryContact),
    /// An owned [`super::PhasesStatus`] value.
    PhasesStatus(super::hvac::controller_status::PhasesStatus),
    /// An owned [`super::RFModeInfo`] value.
    RFModeInfo(super::hvac::controller_status::RFModeInfo),
    /// An owned [`super::CombinedStatusRTSM`] value.
    StatusRTSM(super::hvac::controller_status::CombinedStatusRTSM),
    /// An owned [`super::GeneralStatus`] value.
    GeneralStatus(super::hvac::controller_status::GeneralStatus),
    /// An owned [`super::DeviceControl`] value.
    DeviceControl(super::hvac::controller_status::DeviceControl),
    /// An owned [`super::DHWControllerStatus`] value.
    DHWControllerStatus(super::hvac::controller_status::DHWControllerStatus),
    /// An owned [`super::SupportedMedia`] value.
    SupportedMedia(super::hvac::controller_status::SupportedMedia),
    /// An owned [`super::ChannelActivation16`] value.
    ChannelActivation16(super::hvac::controller_status::ChannelActivation16),
    /// An owned [`super::RoomHeatingCoolingControllerStatus`] value.
    RoomHeatingCoolingControllerStatus(
        super::hvac::controller_status::RoomHeatingCoolingControllerStatus,
    ),
    /// An owned [`super::CombinedStatusHVA`] value.
    StatusHVA(super::hvac::controller_status::CombinedStatusHVA),
    /// An owned [`super::CombinedStatusRTC`] value.
    StatusRTC(super::hvac::controller_status::CombinedStatusRTC),
    /// An owned [`super::Forecast`] value.
    Forecast(super::device::forecast::Forecast),
    /// An owned [`super::RoomTemperatureSetpoints3`] value.
    Setpoints3(super::hvac::setpoints::RoomTemperatureSetpoints3),
    /// An owned [`super::RoomTemperatureSetpoints4`] value.
    Setpoints4(super::hvac::setpoints::RoomTemperatureSetpoints4),
    /// An owned [`super::RoomTemperatureSetpointShifts3`] value.
    SetpointShifts3(super::hvac::setpoints::RoomTemperatureSetpointShifts3),
    /// An owned [`super::RoomTemperatureSetpointShifts4`] value.
    SetpointShifts4(super::hvac::setpoints::RoomTemperatureSetpointShifts4),
    /// DPT 10 time; `day` is 0 for unspecified or 1–7 for Monday–Sunday.
    /// Encoding requires hours 0–23 and minutes and seconds 0–59.
    Time {
        /// Day of the week, or zero when unspecified.
        day: u8,
        /// Hour of the day.
        hour: u8,
        /// Minute within the hour.
        minute: u8,
        /// Second within the minute.
        second: u8,
    },
    /// DPT 11 date with a four-digit year in 1990–2089.
    ///
    /// Encoding checks that the month is 1–12 and the day is 1–31, but does
    /// not check whether that day exists in the specified month and year.
    Date {
        /// Day of the month.
        day: u8,
        /// Month of the year.
        month: u8,
        /// Four-digit year.
        year: u16,
    },
    /// DPT 19 date and time with a four-digit year in 1900–2155.
    ///
    /// Encoding requires day of week 0 for unspecified or 1–7 for Monday–Sunday,
    /// hours 0–24 (with 24 allowed only at 24:00:00), and minutes and seconds
    /// 0–59. Month must be 1–12 and day 1–31; their combination is not checked
    /// as a calendar date.
    /// This representation omits the DPT 19 status and validity flags.
    DateTime {
        /// Four-digit year.
        year: u16,
        /// Month of the year.
        month: u8,
        /// Day of the month.
        day: u8,
        /// Day of the week, or zero when unspecified.
        day_of_week: u8,
        /// Hour of the day.
        hour: u8,
        /// Minute within the hour.
        minute: u8,
        /// Second within the minute.
        second: u8,
    },
    /// One-based scene number, in the range 1–64.
    Scene(u8),
    /// DPT 18 scene number and activation or learning command.
    SceneControl {
        /// One-based scene number, in the range 1–64.
        scene: u8,
        /// `true` stores the current settings; `false` activates the scene.
        learn: bool,
    },
    /// Numeric value of a DPT enumeration; meaning depends on its DPT subtype.
    Enum(u8),
    /// DPT 232 red, green, and blue channel values.
    ColorRGB {
        /// Red channel.
        r: u8,
        /// Green channel.
        g: u8,
        /// Blue channel.
        b: u8,
    },
    /// DPT 251 RGBW channels without their wire validity flags.
    ColorRGBW {
        /// Red channel.
        r: u8,
        /// Green channel.
        g: u8,
        /// Blue channel.
        b: u8,
        /// White channel.
        w: u8,
    },
    /// DPT 242 color coordinates normalized to 0–1 and raw brightness.
    ///
    /// This representation omits the wire validity flags.
    ColorXYY {
        /// Normalized x chromaticity coordinate.
        x: f32,
        /// Normalized y chromaticity coordinate.
        y: f32,
        /// Raw brightness byte.
        brightness: u8,
    },
}

impl DptPayload {
    /// Convert a numeric payload to `f64`; booleans become 0 or 1.
    /// Returns `None` for other variants. Large integers may lose precision.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            Self::UnsignedInt(v) => Some(*v as f64),
            Self::SignedInt(v) => Some(*v as f64),
            Self::Float(v) => Some(*v),
            Self::Scene(v) | Self::Enum(v) => Some(f64::from(*v)),
            _ => None,
        }
    }

    /// Return the value only for the boolean variant.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        if let Self::Bool(value) = self {
            Some(*value)
        } else {
            None
        }
    }

    /// Format the payload for display, appending `unit` to numeric values.
    /// Floating-point values are formatted to one decimal place.
    #[must_use]
    pub fn formatted(&self, unit: Option<Unit>) -> String {
        let unit_str = unit.map_or("", |u| u.symbol());
        match self {
            Self::Bool(true) => "On".to_string(),
            Self::Bool(false) => "Off".to_string(),
            Self::Float(v) => {
                if unit_str.is_empty() {
                    format!("{v:.1}")
                } else {
                    format!("{v:.1} {unit_str}")
                }
            }
            Self::UnsignedInt(v) => {
                if unit_str.is_empty() {
                    format!("{v}")
                } else {
                    format!("{v} {unit_str}")
                }
            }
            Self::SignedInt(v) => {
                if unit_str.is_empty() {
                    format!("{v}")
                } else {
                    format!("{v} {unit_str}")
                }
            }
            Self::String(s) => s.clone(),
            Self::Version(v) => v.to_string(),
            Self::DoubleNibble(v) => v.to_string(),
            Self::SceneInfo(v) => v.to_string(),
            Self::CombinedInfoOnOff(v) => v.to_string(),
            Self::ChannelActivation24(v) => v.to_string(),
            Self::MBusAddress(v) => v.to_string(),
            Self::PrioritisedModeControl(v) => v.to_string(),
            Self::SceneConfig(v) => v.to_string(),
            Self::DALIDiagnostics(v) => v.to_string(),
            Self::DALIControlGearDiagnostic(v) => v.to_string(),
            Self::GeographicalLocation(v) => v.to_string(),
            Self::CombinedPosition(v) => v.to_string(),
            Self::StatusSAB(v) => v.to_string(),
            Self::AccessData(v) => v.to_string(),
            Self::ModeNext(v) => v.to_string(),
            Self::ScalingSpeed(v) => v.to_string(),
            Self::ScalingStepTime(v) => v.to_string(),
            Self::BurnerControllerStatus(v) => v.to_string(),
            Self::LockingSignal(v) => v.to_string(),
            Self::BoilerControllerDemand(v) => v.to_string(),
            Self::ActuatorPositionDemand(v) => v.to_string(),
            Self::ActuatorPositionStatus(v) => v.to_string(),
            Self::LightingActuatorStatus(v) => v.to_string(),
            Self::MeteringValue(v) => v.to_string(),
            Self::AlarmInfo(v) => v.to_string(),
            Self::BatteryInfo(v) => v.to_string(),
            Self::TariffActiveEnergy(v) => v.to_string(),
            Self::ConverterStatus(v) => v.to_string(),
            Self::ConverterInfoFix(v) => v.to_string(),
            Self::ConverterInfo(v) => v.to_string(),
            Self::ConverterTestResult(v) => v.to_string(),
            Self::ConverterTestInfo(v) => v.to_string(),
            Self::ColorTemperatureTransition(v) => v.to_string(),
            Self::ColorTemperatureControl(v) => v.to_string(),
            Self::RelativeControlRGBW(v) => v.to_string(),
            Self::RelativeControlXYY(v) => v.to_string(),
            Self::RelativeControlRGB(v) => v.to_string(),
            Self::XYYColorTransition(v) => v.to_string(),
            Self::ForcingSignal(v) => v.to_string(),
            Self::ForcingSignalCool(v) => v.to_string(),
            Self::RoomHeatingControllerStatus(v) => v.to_string(),
            Self::SolarDHWControllerStatus(v) => v.to_string(),
            Self::FuelTypeSet(v) => v.to_string(),
            Self::RoomCoolingControllerStatus(v) => v.to_string(),
            Self::VentilationControllerStatus(v) => v.to_string(),
            Self::LightActuatorErrorInfo(v) => v.to_string(),
            Self::RFFilterInfo(v) => v.to_string(),
            Self::SecurityReport(v) => v.to_string(),
            Self::ChannelActivation8(v) => v.to_string(),
            Self::VirtualDryContact(v) => v.to_string(),
            Self::PhasesStatus(v) => v.to_string(),
            Self::RFModeInfo(v) => v.to_string(),
            Self::StatusRTSM(v) => v.to_string(),
            Self::GeneralStatus(v) => v.to_string(),
            Self::DeviceControl(v) => v.to_string(),
            Self::DHWControllerStatus(v) => v.to_string(),
            Self::SupportedMedia(v) => v.to_string(),
            Self::ChannelActivation16(v) => v.to_string(),
            Self::RoomHeatingCoolingControllerStatus(v) => v.to_string(),
            Self::StatusHVA(v) => v.to_string(),
            Self::StatusRTC(v) => v.to_string(),
            Self::Forecast(v) => v.to_string(),
            Self::Setpoints3(v) => v.to_string(),
            Self::Setpoints4(v) => v.to_string(),
            Self::SetpointShifts3(v) => v.to_string(),
            Self::SetpointShifts4(v) => v.to_string(),
            Self::Scene(n) => format!("Scene {n}"),
            Self::SceneControl { scene, learn } => format!(
                "Scene {} ({})",
                scene,
                if *learn { "learn" } else { "activate" }
            ),
            Self::Enum(v) => format!("Enum({v})"),
            Self::BinaryControl { control, value } => format!(
                "Control({}, {})",
                if *control { "active" } else { "inactive" },
                u8::from(*value)
            ),
            Self::Control { step, step_code } => format!(
                "Control({}, {})",
                if *step { "increase" } else { "decrease" },
                step_code
            ),
            Self::Time {
                day,
                hour,
                minute,
                second,
            } => format!("{hour:02}:{minute:02}:{second:02} (day {day})"),
            Self::Date { day, month, year } => format!("{year:04}-{month:02}-{day:02}"),
            Self::DateTime {
                year,
                month,
                day,
                day_of_week: _,
                hour,
                minute,
                second,
            } => format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"),
            Self::ColorRGB { r, g, b } => format!("RGB({r}, {g}, {b})"),
            Self::ColorRGBW { r, g, b, w } => format!("RGBW({r}, {g}, {b}, {w})"),
            Self::ColorXYY { x, y, brightness } => format!("XYY({x:.3}, {y:.3}, {brightness})"),
        }
    }
}

impl DptPayload {
    /// Decode a borrowed view into an owned payload.
    ///
    /// Some payload variants omit wire metadata, including date/time status
    /// flags and color validity flags. Use
    /// [`DptView::raw`] to retain the wire representation.
    #[must_use]
    pub fn from_view(view: DptView<'_>) -> Self {
        match view {
            DptView::Bool(v) => Self::Bool(v.value()),
            DptView::Control2(v) => Self::BinaryControl {
                control: v.control(),
                value: v.value(),
            },
            DptView::Control(v) => Self::Control {
                step: v.step(),
                step_code: v.step_code(),
            },
            DptView::U8(v) => Self::UnsignedInt(u64::from(v.value())),
            DptView::I8(v) => Self::SignedInt(i64::from(v.value())),
            DptView::U16(v) => Self::UnsignedInt(u64::from(v.value())),
            DptView::I16(v) => Self::SignedInt(i64::from(v.value())),
            DptView::Float2Byte(v) => Self::Float(v.as_f64()),
            DptView::U32(v) => Self::UnsignedInt(u64::from(v.value())),
            DptView::I32(v) => Self::SignedInt(i64::from(v.value())),
            DptView::Float4Byte(v) => Self::Float(v.as_f64()),
            DptView::I64(v) => Self::SignedInt(v.value()),
            DptView::Str(v) => Self::String(v.to_text()),
            DptView::Character(v) => Self::String(v.to_text()),
            DptView::Version(v) => Self::Version(v.value()),
            DptView::DoubleNibble(v) => Self::DoubleNibble(v.value()),
            DptView::SceneInfo(v) => Self::SceneInfo(v.value()),
            DptView::CombinedInfoOnOff(v) => Self::CombinedInfoOnOff(v.value()),
            DptView::ChannelActivation24(v) => Self::ChannelActivation24(v.value()),
            DptView::MBusAddress(v) => Self::MBusAddress(v.value()),
            DptView::PrioritisedModeControl(v) => Self::PrioritisedModeControl(v.value()),
            DptView::SceneConfig(v) => Self::SceneConfig(v.value()),
            DptView::DALIDiagnostics(v) => Self::DALIDiagnostics(v.value()),
            DptView::DALIControlGearDiagnostic(v) => Self::DALIControlGearDiagnostic(v.value()),
            DptView::GeographicalLocation(v) => Self::GeographicalLocation(v.value()),
            DptView::CombinedPosition(v) => Self::CombinedPosition(v.value()),
            DptView::StatusSAB(v) => Self::StatusSAB(v.value()),
            DptView::AccessData(v) => Self::AccessData(v.value()),
            DptView::ModeNext(v) => Self::ModeNext(v.value()),
            DptView::ScalingSpeed(v) => Self::ScalingSpeed(v.value()),
            DptView::ScalingStepTime(v) => Self::ScalingStepTime(v.value()),
            DptView::Actuator(v) => v.value(),
            DptView::MeteringValue(v) => Self::MeteringValue(v.value()),
            DptView::AlarmInfo(v) => Self::AlarmInfo(v.value()),
            DptView::BatteryInfo(v) => Self::BatteryInfo(v.value()),
            DptView::TariffActiveEnergy(v) => Self::TariffActiveEnergy(v.value()),
            DptView::ConverterStatus(v) => Self::ConverterStatus(v.value()),
            DptView::ConverterInfoFix(v) => Self::ConverterInfoFix(v.value()),
            DptView::ConverterInfo(v) => Self::ConverterInfo(v.value()),
            DptView::ConverterTestResult(v) => Self::ConverterTestResult(v.value()),
            DptView::ConverterTestInfo(v) => Self::ConverterTestInfo(v.value()),
            DptView::ColorTemperatureTransition(v) => Self::ColorTemperatureTransition(v.value()),
            DptView::RelativeColor(v) => v.value(),
            DptView::XYYColorTransition(v) => Self::XYYColorTransition(v.value()),
            DptView::ForcingSignal(v) => Self::ForcingSignal(v.value()),
            DptView::ForcingSignalCool(v) => Self::ForcingSignalCool(v.value()),
            DptView::RoomHeatingControllerStatus(v) => Self::RoomHeatingControllerStatus(v.value()),
            DptView::SolarDHWControllerStatus(v) => Self::SolarDHWControllerStatus(v.value()),
            DptView::FuelTypeSet(v) => Self::FuelTypeSet(v.value()),
            DptView::RoomCoolingControllerStatus(v) => Self::RoomCoolingControllerStatus(v.value()),
            DptView::VentilationControllerStatus(v) => Self::VentilationControllerStatus(v.value()),
            DptView::LightActuatorErrorInfo(v) => Self::LightActuatorErrorInfo(v.value()),
            DptView::RFFilterInfo(v) => Self::RFFilterInfo(v.value()),
            DptView::SecurityReport(v) => Self::SecurityReport(v.value()),
            DptView::ChannelActivation8(v) => Self::ChannelActivation8(v.value()),
            DptView::VirtualDryContact(v) => Self::VirtualDryContact(v.value()),
            DptView::PhasesStatus(v) => Self::PhasesStatus(v.value()),
            DptView::RFModeInfo(v) => Self::RFModeInfo(v.value()),
            DptView::StatusRTSM(v) => Self::StatusRTSM(v.value()),
            DptView::GeneralStatus(v) => Self::GeneralStatus(v.value()),
            DptView::DeviceControl(v) => Self::DeviceControl(v.value()),
            DptView::DHWControllerStatus(v) => Self::DHWControllerStatus(v.value()),
            DptView::SupportedMedia(v) => Self::SupportedMedia(v.value()),
            DptView::ChannelActivation16(v) => Self::ChannelActivation16(v.value()),
            DptView::RoomHeatingCoolingControllerStatus(v) => {
                Self::RoomHeatingCoolingControllerStatus(v.value())
            }
            DptView::StatusHVA(v) => Self::StatusHVA(v.value()),
            DptView::StatusRTC(v) => Self::StatusRTC(v.value()),
            DptView::Forecast(v) => Self::Forecast(v.value()),
            DptView::Setpoints3(v) => Self::Setpoints3(v.value()),
            DptView::Setpoints4(v) => Self::Setpoints4(v.value()),
            DptView::SetpointShifts3(v) => Self::SetpointShifts3(v.value()),
            DptView::SetpointShifts4(v) => Self::SetpointShifts4(v.value()),
            DptView::Code(v) => Self::String(v.value()),
            DptView::Time(v) => Self::Time {
                day: v.day(),
                hour: v.hour(),
                minute: v.minute(),
                second: v.second(),
            },
            DptView::Date(v) => Self::Date {
                day: v.day(),
                month: v.month(),
                year: v.year(),
            },
            DptView::DateTime(v) => Self::DateTime {
                year: v.year(),
                month: v.month(),
                day: v.day(),
                day_of_week: v.day_of_week(),
                hour: v.hour(),
                minute: v.minute(),
                second: v.second(),
            },
            DptView::Scene(v) if v.learn() => Self::SceneControl {
                scene: v.scene_number(),
                learn: true,
            },
            DptView::Scene(v) => Self::Scene(v.scene_number()),
            DptView::Enum(v) => Self::Enum(v.value()),
            DptView::Rgb(v) => Self::ColorRGB {
                r: v.r(),
                g: v.g(),
                b: v.b(),
            },
            DptView::Rgbw(v) => Self::ColorRGBW {
                r: v.r(),
                g: v.g(),
                b: v.b(),
                w: v.w(),
            },
            DptView::Xyy(v) => Self::ColorXYY {
                x: v.x(),
                y: v.y(),
                brightness: v.brightness(),
            },
        }
    }
}

impl Display for DptPayload {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.formatted(None))
    }
}
