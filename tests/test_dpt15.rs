#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{AccessData, DPTAccessData, DptPayload, DptType, DptValue};

#[test]
fn access_data_encodes_decimal_digits_and_validates() {
    assert_eq!("15.000".parse::<DptType>().ok(), Some(DptType::AccessData));
    assert_eq!(
        DptType::from_value_type("access_data")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "15.000"
    );
    for code in [0, 1, 123, 123_456, 999_999] {
        for flags in 0..=u8::MAX {
            let value = AccessData {
                access_code: code,
                detection_error: flags & 128 != 0,
                permission: flags & 64 != 0,
                read_right_to_left: flags & 32 != 0,
                encrypted: flags & 16 != 0,
                index: flags & 15,
            };
            let typed = DPTAccessData::try_new(value)
                .expect("DPTAccessData::try_new(value) should succeed");
            let raw = typed.as_bytes();
            assert_eq!(raw[3], flags);
            assert_eq!(
                DPTAccessData::decode(raw)
                    .expect("DPTAccessData::decode(raw) should succeed")
                    .value(),
                value
            );
            let view = DptType::AccessData
                .decode_ref(raw)
                .expect("DptType::AccessData.decode_ref(raw) should succeed");
            assert_eq!(DptPayload::from_view(view), DptPayload::AccessData(value));
            assert_eq!(
                DptType::AccessData
                    .parse(&value.to_string())
                    .expect("test value should be available"),
                raw
            );
            assert!(
                "15.000"
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(raw)
                    .is_ok()
            );
        }
    }
    let value = AccessData {
        access_code: 123_456,
        detection_error: true,
        permission: false,
        read_right_to_left: true,
        encrypted: false,
        index: 3,
    };
    assert_eq!(
        DPTAccessData::try_new(value)
            .expect("DPTAccessData::try_new(value) should succeed")
            .as_bytes(),
        [0x12, 0x34, 0x56, 0xa3]
    );
    assert!(!format!("{value:?}").contains("123456"));
    assert!(
        !format!(
            "{:?}",
            DPTAccessData::try_new(value).expect("DPTAccessData::try_new(value) should succeed")
        )
        .contains("123456")
    );
    assert!(DPTAccessData::decode(&[0xfa, 0, 0, 0]).is_err());
    assert!(DptType::AccessData.decode_ref(&[0, 0x0a, 0, 0]).is_err());
    assert!(
        DPTAccessData::try_new(AccessData {
            access_code: 1_000_000,
            ..value
        })
        .is_err()
    );
    assert!(
        Telegram::group_write_value::<DPTAccessData>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            AccessData { index: 16, ..value }
        )
        .is_err()
    );
}
