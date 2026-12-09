#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{ConverterStatus, DPTConverterStatus, DptPayload, DptType, DptValue};

#[test]
fn converter_status_validates_enums_and_ignores_reserved_bits() {
    assert_eq!(
        "244.600".parse::<DptType>().ok(),
        Some(DptType::ConverterStatus)
    );
    assert_eq!(
        DptType::from_value_type("converter_status")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "244.600"
    );
    for raw in 0..=u16::MAX {
        let bytes = raw.to_be_bytes();
        let valid = bytes[0] >> 4 <= 9
            && bytes[1] >> 6 <= 2
            && (bytes[1] >> 4) & 3 <= 2
            && (bytes[1] >> 2) & 3 <= 2
            && bytes[1] & 3 <= 2;
        let typed = DPTConverterStatus::decode(&bytes);
        let view = DptType::ConverterStatus.decode_ref(&bytes);
        assert_eq!(typed.is_ok(), valid);
        assert_eq!(view.is_ok(), valid);
        if valid {
            let value = typed.expect("typed should succeed").value();
            assert_eq!(
                DptPayload::from_view(view.expect("view should succeed")),
                DptPayload::ConverterStatus(value)
            );
            let canonical = [bytes[0] & 0xf3, bytes[1]];
            assert_eq!(
                DPTConverterStatus::try_new(value)
                    .expect("DPTConverterStatus::try_new(value) should succeed")
                    .as_bytes(),
                canonical
            );
            assert_eq!(
                DptType::ConverterStatus
                    .parse(&value.to_string())
                    .expect("test value should be available"),
                canonical
            );
        }
    }
    let value = ConverterStatus {
        mode: 5,
        hardwired_inhibit_active: true,
        hardwired_switch_on: false,
        function_test_pending: 2,
        duration_test_pending: 1,
        partial_duration_test_pending: 0,
        failure: 2,
    };
    assert_eq!(
        DPTConverterStatus::try_new(value)
            .expect("DPTConverterStatus::try_new(value) should succeed")
            .as_bytes(),
        [0x51, 0x92]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTConverterStatus>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [0x51, 0x92]
    );
    assert!(DPTConverterStatus::try_new(ConverterStatus { mode: 10, ..value }).is_err());
    assert!(DPTConverterStatus::decode(&[0]).is_err());
}
