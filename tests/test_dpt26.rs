#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTSceneInfo, DptPayload, DptType, DptValue, SceneInfo};

#[test]
fn scene_info_handles_every_octet_and_writes_canonical_values() {
    assert_eq!("26.001".parse::<DptType>().ok(), Some(DptType::SceneInfo));
    assert_eq!(
        DptType::from_value_type("scene_info")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "26.001"
    );
    for byte in 0..=u8::MAX {
        let raw = [byte];
        let expected = SceneInfo {
            scene_number: (byte & 63) + 1,
            active: byte & 64 == 0,
        };
        let typed = DPTSceneInfo::decode(&raw).expect("DPTSceneInfo::decode(&raw) should succeed");
        assert_eq!(typed.value(), expected);
        let view = DptType::SceneInfo
            .decode_ref(&raw)
            .expect("DptType::SceneInfo.decode_ref(&raw) should succeed");
        assert_eq!(DptPayload::from_view(view), DptPayload::SceneInfo(expected));
        let canonical = [byte & 0x7f];
        assert_eq!(
            DptType::SceneInfo
                .encode(&DptPayload::SceneInfo(expected))
                .expect("value should be present"),
            canonical
        );
        assert_eq!(
            DptType::SceneInfo
                .parse(&expected.to_string())
                .expect("test value should be available"),
            canonical
        );
        assert!(
            "26.001"
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&raw)
                .is_ok()
        );
        let telegram = Telegram::group_write_value::<DPTSceneInfo>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            expected,
        )
        .expect("Telegram::group_write_value::<DPTSceneInfo>( Ra... should succeed");
        assert!(!telegram.compact_payload);
        assert_eq!(telegram.payload, canonical);
    }
    for number in [0, 65, 255] {
        assert!(
            DPTSceneInfo::try_new(SceneInfo {
                scene_number: number,
                active: true
            })
            .is_err()
        );
    }
    assert!(DPTSceneInfo::decode(&[]).is_err());
    assert!(DptType::SceneInfo.parse("65,true").is_err());
}
