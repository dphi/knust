#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    CombinedInfoOnOff, DPTCombinedInfoOnOff, DptPayload, DptType, DptValue,
};

#[test]
fn output_masks_and_states_round_trip() {
    assert_eq!(
        "27.001".parse::<DptType>().ok(),
        Some(DptType::CombinedInfoOnOff)
    );
    assert_eq!(
        DptType::from_value_type("combined_info_on_off")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "27.001"
    );
    for bit in 0..16 {
        for state in [None, Some(false), Some(true)] {
            let mut outputs = [None; 16];
            outputs[bit] = state;
            let value = CombinedInfoOnOff { outputs };
            let typed = DPTCombinedInfoOnOff::new(value);
            let mask = if state.is_some() {
                1u32 << (16 + bit)
            } else {
                0
            };
            let bits = if state == Some(true) { 1u32 << bit } else { 0 };
            assert_eq!(typed.as_bytes(), (mask | bits).to_be_bytes());
            assert_eq!(
                DPTCombinedInfoOnOff::decode(typed.as_bytes())
                    .expect("value should be present")
                    .value(),
                value
            );
            let view = DptType::CombinedInfoOnOff
                .decode_ref(typed.as_bytes())
                .expect("DptType::CombinedInfoOnOff .decode_ref(typed.as... should succeed");
            assert_eq!(
                DptPayload::from_view(view),
                DptPayload::CombinedInfoOnOff(value)
            );
            assert_eq!(
                DptType::CombinedInfoOnOff
                    .parse(&value.to_string())
                    .expect("value should be present"),
                typed.as_bytes()
            );
            assert!(
                "27.001"
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(typed.as_bytes())
                    .is_ok()
            );
            let telegram = Telegram::group_write_value::<DPTCombinedInfoOnOff>(
                RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
                value,
            )
            .expect("Telegram::group_write_value::<DPTCombinedInfoOn... should succeed");
            assert_eq!(telegram.payload, typed.as_bytes());
        }
    }
    let raw = [0, 0, 255, 255];
    let value = DPTCombinedInfoOnOff::decode(&raw)
        .expect("DPTCombinedInfoOnOff::decode(&raw) should succeed")
        .value();
    assert_eq!(value.outputs, [None; 16]);
    assert_eq!(DPTCombinedInfoOnOff::new(value).as_bytes(), [0; 4]);
    assert!(DPTCombinedInfoOnOff::decode(&[0; 3]).is_err());
    assert!(DptType::CombinedInfoOnOff.parse("not valid").is_err());
}
