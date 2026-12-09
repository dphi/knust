//! The one list of KNX datapoint main numbers and the module that owns each.
//!
//! Every runtime dispatch ([`DptType::decode_ref`], [`DptType::encode`],
//! [`DptType::parse`], [`DptType::byte_length`]) is generated from this table.
//! To add a datapoint, write its module with `decode_ref`, `encode` and
//! `parse` functions and add one row here.

use super::{DptPayload, DptType, DptView};
use crate::error::Result;

macro_rules! dpt_table {
    ($($($main:literal)|+ => $($segment:ident)::+, $length:literal;)+) => {
        /// Byte length of the encoded payload, or 0 for variable or unknown lengths.
        pub(super) const fn byte_length(main: u16) -> usize {
            match main {
                $($($main)|+ => $length,)+
                _ => 0,
            }
        }

        /// Decode `bytes` with the module that owns `dpt`'s main number.
        pub(super) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
            match dpt.main() {
                $($($main)|+ => super::$($segment)::+::decode_ref(dpt, bytes),)+
                _ => Err(super::dpt_type::unsupported_main(dpt)),
            }
        }

        /// Encode `payload` with the module that owns `dpt`'s main number.
        pub(super) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
            match dpt.main() {
                $($($main)|+ => super::$($segment)::+::encode(dpt, payload),)+
                _ => Err(super::dpt_type::cannot_encode(dpt, payload)),
            }
        }

        /// Parse `text` with the module that owns `dpt`'s main number.
        pub(super) fn parse(dpt: DptType, text: &str) -> Result<DptPayload> {
            match dpt.main() {
                $($($main)|+ => super::$($segment)::+::parse(dpt, text),)+
                _ => Err(super::dpt_type::unsupported_main(dpt)),
            }
        }
    };
}

// main number(s) => owning module, encoded byte length (0 = variable);
dpt_table! {
    1 => basic::boolean, 1;
    2 => basic::binary_control, 1;
    3 => basic::dimming_control, 1;
    4 => basic::character, 1;
    5 => numeric::unsigned8, 1;
    6 => numeric::signed8, 1;
    7 => numeric::unsigned16, 2;
    8 => numeric::signed16, 2;
    9 => numeric::float16, 2;
    10 => time::time_of_day, 3;
    11 => time::date, 3;
    12 => numeric::unsigned32, 4;
    13 => numeric::signed32, 4;
    14 => numeric::float32, 4;
    15 => device::access_data, 4;
    16 => basic::string, 14;
    17 => scene::scene_number, 1;
    18 => scene::scene_control, 1;
    19 => time::date_time, 8;
    20 => hvac::hvac_mode, 1;
    21 => hvac::controller_status, 1;
    22 => hvac::controller_status, 2;
    25 => device::double_nibble, 1;
    26 => scene::scene_info, 1;
    27 => device::combined_info_on_off, 4;
    29 => numeric::signed64, 8;
    30 => device::channel_activation, 3;
    206 => hvac::mode_next, 3;
    207 => hvac::actuator_status, 2;
    217 => device::knx_version, 2;
    219 => device::alarm_info, 6;
    222 => hvac::setpoints, 6;
    225 => device::scaling, 3;
    229 => metering::metering_value, 6;
    230 => device::mbus_address, 8;
    232 => color::rgb, 3;
    234 => device::language_codes, 2;
    235 => metering::tariff_energy, 6;
    236 => device::prioritised_mode, 1;
    237 => dali::control_gear_diagnostic, 2;
    238 => dali::scene_config, 1;
    240 => device::combined_position, 3;
    241 => device::shutter_status, 4;
    242 => color::xyy, 6;
    243 => color::xyy_transition, 8;
    244 => dali::converter_status, 2;
    245 => dali::converter_test_result, 6;
    246 => dali::battery_info, 2;
    247 => dali::converter_test_info, 12;
    248 => dali::converter_info_fix, 5;
    249 => color::color_temperature_transition, 6;
    250 | 254 => color::relative_color, 3;
    251 => color::rgbw, 6;
    252 => color::relative_color, 5;
    253 => color::relative_color, 4;
    255 => device::geographical_location, 8;
    272 => dali::converter_info, 7;
    273 => device::forecast, 8;
    275 => hvac::setpoints, 8;
}
