//! Basic datapoint tests.

use super::*;

#[test]
fn test_switch_encode_decode() {
    let switch_on = Switch::new(true);
    let bytes = switch_on.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded = Switch::from_bytes(bytes).expect("Switch::from_bytes(bytes) should succeed");
    assert_eq!(decoded, switch_on);
}

#[test]
fn test_switch_encode_decode_off() {
    let switch_off = Switch::new(false);
    let bytes = switch_off.as_bytes();
    assert_eq!(bytes, &[0x00]);

    let decoded = Switch::from_bytes(bytes).expect("Switch::from_bytes(bytes) should succeed");
    assert_eq!(decoded, switch_off);
}

#[test]
fn test_binary_control_encode_decode() {
    let control = BinaryControl::new(ControlBit::Active, false);
    let bytes = control.as_bytes();
    assert_eq!(bytes, &[0x02]);
    assert_eq!(control.control(), ControlBit::Active);
    assert!(!control.value());

    let decoded =
        BinaryControl::from_bytes(bytes).expect("BinaryControl::from_bytes(bytes) should succeed");
    assert_eq!(decoded, control);

    let inactive = BinaryControl::new(ControlBit::Inactive, true);
    assert_eq!(inactive.as_bytes(), &[0x01]);
    assert_eq!(inactive.control(), ControlBit::Inactive);
    assert!(BinaryControl::from_bytes(&[0x04]).is_err());
}

#[test]
fn relative_control_directions_match_wire_bits() {
    use crate::protocol::dpt::ControlBlinds;

    for step in 0..=7 {
        let dim_down = ControlDimming::try_new(DimmingDirection::Decrease, step)
            .expect("ControlDimming::try_new(DimmingDirection::Decre... should succeed");
        let dim_up = ControlDimming::try_new(DimmingDirection::Increase, step)
            .expect("ControlDimming::try_new(DimmingDirection::Incre... should succeed");
        assert_eq!(dim_down.as_bytes(), &[step]);
        assert_eq!(dim_up.as_bytes(), &[step | 0x08]);
        assert_eq!(dim_down.direction(), DimmingDirection::Decrease);
        assert_eq!(dim_up.direction(), DimmingDirection::Increase);

        let blinds_up = ControlBlinds::try_new(BlindsDirection::Up, step)
            .expect("ControlBlinds::try_new(BlindsDirection::Up, step) should succeed");
        let blinds_down = ControlBlinds::try_new(BlindsDirection::Down, step)
            .expect("ControlBlinds::try_new(BlindsDirection::Down, s... should succeed");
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
    let bytes = switch_control
        .encode()
        .expect("datapoint operation should succeed");
    let decoded = DPTSwitchControl::decode(&bytes).expect("datapoint operation should succeed");
    assert_eq!(&decoded, &switch_control);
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
        let view = dpt
            .decode_ref(&bytes)
            .expect("dpt.decode_ref(&bytes) should succeed");
        assert_eq!(view.formatted(dpt), format!("Control(false, {label})"));
    }
}

#[test]
fn test_dpt1_semantic_labels() {
    use crate::protocol::dpt::basic::boolean::Switch;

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
        let view = dpt
            .decode_ref(&bytes)
            .expect("dpt.decode_ref(&bytes) should succeed");
        assert_eq!(view.formatted(dpt), label);
    }
}

#[test]
fn test_control_dimming() {
    let control = ControlDimming::try_new(DimmingDirection::Increase, 5)
        .expect("ControlDimming::try_new(DimmingDirection::Incre... should succeed");
    let bytes = control.as_bytes();
    assert_eq!(bytes, &[0x08 | 0x05]); // control bit + step code

    let decoded = ControlDimming::from_bytes(bytes)
        .expect("ControlDimming::from_bytes(bytes) should succeed");
    assert_eq!(decoded, control);
}

#[test]
fn test_parse_bool_synonyms() {
    for input in ["On", "on", "true", "TRUE", "1", "yes"] {
        assert_eq!(
            DptType::Switch
                .parse(input)
                .expect("DptType::Switch.parse(input) should succeed"),
            vec![0x01],
            "{input}"
        );
    }
    for input in ["Off", "off", "false", "FALSE", "0", "no"] {
        assert_eq!(
            DptType::Switch
                .parse(input)
                .expect("DptType::Switch.parse(input) should succeed"),
            vec![0x00],
            "{input}"
        );
    }
    // Per-subtype semantic label pair.
    assert_eq!(
        DptType::OpenClose
            .parse("Open")
            .expect("DptType::OpenClose.parse(\"Open\") should succeed"),
        vec![0x01]
    );
    assert_eq!(
        DptType::OpenClose
            .parse("closed")
            .expect("DptType::OpenClose.parse(\"closed\") should succeed"),
        vec![0x00]
    );
    assert!(DptType::Switch.parse("banana").is_err());
}

#[test]
fn test_parse_control2_reuses_dpt1_labels() {
    assert_eq!(
        DptType::SwitchControl
            .parse("On")
            .expect("DptType::SwitchControl.parse(\"On\") should succeed"),
        vec![0x03]
    );
    assert_eq!(
        DptType::SwitchControl
            .parse("Off")
            .expect("DptType::SwitchControl.parse(\"Off\") should succeed"),
        vec![0x02]
    );
}
