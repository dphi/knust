#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTColorXYYTransition, DptPayload, DptType, DptValue, XYYColorTransition,
};

#[test]
fn xyy_transition_validity_rounding_and_bounds() {
    assert_eq!(
        "243.600".parse::<DptType>().ok(),
        Some(DptType::XYYColorTransition)
    );
    assert_eq!(
        DptType::from_value_type("color_xyy_transition")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "243.600"
    );
    for flags in 0..=u8::MAX {
        let raw = [0, 15, 0, 0, 255, 255, 200, flags];
        let value = XYYColorTransition {
            fade_time: 1.5,
            color: (flags & 2 != 0).then_some((0.0, 1.0)),
            brightness: (flags & 1 != 0).then_some(200),
        };
        assert_eq!(
            DPTColorXYYTransition::decode(&raw)
                .expect("DPTColorXYYTransition::decode(&raw) should succeed")
                .value(),
            value
        );
        let view = DptType::XYYColorTransition
            .decode_ref(&raw)
            .expect("DptType::XYYColorTransition.decode_ref(&raw) should succeed");
        assert_eq!(
            DptPayload::from_view(view),
            DptPayload::XYYColorTransition(value)
        );
        let canonical = DPTColorXYYTransition::try_new(value)
            .expect("DPTColorXYYTransition::try_new(value) should succeed");
        assert_eq!(canonical.as_bytes()[7], flags & 3);
        assert_eq!(
            DptType::XYYColorTransition
                .parse(&value.to_string())
                .expect("value should be present"),
            canonical.as_bytes()
        );
    }
    let value = XYYColorTransition {
        fade_time: 0.25,
        color: Some((0.5, 1.0)),
        brightness: Some(255),
    };
    assert_eq!(
        DPTColorXYYTransition::try_new(value)
            .expect("DPTColorXYYTransition::try_new(value) should succeed")
            .as_bytes(),
        [0, 2, 128, 0, 255, 255, 255, 3]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTColorXYYTransition>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [0, 2, 128, 0, 255, 255, 255, 3]
    );
    for invalid in [
        XYYColorTransition {
            fade_time: f64::NAN,
            ..value
        },
        XYYColorTransition {
            fade_time: 6553.6,
            ..value
        },
        XYYColorTransition {
            color: Some((-0.1, 0.0)),
            ..value
        },
        XYYColorTransition {
            color: Some((0.0, f64::INFINITY)),
            ..value
        },
    ] {
        assert!(DPTColorXYYTransition::try_new(invalid).is_err());
    }
    assert!(
        DptType::XYYColorTransition
            .parse("1,0.5,none,none")
            .is_err()
    );
    assert!(DPTColorXYYTransition::decode(&[0; 7]).is_err());
}
