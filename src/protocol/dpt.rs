//! Typed codecs and runtime decoding for KNX datapoint types.
//!
//! Family modules such as [`dali::battery_info`] contain the wire codec and borrowed view.
//! Common values such as [`BatteryInfo`] are also available directly in this
//! module. Use [`DptType::decode_ref`] when the datapoint number is known at runtime.

pub mod basic;
pub mod color;
pub mod dali;
pub mod device;
pub mod hvac;
pub mod metering;
pub mod numeric;
pub mod scene;
pub mod time;

mod decoded_telegram;
mod dpt_payload;
mod dpt_type;
mod dpt_value;
mod group_address_registry;
mod parse;
mod refresh;
mod table;
mod unit;
mod view;

#[cfg(test)]
mod tests;

// Re-export all DPT types for convenience
pub use basic::binary_control::*;
pub use basic::boolean::*;
pub use basic::character::*;
pub use basic::dimming_control::*;
pub use basic::string::*;
pub use color::color_temperature_transition::*;
pub use color::relative_color::*;
pub use color::rgb::*;
pub use color::rgbw::*;
pub use color::xyy::*;
pub use color::xyy_transition::*;
pub use dali::battery_info::{BatteryInfo, DPTBatteryInfo};
pub use dali::control_gear_diagnostic::*;
pub use dali::converter_info::*;
pub use dali::converter_info_fix::*;
pub use dali::converter_status::*;
pub use dali::converter_test_info::*;
pub use dali::converter_test_result::*;
pub use dali::scene_config::*;
pub use decoded_telegram::{DecodedTelegram, decode_telegram};
pub use device::access_data::*;
pub use device::alarm_info::*;
pub use device::channel_activation::*;
pub use device::combined_info_on_off::*;
pub use device::combined_position::*;
pub use device::double_nibble::*;
pub use device::forecast::*;
pub use device::geographical_location::*;
pub use device::knx_version::*;
pub use device::language_codes::*;
pub use device::mbus_address::*;
pub use device::prioritised_mode::*;
pub use device::scaling::*;
pub use device::shutter_status::*;
pub use dpt_payload::DptPayload;
pub use dpt_type::DptType;
pub use dpt_value::{Dpt, DptInnerType, DptValue, WriteValue};
pub use group_address_registry::{GroupAddressBinding, GroupAddressRegistry, GroupAddressState};
pub(crate) use group_address_registry::{GroupValueUpdate, GroupWritePermit};
pub use hvac::actuator_status::*;
pub use hvac::controller_status::*;
pub use hvac::hvac_mode::*;
pub use hvac::hvac_modes::*;
pub use hvac::mode_next::*;
pub use hvac::setpoints::*;
pub use metering::metering_value::*;
pub use metering::tariff_energy::*;
pub use numeric::float16::*;
pub use numeric::float32::*;
pub use numeric::signed8::*;
pub use numeric::signed16::*;
pub use numeric::signed32::*;
pub use numeric::signed64::*;
pub use numeric::unsigned8::*;
pub use numeric::unsigned16::*;
pub use numeric::unsigned32::*;
pub use refresh::{
    DEFAULT_ANSWER_TIMEOUT, RefreshConfig, RefreshEvent, RefreshListener, RefreshOutcome,
};
pub use scene::scene_control::*;
pub use scene::scene_info::*;
pub use scene::scene_number::*;
pub use time::date::*;
pub use time::date_time::*;
pub use time::time_of_day::*;
pub use unit::{ParseUnitError, Unit};
pub use view::DptView;
