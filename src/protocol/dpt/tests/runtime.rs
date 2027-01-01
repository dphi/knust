//! Runtime datapoint tests.

use super::*;
use crate::protocol::ControlBlinds;

#[test]
fn component_validity_flags_round_trip() {
    for first in [false, true] {
        for second in [false, true] {
            let color = ColorXYY::new_with_validity(
                1,
                2,
                3,
                ColorXYYValidity {
                    color: first,
                    brightness: second,
                },
            );
            assert_eq!(
                color.as_bytes()[5],
                (u8::from(first) << 1) | u8::from(second)
            );
            let decoded = ColorXYY::from_bytes(color.as_bytes())
                .expect("ColorXYY::from_bytes(color.as_bytes()) should succeed");
            assert_eq!(
                (decoded.color_valid, decoded.brightness_valid),
                (first, second)
            );

            let energy = TariffActiveEnergy::new_with_validity(
                1,
                2,
                TariffEnergyValidity {
                    energy: first,
                    tariff: second,
                },
            );
            assert_eq!(
                energy.as_bytes()[5],
                (u8::from(!first) << 1) | u8::from(!second)
            );
            let decoded = TariffActiveEnergy::from_bytes(energy.as_bytes())
                .expect("TariffActiveEnergy::from_bytes(energy.as_bytes()) should succeed");
            assert_eq!(
                (decoded.energy_valid, decoded.tariff_valid),
                (first, second)
            );
        }
    }
}

#[test]
fn test_dpt_wrapper() {
    let switch = Switch::new(true);
    let dpt_switch =
        Dpt::try_new(switch.clone()).expect("Dpt::try_new(switch.clone()) should succeed");

    assert_eq!(dpt_switch.value(), &switch);

    let bytes = dpt_switch.as_bytes();
    assert_eq!(bytes, &[0x01]);
    assert_eq!(dpt_switch.encode(), bytes);

    let decoded =
        Dpt::<Switch>::decode(bytes).expect("Dpt::<Switch>::decode(bytes) should succeed");
    assert_eq!(decoded.value(), &switch);
}

#[test]
fn test_dpt_registry() {
    assert!(
        "1.001"
            .parse::<DptType>()
            .expect("known DPT number")
            .decode_ref(&[])
            .is_err()
    );
    assert!("65535.001".parse::<DptType>().is_err());

    // Test DPTSwitch (using alias)
    let switch = DPTSwitch::new(true);
    let bytes = switch.encode().expect("datapoint operation should succeed");
    assert_eq!(bytes, &[0x01]);

    let decoded = DPTSwitch::decode(&bytes).expect("datapoint operation should succeed");
    let decoded_switch = &decoded;
    assert_eq!(decoded_switch, &switch);

    // Test DPTTemperature
    let temp = DPTTemperature::try_new(25.0).expect("DPTTemperature::try_new(25.0) should succeed");
    let bytes = temp.encode().expect("datapoint operation should succeed");

    let decoded = DPTTemperature::decode(&bytes).expect("datapoint operation should succeed");
    let decoded_temp = &decoded;
    assert!((decoded_temp.value() - 25.0).abs() < 0.1);
}

#[test]
fn test_dpt_aliases() {
    // Test DPTSwitch alias
    let dpt_switch = DPTSwitch::new(true);
    let bytes = dpt_switch.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded =
        DPTSwitch::from_bytes(bytes).expect("DPTSwitch::from_bytes(bytes) should succeed");
    assert_eq!(decoded, dpt_switch);

    // Verify different DPT number
    assert_eq!(DPTSwitch::DPT_NUMBER, "1.001");
    assert_eq!(Switch::DPT_NUMBER, "1.001"); // Same as base

    // Test DPTBool alias with different DPT number
    assert_eq!(DPTBool::DPT_NUMBER, "1.002");

    // Test DPTTemperature alias
    let dpt_temp =
        DPTTemperature::try_new(20.0).expect("DPTTemperature::try_new(20.0) should succeed");
    let bytes = dpt_temp.as_bytes();

    let decoded = DPTTemperature::from_bytes(bytes)
        .expect("DPTTemperature::from_bytes(bytes) should succeed");
    assert!((decoded.value() - 20.0).abs() < 1.0);

    assert_eq!(DPTTemperature::DPT_NUMBER, "9.001");
    assert_eq!(DPTTemperature::HA_DEVICE_CLASS, Some("temperature"));
}

#[test]
fn test_dpt_alias_registry() {
    // Test that aliases are registered with different DPT numbers
    let dpt_switch = DPTSwitch::new(true);
    let bytes = dpt_switch
        .encode()
        .expect("datapoint operation should succeed");
    assert_eq!(bytes, &[0x01]);

    let dpt_bool = DPTBool::new(false);
    let bytes = dpt_bool
        .encode()
        .expect("datapoint operation should succeed");
    assert_eq!(bytes, &[0x00]);

    // Verify they decode correctly
    let decoded = DPTSwitch::decode(&[0x01]).expect("datapoint operation should succeed");
    let decoded_switch = &decoded;
    assert!(decoded_switch.value());
}

#[test]
fn test_parse_numeric_round_trips_formatted() {
    let bytes = DptType::Temperature
        .parse("20.0 °C")
        .expect("DptType::Temperature.parse(\"20.0 °C\") should succeed");
    let view = DptType::Temperature
        .decode_ref(&bytes)
        .expect("DptType::Temperature.decode_ref(&bytes) should succeed");
    assert_eq!(view.formatted(DptType::Temperature), "20 °C");

    assert_eq!(
        DptType::Scaling
            .parse("100")
            .expect("DptType::Scaling.parse(\"100\") should succeed"),
        vec![100]
    );
    assert!(DptType::Scaling.parse("999").is_err());
    assert!(DptType::PercentV8.parse("-999").is_err());
}

#[test]
fn every_dpt_type_has_a_unique_value_type() {
    use strum::IntoEnumIterator as _;
    let mut seen = std::collections::HashSet::new();
    for dpt in DptType::iter() {
        assert!(
            seen.insert(dpt.value_type()),
            "duplicate value type for {dpt}"
        );
        assert_eq!(DptType::from_value_type(dpt.value_type()), Some(dpt));
    }
}

#[test]
fn runtime_bit_values_reject_out_of_range_payloads() {
    for raw in u8::MIN..=u8::MAX {
        let bytes = [raw];
        assert_eq!(DptType::Switch.decode_ref(&bytes).is_ok(), raw <= 1);
        assert_eq!(DptType::SwitchControl.decode_ref(&bytes).is_ok(), raw <= 3);
        assert_eq!(
            DptType::Switch.decode_ref(&bytes).is_ok(),
            Switch::from_bytes(&bytes).is_ok()
        );
        assert_eq!(
            DptType::SwitchControl.decode_ref(&bytes).is_ok(),
            BinaryControl::from_bytes(&bytes).is_ok()
        );
    }
}

#[test]
fn dimming_control_rejects_payloads_wider_than_four_bits() {
    for raw in u8::MIN..=u8::MAX {
        let bytes = [raw];
        assert_eq!(
            DptType::ControlDimming.decode_ref(&bytes).is_ok(),
            raw <= 15
        );
        assert_eq!(DptType::ControlBlinds.decode_ref(&bytes).is_ok(), raw <= 15);
        assert_eq!(ControlDimming::from_bytes(&bytes).is_ok(), raw <= 15);
        assert_eq!(ControlBlinds::from_bytes(&bytes).is_ok(), raw <= 15);
    }
}
