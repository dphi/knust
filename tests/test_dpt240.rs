#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{CombinedPosition, DPTCombinedPosition, DptPayload, DptType, DptValue};

#[test]
fn blind_positions_use_independent_validity_bits() {
    assert_eq!(
        "240.800".parse::<DptType>().ok(),
        Some(DptType::CombinedPosition)
    );
    assert_eq!(
        DptType::from_value_type("combined_position")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "240.800"
    );
    for percent in 0..=100 {
        for mask in 0..4 {
            let value = CombinedPosition {
                height_position: (mask & 1 != 0).then_some(percent),
                slats_position: (mask & 2 != 0).then_some(100 - percent),
            };
            let typed = DPTCombinedPosition::try_new(value)
                .expect("DPTCombinedPosition::try_new(value) should succeed");
            assert_eq!(typed.as_bytes()[2], mask);
            assert_eq!(
                DPTCombinedPosition::decode(typed.as_bytes())
                    .expect("value should be present")
                    .value(),
                value
            );
            let view = DptType::CombinedPosition
                .decode_ref(typed.as_bytes())
                .expect("DptType::CombinedPosition .decode_ref(typed.as_... should succeed");
            assert_eq!(
                DptPayload::from_view(view),
                DptPayload::CombinedPosition(value)
            );
            assert_eq!(
                DptType::CombinedPosition
                    .parse(&value.to_string())
                    .expect("test value should be available"),
                typed.as_bytes()
            );
            assert!(
                "240.800"
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(typed.as_bytes())
                    .is_ok()
            );
        }
    }
    let raw = [128, 255, 0xff];
    assert_eq!(
        DPTCombinedPosition::decode(&raw)
            .expect("DPTCombinedPosition::decode(&raw) should succeed")
            .value(),
        CombinedPosition {
            height_position: Some(50),
            slats_position: Some(100)
        }
    );
    assert_eq!(
        DPTCombinedPosition::decode(&[255, 255, 0])
            .expect("DPTCombinedPosition::decode(&[255, 255, 0]) should succeed")
            .value(),
        CombinedPosition {
            height_position: None,
            slats_position: None
        }
    );
    let invalid = CombinedPosition {
        height_position: Some(101),
        slats_position: None,
    };
    assert!(DPTCombinedPosition::try_new(invalid).is_err());
    assert!(
        Telegram::group_write_value::<DPTCombinedPosition>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            invalid
        )
        .is_err()
    );
    assert!(DPTCombinedPosition::decode(&[0; 2]).is_err());
}
