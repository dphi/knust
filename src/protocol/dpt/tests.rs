//! Tests for the modern DPT system

use super::{
    ActiveEnergy, ActiveEnergy8Byte, BinaryControl, BinaryControlValue, BlindsDirection, ColorRGB,
    ColorRGBW, ColorRGBWValidity, ColorXYY, ColorXYYValidity, ControlBit, ControlDimming, DPTBool,
    DPTInvertControl, DPTPercentV16, DPTRotationAngle, DPTStepControl, DPTSwitch, DPTSwitchControl,
    DPTTemperature, DPTValue2Count, Date, DateTime, DateTimeFlags, DateTimeParts, DimmingDirection,
    Dpt, DptPayload, DptRegistry, DptType, DptValue, Scaling, SceneCommand, SceneControl,
    SceneNumber, StringAscii, StringLatin1, Switch, TariffActiveEnergy, TariffEnergyValidity,
    Temperature, TimeOfDay, Value4ByteUnsigned,
};

#[test]
fn wire_temperature_can_require_separate_validation() {
    let encoded = Temperature::try_new(-300.0).unwrap();
    let decoded = Temperature::from_bytes(encoded.as_bytes()).unwrap();
    assert!(decoded.validate().is_err());
}

#[test]
fn value_ranges_include_both_bounds() {
    assert_eq!(Switch::value_range(), 0.0..=1.0);
    assert_eq!(DPTSwitch::value_range(), Switch::value_range());
    let range = Temperature::value_range();
    assert!(range.contains(&-273.0));
    assert!(range.contains(&670_433.28));
    assert!(!range.contains(&-274.0));
}

#[test]
fn test_basic_zero_copy() {
    use super::dpt1::Switch;
    use super::dpt9::Temperature;

    // Test switch zero-copy
    let switch = Switch::new(true);
    let bytes = switch.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded = Switch::from_bytes(bytes).unwrap();
    assert!(decoded.value());

    // Test temperature zero-copy
    let temp = Temperature::try_new(20.0).unwrap();
    let bytes = temp.as_bytes();
    assert_eq!(bytes, &[7, 208]);

    let decoded = Temperature::from_bytes(bytes).unwrap();
    assert!((decoded.value() - 20.0).abs() < 0.01);
}

#[test]
fn test_color_rgb_python_parity() {
    let color = ColorRGB::new(1, 2, 3);
    assert_eq!(color.as_bytes(), &[1, 2, 3]);

    let decoded = ColorRGB::from_bytes(&[255, 128, 0]).unwrap();
    assert_eq!(decoded.red, 255);
    assert_eq!(decoded.green, 128);
    assert_eq!(decoded.blue, 0);
    assert_eq!(decoded.as_bytes(), &[255, 128, 0]);

    assert!(ColorRGB::from_bytes(&[1, 2]).is_err());
}

#[test]
fn test_active_energy_8byte_python_parity() {
    let energy = ActiveEnergy8Byte::new(1);
    assert_eq!(energy.value(), 1);
    assert_eq!(energy.as_bytes(), &[0, 0, 0, 0, 0, 0, 0, 1]);

    let negative = ActiveEnergy8Byte::new(-1);
    assert_eq!(
        negative.as_bytes(),
        &[255, 255, 255, 255, 255, 255, 255, 255]
    );

    let decoded = ActiveEnergy8Byte::from_bytes(&[255, 255, 255, 255, 255, 255, 255, 254]).unwrap();
    assert_eq!(decoded.value(), -2);
    assert_eq!(
        decoded.as_bytes(),
        &[255, 255, 255, 255, 255, 255, 255, 254]
    );

    assert!(ActiveEnergy8Byte::from_bytes(&[0, 0, 0, 1]).is_err());
}

#[test]
fn test_color_rgbw_python_parity() {
    let color = ColorRGBW::new(1, 2, 3, 4);
    assert_eq!(color.as_bytes(), &[1, 2, 3, 4, 0, 0x0F]);

    let partial = ColorRGBW::new_with_validity(
        1,
        2,
        3,
        4,
        ColorRGBWValidity {
            red: true,
            green: false,
            blue: true,
            white: false,
        },
    );
    assert_eq!(partial.as_bytes(), &[1, 0, 3, 0, 0, 0x0A]);

    let decoded = ColorRGBW::from_bytes(&[9, 8, 7, 6, 0, 0x05]).unwrap();
    assert_eq!(decoded.red, 9);
    assert_eq!(decoded.green, 8);
    assert_eq!(decoded.blue, 7);
    assert_eq!(decoded.white, 6);
    assert!(!decoded.red_valid);
    assert!(decoded.green_valid);
    assert!(!decoded.blue_valid);
    assert!(decoded.white_valid);
    assert_eq!(decoded.as_bytes(), &[0, 8, 0, 6, 0, 0x05]);

    assert!(ColorRGBW::from_bytes(&[1, 2, 3, 4]).is_err());
}

