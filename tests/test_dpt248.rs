#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{ConverterInfoFix, DPTConverterInfoFix, DptPayload, DptType, DptValue};

#[test]
fn fixed_converter_info_validity_levels_and_feature_bits() {
    assert_eq!(
        "248.600".parse::<DptType>().ok(),
        Some(DptType::ConverterInfoFix)
    );
    assert_eq!(
        DptType::from_value_type("converter_info_fix")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "248.600"
    );
    for validity in 0..=u8::MAX {
        for flags in 0..=u8::MAX {
            let raw = [validity, 255, 254, 123, flags];
            let typed = DPTConverterInfoFix::decode(&raw);
            let view = DptType::ConverterInfoFix.decode_ref(&raw);
            assert_eq!(typed.is_ok(), validity <= 2);
            assert_eq!(view.is_ok(), validity <= 2);
            if let Ok(typed) = typed {
                let value = typed.value();
                assert_eq!(value.emergency_min_level, None);
                assert_eq!(value.emergency_max_level, Some(254));
                assert_eq!(
                    DptPayload::from_view(view.expect("view should succeed")),
                    DptPayload::ConverterInfoFix(value)
                );
                assert_eq!(
                    DPTConverterInfoFix::try_new(value)
                        .expect("DPTConverterInfoFix::try_new(value) should succeed")
                        .as_bytes(),
                    raw
                );
                assert_eq!(
                    DptType::ConverterInfoFix
                        .parse(&value.to_string())
                        .expect("test value should be available"),
                    raw
                );
            }
        }
    }
    let raw = [1, 0, 255, 2, 0x81];
    let value = DPTConverterInfoFix::decode(&raw)
        .expect("DPTConverterInfoFix::decode(&raw) should succeed")
        .value();
    assert!(value.integral_emergency_control_gear && value.relight_in_rest_mode_supported);
    assert_eq!(
        Telegram::group_write_value::<DPTConverterInfoFix>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        raw
    );
    assert!(
        "248.600"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(&raw)
            .is_ok()
    );
    assert!(
        DPTConverterInfoFix::try_new(ConverterInfoFix {
            emergency_min_level: Some(255),
            ..value
        })
        .is_err()
    );
    assert!(DPTConverterInfoFix::decode(&[0; 4]).is_err());
}
