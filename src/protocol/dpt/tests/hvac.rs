//! Hvac datapoint tests.

use super::*;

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
        let view = DptType::HVACContrMode
            .decode_ref(&bytes)
            .expect("DptType::HVACContrMode.decode_ref(&bytes) should succeed");
        assert_eq!(view.formatted(DptType::HVACContrMode), label);
    }
}

#[test]
fn test_hvac_mode_python_parity() {
    let mode = crate::protocol::dpt::hvac::hvac_mode::HVACMode::try_new(4)
        .expect("crate::protocol::dpt::hvac::hvac_mode::HVACMode::try_new(4) should succeed");
    assert_eq!(mode.as_bytes(), &[4]);

    let decoded = crate::protocol::dpt::hvac::hvac_mode::HVACMode::from_bytes(&[4])
        .expect("crate::protocol::dpt::hvac::hvac_mode::HVACMode::from_bytes(&[4]) should succeed");
    assert_eq!(decoded.value(), 4);

    assert!(crate::protocol::dpt::hvac::hvac_mode::HVACMode::from_bytes(&[5]).is_err());
}

#[test]
fn test_hvac_controller_mode_python_parity() {
    let mode = crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::try_new(20).expect(
        "crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::try_new(20) should succeed",
    );
    assert_eq!(mode.as_bytes(), &[20]);

    let decoded = crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[17])
        .expect("crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[... should succeed");
    assert_eq!(decoded.value(), 17);

    assert!(crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[18]).is_err());

    let decoded = crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[20])
        .expect("crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[... should succeed");
    assert_eq!(decoded.value(), 20);

    assert!(crate::protocol::dpt::hvac::hvac_mode::HVACControllerMode::from_bytes(&[21]).is_err());
}
