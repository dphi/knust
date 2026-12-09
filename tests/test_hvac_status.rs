#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTCombinedStatusHVA, DPTCombinedStatusRTC, DPTCombinedStatusRTSM, DptPayload, DptType,
    DptValue,
};

#[test]
fn combined_hvac_statuses_preserve_known_bits_and_ignore_reserved_bits() {
    for raw in 0..=u16::MAX {
        let bytes = raw.to_be_bytes();
        for (dpt, number) in [
            (DptType::CombinedStatusHVA, "22.102"),
            (DptType::CombinedStatusRTC, "22.103"),
        ] {
            let view = dpt
                .decode_ref(&bytes)
                .expect("dpt.decode_ref(&bytes) should succeed");
            let payload = DptPayload::from_view(view);
            assert_eq!(
                dpt.encode(&payload)
                    .expect("dpt.encode(&payload) should succeed"),
                (raw & 0x01ff).to_be_bytes()
            );
            assert_eq!(
                dpt.parse(&view.formatted(dpt))
                    .expect("test value should be available"),
                (raw & 0x01ff).to_be_bytes()
            );
            assert!(
                number
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(&bytes)
                    .is_ok()
            );
        }
        let typed = DPTCombinedStatusRTC::decode(&bytes)
            .expect("DPTCombinedStatusRTC::decode(&bytes) should succeed");
        assert_eq!(typed.value().heating_mode, raw & 2 != 0);
        assert_eq!(
            DPTCombinedStatusHVA::new(
                DPTCombinedStatusHVA::decode(&bytes)
                    .expect("DPTCombinedStatusHVA::decode(&bytes) should succeed")
                    .value()
            )
            .as_bytes(),
            (raw & 0x01ff).to_be_bytes()
        );
    }
    for raw in 0..=u8::MAX {
        let bytes = [raw];
        let typed = DPTCombinedStatusRTSM::decode(&bytes)
            .expect("DPTCombinedStatusRTSM::decode(&bytes) should succeed");
        assert_eq!(
            DPTCombinedStatusRTSM::new(typed.value()).as_bytes(),
            [raw & 0x1f]
        );
        assert_eq!(
            DptPayload::from_view(
                DptType::CombinedStatusRTSM
                    .decode_ref(&bytes)
                    .expect("DptType::CombinedStatusRTSM.decode_ref(&bytes) should succeed")
            ),
            DptPayload::StatusRTSM(typed.value())
        );
        assert_eq!(
            Telegram::group_write_value::<DPTCombinedStatusRTSM>(
                RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
                typed.value()
            )
            .expect("value should be present")
            .payload,
            [raw & 0x1f]
        );
    }
    assert!(DPTCombinedStatusRTSM::decode(&[]).is_err());
    assert!(DPTCombinedStatusRTC::decode(&[0]).is_err());
}
