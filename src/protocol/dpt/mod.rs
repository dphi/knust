//! Typed codecs and runtime decoding for KNX datapoint types.
//!
//! Family modules such as [`dpt246`] contain the wire codec and borrowed view.
//! Common values such as [`BatteryInfo`] are also available directly in this
//! module. Use [`DptType::decode_ref`] when the datapoint number is known at runtime.

mod decoded_telegram;
mod dpt_payload;
mod dpt_registry;
mod dpt_type;
mod dpt_value;
mod group_address_registry;
mod parse;
mod unit;
mod view;

// DPT type modules - organized by DPT number like Python implementation
pub mod dpt1; // Boolean
pub mod dpt10; // Time
pub mod dpt11; // Date
pub mod dpt12; // Unsigned 32-bit
pub mod dpt13; // Signed 32-bit
pub mod dpt14;
pub mod dpt15; // Access data
pub mod dpt16; // String
pub mod dpt17; // Scene Number
pub mod dpt18; // Scene Control
pub mod dpt19; // Date and Time
pub mod dpt2; // 2-bit control
pub mod dpt20; // HVAC
pub mod dpt206;
pub mod dpt207;
mod dpt20_modes;
pub mod dpt217;
pub mod dpt219; // Alarm information
pub mod dpt225;
pub mod dpt229;
pub mod dpt230;
pub mod dpt232; // RGB Color
pub mod dpt234;
pub mod dpt235;
pub mod dpt236;
pub mod dpt237;
pub mod dpt238;
pub mod dpt240;
pub mod dpt241; // Shutter and sunblind actuator status
pub mod dpt242; // XYY color
pub mod dpt243; // XYY color transition
pub mod dpt244;
pub mod dpt245;
pub mod dpt246;
pub mod dpt247;
pub mod dpt248;
pub mod dpt249;
pub mod dpt25;
pub mod dpt251; // RGBW color
pub mod dpt255;
pub mod dpt26;
pub mod dpt27;
pub mod dpt272;
pub mod dpt273;
pub mod dpt29; // Signed 64-bit
pub mod dpt3; // Control
pub mod dpt30;
pub mod dpt4; // Character
pub mod dpt5; // Unsigned 8-bit
pub mod dpt6; // Signed 8-bit
pub mod dpt7; // Unsigned 16-bit
pub mod dpt8; // Signed 16-bit
pub mod dpt9; // 2-byte float
mod dpt_hvac_status;
mod dpt_relative_color;
mod dpt_setpoints;

#[cfg(test)]
mod tests;

// Re-export all DPT types for convenience
pub use decoded_telegram::{DecodedTelegram, decode_telegram};
pub use dpt_hvac_status::*;
pub use dpt_payload::DptPayload;
pub use dpt_registry::{DptMetadata, DptRegistry};
pub use dpt_relative_color::*;
pub use dpt_setpoints::*;
pub use dpt_type::DptType;
pub use dpt_value::{Dpt, DptInnerType, DptValue, WriteValue};
pub use dpt1::*;
pub use dpt2::*;
pub use dpt3::*;
pub use dpt4::*;
pub use dpt5::*;
pub use dpt6::*;
pub use dpt7::*;
pub use dpt8::*;
pub use dpt9::*;
pub use dpt10::*;
pub use dpt11::*;
pub use dpt12::*;
pub use dpt13::*;
pub use dpt14::*;
pub use dpt15::*;
pub use dpt16::*;
pub use dpt17::*;
pub use dpt18::*;
pub use dpt19::*;
pub use dpt20::*;
pub use dpt20_modes::*;
pub use dpt25::*;
pub use dpt26::*;
pub use dpt27::*;
pub use dpt29::*;
pub use dpt30::*;
pub use dpt206::*;
pub use dpt207::*;
pub use dpt217::*;
pub use dpt219::*;
pub use dpt225::*;
pub use dpt229::*;
pub use dpt230::*;
pub use dpt232::*;
pub use dpt234::*;
pub use dpt235::*;
pub use dpt236::*;
pub use dpt237::*;
pub use dpt238::*;
pub use dpt240::*;
pub use dpt241::*;
pub use dpt242::*;
pub use dpt243::*;
pub use dpt244::*;
pub use dpt245::*;
pub use dpt246::{BatteryInfo, DPTBatteryInfo};
pub use dpt247::*;
pub use dpt248::*;
pub use dpt249::*;
pub use dpt251::*;
pub use dpt255::*;
pub use dpt272::*;
pub use dpt273::*;
pub use group_address_registry::{GroupAddressBinding, GroupAddressRegistry, GroupAddressState};
pub(crate) use group_address_registry::{GroupValueUpdate, GroupWritePermit};
pub use unit::{ParseUnitError, Unit};
pub use view::{
    BoolView, Control2View, ControlView, DateTimeView, DateView, DptView, EnumView, Float2ByteView,
    Float4ByteView, I8View, I16View, I32View, I64View, RgbView, RgbwView, SceneView, TimeView,
    U8View, U16View, U32View, XyyView,
};
