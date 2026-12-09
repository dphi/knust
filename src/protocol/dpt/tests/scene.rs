//! Scene datapoint tests.

use super::*;

#[test]
fn test_scene_control_learn_label() {
    let bytes = [0x80];
    let view = DptType::SceneControl
        .decode_ref(&bytes)
        .expect("DptType::SceneControl.decode_ref(&bytes) should succeed");
    assert_eq!(view.formatted(DptType::SceneControl), "Scene 1 (learn)");

    let bytes = [0x00];
    let view = DptType::SceneControl
        .decode_ref(&bytes)
        .expect("DptType::SceneControl.decode_ref(&bytes) should succeed");
    assert_eq!(view.formatted(DptType::SceneControl), "Scene 1 (activate)");

    // DPT 17 SceneNumber shares the view type but has no learn bit to show.
    let bytes = [0x00];
    let view = DptType::SceneNumber
        .decode_ref(&bytes)
        .expect("DptType::SceneNumber.decode_ref(&bytes) should succeed");
    assert_eq!(view.formatted(DptType::SceneNumber), "Scene 1");
}

#[test]
fn test_scene_number_python_parity() {
    let scene = SceneNumber::try_new(1).expect("SceneNumber::try_new(1) should succeed");
    assert_eq!(scene.as_bytes(), &[0]);

    let decoded =
        SceneNumber::from_bytes(&[0]).expect("SceneNumber::from_bytes(&[0]) should succeed");
    assert_eq!(decoded.value(), 1);

    let scene = SceneNumber::try_new(64).expect("SceneNumber::try_new(64) should succeed");
    assert_eq!(scene.as_bytes(), &[63]);

    assert!(SceneNumber::try_new(0).is_err());
    assert!(SceneNumber::try_new(65).is_err());
}

#[test]
fn test_scene_control_python_parity() {
    let scene = SceneControl::try_new(1, SceneCommand::Activate)
        .expect("SceneControl::try_new(1, SceneCommand::Activate) should succeed");
    assert_eq!(scene.as_bytes(), &[0]);

    let scene = SceneControl::try_new(64, SceneCommand::Learn)
        .expect("SceneControl::try_new(64, SceneCommand::Learn) should succeed");
    assert_eq!(scene.as_bytes(), &[0xBF]);

    let decoded = SceneControl::from_bytes(&[0x80])
        .expect("SceneControl::from_bytes(&[0x80]) should succeed");
    assert_eq!(decoded.scene_number(), 1);
    assert_eq!(decoded.command(), SceneCommand::Learn);

    for number in 1..=64 {
        for (command, flag) in [(SceneCommand::Activate, 0), (SceneCommand::Learn, 0x80)] {
            let scene = SceneControl::try_new(number, command)
                .expect("SceneControl::try_new(number, command) should succeed");
            assert_eq!(scene.as_bytes(), &[(number - 1) | flag]);
            let decoded = SceneControl::from_bytes(scene.as_bytes())
                .expect("SceneControl::from_bytes(scene.as_bytes()) should succeed");
            assert_eq!(decoded.scene_number(), number);
            assert_eq!(decoded.command(), command);
        }
    }

    assert!(SceneControl::try_new(0, SceneCommand::Activate).is_err());
    assert!(SceneControl::try_new(65, SceneCommand::Activate).is_err());
}

#[test]
fn test_parse_scene_and_enum() {
    assert_eq!(
        DptType::SceneNumber
            .parse("Scene 1")
            .expect("DptType::SceneNumber.parse(\"Scene 1\") should succeed"),
        vec![0x00]
    );
    assert_eq!(
        DptType::SceneControl
            .parse("Scene 1 (learn)")
            .expect("test value should be available"),
        vec![0x80]
    );
    assert_eq!(
        DptType::SceneControl
            .parse("Scene 1 (activate)")
            .expect("test value should be available"),
        vec![0x00]
    );
    assert_eq!(
        DptType::HVACMode
            .parse("Comfort")
            .expect("DptType::HVACMode.parse(\"Comfort\") should succeed"),
        vec![1]
    );
    assert_eq!(
        DptType::HVACMode
            .parse("4")
            .expect("DptType::HVACMode.parse(\"4\") should succeed"),
        vec![4]
    );
}
