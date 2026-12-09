#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTPrioritisedModeControl, DptPayload, DptType, DptValue, PrioritisedModeControl,
};

#[test]
fn prioritised_mode_round_trips_every_octet() {
    assert_eq!(
        "236.001".parse::<DptType>().ok(),
        Some(DptType::PrioritisedModeControl)
    );
    assert_eq!(
        DptType::from_value_type("prioritised_mode_control")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "236.001"
    );
    for byte in 0..=u8::MAX {
        let raw = [byte];
        let value = PrioritisedModeControl {
            priority_level: (byte >> 4) & 7,
            mode_level: byte & 15,
            deactivate_priority: byte & 128 != 0,
        };
        assert_eq!(
            DPTPrioritisedModeControl::decode(&raw)
                .expect("DPTPrioritisedModeControl::decode(&raw) should succeed")
                .value(),
            value
        );
        assert_eq!(
            DPTPrioritisedModeControl::try_new(value)
                .expect("value should be present")
                .as_bytes(),
            raw
        );
        let view = DptType::PrioritisedModeControl
            .decode_ref(&raw)
            .expect("DptType::PrioritisedModeControl.decode_ref(&raw) should succeed");
        assert_eq!(
            DptPayload::from_view(view),
            DptPayload::PrioritisedModeControl(value)
        );
        assert_eq!(
            DptType::PrioritisedModeControl
                .parse(&value.to_string())
                .expect("value should be present"),
            raw
        );
        assert!(
            "236.001"
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&raw)
                .is_ok()
        );
        let telegram = Telegram::group_write_value::<DPTPrioritisedModeControl>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value,
        )
        .expect("Telegram::group_write_value::<DPTPrioritisedMod... should succeed");
        assert!(!telegram.compact_payload);
        assert_eq!(telegram.payload, raw);
    }
    assert!(
        DPTPrioritisedModeControl::try_new(PrioritisedModeControl {
            priority_level: 8,
            mode_level: 0,
            deactivate_priority: false
        })
        .is_err()
    );
    assert!(
        DPTPrioritisedModeControl::try_new(PrioritisedModeControl {
            priority_level: 0,
            mode_level: 16,
            deactivate_priority: false
        })
        .is_err()
    );
    assert!(DPTPrioritisedModeControl::decode(&[]).is_err());
}
