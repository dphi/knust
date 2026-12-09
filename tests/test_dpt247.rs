#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    ConverterTestInfo, DPTConverterTestInfo, DateTime, DptPayload, DptType, DptValue,
};

#[test]
fn converter_test_info_reuses_date_time_flags_and_encodes_updated_fields() {
    assert_eq!(
        "247.600".parse::<DptType>().ok(),
        Some(DptType::ConverterTestInfo)
    );
    assert_eq!(
        DptType::from_value_type("converter_test_info")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "247.600"
    );
    let mut date = DateTime::try_new(125, 11, 15, 6, 10, 20, 30)
        .expect("DateTime::try_new(125, 11, 15, 6, 10, 20, 30) should succeed");
    date.hour = 11;
    let value = ConverterTestInfo {
        test_start: date,
        automated_test_interval: 65535,
        test_execution_time: 42,
    };
    let typed = DPTConverterTestInfo::try_new(value.clone())
        .expect("DPTConverterTestInfo::try_new(value.clone()) should succeed");
    assert_eq!(
        typed.as_bytes(),
        [125, 11, 15, 0xcb, 20, 30, 0, 0, 255, 255, 0, 42]
    );
    let decoded = DPTConverterTestInfo::decode(typed.as_bytes())
        .expect("DPTConverterTestInfo::decode(typed.as_bytes()) should succeed")
        .value();
    assert_eq!(decoded.test_start.hour, 11);
    let view = DptType::ConverterTestInfo
        .decode_ref(typed.as_bytes())
        .expect("DptType::ConverterTestInfo .decode_ref(typed.as... should succeed");
    assert_eq!(
        DptPayload::from_view(view),
        DptPayload::ConverterTestInfo(decoded.clone())
    );
    assert_eq!(
        DptType::ConverterTestInfo
            .parse(&decoded.to_string())
            .expect("value should be present"),
        typed.as_bytes()
    );
    assert!(
        "247.600"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(typed.as_bytes())
            .is_ok()
    );
    assert_eq!(
        Telegram::group_write_value::<DPTConverterTestInfo>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value.clone()
        )
        .expect("value should be present")
        .payload,
        typed.as_bytes()
    );
    let mut invalid = value;
    invalid.test_start.month = 13;
    assert!(DPTConverterTestInfo::try_new(invalid).is_err());
    let mut raw = typed.as_bytes().to_vec();
    raw[1] = 13;
    assert!(DPTConverterTestInfo::decode(&raw).is_err());
    assert!(DptType::ConverterTestInfo.decode_ref(&raw).is_err());
    assert!(DPTConverterTestInfo::decode(&[0; 11]).is_err());
}
