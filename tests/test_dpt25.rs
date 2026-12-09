#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTDoubleNibble, DoubleNibble, DptPayload, DptType, DptValue};

#[test]
fn repetitions_validate_all_octets_and_round_trip() {
    assert_eq!(
        "25.1000".parse::<DptType>().ok(),
        Some(DptType::DoubleNibble)
    );
    assert_eq!(
        DptType::from_value_type("double_nibble")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "25.1000"
    );
    for byte in 0..=u8::MAX {
        let raw = [byte];
        let decoded = DPTDoubleNibble::decode(&raw);
        let view = DptType::DoubleNibble.decode_ref(&raw);
        let valid = byte >> 4 <= 3 && byte & 15 <= 3;
        assert_eq!(decoded.is_ok(), valid);
        assert_eq!(view.is_ok(), valid);
        if valid {
            let value = DoubleNibble {
                busy: byte >> 4,
                nak: byte & 15,
            };
            assert_eq!(decoded.expect("decoded should succeed").value(), value);
            assert_eq!(
                DptPayload::from_view(view.expect("view should succeed")),
                DptPayload::DoubleNibble(value)
            );
            assert_eq!(
                DptType::DoubleNibble
                    .encode(&DptPayload::DoubleNibble(value))
                    .expect("value should be present"),
                raw
            );
            assert_eq!(
                DptType::DoubleNibble
                    .parse(&value.to_string())
                    .expect("test value should be available"),
                raw
            );
            assert!(
                "25.1000"
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(&raw)
                    .is_ok()
            );
            let telegram = Telegram::group_write_value::<DPTDoubleNibble>(
                RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
                value,
            )
            .expect("Telegram::group_write_value::<DPTDoubleNibble>(... should succeed");
            assert!(!telegram.compact_payload);
            assert_eq!(telegram.payload, raw);
        }
    }
    assert!(DPTDoubleNibble::try_new(DoubleNibble { busy: 4, nak: 0 }).is_err());
    assert!(DPTDoubleNibble::decode(&[]).is_err());
    assert!(DptType::DoubleNibble.parse("1,4").is_err());
}
