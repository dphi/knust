#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    ColorTemperatureControl, ControlDimming, DPTColorTemperatureControl, DptPayload, DptType,
    DptValue,
};

#[test]
fn relative_color_components_apply_validity_and_ignore_reserved_bits() {
    for (dpt, number, len, masked) in [
        (DptType::ColorTemperatureControl, "250.600", 3, true),
        (DptType::RelativeControlRGBW, "252.600", 5, true),
        (DptType::RelativeControlXYY, "253.600", 4, true),
        (DptType::RelativeControlRGB, "254.600", 3, false),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        for first in 0..=u8::MAX {
            for flags in 0..=u8::MAX {
                let mut raw = vec![0xf9; len];
                raw[0] = first;
                if masked {
                    raw[len - 1] = flags;
                }
                let view = dpt
                    .decode_ref(&raw)
                    .expect("dpt.decode_ref(&raw) should succeed");
                let payload = DptPayload::from_view(view);
                let canonical = dpt
                    .encode(&payload)
                    .expect("dpt.encode(&payload) should succeed");
                assert_eq!(
                    dpt.parse(&payload.formatted(None))
                        .expect("test value should be available"),
                    canonical
                );
                assert_eq!(
                    DptPayload::from_view(
                        dpt.decode_ref(&canonical)
                            .expect("dpt.decode_ref(&canonical) should succeed")
                    ),
                    payload
                );
                if !masked {
                    break;
                }
            }
        }
        assert!(dpt.decode_ref(&vec![0; len - 1]).is_err());
        assert!(
            number
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&vec![0; len])
                .is_ok()
        );
    }
    let value = ColorTemperatureControl {
        color_temperature: Some(
            ControlDimming::try_new(knust::protocol::dpt::DimmingDirection::Increase, 3)
                .expect("ControlDimming::try_new(knust::protocol::dpt::D... should succeed"),
        ),
        brightness: None,
    };
    let typed = DPTColorTemperatureControl::new(value.clone());
    assert_eq!(typed.as_bytes(), [11, 0, 2]);
    assert_eq!(
        DPTColorTemperatureControl::decode(typed.as_bytes())
            .expect("value should be present")
            .value(),
        value
    );
    assert_eq!(
        Telegram::group_write_value::<DPTColorTemperatureControl>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value
        )
        .expect("value should be present")
        .payload,
        [11, 0, 2]
    );
    assert!(DptType::RelativeControlRGB.parse("--1").is_err());
}
