#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    ConverterTestResult, DPTConverterTestResult, DptPayload, DptType, DptValue,
};

#[test]
fn converter_results_validate_fields_and_preserve_unknown_charge() {
    assert_eq!(
        "245.600".parse::<DptType>().ok(),
        Some(DptType::ConverterTestResult)
    );
    assert_eq!(
        DptType::from_value_type("converter_test_result")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "245.600"
    );
    for first in 0..=u8::MAX {
        for methods in 0..=u8::MAX {
            let raw = [first, 0x5f, methods, 1, 0xfe, 255];
            let valid = first >> 4 <= 5
                && first & 15 <= 5
                && methods >> 6 <= 2
                && (methods >> 4) & 3 <= 2
                && (methods >> 2) & 3 <= 2;
            let typed = DPTConverterTestResult::decode(&raw);
            let view = DptType::ConverterTestResult.decode_ref(&raw);
            assert_eq!(typed.is_ok(), valid);
            assert_eq!(view.is_ok(), valid);
            if valid {
                let value = typed.expect("typed should succeed").value();
                assert_eq!(value.duration_test_discharge_time, 510);
                assert_eq!(value.partial_duration_test_charge_level, None);
                assert_eq!(
                    DptPayload::from_view(view.expect("view should succeed")),
                    DptPayload::ConverterTestResult(value)
                );
                let canonical = [first, 0x50, methods & 0xfc, 1, 0xfe, 255];
                assert_eq!(
                    DPTConverterTestResult::try_new(value)
                        .expect("DPTConverterTestResult::try_new(value) should succeed")
                        .as_bytes(),
                    canonical
                );
                assert_eq!(
                    DptType::ConverterTestResult
                        .parse(&value.to_string())
                        .expect("value should be present"),
                    canonical
                );
            }
        }
    }
    let value = ConverterTestResult {
        function_test_result: 1,
        duration_test_result: 2,
        partial_duration_test_result: 3,
        function_test_start_method: 1,
        duration_test_start_method: 2,
        partial_duration_test_start_method: 0,
        duration_test_discharge_time: 42,
        partial_duration_test_charge_level: Some(254),
    };
    let raw = [0x12, 0x30, 0x60, 0, 42, 254];
    assert_eq!(
        DPTConverterTestResult::try_new(value)
            .expect("DPTConverterTestResult::try_new(value) should succeed")
            .as_bytes(),
        raw
    );
    assert_eq!(
        Telegram::group_write_value::<DPTConverterTestResult>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        raw
    );
    assert!(
        "245.600"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(&raw)
            .is_ok()
    );
    assert!(
        DPTConverterTestResult::try_new(ConverterTestResult {
            duration_test_discharge_time: 511,
            ..value
        })
        .is_err()
    );
    assert!(
        DPTConverterTestResult::try_new(ConverterTestResult {
            partial_duration_test_charge_level: Some(255),
            ..value
        })
        .is_err()
    );
    assert!(DPTConverterTestResult::decode(&[0; 5]).is_err());
}
