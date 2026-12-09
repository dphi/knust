#![cfg(feature = "dpt")]

use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTChangeoverMode, DPTEnableHCStage, DptPayload, DptType, DptValue};

#[test]
fn modes_validate_and_round_trip_all_wire_values() {
    for (dpt, number, kind, names) in [
        (
            DptType::ChangeoverMode,
            "20.107",
            "changeover_mode",
            &["Auto", "Cooling Only", "Heating Only"][..],
        ),
        (
            DptType::EnableHCStage,
            "20.116",
            "enable_hc_stage",
            &["Disabled", "Stage A", "Stage B", "Both Stages"][..],
        ),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        assert_eq!(
            DptType::from_value_type(kind)
                .map(|dpt| dpt.to_string())
                .ok_or("unknown value type")
                .expect("datapoint operation should succeed"),
            number
        );
        for raw in 0..=u8::MAX {
            let bytes = [raw];
            let payload = DptPayload::Enum(raw);
            if (raw as usize) < names.len() {
                let view = dpt
                    .decode_ref(&bytes)
                    .expect("dpt.decode_ref(&bytes) should succeed");
                assert_eq!(view.formatted(dpt), names[raw as usize]);
                assert_eq!(
                    dpt.parse(names[raw as usize])
                        .expect("dpt.parse(names[raw as usize]) should succeed"),
                    bytes
                );
                assert_eq!(
                    dpt.encode(&payload)
                        .expect("dpt.encode(&payload) should succeed"),
                    bytes
                );
                assert!(
                    number
                        .parse::<DptType>()
                        .expect("known DPT number")
                        .decode_ref(&bytes)
                        .is_ok()
                );
            } else {
                assert!(dpt.decode_ref(&bytes).is_err());
                assert!(dpt.encode(&payload).is_err());
                assert!(
                    number
                        .parse::<DptType>()
                        .expect("known DPT number")
                        .decode_ref(&bytes)
                        .is_err()
                );
            }
        }
        assert!(dpt.decode_ref(&[]).is_err());
    }
    let address =
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed");
    assert_eq!(
        Telegram::group_write_value::<DPTChangeoverMode>(address, 2u8)
            .expect("value should be present")
            .payload,
        [2]
    );
    assert!(Telegram::group_write_value::<DPTChangeoverMode>(address, 3u8).is_err());
    assert_eq!(
        DPTEnableHCStage::decode(&[3])
            .expect("DPTEnableHCStage::decode(&[3]) should succeed")
            .value(),
        3
    );
    assert!(DPTEnableHCStage::decode(&[4]).is_err());
}
