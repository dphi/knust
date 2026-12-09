#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTMBusAddress, DptPayload, DptType, DptValue, MBusAddress};

#[test]
fn mbus_address_fields_round_trip_and_preserve_unknown_media() {
    assert_eq!(
        "230.1000".parse::<DptType>().ok(),
        Some(DptType::MBusAddress)
    );
    assert_eq!(
        DptType::from_value_type("mbus_address")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "230.1000"
    );
    for medium in 0..=u8::MAX {
        let value = MBusAddress {
            manufacturer_id: 0x1234,
            identification_number: 0x89ab_cdef,
            version: 0x56,
            medium,
        };
        let raw = [0x12, 0x34, 0x89, 0xab, 0xcd, 0xef, 0x56, medium];
        let typed = DPTMBusAddress::new(value);
        assert_eq!(typed.as_bytes(), raw);
        assert_eq!(
            DPTMBusAddress::decode(&raw)
                .expect("DPTMBusAddress::decode(&raw) should succeed")
                .value(),
            value
        );
        let view = DptType::MBusAddress
            .decode_ref(&raw)
            .expect("DptType::MBusAddress.decode_ref(&raw) should succeed");
        assert_eq!(DptPayload::from_view(view), DptPayload::MBusAddress(value));
        assert_eq!(
            DptType::MBusAddress
                .parse(&value.to_string())
                .expect("test value should be available"),
            raw
        );
        assert!(
            "230.1000"
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&raw)
                .is_ok()
        );
        let telegram = Telegram::group_write_value::<DPTMBusAddress>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value,
        )
        .expect("Telegram::group_write_value::<DPTMBusAddress>( ... should succeed");
        assert_eq!(telegram.payload, raw);
    }
    assert!(DPTMBusAddress::decode(&[0; 7]).is_err());
    assert!(DptType::MBusAddress.parse("65536,0,0,0").is_err());
    assert!(DptType::MBusAddress.parse("1,2,3,256").is_err());
}
