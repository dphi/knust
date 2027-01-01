//! Runtime round trips for every `DptType` through the public API.
#![cfg(feature = "dpt")]

use knust::protocol::dpt::{DptPayload, DptType, Unit};
use strum::IntoEnumIterator as _;

/// Candidate payloads to find one the datapoint type accepts.
fn candidates(length: usize) -> Vec<Vec<u8>> {
    let length = if length == 0 { 14 } else { length };
    vec![
        vec![0x41; length],
        vec![0x01; length],
        vec![0x0A; length],
        vec![0x00; length],
        (1..=u8::try_from(length).expect("short payload")).collect(),
    ]
}

/// What a round trip through the runtime API showed for one datapoint type.
enum RoundTrip {
    /// No candidate payload decodes.
    Undecodable,
    /// Bytes, view, payload and re-encoding agree; `parsed` tells whether
    /// the text form parsed back too.
    Ok { parsed: bool },
}

#[test]
fn generic_types_keep_their_own_identity_and_wire_format() {
    let cases: &[(DptType, &str, DptPayload, &[u8])] = &[
        (
            DptType::GenericBoolean,
            "1bit",
            DptPayload::Bool(true),
            &[1],
        ),
        (
            DptType::GenericBinaryControl,
            "2bit",
            DptPayload::BinaryControl {
                control: true,
                value: false,
            },
            &[2],
        ),
        (
            DptType::GenericUnsigned8,
            "1byte_unsigned",
            DptPayload::UnsignedInt(255),
            &[255],
        ),
        (
            DptType::GenericSigned8,
            "1byte_signed",
            DptPayload::SignedInt(-1),
            &[255],
        ),
        (
            DptType::GenericUnsigned16,
            "2byte_unsigned",
            DptPayload::UnsignedInt(258),
            &[1, 2],
        ),
        (
            DptType::GenericSigned16,
            "2byte_signed",
            DptPayload::SignedInt(-2),
            &[255, 254],
        ),
        (
            DptType::GenericFloat16,
            "2byte_float",
            DptPayload::Float(1.0),
            &[0, 100],
        ),
        (
            DptType::GenericUnsigned32,
            "4byte_unsigned",
            DptPayload::UnsignedInt(1),
            &[0, 0, 0, 1],
        ),
        (
            DptType::GenericSigned32,
            "4byte_signed",
            DptPayload::SignedInt(-1),
            &[255, 255, 255, 255],
        ),
        (
            DptType::GenericFloat32,
            "4byte_float",
            DptPayload::Float(1.0),
            &[0x3f, 0x80, 0, 0],
        ),
        (
            DptType::GenericSigned64,
            "8byte_signed",
            DptPayload::SignedInt(-1),
            &[255; 8],
        ),
    ];
    for (dpt, name, payload, bytes) in cases {
        assert_eq!(dpt.sub(), None);
        assert_eq!(DptType::from_main(dpt.main()), Some(*dpt));
        assert_eq!(DptType::from_value_type(name), Some(*dpt));
        assert_eq!(dpt.number_str().parse::<DptType>().ok(), Some(*dpt));
        assert_eq!(dpt.unit(), None);
        assert_eq!(dpt.encode(payload).expect("encode generic type"), *bytes);
        assert_eq!(
            DptPayload::from_view(dpt.decode_ref(bytes).expect("decode generic type")),
            *payload
        );
    }
    assert_eq!(DptType::from_number(14, 0), Some(DptType::Acceleration));
    assert_ne!(DptType::from_main(14), DptType::from_number(14, 0));
    assert_eq!(DptType::from_main(3), None);
}

