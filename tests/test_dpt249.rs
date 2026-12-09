#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    ColorTemperatureTransition, DPTColorTemperatureTransition, DptPayload, DptType, DptValue,
};

#[test]
fn color_temperature_transition_tracks_validity_and_rounding() {
    assert_eq!(
        "249.600".parse::<DptType>().ok(),
        Some(DptType::ColorTemperatureTransition)
    );
    assert_eq!(
        DptType::from_value_type("color_temperature_transition")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "249.600"
    );
    for flags in 0..=u8::MAX {
        let raw = [0, 15, 0x12, 0x34, 200, flags];
        let value = ColorTemperatureTransition {
            fade_time: (flags & 4 != 0).then_some(1.5),
            color_temperature: (flags & 2 != 0).then_some(0x1234),
            brightness: (flags & 1 != 0).then_some(200),
        };
        assert_eq!(
            DPTColorTemperatureTransition::decode(&raw)
                .expect("DPTColorTemperatureTransition::decode(&raw) should succeed")
                .value(),
            value
        );
        let view = DptType::ColorTemperatureTransition
            .decode_ref(&raw)
            .expect("DptType::ColorTemperatureTransition .decode_ref... should succeed");
        assert_eq!(
            DptPayload::from_view(view),
            DptPayload::ColorTemperatureTransition(value)
        );
        let canonical = DPTColorTemperatureTransition::try_new(value)
            .expect("DPTColorTemperatureTransition::try_new(value) should succeed");
        assert_eq!(canonical.as_bytes()[5], flags & 7);
        assert_eq!(
            DptType::ColorTemperatureTransition
                .parse(&value.to_string())
                .expect("value should be present"),
            canonical.as_bytes()
        );
    }
    let value = ColorTemperatureTransition {
        fade_time: Some(0.25),
        color_temperature: Some(65535),
        brightness: Some(255),
    };
    assert_eq!(
        DPTColorTemperatureTransition::try_new(value)
            .expect("value should be present")
            .as_bytes(),
        [0, 2, 255, 255, 255, 7]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTColorTemperatureTransition>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [0, 2, 255, 255, 255, 7]
    );
    for fade in [-1.0, 6553.6, f64::NAN, f64::INFINITY] {
        assert!(
            DPTColorTemperatureTransition::try_new(ColorTemperatureTransition {
                fade_time: Some(fade),
                ..value
            })
            .is_err()
        );
    }
    assert!(DPTColorTemperatureTransition::decode(&[0; 5]).is_err());
}
