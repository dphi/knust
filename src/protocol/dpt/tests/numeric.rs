//! Numeric datapoint tests.

use super::*;

#[test]
fn wire_temperature_can_require_separate_validation() {
    let encoded =
        Temperature::try_new(-300.0).expect("Temperature::try_new(-300.0) should succeed");
    let decoded = Temperature::from_bytes(encoded.as_bytes())
        .expect("Temperature::from_bytes(encoded.as_bytes()) should succeed");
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
    use crate::protocol::dpt::basic::boolean::Switch;
    use crate::protocol::dpt::numeric::float16::Temperature;

    // Test switch zero-copy
    let switch = Switch::new(true);
    let bytes = switch.as_bytes();
    assert_eq!(bytes, &[0x01]);

    let decoded = Switch::from_bytes(bytes).expect("Switch::from_bytes(bytes) should succeed");
    assert!(decoded.value());

    // Test temperature zero-copy
    let temp = Temperature::try_new(20.0).expect("Temperature::try_new(20.0) should succeed");
    let bytes = temp.as_bytes();
    assert_eq!(bytes, &[7, 208]);

    let decoded =
        Temperature::from_bytes(bytes).expect("Temperature::from_bytes(bytes) should succeed");
    assert!((decoded.value() - 20.0).abs() < 0.01);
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

    let decoded = ActiveEnergy8Byte::from_bytes(&[255, 255, 255, 255, 255, 255, 255, 254])
        .expect("ActiveEnergy8Byte::from_bytes(&[255, 255, 255, ... should succeed");
    assert_eq!(decoded.value(), -2);
    assert_eq!(
        decoded.as_bytes(),
        &[255, 255, 255, 255, 255, 255, 255, 254]
    );

    assert!(ActiveEnergy8Byte::from_bytes(&[0, 0, 0, 1]).is_err());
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

    let decoded = TariffActiveEnergy::from_bytes(&[255, 255, 255, 254, 9, 0x01])
        .expect("TariffActiveEnergy::from_bytes(&[255, 255, 255,... should succeed");
    assert_eq!(decoded.energy, -2);
    assert_eq!(decoded.tariff, 9);
    assert!(decoded.energy_valid);
    assert!(!decoded.tariff_valid);
    assert_eq!(decoded.as_bytes(), &[255, 255, 255, 254, 0, 0x01]);

    assert!(TariffActiveEnergy::from_bytes(&[0, 0, 0, 1, 1]).is_err());
}

#[test]
fn test_scaling_encode_decode() {
    let scaling = Scaling::new(128);
    let bytes = scaling.as_bytes();
    assert_eq!(bytes, &[128]);

    let decoded = Scaling::from_bytes(bytes).expect("Scaling::from_bytes(bytes) should succeed");
    assert_eq!(decoded, scaling);
}

#[test]
fn test_temperature() {
    let temp = Temperature::try_new(20.0).expect("Temperature::try_new(20.0) should succeed"); // Use a simpler value
    let bytes = temp.as_bytes();

    let decoded =
        Temperature::from_bytes(bytes).expect("Temperature::from_bytes(bytes) should succeed");
    // Allow larger floating point differences for 2-byte float
    assert!((decoded.value() - 20.0).abs() < 1.0);
}

#[test]
fn test_value_4byte_unsigned() {
    let value = Value4ByteUnsigned::new(0x1234_5678);
    let bytes = value.as_bytes();
    assert_eq!(bytes, &[0x12, 0x34, 0x56, 0x78]);

    let decoded = Value4ByteUnsigned::from_bytes(bytes)
        .expect("Value4ByteUnsigned::from_bytes(bytes) should succeed");
    assert_eq!(decoded, value);
}

#[test]
fn test_active_energy_encode_decode() {
    let energy = ActiveEnergy::new(1000);
    let bytes = energy.as_bytes();

    let decoded =
        ActiveEnergy::from_bytes(bytes).expect("ActiveEnergy::from_bytes(bytes) should succeed");
    assert_eq!(decoded, energy);
}

#[test]
fn test_power_encode_decode() {
    use crate::protocol::dpt::numeric::float32::DPTPower;
    let power = DPTPower::new(1500.0);
    let bytes = power.as_bytes();

    let decoded = DPTPower::from_bytes(bytes).expect("DPTPower::from_bytes(bytes) should succeed");
    assert_eq!(decoded, power);

    assert_eq!(DPTPower::UNIT, Some("W"));
    assert_eq!(DPTPower::HA_DEVICE_CLASS, Some("power"));
}

#[test]
fn test_dpt8_percent_v16_python_parity() {
    let negative_one =
        DPTPercentV16::try_new(-1.0).expect("DPTPercentV16::try_new(-1.0) should succeed");
    assert_eq!(negative_one.as_bytes(), &[255, 156]);
    assert!((negative_one.value() - -1.0).abs() < f64::EPSILON);

    let positive_one =
        DPTPercentV16::try_new(1.0).expect("DPTPercentV16::try_new(1.0) should succeed");
    assert_eq!(positive_one.as_bytes(), &[0, 100]);
    assert!((positive_one.value() - 1.0).abs() < f64::EPSILON);

    let negative_large =
        DPTPercentV16::try_new(-123.0).expect("DPTPercentV16::try_new(-123.0) should succeed");
    assert_eq!(negative_large.as_bytes(), &[207, 244]);
    assert!((negative_large.value() - -123.0).abs() < f64::EPSILON);

    let decoded = DPTPercentV16::from_bytes(&[207, 244])
        .expect("DPTPercentV16::from_bytes(&[207, 244]) should succeed");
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
        assert_eq!(
            dpt.encode(&DptPayload::Float(value))
                .expect("test value should be available"),
            expected
        );
        assert_eq!(
            dpt.parse(&value.to_string())
                .expect("test value should be available"),
            expected
        );
        assert_eq!(
            Temperature::try_new(value as f32)
                .expect("Temperature::try_new(value as f32) should succeed")
                .as_bytes(),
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

#[test]
fn tariff_active_energy_runtime_round_trip() {
    let dpt = DptType::TariffActiveEnergy;
    let bytes = [0, 0, 0x04, 0xD2, 2, 0];
    let view = dpt
        .decode_ref(&bytes)
        .expect("6-byte DPT 235 payload should decode");
    assert_eq!(view.raw(), &bytes);
    assert_eq!(view.as_f64(), Some(1234.0));
    assert_eq!(view.formatted(dpt), "1234 Wh, tariff 2");

    let payload = DptPayload::from_view(view);
    assert_eq!(dpt.encode(&payload).expect("payload should encode"), bytes);
    assert_eq!(
        dpt.parse("1234 Wh, tariff 2").expect("text should parse"),
        bytes
    );
    assert_eq!(
        dpt.parse("- Wh, tariff -")
            .expect("invalid parts should parse"),
        [0, 0, 0, 0, 0, 0x03]
    );
    assert!(dpt.decode_ref(&bytes[..5]).is_err());
}
