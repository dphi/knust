#![cfg(feature = "dpt")]

use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{DPTVersion, DptPayload, DptType, DptValue, KnxVersion};
use knust::protocol::{GroupValueService, Telegram};

#[test]
fn version_wire_vectors_and_sentinel() {
    for (magic_number, version_number, revision_number, raw) in [
        (0, 0, 0, [0x00, 0x00]),
        (1, 2, 3, [0x08, 0x83]),
        (31, 0, 0, [0xf8, 0x00]),
        (0, 31, 0, [0x07, 0xc0]),
        (0, 0, 63, [0x00, 0x3f]),
        (31, 31, 63, [0xff, 0xff]),
    ] {
        let value = KnxVersion {
            magic_number,
            version_number,
            revision_number,
        };
        let typed = DPTVersion::try_new(value).expect("DPTVersion::try_new(value) should succeed");
        assert_eq!(typed.as_bytes(), raw);
        assert_eq!(typed.value(), value);
        assert_eq!(
            DptType::Version
                .encode(&DptPayload::Version(value))
                .expect("value should be present"),
            raw
        );
        assert_eq!(
            DptType::Version
                .parse(&value.to_string())
                .expect("test value should be available"),
            raw
        );
        assert_eq!(
            DptPayload::Version(value).formatted(None),
            value.to_string()
        );
        assert_eq!(value.is_invalid(), raw == [0xff, 0xff]);
    }
    assert_eq!(
        DPTVersion::try_new(KnxVersion::invalid())
            .expect("value should be present")
            .as_bytes(),
        [0xff, 0xff]
    );
}

#[test]
fn version_decodes_every_wire_value_without_losing_bits() {
    for raw in 0..=u16::MAX {
        let bytes = raw.to_be_bytes();
        let typed = DPTVersion::decode(&bytes).expect("DPTVersion::decode(&bytes) should succeed");
        let value = typed.value();
        assert_eq!(value.magic_number, (raw >> 11) as u8);
        assert_eq!(value.version_number, ((raw >> 6) & 31) as u8);
        assert_eq!(value.revision_number, (raw & 63) as u8);
        let view = DptType::Version
            .decode_ref(&bytes)
            .expect("DptType::Version.decode_ref(&bytes) should succeed");
        assert_eq!(view.raw().as_ptr(), bytes.as_ptr());
        assert_eq!(DptPayload::from_view(view), DptPayload::Version(value));
        assert_eq!(view.formatted(DptType::Version), value.to_string());
        assert_eq!(
            DptType::Version
                .encode(&DptPayload::from_view(view))
                .expect("value should be present"),
            bytes
        );
        assert_eq!(view.as_f64(), None);
        assert_eq!(view.as_bool(), None);
    }
}

#[test]
fn version_rejects_malformed_values_and_registers_typed_writes() {
    for value in [
        KnxVersion {
            magic_number: 32,
            version_number: 0,
            revision_number: 0,
        },
        KnxVersion {
            magic_number: 0,
            version_number: 32,
            revision_number: 0,
        },
        KnxVersion {
            magic_number: 0,
            version_number: 0,
            revision_number: 64,
        },
        KnxVersion {
            magic_number: 255,
            version_number: 255,
            revision_number: 255,
        },
    ] {
        assert!(DPTVersion::try_new(value).is_err());
        assert!(
            DptType::Version
                .encode(&DptPayload::Version(value))
                .is_err()
        );
        assert!(
            Telegram::group_write_value::<DPTVersion>(
                RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
                value
            )
            .is_err()
        );
    }
    for input in [
        "", "1", "1.2", "1.2.3.4", "1..3", "-1.2.3", "1.2.256", "32.0.0", "0.32.0", "0.0.64",
        "1.2.a",
    ] {
        assert!(DptType::Version.parse(input).is_err());
    }
    for bytes in [&[][..], &[0][..], &[0; 3][..]] {
        assert!(DPTVersion::from_bytes(bytes).is_err());
        assert!(DptType::Version.decode_ref(bytes).is_err());
    }
    assert!(
        DptType::Version
            .encode(&DptPayload::UnsignedInt(1))
            .is_err()
    );
    assert_eq!("217.001".parse::<DptType>().ok(), Some(DptType::Version));
    assert_eq!(
        DPTVersion::dpt_type().expect("DPTVersion::dpt_type() should succeed"),
        DptType::Version
    );
    assert_eq!(
        DptType::from_value_type("version")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("datapoint operation should succeed"),
        "217.001"
    );
    assert_eq!(
        "217.001"
            .parse::<DptType>()
            .expect("datapoint operation should succeed")
            .byte_length(),
        2
    );
    let decoded = DPTVersion::decode(&[0x08, 0x83]).expect("datapoint operation should succeed");
    let typed = &decoded;
    assert_eq!(
        typed.encode().expect("datapoint operation should succeed"),
        [0x08, 0x83]
    );
    let address =
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed");
    let telegram = Telegram::group_write_value::<DPTVersion>(address, "1.2.3")
        .expect("Telegram::group_write_value::<DPTVersion>(addre... should succeed");
    assert_eq!(telegram.payload, [0x08, 0x83]);
    assert!(!telegram.compact_payload);
    assert_eq!(
        GroupValueService::Write(telegram.payload)
            .encode_with_payload_encoding(knust::protocol::PayloadEncoding::Separate),
        [0x80, 0x08, 0x83]
    );
}