#[test]
fn test_color_xyy_python_parity() {
    let color = ColorXYY::new(1, 2, 3);
    assert_eq!(color.as_bytes(), &[0, 1, 0, 2, 3, 0x03]);

    let partial = ColorXYY::new_with_validity(
        1,
        2,
        3,
        ColorXYYValidity {
            color: false,
            brightness: true,
        },
    );
    assert_eq!(partial.as_bytes(), &[0, 0, 0, 0, 3, 0x01]);

    let decoded = ColorXYY::from_bytes(&[0, 10, 0, 20, 30, 0x02]).unwrap();
    assert_eq!(decoded.x, 10);
    assert_eq!(decoded.y, 20);
    assert_eq!(decoded.brightness, 30);
    assert!(decoded.color_valid);
    assert!(!decoded.brightness_valid);
    assert_eq!(decoded.as_bytes(), &[0, 10, 0, 20, 0, 0x02]);

    assert!(ColorXYY::from_bytes(&[0, 1, 0, 2, 3]).is_err());
}

#[test]
fn test_tariff_active_energy_python_parity() {
    let value = TariffActiveEnergy::new(1, 2);
    assert_eq!(value.as_bytes(), &[0, 0, 0, 1, 2, 0]);

    let invalid_energy = TariffActiveEnergy::new_with_validity(
        1,
        2,
        TariffEnergyValidity {
            energy: false,
            tariff: true,
        },
    );
    assert_eq!(invalid_energy.as_bytes(), &[0, 0, 0, 0, 2, 0x02]);

    let decoded = TariffActiveEnergy::from_bytes(&[255, 255, 255, 254, 9, 0x01]).unwrap();
    assert_eq!(decoded.energy, -2);
    assert_eq!(decoded.tariff, 9);
    assert!(decoded.energy_valid);
    assert!(!decoded.tariff_valid);
    assert_eq!(decoded.as_bytes(), &[255, 255, 255, 254, 0, 0x01]);

    assert!(TariffActiveEnergy::from_bytes(&[0, 0, 0, 1, 1]).is_err());
}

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
            let decoded = ColorXYY::from_bytes(color.as_bytes()).unwrap();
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
            let decoded = TariffActiveEnergy::from_bytes(energy.as_bytes()).unwrap();
            assert_eq!(
                (decoded.energy_valid, decoded.tariff_valid),
                (first, second)
            );
        }
    }
}

