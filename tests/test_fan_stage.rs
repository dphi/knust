#![cfg(feature = "dpt")]

use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTFanStage, DptPayload, DptType, DptValue};

#[test]
fn fan_stage_preserves_every_octet() {
    assert_eq!("5.100".parse::<DptType>().ok(), Some(DptType::FanStage));
    assert_eq!(
        DptType::from_value_type("fan_stage")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "5.100"
    );
    for value in 0..=u8::MAX {
        let typed = DPTFanStage::new(value);
        assert_eq!(typed.as_bytes(), [value]);
        assert_eq!(
            DPTFanStage::decode(&[value])
                .expect("DPTFanStage::decode(&[value]) should succeed")
                .value(),
            value
        );
        let payload = DptPayload::UnsignedInt(value.into());
        assert_eq!(
            DptType::FanStage
                .encode(&payload)
                .expect("DptType::FanStage.encode(&payload) should succeed"),
            [value]
        );
        assert_eq!(
            DptPayload::from_view(
                DptType::FanStage
                    .decode_ref(&[value])
                    .expect("DptType::FanStage.decode_ref(&[value]) should succeed")
            ),
            payload
        );
        let telegram = Telegram::group_write_value::<DPTFanStage>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value,
        )
        .expect("Telegram::group_write_value::<DPTFanStage>( Raw... should succeed");
        assert_eq!(telegram.payload, [value]);
        assert!(!telegram.compact_payload);
    }
    assert!(DPTFanStage::decode(&[]).is_err());
    assert!(DPTFanStage::decode(&[0, 0]).is_err());
}
