#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTStatusSAB, DptPayload, DptType, DptValue};

#[test]
fn shutter_status_bits_and_position_validity_round_trip() {
    assert_eq!("241.800".parse::<DptType>().ok(), Some(DptType::StatusSAB));
    assert_eq!(
        DptType::from_value_type("status_sab")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "241.800"
    );
    for bits in 0..=u16::MAX {
        let [hi, lo] = bits.to_be_bytes();
        let raw = [128, 255, hi, lo];
        let typed = DPTStatusSAB::decode(&raw).expect("DPTStatusSAB::decode(&raw) should succeed");
        let value = typed.value();
        assert_eq!(value.height_position, (bits & 0x4000 != 0).then_some(50));
        assert_eq!(value.slats_position, (bits & 0x8000 != 0).then_some(100));
        let flags = [
            value.upper_end_position,
            value.lower_end_position,
            value.lower_predefined_position,
            value.target_position_reached,
            value.target_height_position_restricted,
            value.target_slats_position_restricted,
            value.weather_alarm,
            value.forced,
            value.locked,
            value.local_override,
            value.failure,
        ];
        for (bit, flag) in flags.into_iter().enumerate() {
            assert_eq!(flag, bits & (1 << bit) != 0);
        }
        let encoded =
            DPTStatusSAB::try_new(value).expect("DPTStatusSAB::try_new(value) should succeed");
        assert_eq!(&encoded.as_bytes()[2..], &(bits & 0xc7ff).to_be_bytes());
        let view = DptType::StatusSAB
            .decode_ref(&raw)
            .expect("DptType::StatusSAB.decode_ref(&raw) should succeed");
        assert_eq!(DptPayload::from_view(view), DptPayload::StatusSAB(value));
        assert_eq!(
            DptType::StatusSAB
                .parse(&value.to_string())
                .expect("test value should be available"),
            encoded.as_bytes()
        );
    }
    let raw = [128, 255, 0xc0, 0];
    assert!(
        "241.800"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(&raw)
            .is_ok()
    );
    let value = DPTStatusSAB::decode(&raw)
        .expect("DPTStatusSAB::decode(&raw) should succeed")
        .value();
    assert_eq!(
        Telegram::group_write_value::<DPTStatusSAB>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        raw
    );
    assert!(DPTStatusSAB::decode(&[0; 3]).is_err());
    assert!(DptType::StatusSAB.parse("none,none,invalid").is_err());
}