#[test]
fn test_dpt16_ascii_padding() {
    let value = StringAscii::try_new("Hi").unwrap();

    assert_eq!(
        value.as_bytes(),
        &[b'H', b'i', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );

    let decoded = StringAscii::from_bytes(value.as_bytes()).unwrap();
    assert_eq!(decoded.value(), "Hi");
    assert_eq!(decoded.as_bytes(), value.as_bytes());
}

#[test]
fn test_dpt16_ascii_replacement() {
    let value = StringAscii::try_new("hé🙂").unwrap();

    assert_eq!(
        value.as_bytes(),
        &[b'h', b'?', b'?', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn test_dpt16_latin1_byte_preservation() {
    let value = StringLatin1::try_new("Grüße").unwrap();

    assert_eq!(
        value.as_bytes(),
        &[b'G', b'r', 0xFC, 0xDF, b'e', 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(value.value(), "Grüße");

    let decoded = StringLatin1::from_bytes(value.as_bytes()).unwrap();
    assert_eq!(decoded.value(), "Grüße");
    assert_eq!(decoded.as_bytes(), value.as_bytes());
}

#[test]
fn test_dpt16_decode_zero_stripping() {
    let raw = [b'H', 0, b'i', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let decoded = StringAscii::from_bytes(&raw).unwrap();

    assert_eq!(decoded.value(), "Hi");
    assert_eq!(decoded.as_bytes(), &raw);
}

#[test]
fn test_dpt16_rejects_too_long_strings() {
    let fourteen = "é".repeat(14);
    let fifteen = "é".repeat(15);

    assert!(StringAscii::try_new(&fourteen).is_ok());
    assert!(StringAscii::try_new(&fifteen).is_err());
    assert!(StringLatin1::try_new(&fifteen).is_err());
}

#[test]
fn test_switch_encode_decode() {
    let switch_on = Switch::new(true);
    let bytes = switch_on.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded = Switch::from_bytes(bytes).unwrap();
    assert_eq!(decoded, switch_on);
}

#[test]
fn test_switch_encode_decode_off() {
    let switch_off = Switch::new(false);
    let bytes = switch_off.as_bytes();
    assert_eq!(bytes, &[0x00]);

    let decoded = Switch::from_bytes(bytes).unwrap();
    assert_eq!(decoded, switch_off);
}

#[test]
fn test_binary_control_encode_decode() {
    let control = BinaryControl::new(ControlBit::Active, false);
    let bytes = control.as_bytes();
    assert_eq!(bytes, &[0x02]);
    assert_eq!(control.control(), ControlBit::Active);
    assert!(!control.value());

    let decoded = BinaryControl::from_bytes(bytes).unwrap();
    assert_eq!(decoded, control);

    let inactive = BinaryControl::new(ControlBit::Inactive, true);
    assert_eq!(inactive.as_bytes(), &[0x01]);
    assert_eq!(inactive.control(), ControlBit::Inactive);
    assert!(BinaryControl::from_bytes(&[0x04]).is_err());
}

#[test]
fn relative_control_directions_match_wire_bits() {
    use super::ControlBlinds;

    for step in 0..=7 {
        let dim_down = ControlDimming::try_new(DimmingDirection::Decrease, step).unwrap();
        let dim_up = ControlDimming::try_new(DimmingDirection::Increase, step).unwrap();
        assert_eq!(dim_down.as_bytes(), &[step]);
        assert_eq!(dim_up.as_bytes(), &[step | 0x08]);
        assert_eq!(dim_down.direction(), DimmingDirection::Decrease);
        assert_eq!(dim_up.direction(), DimmingDirection::Increase);

        let blinds_up = ControlBlinds::try_new(BlindsDirection::Up, step).unwrap();
        let blinds_down = ControlBlinds::try_new(BlindsDirection::Down, step).unwrap();
        assert_eq!(blinds_up.as_bytes(), &[step]);
        assert_eq!(blinds_down.as_bytes(), &[step | 0x08]);
        assert_eq!(blinds_up.direction(), BlindsDirection::Up);
        assert_eq!(blinds_down.direction(), BlindsDirection::Down);
    }
}

#[test]
fn test_dpt2_aliases() {
    let switch_control = DPTSwitchControl::new(BinaryControlValue {
        control: ControlBit::Active,
        value: true,
    });
    assert_eq!(switch_control.as_bytes(), &[0x03]);
    assert_eq!(
        switch_control.value(),
        BinaryControlValue {
            control: ControlBit::Active,
            value: true
        }
    );
    assert_eq!(DPTSwitchControl::DPT_NUMBER, "2.001");
    assert_eq!(DPTStepControl::DPT_NUMBER, "2.007");
    assert_eq!(DPTInvertControl::DPT_NUMBER, "2.012");

    let registry = DptRegistry::new();
    let bytes = registry.encode("2.001", &switch_control).unwrap();
    let decoded = registry.decode("2.001", &bytes).unwrap();
    assert_eq!(
        decoded.downcast_ref::<DPTSwitchControl>().unwrap(),
        &switch_control
    );
}

#[test]
fn test_dpt2_semantic_labels() {
    let cases = [
        (DptType::SwitchControl, false, "Off"),
        (DptType::SwitchControl, true, "On"),
        (DptType::BoolControl, false, "False"),
        (DptType::BoolControl, true, "True"),
        (DptType::EnableControl, false, "Disable"),
        (DptType::EnableControl, true, "Enable"),
        (DptType::RampControl, false, "No Ramp"),
        (DptType::RampControl, true, "Ramp"),
        (DptType::AlarmControl, false, "No Alarm"),
        (DptType::AlarmControl, true, "Alarm"),
        (DptType::BinaryValueControl, false, "Low"),
        (DptType::BinaryValueControl, true, "High"),
        (DptType::StepControl, false, "Decrease"),
        (DptType::StepControl, true, "Increase"),
        (DptType::Direction1Control, false, "Up"),
        (DptType::Direction1Control, true, "Down"),
        (DptType::Direction2Control, false, "Up"),
        (DptType::Direction2Control, true, "Down"),
        (DptType::StartControl, false, "Stop"),
        (DptType::StartControl, true, "Start"),
        (DptType::StateControl, false, "Inactive"),
        (DptType::StateControl, true, "Active"),
        (DptType::InvertControl, false, "Not Inverted"),
        (DptType::InvertControl, true, "Inverted"),
    ];

    for (dpt, value, label) in cases {
        let bytes = [u8::from(value)];
        let view = dpt.decode_ref(&bytes).unwrap();
        assert_eq!(view.formatted(dpt), format!("Control(false, {label})"));
    }
}

#[test]
fn test_dpt1_semantic_labels() {
    use super::dpt1::Switch;

    let cases = [
        (DptType::Switch, false, "Off"),
        (DptType::Switch, true, "On"),
        (DptType::Bool, false, "False"),
        (DptType::Bool, true, "True"),
        (DptType::Enable, false, "Disable"),
        (DptType::Enable, true, "Enable"),
        (DptType::Ramp, false, "No Ramp"),
        (DptType::Ramp, true, "Ramp"),
        (DptType::Alarm, false, "No Alarm"),
        (DptType::Alarm, true, "Alarm"),
        (DptType::BinaryValue, false, "Low"),
        (DptType::BinaryValue, true, "High"),
        (DptType::Step, false, "Decrease"),
        (DptType::Step, true, "Increase"),
        (DptType::UpDown, false, "Up"),
        (DptType::UpDown, true, "Down"),
        (DptType::OpenClose, false, "Closed"),
        (DptType::OpenClose, true, "Open"),
        (DptType::WindowDoor, false, "Closed"),
        (DptType::WindowDoor, true, "Open"),
        (DptType::Start, false, "Stop"),
        (DptType::Start, true, "Start"),
        (DptType::State, false, "Inactive"),
        (DptType::State, true, "Active"),
        (DptType::Invert, false, "Not Inverted"),
        (DptType::Invert, true, "Inverted"),
        (DptType::DimSendStyle, false, "Start/Stop"),
        (DptType::DimSendStyle, true, "Cyclically"),
        (DptType::InputSource, false, "Fixed"),
        (DptType::InputSource, true, "Calculated"),
        (DptType::Reset, false, "No Action"),
        (DptType::Reset, true, "Reset"),
        (DptType::Ack, false, "No Action"),
        (DptType::Ack, true, "Acknowledge"),
        (DptType::Trigger, false, "Trigger 0"),
        (DptType::Trigger, true, "Trigger"),
        (DptType::Occupancy, false, "Not Occupied"),
        (DptType::Occupancy, true, "Occupied"),
        (DptType::LogicalFunction, false, "Or"),
        (DptType::LogicalFunction, true, "And"),
        (DptType::SceneAB, false, "Scene A"),
        (DptType::SceneAB, true, "Scene B"),
        (DptType::ShutterBlindsMode, false, "Up/Down Mode"),
        (DptType::ShutterBlindsMode, true, "Step/Stop Mode"),
        (DptType::DayNight, false, "Day"),
        (DptType::DayNight, true, "Night"),
        (DptType::HeatCool, false, "Cool"),
        (DptType::HeatCool, true, "Heat"),
        (DptType::ConsumerProducer, false, "Consumer"),
        (DptType::ConsumerProducer, true, "Producer"),
        (DptType::EnergyDirection, false, "Positive"),
        (DptType::EnergyDirection, true, "Negative"),
    ];

    for (dpt, value, label) in cases {
        let bytes = Switch::new(value).as_bytes().to_vec();
        let view = dpt.decode_ref(&bytes).unwrap();
        assert_eq!(view.formatted(dpt), label);
    }
}

#[test]
fn test_hvac_contr_mode_semantic_labels() {
    let cases: [(u8, &str); 19] = [
        (0, "Auto"),
        (1, "Heat"),
        (2, "Morning Warmup"),
        (3, "Cool"),
        (4, "Night Purge"),
        (5, "Precool"),
        (6, "Off"),
        (7, "Test"),
        (8, "Emergency Heat"),
        (9, "Fan Only"),
        (10, "Free Cool"),
        (11, "Ice"),
        (12, "Maximum Heating Mode"),
        (13, "Economic Heat/Cool Mode"),
        (14, "Dehumidification"),
        (15, "Calibration Mode"),
        (16, "Emergency Cool Mode"),
        (17, "Emergency Steam Mode"),
        (20, "No Demand"),
    ];

    for (raw, label) in cases {
        let bytes = [raw];
        let view = DptType::HVACContrMode.decode_ref(&bytes).unwrap();
        assert_eq!(view.formatted(DptType::HVACContrMode), label);
    }
}

#[test]
fn test_time_weekday_label() {
    let no_day = [8, 14, 22];
    let view = DptType::TimeOfDay.decode_ref(&no_day).unwrap();
    assert_eq!(view.formatted(DptType::TimeOfDay), "08:14:22");

    let thursday = [(4 << 5) | 8, 14, 22];
    let view = DptType::TimeOfDay.decode_ref(&thursday).unwrap();
    assert_eq!(view.formatted(DptType::TimeOfDay), "08:14:22 (Thursday)");
}

#[test]
fn test_datetime_weekday_label() {
    // 2026-06-11, Thursday, 08:14:22 (see datetime_view_byte_layout in view.rs)
    let bytes = [0x7E, 0x06, 0x0B, (4 << 5) | 8, 14, 22, 0x00, 0x00];
    let view = DptType::DateTime.decode_ref(&bytes).unwrap();
    assert_eq!(
        view.formatted(DptType::DateTime),
        "2026-06-11 08:14:22 (Thursday)"
    );

    let no_day = [0x7E, 0x06, 0x0B, 8, 14, 22, 0x00, 0x00];
    let view = DptType::DateTime.decode_ref(&no_day).unwrap();
    assert_eq!(view.formatted(DptType::DateTime), "2026-06-11 08:14:22");
}

#[test]
fn test_scene_control_learn_label() {
    let bytes = [0x80];
    let view = DptType::SceneControl.decode_ref(&bytes).unwrap();
    assert_eq!(view.formatted(DptType::SceneControl), "Scene 1 (learn)");

    let bytes = [0x00];
    let view = DptType::SceneControl.decode_ref(&bytes).unwrap();
    assert_eq!(view.formatted(DptType::SceneControl), "Scene 1 (activate)");

    // DPT 17 SceneNumber shares the view type but has no learn bit to show.
    let bytes = [0x00];
    let view = DptType::SceneNumber.decode_ref(&bytes).unwrap();
    assert_eq!(view.formatted(DptType::SceneNumber), "Scene 1");
}

#[test]
fn test_scaling_encode_decode() {
    let scaling = Scaling::new(128);
    let bytes = scaling.as_bytes();
    assert_eq!(bytes, &[128]);

    let decoded = Scaling::from_bytes(bytes).unwrap();
    assert_eq!(decoded, scaling);
}

#[test]
fn test_control_dimming() {
    let control = ControlDimming::try_new(DimmingDirection::Increase, 5).unwrap();
    let bytes = control.as_bytes();
    assert_eq!(bytes, &[0x08 | 0x05]); // control bit + step code

    let decoded = ControlDimming::from_bytes(bytes).unwrap();
    assert_eq!(decoded, control);
}

#[test]
fn test_scene_number_python_parity() {
    let scene = SceneNumber::try_new(1).unwrap();
    assert_eq!(scene.as_bytes(), &[0]);

    let decoded = SceneNumber::from_bytes(&[0]).unwrap();
    assert_eq!(decoded.value(), 1);

    let scene = SceneNumber::try_new(64).unwrap();
    assert_eq!(scene.as_bytes(), &[63]);

    assert!(SceneNumber::try_new(0).is_err());
    assert!(SceneNumber::try_new(65).is_err());
}

#[test]
fn test_scene_control_python_parity() {
    let scene = SceneControl::try_new(1, SceneCommand::Activate).unwrap();
    assert_eq!(scene.as_bytes(), &[0]);

    let scene = SceneControl::try_new(64, SceneCommand::Learn).unwrap();
    assert_eq!(scene.as_bytes(), &[0xBF]);

    let decoded = SceneControl::from_bytes(&[0x80]).unwrap();
    assert_eq!(decoded.scene_number(), 1);
    assert_eq!(decoded.command(), SceneCommand::Learn);

    for number in 1..=64 {
        for (command, flag) in [(SceneCommand::Activate, 0), (SceneCommand::Learn, 0x80)] {
            let scene = SceneControl::try_new(number, command).unwrap();
            assert_eq!(scene.as_bytes(), &[(number - 1) | flag]);
            let decoded = SceneControl::from_bytes(scene.as_bytes()).unwrap();
            assert_eq!(decoded.scene_number(), number);
            assert_eq!(decoded.command(), command);
        }
    }

    assert!(SceneControl::try_new(0, SceneCommand::Activate).is_err());
    assert!(SceneControl::try_new(65, SceneCommand::Activate).is_err());
}

#[test]
fn test_temperature() {
    let temp = Temperature::try_new(20.0).unwrap(); // Use a simpler value
    let bytes = temp.as_bytes();

    let decoded = Temperature::from_bytes(bytes).unwrap();
    // Allow larger floating point differences for 2-byte float
    assert!((decoded.value() - 20.0).abs() < 1.0);
}

#[test]
fn test_value_4byte_unsigned() {
    let value = Value4ByteUnsigned::new(0x1234_5678);
    let bytes = value.as_bytes();
    assert_eq!(bytes, &[0x12, 0x34, 0x56, 0x78]);

    let decoded = Value4ByteUnsigned::from_bytes(bytes).unwrap();
    assert_eq!(decoded, value);
}

#[test]
fn test_active_energy_encode_decode() {
    let energy = ActiveEnergy::new(1000);
    let bytes = energy.as_bytes();

    let decoded = ActiveEnergy::from_bytes(bytes).unwrap();
    assert_eq!(decoded, energy);
}

#[test]
fn test_power_encode_decode() {
    use super::dpt14::DPTPower;
    let power = DPTPower::new(1500.0);
    let bytes = power.as_bytes();

    let decoded = DPTPower::from_bytes(bytes).unwrap();
    assert_eq!(decoded, power);

    // Test metadata
    let metadata = DPTPower::metadata();
    assert_eq!(metadata.unit, Some("W"));
    assert_eq!(metadata.ha_device_class, Some("power"));
}

#[test]
fn test_dpt_wrapper() {
    let switch = Switch::new(true);
    let dpt_switch = Dpt::try_new(switch.clone()).unwrap();

    assert_eq!(dpt_switch.value(), &switch);

    let bytes = dpt_switch.as_bytes();
    assert_eq!(bytes, &[0x01]);
    assert_eq!(dpt_switch.encode(), bytes);

    let decoded = Dpt::<Switch>::decode(bytes).unwrap();
    assert_eq!(decoded.value(), &switch);
}

#[test]
fn owned_payload_drops_rgbw_validity_flags() {
    let bytes = [1, 2, 3, 4, 0, 0x05];
    let view = DptType::ColorRGBW.decode_ref(&bytes).unwrap();
    let payload = DptPayload::from_view(view);

    assert_eq!(view.raw(), bytes);
    assert_eq!(
        payload,
        DptPayload::ColorRGBW {
            r: 1,
            g: 2,
            b: 3,
            w: 4,
        }
    );
    assert_eq!(DptType::ColorRGBW.encode(&payload).unwrap()[5], 0x0f);
}

#[test]
fn test_dpt_registry() {
    let registry = DptRegistry::new();
    assert!(registry.decode("1.001", &[]).is_err());
    assert!(registry.encode("1.001", &true).is_err());
    assert!(registry.metadata("65535.001").is_err());

    // Test DPTSwitch (using alias)
    let switch = DPTSwitch::new(true);
    let bytes = registry.encode("1.001", &switch).unwrap();
    assert_eq!(bytes, &[0x01]);

    let decoded = registry.decode("1.001", &bytes).unwrap();
    let decoded_switch = decoded.downcast_ref::<DPTSwitch>().unwrap();
    assert_eq!(decoded_switch, &switch);

    // Test DPTTemperature
    let temp = DPTTemperature::try_new(25.0).unwrap();
    let bytes = registry.encode("9.001", &temp).unwrap();

    let decoded = registry.decode("9.001", &bytes).unwrap();
    let decoded_temp = decoded.downcast_ref::<DPTTemperature>().unwrap();
    assert!((decoded_temp.value() - 25.0).abs() < 0.1);
}

#[test]
fn test_dpt_aliases() {
    // Test DPTSwitch alias
    let dpt_switch = DPTSwitch::new(true);
    let bytes = dpt_switch.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded = DPTSwitch::from_bytes(bytes).unwrap();
    assert_eq!(decoded, dpt_switch);

    // Verify different DPT number
    assert_eq!(DPTSwitch::DPT_NUMBER, "1.001");
    assert_eq!(Switch::DPT_NUMBER, "1.001"); // Same as base

    // Test DPTBool alias with different DPT number
    assert_eq!(DPTBool::DPT_NUMBER, "1.002");

    // Test DPTTemperature alias
    let dpt_temp = DPTTemperature::try_new(20.0).unwrap();
    let bytes = dpt_temp.as_bytes();

    let decoded = DPTTemperature::from_bytes(bytes).unwrap();
    assert!((decoded.value() - 20.0).abs() < 1.0);

    assert_eq!(DPTTemperature::DPT_NUMBER, "9.001");
    assert_eq!(DPTTemperature::HA_DEVICE_CLASS, Some("temperature"));
}

#[test]
fn test_dpt8_percent_v16_python_parity() {
    let negative_one = DPTPercentV16::try_new(-1.0).unwrap();
    assert_eq!(negative_one.as_bytes(), &[255, 156]);
    assert!((negative_one.value() - -1.0).abs() < f64::EPSILON);

    let positive_one = DPTPercentV16::try_new(1.0).unwrap();
    assert_eq!(positive_one.as_bytes(), &[0, 100]);
    assert!((positive_one.value() - 1.0).abs() < f64::EPSILON);

    let negative_large = DPTPercentV16::try_new(-123.0).unwrap();
    assert_eq!(negative_large.as_bytes(), &[207, 244]);
    assert!((negative_large.value() - -123.0).abs() < f64::EPSILON);

    let decoded = DPTPercentV16::from_bytes(&[207, 244]).unwrap();
    assert!((decoded.value() - -123.0).abs() < f64::EPSILON);
    assert_eq!(decoded.as_bytes(), &[207, 244]);
}

#[test]
fn test_dpt8_raw_aliases_remain_unscaled() {
    let count = DPTValue2Count::new(-123);
    assert_eq!(count.as_bytes(), &[255, 133]);
    assert_eq!(count.value(), -123);

    let angle = DPTRotationAngle::new(123);
    assert_eq!(angle.as_bytes(), &[0, 123]);
    assert_eq!(angle.value(), 123);
}

#[test]
fn test_dpt_alias_registry() {
    let registry = DptRegistry::new();

    // Test that aliases are registered with different DPT numbers
    let dpt_switch = DPTSwitch::new(true);
    let bytes = registry.encode("1.001", &dpt_switch).unwrap();
    assert_eq!(bytes, &[0x01]);

    let dpt_bool = DPTBool::new(false);
    let bytes = registry.encode("1.002", &dpt_bool).unwrap();
    assert_eq!(bytes, &[0x00]);

    // Verify they decode correctly
    let decoded = registry.decode("1.001", &[0x01]).unwrap();
    let decoded_switch = decoded.downcast_ref::<DPTSwitch>().unwrap();
    assert!(decoded_switch.value());
}

#[test]
fn test_hvac_mode_python_parity() {
    let mode = super::dpt20::HVACMode::try_new(4).unwrap();
    assert_eq!(mode.as_bytes(), &[4]);

    let decoded = super::dpt20::HVACMode::from_bytes(&[4]).unwrap();
    assert_eq!(decoded.value(), 4);

    assert!(super::dpt20::HVACMode::from_bytes(&[5]).is_err());
}

#[test]
fn test_hvac_controller_mode_python_parity() {
    let mode = super::dpt20::HVACControllerMode::try_new(20).unwrap();
    assert_eq!(mode.as_bytes(), &[20]);

    let decoded = super::dpt20::HVACControllerMode::from_bytes(&[17]).unwrap();
    assert_eq!(decoded.value(), 17);

    assert!(super::dpt20::HVACControllerMode::from_bytes(&[18]).is_err());

    let decoded = super::dpt20::HVACControllerMode::from_bytes(&[20]).unwrap();
    assert_eq!(decoded.value(), 20);

    assert!(super::dpt20::HVACControllerMode::from_bytes(&[21]).is_err());
}

#[test]
fn test_time_of_day_python_parity() {
    let time = TimeOfDay::try_new(1, 23, 59, 58).unwrap();
    assert_eq!(time.as_bytes(), &[(1 << 5) | 0x17, 59, 58]);

    let decoded = TimeOfDay::from_bytes(&[(7 << 5) | 0x0c, 34, 56]).unwrap();
    assert_eq!(decoded.day, 7);
    assert_eq!(decoded.hour, 12);
    assert_eq!(decoded.minute, 34);
    assert_eq!(decoded.second, 56);
    assert_eq!(decoded.as_bytes(), &[(7 << 5) | 0x0c, 34, 56]);

    assert!(TimeOfDay::from_bytes(&[24, 0, 0]).is_err());
    assert!(TimeOfDay::from_bytes(&[0, 60, 0]).is_err());
    assert!(TimeOfDay::from_bytes(&[0, 0, 60]).is_err());
}

#[test]
fn test_date_python_parity() {
    let date = Date::try_new(31, 12, 89).unwrap();
    assert_eq!(date.as_bytes(), &[31, 12, 89]);

    let decoded = Date::from_bytes(&[1, 1, 24]).unwrap();
    assert_eq!(decoded.day, 1);
    assert_eq!(decoded.month, 1);
    assert_eq!(decoded.year, 24);
    assert_eq!(decoded.as_bytes(), &[1, 1, 24]);

    assert!(Date::from_bytes(&[0, 1, 24]).is_err());
    assert!(Date::from_bytes(&[1, 0, 24]).is_err());
    assert!(Date::from_bytes(&[1, 13, 24]).is_err());
}

#[test]
fn test_datetime_python_parity_encode_midnight() {
    let datetime = DateTime::try_new(24, 1, 1, 0, 0, 0, 0).unwrap();

    assert_eq!(datetime.as_bytes(), &[24, 1, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn test_datetime_python_parity_decode_external_sync_source_reliable() {
    let raw = [24, 1, 1, 0, 0, 0, 0, 0xC0];
    let datetime = DateTime::from_bytes(&raw).unwrap();

    assert_eq!(datetime.as_bytes(), &raw);

    let debug = format!("{datetime:?}");
    assert!(debug.contains("external_sync: true"));
    assert!(debug.contains("source_reliable: true"));
}

#[test]
fn test_datetime_python_parity_invalid_group_flags() {
    let datetime = DateTime::try_new_with_flags(
        DateTimeParts {
            year: 24,
            month: 1,
            day: 1,
            day_of_week: 1,
            hour: 12,
            minute: 34,
            second: 56,
        },
        DateTimeFlags {
            no_wd: true,
            no_year: true,
            no_date: true,
            no_dow: true,
            no_time: true,
            ..DateTimeFlags::default()
        },
    )
    .unwrap();

    assert_eq!(datetime.as_bytes(), &[0, 0, 0, 0, 0, 0, 0x3E, 0]);
}

#[test]
fn test_datetime_python_parity_24_hour_validation() {
    let midnight = DateTime::from_bytes(&[24, 1, 1, 24, 0, 0, 0, 0]).unwrap();
    assert_eq!(midnight.as_bytes(), &[24, 1, 1, 24, 0, 0, 0, 0]);

    assert!(DateTime::from_bytes(&[24, 1, 1, 24, 1, 0, 0, 0]).is_err());
}

#[test]
fn test_parse_bool_synonyms() {
    for input in ["On", "on", "true", "TRUE", "1", "yes"] {
        assert_eq!(DptType::Switch.parse(input).unwrap(), vec![0x01], "{input}");
    }
    for input in ["Off", "off", "false", "FALSE", "0", "no"] {
        assert_eq!(DptType::Switch.parse(input).unwrap(), vec![0x00], "{input}");
    }
    // Per-subtype semantic label pair.
    assert_eq!(DptType::OpenClose.parse("Open").unwrap(), vec![0x01]);
    assert_eq!(DptType::OpenClose.parse("closed").unwrap(), vec![0x00]);
    assert!(DptType::Switch.parse("banana").is_err());
}

#[test]
fn test_parse_control2_reuses_dpt1_labels() {
    assert_eq!(DptType::SwitchControl.parse("On").unwrap(), vec![0x03]);
    assert_eq!(DptType::SwitchControl.parse("Off").unwrap(), vec![0x02]);
}

#[test]
fn test_parse_numeric_round_trips_formatted() {
    let bytes = DptType::Temperature.parse("20.0 °C").unwrap();
    let view = DptType::Temperature.decode_ref(&bytes).unwrap();
    assert_eq!(view.formatted(DptType::Temperature), "20 °C");

    assert_eq!(DptType::Scaling.parse("100").unwrap(), vec![100]);
    assert!(DptType::Scaling.parse("999").is_err());
    assert!(DptType::PercentV8.parse("-999").is_err());
}

#[test]
fn test_parse_date_time_datetime_round_trip() {
    assert_eq!(
        DptType::TimeOfDay.parse("08:14:22 (Thursday)").unwrap(),
        vec![(4 << 5) | 8, 14, 22]
    );
    assert_eq!(DptType::Date.parse("2026-06-11").unwrap(), vec![11, 6, 26]);
    assert_eq!(
        DptType::DateTime
            .parse("2026-06-11 08:14:22 (Thursday)")
            .unwrap(),
        vec![0x7E, 0x06, 0x0B, (4 << 5) | 8, 14, 22, 0x00, 0x00]
    );
}

#[test]
fn test_parse_date_datetime_out_of_range_year_errors_instead_of_panicking_or_truncating() {
    // DPT 11 (Date) only fits years 1990-2089 in its 2-digit field; out of
    // range must error, not underflow-panic.
    assert!(DptType::Date.parse("1800-01-01").is_err());
    assert!(DptType::Date.parse("2200-01-01").is_err());
    assert!(DptType::Date.parse("1990-01-01").is_ok());
    assert!(DptType::Date.parse("2089-01-01").is_ok());

    // DPT 19 (DateTime) only fits years 1900-2155 in its 1-byte field; out
    // of range must error, not silently wrap to the wrong year.
    assert!(DptType::DateTime.parse("2300-01-01 00:00:00").is_err());
    assert!(DptType::DateTime.parse("1899-01-01 00:00:00").is_err());
    assert!(DptType::DateTime.parse("2155-01-01 00:00:00").is_ok());
}

#[test]
fn test_parse_scene_and_enum() {
    assert_eq!(DptType::SceneNumber.parse("Scene 1").unwrap(), vec![0x00]);
    assert_eq!(
        DptType::SceneControl.parse("Scene 1 (learn)").unwrap(),
        vec![0x80]
    );
    assert_eq!(
        DptType::SceneControl.parse("Scene 1 (activate)").unwrap(),
        vec![0x00]
    );
    assert_eq!(DptType::HVACMode.parse("Comfort").unwrap(), vec![1]);
    assert_eq!(DptType::HVACMode.parse("4").unwrap(), vec![4]);
}

#[test]
fn test_parse_colors() {
    assert_eq!(
        DptType::ColorRGB.parse("RGB(255, 128, 0)").unwrap(),
        vec![255, 128, 0]
    );
    assert_eq!(
        DptType::ColorRGB.parse("#FF8000").unwrap(),
        vec![255, 128, 0]
    );
}

#[test]
fn dpt9_invalid_data_and_wire_boundaries() {
    let dpt = DptType::TemperatureDifference2Byte;
    assert!(dpt.decode_ref(&[0x7f, 0xff]).is_err());
    assert!(Temperature::from_bytes(&[0x7f, 0xff]).is_err());
    for (value, expected) in [
        (-671_088.64, [0xf8, 0x00]),
        (670_433.28, [0x7f, 0xfe]),
        (-0.005, [0, 0]),
        (0.005, [0, 0]),
        (20.0, [0x07, 0xd0]),
    ] {
        assert_eq!(dpt.encode(&DptPayload::Float(value)).unwrap(), expected);
        assert_eq!(dpt.parse(&value.to_string()).unwrap(), expected);
        assert_eq!(
            Temperature::try_new(value as f32).unwrap().as_bytes(),
            expected
        );
    }
    for value in [
        670_760.96,
        -671_089.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert!(dpt.encode(&DptPayload::Float(value)).is_err());
        assert!(Temperature::try_new(value as f32).is_err());
    }
}
