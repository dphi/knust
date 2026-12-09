#![cfg(feature = "dpt")]

use knust::protocol::dpt::{DptPayload, DptType};

#[test]
fn unsigned_values_must_fit_the_wire_width() {
    for (dpt, max, expected) in [
        (DptType::Value1Ucount, u64::from(u8::MAX), vec![u8::MAX]),
        (DptType::Value2Ucount, u64::from(u16::MAX), vec![u8::MAX; 2]),
        (DptType::Value4Ucount, u64::from(u32::MAX), vec![u8::MAX; 4]),
    ] {
        assert_eq!(
            dpt.encode(&DptPayload::UnsignedInt(max))
                .expect("test value should be available"),
            expected
        );
        assert!(dpt.encode(&DptPayload::UnsignedInt(max + 1)).is_err());
        assert!(dpt.encode(&DptPayload::UnsignedInt(u64::MAX)).is_err());
    }
}

#[test]
fn signed_values_must_fit_the_wire_width() {
    for (dpt, min, max, min_bytes, max_bytes) in [
        (
            DptType::Value1Count,
            i64::from(i8::MIN),
            i64::from(i8::MAX),
            i8::MIN.to_be_bytes().to_vec(),
            i8::MAX.to_be_bytes().to_vec(),
        ),
        (
            DptType::Value2Count,
            i64::from(i16::MIN),
            i64::from(i16::MAX),
            i16::MIN.to_be_bytes().to_vec(),
            i16::MAX.to_be_bytes().to_vec(),
        ),
        (
            DptType::Value4Count,
            i64::from(i32::MIN),
            i64::from(i32::MAX),
            i32::MIN.to_be_bytes().to_vec(),
            i32::MAX.to_be_bytes().to_vec(),
        ),
    ] {
        assert_eq!(
            dpt.encode(&DptPayload::SignedInt(min))
                .expect("test value should be available"),
            min_bytes
        );
        assert_eq!(
            dpt.encode(&DptPayload::SignedInt(max))
                .expect("test value should be available"),
            max_bytes
        );
        assert!(dpt.encode(&DptPayload::SignedInt(min - 1)).is_err());
        assert!(dpt.encode(&DptPayload::SignedInt(max + 1)).is_err());
    }
}

#[test]
fn control_step_code_must_fit_three_bits() {
    let payload = |step_code| DptPayload::Control {
        step: true,
        step_code,
    };
    assert_eq!(
        DptType::ControlDimming
            .encode(&payload(7))
            .expect("test value should be available"),
        [15]
    );
    assert!(DptType::ControlDimming.encode(&payload(8)).is_err());
    assert!(DptType::ControlDimming.encode(&payload(u8::MAX)).is_err());
}
