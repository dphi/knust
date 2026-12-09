#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{BurnerControllerStatus, DPTStatusBUC, DptPayload, DptType, DptValue};

#[test]
fn actuator_subtypes_validate_percentages_and_masks() {
    for (dpt, number, optional, scaled, mask) in [
        (
            DptType::BurnerControllerStatus,
            "207.100",
            true,
            false,
            15u8,
        ),
        (DptType::LockingSignal, "207.101", true, false, 3),
        (DptType::BoilerControllerDemand, "207.102", false, false, 3),
        (DptType::ActuatorPositionDemand, "207.104", true, false, 15),
        (DptType::ActuatorPositionStatus, "207.105", false, false, 31),
        (DptType::LightingActuatorStatus, "207.600", true, true, 255),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        for raw in 0..=u16::MAX {
            let bytes = raw.to_be_bytes();
            let valid = scaled || (optional && bytes[1] & 1 == 0) || bytes[0] <= 100;
            let view = dpt.decode_ref(&bytes);
            assert_eq!(view.is_ok(), valid);
            if let Ok(view) = view {
                let payload = DptPayload::from_view(view);
                let canonical = dpt
                    .encode(&payload)
                    .expect("dpt.encode(&payload) should succeed");
                assert_eq!(canonical[1], bytes[1] & mask);
                if optional && bytes[1] & 1 == 0 {
                    assert_eq!(canonical[0], 0);
                }
                assert_eq!(
                    dpt.parse(&payload.formatted(None))
                        .expect("test value should be available"),
                    canonical
                );
            }
        }
        assert!(dpt.decode_ref(&[0]).is_err());
        assert!(
            number
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&[0, 0])
                .is_ok()
        );
    }
    let value = BurnerControllerStatus {
        relative_power: Some(75),
        fault: true,
        stage_1_active: false,
        stage_2_active: true,
    };
    let typed = DPTStatusBUC::try_new(value).expect("DPTStatusBUC::try_new(value) should succeed");
    assert_eq!(typed.as_bytes(), [75, 11]);
    assert_eq!(
        DPTStatusBUC::decode(typed.as_bytes())
            .expect("test value should be available")
            .value(),
        value
    );
    assert_eq!(
        Telegram::group_write_value::<DPTStatusBUC>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        typed.as_bytes()
    );
    assert!(
        DPTStatusBUC::try_new(BurnerControllerStatus {
            relative_power: Some(101),
            ..value
        })
        .is_err()
    );
}
