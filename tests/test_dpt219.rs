#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{AlarmInfo, DPTAlarmInfo, DptPayload, DptType, DptValue};

#[test]
fn alarm_info_checks_priority_area_and_ignores_reserved_bits() {
    assert_eq!("219.001".parse::<DptType>().ok(), Some(DptType::AlarmInfo));
    assert_eq!(
        DptType::from_value_type("alarm_info")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "219.001"
    );
    for priority in 0..=u8::MAX {
        for area in 0..=u8::MAX {
            let raw = [7, priority, area, 42, 0xff, 0xff];
            let valid = priority <= 3 && matches!(area, 0 | 1 | 10..=14 | 20 | 30 | 40 | 50);
            let typed = DPTAlarmInfo::decode(&raw);
            let view = DptType::AlarmInfo.decode_ref(&raw);
            assert_eq!(typed.is_ok(), valid);
            assert_eq!(view.is_ok(), valid);
            if valid {
                let value = typed.expect("typed should succeed").value();
                assert_eq!(
                    value.alarm_priority,
                    if priority == 3 { None } else { Some(priority) }
                );
                assert_eq!(
                    DptPayload::from_view(view.expect("view should succeed")),
                    DptPayload::AlarmInfo(value)
                );
                assert_eq!(
                    DPTAlarmInfo::try_new(value)
                        .expect("DPTAlarmInfo::try_new(value) should succeed")
                        .as_bytes(),
                    [7, priority, area, 42, 15, 7]
                );
                assert_eq!(
                    DptType::AlarmInfo
                        .parse(&value.to_string())
                        .expect("test value should be available"),
                    [7, priority, area, 42, 15, 7]
                );
            }
        }
    }
    let value = AlarmInfo {
        log_number: 1,
        alarm_priority: None,
        application_area: 10,
        error_class: 255,
        ack_sup: true,
        time_stamp_sup: false,
        alarm_text_sup: false,
        error_code_sup: false,
        in_alarm: true,
        alarm_un_ack: false,
        locked: true,
    };
    assert_eq!(
        DPTAlarmInfo::try_new(value)
            .expect("DPTAlarmInfo::try_new(value) should succeed")
            .as_bytes(),
        [1, 3, 10, 255, 1, 5]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTAlarmInfo>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [1, 3, 10, 255, 1, 5]
    );
    assert!(
        "219.001"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(&[1, 3, 10, 255, 1, 5])
            .is_ok()
    );
    assert!(DPTAlarmInfo::decode(&[0; 5]).is_err());
}