fn check_round_trip(dpt: DptType) -> Result<RoundTrip, String> {
    let Some(bytes) = candidates(dpt.byte_length())
        .into_iter()
        .find(|bytes| dpt.decode_ref(bytes).is_ok())
    else {
        return Ok(RoundTrip::Undecodable);
    };
    let view = dpt.decode_ref(&bytes).map_err(|e| e.to_string())?;
    if view.raw() != bytes.as_slice() {
        return Err("view does not keep its bytes".into());
    }
    let _ = (view.as_f64(), view.as_bool());
    let text = view.formatted(dpt);

    let payload = DptPayload::from_view(view);
    let _ = (payload.as_f64(), payload.as_bool(), payload.to_string());
    let _ = payload.formatted(dpt.unit());
    let encoded = dpt
        .encode(&payload)
        .map_err(|e| format!("cannot re-encode {payload:?}: {e}"))?;
    let again = dpt.decode_ref(&encoded).map_err(|e| e.to_string())?;
    if again.formatted(dpt) != text {
        return Err(format!(
            "text changed: {text:?} -> {:?}",
            again.formatted(dpt)
        ));
    }

    let parsed = match dpt.parse(&text) {
        Ok(parsed) => {
            let reparsed = dpt.decode_ref(&parsed).map_err(|e| e.to_string())?;
            if reparsed.formatted(dpt) != text {
                return Err(format!(
                    "parsing {text:?} gives {:?}",
                    reparsed.formatted(dpt)
                ));
            }
            true
        }
        Err(_) => false,
    };

    if dpt.byte_length() > 0 && dpt.decode_ref(&bytes[1..]).is_ok() {
        return Err("accepts a short payload".into());
    }
    Ok(RoundTrip::Ok { parsed })
}

#[test]
fn every_dpt_type_has_consistent_metadata() {
    let mut count = 0;
    for dpt in DptType::iter() {
        count += 1;
        let found = match dpt.sub() {
            Some(sub) => DptType::from_number(dpt.main(), sub),
            None => DptType::from_main(dpt.main()),
        };
        assert_eq!(found, Some(dpt));
        assert_eq!(dpt.number_str().parse::<DptType>().ok(), Some(dpt));
        assert_eq!(DptType::from_value_type(dpt.value_type()), Some(dpt));
        assert_eq!(dpt.to_string(), dpt.number_str());
        if let Some(unit) = dpt.unit() {
            assert!(!unit.symbol().is_empty(), "{dpt} has an empty unit symbol");
        }
    }
    assert!(count > 250, "expected every DPT variant, saw {count}");
}

#[test]
fn every_dpt_type_round_trips_a_valid_payload() {
    let mut failures = Vec::new();
    let mut undecodable = Vec::new();
    let mut decoded = 0;
    let mut parsed = 0;
    for dpt in DptType::iter() {
        match check_round_trip(dpt) {
            Ok(RoundTrip::Ok {
                parsed: text_parsed,
            }) => {
                decoded += 1;
                parsed += usize::from(text_parsed);
            }
            Ok(RoundTrip::Undecodable) => undecodable.push(dpt.to_string()),
            Err(failure) => failures.push(format!("{dpt}: {failure}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        undecodable.len() < 10,
        "nothing decodes for {undecodable:?}"
    );
    assert!(decoded > 250, "decoded {decoded} types");
    assert!(parsed > 200, "text round trips: {parsed}");
}

#[test]
fn unit_symbols_parse_back() {
    for dpt in DptType::iter() {
        if let Some(unit) = dpt.unit() {
            assert_eq!(unit.symbol().parse::<Unit>().ok(), Some(unit), "{dpt}");
        }
    }
}

#[test]
fn encoding_rejects_payloads_of_the_wrong_kind() {
    for dpt in DptType::iter() {
        if matches!(dpt.main(), 4 | 16 | 234) {
            continue;
        }
        assert!(
            dpt.encode(&DptPayload::String("x".into())).is_err(),
            "{dpt} accepts a string payload"
        );
        assert!(dpt.parse("not a value ¤").is_err(), "{dpt} parses garbage");
    }
}

#[test]
fn scene_control_keeps_its_learn_bit_through_the_owned_payload() {
    let dpt = DptType::SceneControl;
    for raw in [0x05_u8, 0x85] {
        let bytes = [raw];
        let view = dpt.decode_ref(&bytes).expect("scene control decodes");
        let payload = DptPayload::from_view(view);
        assert_eq!(dpt.encode(&payload).expect("payload encodes"), [raw]);
    }
}
