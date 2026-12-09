#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTMeteringValue, DptPayload, DptType, DptValue, MeteringValue, MeteringValueUnit,
};

#[test]
fn metering_values_validate_unit_codes_and_status_flags() {
    assert_eq!(
        "229.001".parse::<DptType>().ok(),
        Some(DptType::MeteringValue)
    );
    assert_eq!(
        DptType::from_value_type("metering_value")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "229.001"
    );
    for code in 0..=u8::MAX {
        let valid = matches!(code,0x00..=0x1f|0x28..=0x57|0x6e|0x80..=0x81|0x88..=0x89|0xa8..=0xa9|0xb0..=0xb1|0xba);
        for flags in [0, 1, 31, 255] {
            let raw = [0x80, 0, 0, 1, code, flags];
            let typed = DPTMeteringValue::decode(&raw);
            let view = DptType::MeteringValue.decode_ref(&raw);
            assert_eq!(typed.is_ok(), valid);
            assert_eq!(view.is_ok(), valid);
            if valid {
                let value = typed.expect("typed should succeed").value();
                assert_eq!(value.counter_value, i32::MIN + 1);
                assert_eq!(value.fault, flags & 2 != 0);
                let canonical = [0x80, 0, 0, 1, code, flags & 31];
                assert_eq!(
                    DPTMeteringValue::try_new(value)
                        .expect("DPTMeteringValue::try_new(value) should succeed")
                        .as_bytes(),
                    canonical
                );
                assert_eq!(
                    DptPayload::from_view(view.expect("view should succeed")),
                    DptPayload::MeteringValue(value)
                );
                assert_eq!(
                    DptType::MeteringValue
                        .parse(&value.to_string())
                        .expect("test value should be available"),
                    canonical
                );
                assert!(
                    "229.001"
                        .parse::<DptType>()
                        .expect("known DPT number")
                        .decode_ref(&raw)
                        .is_ok()
                );
            }
        }
    }
    let value = MeteringValue {
        counter_value: 123,
        unit: MeteringValueUnit::EnergyWh,
        exponent: -3,
        out_of_service: false,
        fault: false,
        overridden: false,
        in_alarm: false,
        alarm_un_ack: false,
    };
    assert_eq!(
        DPTMeteringValue::try_new(value)
            .expect("DPTMeteringValue::try_new(value) should succeed")
            .as_bytes(),
        [0, 0, 0, 123, 0, 0]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTMeteringValue>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [0, 0, 0, 123, 0, 0]
    );
    assert!(
        DPTMeteringValue::try_new(MeteringValue {
            exponent: 7,
            ..value
        })
        .is_err()
    );
    assert!(DPTMeteringValue::decode(&[0; 5]).is_err());
}
