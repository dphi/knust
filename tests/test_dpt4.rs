#![cfg(feature = "dpt")]

use knust::protocol::dpt::basic::character::CharacterView;
use knust::protocol::dpt::{
    CharacterAscii, CharacterLatin1, DPTCharacter, DPTCharacterLatin1, DptPayload, DptType,
    DptValue, DptView, WriteValue,
};

#[test]
fn character_encoding_matches_xknx_vectors() {
    for (input, ascii, latin1) in [
        ("", 0x00, 0x00),
        ("\0", 0x00, 0x00),
        ("A", 0x41, 0x41),
        (" ", 0x20, 0x20),
        ("\n", 0x0a, 0x0a),
        ("\u{7f}", 0x7f, 0x7f),
        ("é", b'?', 0xe9),
        ("ÿ", b'?', 0xff),
        ("€", b'?', b'?'),
        ("😀", b'?', b'?'),
    ] {
        assert_eq!(
            DPTCharacter::try_new(input)
                .expect("DPTCharacter::try_new(input) should succeed")
                .as_bytes(),
            [ascii]
        );
        assert_eq!(
            DPTCharacterLatin1::try_new(input)
                .expect("DPTCharacterLatin1::try_new(input) should succeed")
                .as_bytes(),
            [latin1]
        );
        for (dpt, expected) in [
            (DptType::Character, ascii),
            (DptType::CharacterLatin1, latin1),
        ] {
            assert_eq!(
                dpt.encode(&DptPayload::String(input.into()))
                    .expect("test value should be available"),
                [expected]
            );
            assert_eq!(
                dpt.parse(input).expect("dpt.parse(input) should succeed"),
                [expected]
            );
        }
    }
    let value: CharacterLatin1 = "é"
        .resolve(DptType::CharacterLatin1)
        .expect("\"é\".resolve(DptType::CharacterLatin1) should succeed");
    assert_eq!(value.value(), "é");
}

#[test]
fn all_character_octets_decode_consistently() {
    for byte in 0..=u8::MAX {
        let raw = [byte];
        for (dpt, expected) in [
            (
                DptType::Character,
                match byte {
                    0 => String::new(),
                    1..=127 => char::from(byte).to_string(),
                    _ => "�".into(),
                },
            ),
            (
                DptType::CharacterLatin1,
                if byte == 0 {
                    String::new()
                } else {
                    char::from(byte).to_string()
                },
            ),
        ] {
            let view = dpt
                .decode_ref(&raw)
                .expect("dpt.decode_ref(&raw) should succeed");
            let DptView::Character(character) = view else {
                panic!("expected a character view");
            };
            let character: CharacterView<'_> = character;
            assert_eq!(character.to_text(), expected);
            assert_eq!(view.raw().as_ptr(), raw.as_ptr());
            assert_eq!(view.formatted(dpt), expected);
            assert_eq!(
                DptPayload::from_view(view),
                DptPayload::String(expected.clone())
            );
            assert_eq!(view.as_f64(), None);
            assert_eq!(view.as_bool(), None);
            let typed = if dpt == DptType::Character {
                CharacterAscii::from_bytes(&raw)
                    .expect("CharacterAscii::from_bytes(&raw) should succeed")
                    .value()
            } else {
                CharacterLatin1::from_bytes(&raw)
                    .expect("CharacterLatin1::from_bytes(&raw) should succeed")
                    .value()
            };
            assert_eq!(typed, expected);
        }
    }
}

#[test]
fn character_length_validation_and_registry() {
    for (dpt, name) in [
        (DptType::Character, "character"),
        (DptType::CharacterLatin1, "character_latin_1"),
    ] {
        let number = dpt.number_str();
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        assert_eq!(dpt.byte_length(), 1);
        assert_eq!(
            DptType::from_value_type(name)
                .map(|dpt| dpt.to_string())
                .ok_or("unknown value type")
                .expect("datapoint operation should succeed"),
            number
        );
        assert!(dpt.encode(&DptPayload::UnsignedInt(65)).is_err());
        for input in ["AB", "éé", "A ", "  ", "e\u{301}"] {
            assert!(dpt.parse(input).is_err());
            assert!(dpt.encode(&DptPayload::String(input.into())).is_err());
            assert!(CharacterAscii::try_new(input).is_err());
            assert!(CharacterLatin1::try_new(input).is_err());
        }
        for raw in [&[][..], &[0, 1][..], &[0; 14][..]] {
            assert!(dpt.decode_ref(raw).is_err());
            assert!(
                &number
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(raw)
                    .is_err()
            );
            assert!(CharacterAscii::decode(raw).is_err());
            assert!(CharacterLatin1::decode(raw).is_err());
        }
    }
    assert_eq!(
        CharacterAscii::dpt_type().expect("CharacterAscii::dpt_type() should succeed"),
        DptType::Character
    );
    assert_eq!(
        CharacterLatin1::dpt_type().expect("CharacterLatin1::dpt_type() should succeed"),
        DptType::CharacterLatin1
    );
    let ascii = CharacterAscii::decode(&[0x41]).expect("datapoint operation should succeed");
    assert_eq!(&ascii.value(), "A");
    let latin1 = CharacterLatin1::decode(&[0xe9]).expect("datapoint operation should succeed");
    assert_eq!(&latin1.value(), "é");
    assert_eq!(
        CharacterLatin1::try_new("é")
            .expect("CharacterLatin1::try_new(\"é\") should succeed")
            .encode()
            .expect("value should be present"),
        [0xe9]
    );
}
