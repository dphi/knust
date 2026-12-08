#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTScalingSpeed, DPTScalingStepTime, DptPayload, DptRegistry, DptType, DptValue, ScalingSpeed,
    ScalingStepTime,
};

#[test]
fn scaling_times_validate_writes_but_decode_zero_wire_values() {
    let registry = DptRegistry::new();
    for (dpt, number, resolution) in [
        (DptType::ScalingSpeed, "225.001", 100u32),
        (DptType::ScalingStepTime, "225.002", 1u32),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        for ticks in [1u32, 2, 255, 65535] {
            for percent in 1..=100 {
                let value = scaling_payload(dpt, ticks * resolution, percent);
                let raw = dpt.encode(&value).unwrap();
                assert_eq!(&raw[..2], u16::try_from(ticks).unwrap().to_be_bytes());
                let view = dpt.decode_ref(&raw).unwrap();
                assert_eq!(DptPayload::from_view(view), value);
                assert_eq!(dpt.parse(&view.formatted(dpt)).unwrap(), raw);
                assert!(registry.decode(number, &raw).is_ok());
            }
        }
        assert!(dpt.decode_ref(&[0; 3]).is_ok());
        assert!(dpt.encode(&scaling_payload(dpt, 0, 1)).is_err());
        assert!(dpt.encode(&scaling_payload(dpt, resolution, 0)).is_err());
        assert!(dpt.encode(&scaling_payload(dpt, resolution, 101)).is_err());
        assert!(dpt.decode_ref(&[0; 2]).is_err());
    }
    let value = ScalingSpeed {
        time_period: 1000,
        percent: 50,
    };
    let step = ScalingStepTime {
        time_period: 1000,
        percent: 50,
    };
    assert_eq!(
        DPTScalingSpeed::try_new(value).unwrap().as_bytes(),
        [0, 10, 128]
    );
    assert_eq!(
        DPTScalingStepTime::try_new(step).unwrap().as_bytes(),
        [3, 232, 128]
    );
    assert_eq!(
        Telegram::group_write_value::<DPTScalingSpeed>(
            RawGroupAddress::try_from_raw(1).unwrap(),
            value
        )
        .unwrap()
        .payload,
        [0, 10, 128]
    );
}

fn scaling_payload(dpt: DptType, time_period: u32, percent: u8) -> DptPayload {
    match dpt {
        DptType::ScalingSpeed => DptPayload::ScalingSpeed(ScalingSpeed {
            time_period,
            percent,
        }),
        DptType::ScalingStepTime => DptPayload::ScalingStepTime(ScalingStepTime {
            time_period,
            percent,
        }),
        _ => panic!("expected a DPT 225 subtype"),
    }
}

#[test]
fn scaling_subtypes_reject_the_other_payload() {
    let speed = DptPayload::ScalingSpeed(ScalingSpeed {
        time_period: 1000,
        percent: 50,
    });
    let step = DptPayload::ScalingStepTime(ScalingStepTime {
        time_period: 1000,
        percent: 50,
    });
    assert!(DptType::ScalingSpeed.encode(&step).is_err());
    assert!(DptType::ScalingStepTime.encode(&speed).is_err());
}
