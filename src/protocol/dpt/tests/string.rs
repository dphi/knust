//! String datapoint tests.

use super::*;

#[test]
fn test_dpt16_ascii_padding() {
    let value = StringAscii::try_new("Hi").expect("StringAscii::try_new(\"Hi\") should succeed");

    assert_eq!(
        value.as_bytes(),
        &[b'H', b'i', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );

    let decoded = StringAscii::from_bytes(value.as_bytes())
        .expect("StringAscii::from_bytes(value.as_bytes()) should succeed");
    assert_eq!(decoded.value(), "Hi");
    assert_eq!(decoded.as_bytes(), value.as_bytes());
}

#[test]
fn test_dpt16_ascii_replacement() {
    let value =
        StringAscii::try_new("hé🙂").expect("StringAscii::try_new(\"hé🙂\") should succeed");

    assert_eq!(
        value.as_bytes(),
        &[b'h', b'?', b'?', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn test_dpt16_latin1_byte_preservation() {
    let value =
        StringLatin1::try_new("Grüße").expect("StringLatin1::try_new(\"Grüße\") should succeed");

    assert_eq!(
        value.as_bytes(),
        &[b'G', b'r', 0xFC, 0xDF, b'e', 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(value.value(), "Grüße");

    let decoded = StringLatin1::from_bytes(value.as_bytes())
        .expect("StringLatin1::from_bytes(value.as_bytes()) should succeed");
    assert_eq!(decoded.value(), "Grüße");
    assert_eq!(decoded.as_bytes(), value.as_bytes());
}

#[test]
fn test_dpt16_decode_zero_stripping() {
    let raw = [b'H', 0, b'i', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let decoded =
        StringAscii::from_bytes(&raw).expect("StringAscii::from_bytes(&raw) should succeed");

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
