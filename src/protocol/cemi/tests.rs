use super::*;
use proptest::prelude::*;

#[test]
fn frame_hex_formats_borrowed_bytes() {
    assert_eq!(FrameHex(&[]).to_string(), "");
    assert_eq!(FrameHex(&[0x01, 0xab, 0xff]).to_string(), "01 AB FF");
}

#[test]
fn property_header_try_from_uses_wire_decoder() {
    let bytes = [0, 1, 2, 3, 0x10, 4];
    let decoded = CemiPropertyInfo::try_from(bytes.as_slice())
        .expect("CemiPropertyInfo::try_from(bytes.as_slice()) should succeed");
    assert_eq!(
        decoded.encode().expect("decoded.encode() should succeed"),
        bytes
    );
    assert!(CemiPropertyInfo::try_from(&bytes[..5]).is_err());
    assert!(CemiPropertyInfoIndication::try_from(&bytes[..]).is_err());
}

#[test]
fn cemi_try_from_matches_parser_for_valid_and_invalid_bytes() {
    let data = [0x11, 0x00, 0xbc, 0xe0, 0x12, 0x34, 0x56, 0x78, 0x00];
    let parsed = CemiFrame::parse(&data).expect("CemiFrame::parse(&data) should succeed");
    assert_eq!(
        CemiFrame::try_from(data.as_slice()).expect("test value should be available"),
        parsed
    );
    assert!(CemiFrame::try_from(&data[..1]).is_err());
}

#[test]
fn message_code_byte_conversions_accept_only_known_codes() {
    let known = [
        0x11, 0x2e, 0x29, 0x2b, 0x10, 0x2d, 0x2f, 0xfc, 0xfb, 0xf6, 0xf5, 0xf7,
    ];
    for byte in u8::MIN..=u8::MAX {
        match MessageCode::try_from(byte) {
            Ok(code) => {
                assert!(known.contains(&byte));
                assert_eq!(u8::from(code), byte);
            }
            Err(_) => assert!(!known.contains(&byte)),
        }
    }
}

/// Generate a valid `MessageCode` for property testing
fn arb_message_code() -> impl Strategy<Value = MessageCode> {
    prop_oneof![
        Just(MessageCode::LDataReq),
        Just(MessageCode::LDataCon),
        Just(MessageCode::LDataInd),
        Just(MessageCode::LBusmonInd),
        Just(MessageCode::LRawReq),
        Just(MessageCode::LRawInd),
        Just(MessageCode::LRawCon),
        Just(MessageCode::MPropReadReq),
        Just(MessageCode::MPropReadCon),
        Just(MessageCode::MPropWriteReq),
        Just(MessageCode::MPropWriteCon),
    ]
}

/// Generate a valid `AdditionalInfo` for property testing
fn arb_additional_info() -> impl Strategy<Value = AdditionalInfo> {
    (
        any::<u8>(),
        // Limit additional info data to reasonable sizes (max 50 bytes per field)
        // to ensure total additional info length fits in u8
        prop::collection::vec(any::<u8>(), 0..=50),
    )
        .prop_map(|(info_type, data)| AdditionalInfo { info_type, data })
}

/// Generate a valid `IndividualAddress` for property testing
fn arb_individual_address() -> impl Strategy<Value = IndividualAddress> {
    any::<u16>().prop_map(IndividualAddress::from_raw)
}

/// Generate a valid `RawGroupAddress` for property testing
fn arb_group_address() -> impl Strategy<Value = RawGroupAddress> {
    (
        0u8..=RawGroupAddress::MAX_MAIN,
        0u8..=RawGroupAddress::MAX_MIDDLE,
        0u8..=RawGroupAddress::MAX_SUB,
    )
        .prop_map(|(main, middle, sub)| {
            RawGroupAddress::new(MainGroup::new(main), MiddleGroup::new(middle), sub)
        })
}

/// Generate a valid Address for property testing
fn arb_address() -> impl Strategy<Value = Address> {
    prop_oneof![
        arb_individual_address().prop_map(Address::Individual),
        arb_group_address().prop_map(Address::Group),
    ]
}

/// Generate a valid `CemiFrame` for property testing
fn arb_cemi_frame() -> impl Strategy<Value = CemiFrame> {
    (
        arb_message_code(),
        // Limit to 2 additional info fields to ensure total length fits in u8
        prop::collection::vec(arb_additional_info(), 0..=2),
        arb_individual_address(),
        arb_address(),
        any::<u8>(),
        prop::collection::vec(any::<u8>(), 0..=254),
    )
        .prop_map(
            |(message_code, additional_info, source_addr, dest_addr, tpci, apci_data)| {
                // Ensure data_length matches actual data
                let actual_data_length = apci_data.len() as u8;

                let destination_address_type = match dest_addr {
                    Address::Group(_) => AddressType::Group,
                    Address::Individual(_) => AddressType::Individual,
                };

                let control_field = ControlField {
                    frame_type: if actual_data_length > 14 {
                        FrameType::Extended
                    } else {
                        FrameType::Standard
                    },
                    repeat: false,
                    system_broadcast: false,
                    priority: Priority::System,
                    ack_request: false,
                    confirm: false,
                    destination_address_type,
                    hop_count: 0,
                };
                let extended_control_field =
                    (actual_data_length > 14).then_some(ExtendedControlField {
                        destination_address_type,
                        hop_count: 0,
                        extended_frame_format: 0,
                    });

                // Ensure TPCI is consistent with data_length
                let (final_tpci, final_apci_data) = if actual_data_length == 0 {
                    (0, Vec::new())
                } else {
                    (tpci, apci_data)
                };

                CemiFrame {
                    message_code,
                    additional_info,
                    control_field,
                    extended_control_field,
                    source_addr,
                    dest_addr,
                    data_length: actual_data_length,
                    tpci: final_tpci,
                    apci_data: final_apci_data,
                }
            },
        )
}

/// For any valid telegram, serializing then deserializing should produce an equivalent telegram.
/// This ensures that our CEMI frame parsing and serialization implementations are consistent
/// and preserve all frame information correctly.
#[test]
fn property_cemi_frame_round_trip() {
    proptest!(|(frame in arb_cemi_frame())| {
        let serialized = frame.serialize()?;
        let parsed = CemiFrame::parse(&serialized)?;
        prop_assert_eq!(frame, parsed);
    });
}

/// For any invalid or malformed input data, processing should handle errors gracefully
/// without panics or memory corruption. This ensures our parsing is robust against
/// malicious or corrupted network data.
#[test]
fn property_memory_safety_under_invalid_input() {
    proptest!(|(data in prop::collection::vec(any::<u8>(), 0..1000))| {
        if let Ok(frame) = CemiFrame::parse(&data)
            && let Ok(serialized) = frame.serialize()
        {
            let _ = CemiFrame::parse(&serialized);
        }
    });
}

#[test]
fn test_message_code_conversion() {
    // Test all message codes round trip correctly
    let codes = [
        MessageCode::LDataReq,
        MessageCode::LDataCon,
        MessageCode::LDataInd,
        MessageCode::LBusmonInd,
        MessageCode::LRawReq,
        MessageCode::LRawInd,
        MessageCode::LRawCon,
        MessageCode::MPropReadReq,
        MessageCode::MPropReadCon,
        MessageCode::MPropWriteReq,
        MessageCode::MPropWriteCon,
        MessageCode::MPropInfoInd,
    ];

    for code in &codes {
        let byte = code.to_u8();
        let parsed = MessageCode::from_u8(byte).expect("MessageCode::from_u8(byte) should succeed");
        assert_eq!(*code, parsed);
    }

    // Test invalid message code
    assert!(MessageCode::from_u8(0xFF).is_err());
}

#[test]
fn property_info_indication_round_trips_its_cemi_payload() {
    let frame = CemiFrame::new(
        MessageCode::MPropInfoInd,
        IndividualAddress::new(1, 1, 1),
        Address::Individual(IndividualAddress::new(1, 1, 2)),
        vec![0x01, 0x02, 0x03],
    );
    let wire = frame.serialize().expect("frame.serialize() should succeed");
    assert_eq!(wire[0], 0xF7);
    assert_eq!(
        CemiFrame::parse(&wire).expect("CemiFrame::parse(&wire) should succeed"),
        frame
    );
}

#[test]
fn property_read_and_write_messages_match_wire_vectors() {
    let property = CemiPropertyInfo {
        object_type: 0x0029,
        object_instance: 1,
        property_id: 9,
        number_of_elements: 2,
        start_index: 3,
    };
    let read = CemiPropertyReadRequest { property };
    let read_wire = read.encode().expect("read.encode() should succeed");
    assert_eq!(read_wire, [0xFC, 0x00, 0x29, 1, 9, 0x20, 3]);
    assert_eq!(
        CemiPropertyReadRequest::decode(&read_wire)
            .expect("CemiPropertyReadRequest::decode(&read_wire) should succeed"),
        read
    );

    let read_response = CemiPropertyReadResponse {
        property,
        data: vec![0xAA, 0xBB],
        error_code: None,
    };
    let read_response_wire = read_response
        .encode()
        .expect("read_response.encode() should succeed");
    assert_eq!(
        read_response_wire,
        [0xFB, 0x00, 0x29, 1, 9, 0x20, 3, 0xAA, 0xBB]
    );
    assert_eq!(
        CemiPropertyReadResponse::decode(&read_response_wire)
            .expect("CemiPropertyReadResponse::decode(&read_response... should succeed"),
        read_response
    );

    let write = CemiPropertyWriteRequest {
        property,
        data: vec![0xAA, 0xBB],
    };
    let write_wire = write.encode().expect("write.encode() should succeed");
    assert_eq!(write_wire, [0xF6, 0x00, 0x29, 1, 9, 0x20, 3, 0xAA, 0xBB]);
    assert_eq!(
        CemiPropertyWriteRequest::decode(&write_wire)
            .expect("CemiPropertyWriteRequest::decode(&write_wire) should succeed"),
        write
    );

    let write_response = CemiPropertyWriteResponse {
        property,
        error_code: None,
    };
    let write_response_wire = write_response
        .encode()
        .expect("write_response.encode() should succeed");
    assert_eq!(write_response_wire, [0xF5, 0x00, 0x29, 1, 9, 0x20, 3]);
    assert_eq!(
        CemiPropertyWriteResponse::decode(&write_response_wire)
            .expect("CemiPropertyWriteResponse::decode(&write_respon... should succeed"),
        write_response
    );
}

#[test]
fn property_read_error_and_invalid_ranges_are_distinguished() {
    let error = CemiPropertyReadResponse {
        property: CemiPropertyInfo {
            object_type: 0x0029,
            object_instance: 1,
            property_id: 9,
            number_of_elements: 0,
            start_index: 0,
        },
        data: Vec::new(),
        error_code: Some(0x0B),
    };
    let wire = error.encode().expect("error.encode() should succeed");
    assert_eq!(wire, [0xFB, 0x00, 0x29, 1, 9, 0, 0, 0x0B]);
    assert_eq!(
        CemiPropertyReadResponse::decode(&wire)
            .expect("CemiPropertyReadResponse::decode(&wire) should succeed"),
        error
    );

    let mut invalid = error.property;
    invalid.number_of_elements = 16;
    assert!(invalid.encode().is_err());
    invalid.number_of_elements = 1;
    invalid.start_index = 4096;
    assert!(invalid.encode().is_err());
    assert!(CemiPropertyReadResponse::decode(&wire[..7]).is_err());
}

#[test]
fn property_info_indication_decodes_knx_property_fields() {
    let wire = [
        0xF7, 0x00, 0x00, 0x01, 0x36, 0x10, 0x01, 0x00, 0xC5, 0, 0, 0, 0,
    ];
    let indication = CemiPropertyInfoIndication::parse(&wire)
        .expect("CemiPropertyInfoIndication::parse(&wire) should succeed");

    assert_eq!(indication.object_type, 0);
    assert_eq!(indication.object_instance, 1);
    assert_eq!(indication.property_id, 0x36);
    assert_eq!(indication.element_count, 1);
    assert_eq!(indication.start_index, 1);
    assert_eq!(indication.data, [0x00, 0xC5, 0, 0, 0, 0]);
    assert_eq!(
        indication
            .serialize()
            .expect("indication.serialize() should succeed"),
        wire
    );

    assert!(CemiPropertyInfoIndication::parse(&wire[1..]).is_err());
    assert!(CemiPropertyInfoIndication::parse(&wire[..6]).is_err());

    let mut invalid = indication;
    invalid.element_count = 16;
    assert!(invalid.serialize().is_err());
}

#[test]
fn cemi_and_telegram_share_all_four_wire_priorities() {
    use crate::protocol::Telegram;

    for (bits, priority) in [
        (0, Priority::System),
        (1, Priority::Normal),
        (2, Priority::Urgent),
        (3, Priority::Low),
    ] {
        let mut telegram = Telegram::group_write(
            "1/2/3".parse().expect("\"1/2/3\".parse() should succeed"),
            vec![1],
        );
        telegram.source = IndividualAddress::new(1, 1, 1);
        telegram.priority = priority;
        for service in [MessageCode::LDataReq, MessageCode::LDataInd] {
            let wire = CemiFrame::from_telegram(&telegram, service)
                .serialize()
                .expect("CemiFrame::from_telegram(&telegram, service) .s... should succeed");
            assert_eq!((wire[2] >> 2) & 3, bits);
            let received = CemiFrame::parse(&wire).expect("CemiFrame::parse(&wire) should succeed");
            assert_eq!(received.control_field.priority, priority);
            assert_eq!(
                Telegram::from_cemi_frame(received)
                    .expect("Telegram::from_cemi_frame(received) should succeed")
                    .priority,
                priority
            );
        }
    }
}

#[test]
fn test_control_field_conversion() {
    let control_field = ControlField {
        frame_type: FrameType::Standard,
        repeat: true,
        system_broadcast: false,
        priority: Priority::Urgent,
        ack_request: true,
        confirm: false,
        destination_address_type: AddressType::Group,
        hop_count: 5,
    };

    let byte = control_field.to_u8();
    let parsed = ControlField::from_u8(byte);

    assert_eq!(control_field.frame_type, parsed.frame_type);
    assert_eq!(control_field.repeat, parsed.repeat);
    assert_eq!(control_field.system_broadcast, parsed.system_broadcast);
    assert_eq!(control_field.priority, parsed.priority);
    assert_eq!(control_field.ack_request, parsed.ack_request);
    assert_eq!(control_field.confirm, parsed.confirm);
}

#[test]
fn test_extended_control_field_conversion() {
    let ext_control_field = ExtendedControlField {
        destination_address_type: AddressType::Group,
        hop_count: 7,
        extended_frame_format: 15,
    };

    let byte = ext_control_field.to_u8();
    let parsed = ExtendedControlField::from_u8(byte);

    assert_eq!(ext_control_field, parsed);
}

#[test]
fn test_cemi_frame_creation() {
    let source = IndividualAddress::new(1, 2, 3);
    let dest = Address::Group(RawGroupAddress::try_from_raw(0x1234).expect("Valid test address"));
    let data = vec![0x01, 0x02, 0x03];

    let frame = CemiFrame::new(MessageCode::LDataReq, source, dest, data.clone());

    assert_eq!(frame.message_code, MessageCode::LDataReq);
    assert_eq!(frame.source_addr, source);
    assert_eq!(frame.dest_addr, dest);
    assert_eq!(frame.apci_data, data);
    assert_eq!(frame.data_length, 3);
    assert_eq!(
        frame.control_field.destination_address_type,
        AddressType::Group
    );
}

#[test]
fn test_empty_frame_parsing() {
    let result = CemiFrame::parse(&[]);
    assert!(result.is_err());

    let result = CemiFrame::parse(&[0x11]); // Only message code
    assert!(result.is_err());
}

#[test]
fn test_minimal_valid_frame() {
    // Create minimal valid CEMI frame (standard frame)
    // Format: message_code, add_info_len, ctrl1, ctrl2, src_hi, src_lo, dst_hi, dst_lo, data_len, tpci
    let data = vec![
        0x11, // L_Data.req
        0x00, // No additional info
        0xBC, // Control byte 1: Standard frame (0x80), repeat (0x20), system broadcast (0x10), normal priority (0x0C)
        0xE0, // Control byte 2: Group address (0x80), hop count 6 (0x60)
        0x12, 0x34, // Source address
        0x56, 0x78, // Destination address
        0x00, // Data length
    ];

    let frame = CemiFrame::parse(&data).expect("CemiFrame::parse(&data) should succeed");
    assert_eq!(frame.message_code, MessageCode::LDataReq);
    assert_eq!(frame.source_addr.raw(), 0x1234);
    assert_eq!(frame.data_length, 0);
    assert_eq!(frame.tpci, 0x00);
    assert_eq!(frame.apci_data, [] as [u8; 0]);
    assert_eq!(frame.control_field.frame_type, FrameType::Standard);
    // Standard frames don't have extended control field in the new parsing
    // The destination address type comes from the 2-byte control field
}

#[test]
fn rejects_trailing_bytes_after_declared_payload() {
    let data = [0x11, 0x00, 0xBC, 0xE0, 0x12, 0x34, 0x56, 0x78, 0x00, 0xAA];
    assert!(CemiFrame::parse(&data).is_err());
}

#[test]
fn rejects_hop_count_outside_ctrl2_field_range() {
    let mut frame = CemiFrame::parse(&[0x11, 0x00, 0xBC, 0xE0, 0x12, 0x34, 0x56, 0x78, 0x00])
        .expect("CemiFrame::parse(&[0x11, 0x00, 0xBC, 0xE0, 0x12... should succeed");
    frame.control_field.hop_count = 8;
    assert!(frame.serialize().is_err());
}

#[test]
fn preserves_individual_control_tpci_with_zero_npdu_length() {
    for message_code in [
        MessageCode::LDataReq,
        MessageCode::LDataInd,
        MessageCode::LDataCon,
    ] {
        for tpci in [0x80, 0x81, 0xC2, 0xC3, 0xFE, 0xFF] {
            let wire = [
                message_code.to_u8(),
                0x00,
                0xBC,
                0xE0,
                0x12,
                0x34,
                0x56,
                0x78,
                0x00,
                tpci,
            ];
            let frame = CemiFrame::parse(&wire).expect("CemiFrame::parse(&wire) should succeed");
            assert_eq!(frame.tpci, tpci);
            assert_eq!(
                frame.serialize().expect("frame.serialize() should succeed"),
                wire
            );
        }
    }
}

#[test]
fn rejects_apdu_length_mismatch_and_u8_overflow() {
    let source = IndividualAddress::new(1, 1, 1);
    let destination = Address::Group(
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed"),
    );
    let mut mismatched = CemiFrame::new(MessageCode::LDataReq, source, destination, vec![0x00]);
    mismatched.data_length = 2;
    assert!(mismatched.serialize().is_err());

    let oversized = CemiFrame::new(MessageCode::LDataReq, source, destination, vec![0; 256]);
    assert!(oversized.serialize().is_err());
}

#[test]
fn extended_frame_uses_two_control_octets() {
    for length in [14, 15, 254] {
        let mut wire = vec![
            0x11,
            0,
            if length > 14 { 0x3c } else { 0xbc },
            0xe0,
            0x12,
            0x34,
            0x56,
            0x78,
            length,
            0,
        ];
        wire.extend(vec![0x81; usize::from(length)]);
        let frame = CemiFrame::parse(&wire).expect("CemiFrame::parse(&wire) should succeed");
        assert_eq!(frame.source_addr.raw(), 0x1234);
        assert_eq!(
            frame.dest_addr,
            Address::Group(
                RawGroupAddress::try_from_raw(0x5678)
                    .expect("RawGroupAddress::try_from_raw(0x5678) should succeed")
            )
        );
        assert_eq!(frame.apci_data.len(), usize::from(length));
        assert_eq!(
            frame.serialize().expect("frame.serialize() should succeed"),
            wire
        );
        let mut frame = frame;
        frame.control_field.frame_type = FrameType::Standard;
        assert_eq!(
            frame.serialize().expect("frame.serialize() should succeed"),
            wire
        );
    }
}

#[test]
fn rejects_nonstandard_extended_frame_formats() {
    for format in 1..=15 {
        let wire = [0x11, 0, 0x3c, 0xe0 | format, 0x12, 0x34, 0x56, 0x78, 0];
        assert!(CemiFrame::parse(&wire).is_err());
    }
}

#[test]
fn test_frame_with_additional_info() {
    // Create frame with additional info
    // Format: message_code, add_info_len, [add_info...], ctrl1, ctrl2, src_hi, src_lo, dst_hi, dst_lo, data_len, tpci, [apci_data...]
    let data = vec![
        0x11, // L_Data.req
        0x04, // Additional info length: 4 bytes
        0x01, 0x02, 0xAA, 0xBB, // Additional info: type=1, len=2, data=[0xAA, 0xBB]
        0xBC, // Control byte 1: Standard frame
        0xE0, // Control byte 2: Group address, hop count 6
        0x12, 0x34, // Source address
        0x56, 0x78, // Destination address
        0x01, // Data length
        0x00, 0x81, // TPCI + APCI/data
    ];

    let frame = CemiFrame::parse(&data).expect("CemiFrame::parse(&data) should succeed");
    assert_eq!(frame.additional_info.len(), 1);
    assert_eq!(frame.additional_info[0].info_type, 0x01);
    assert_eq!(frame.additional_info[0].data, vec![0xAA, 0xBB]);
    assert_eq!(frame.data_length, 1);
    assert_eq!(frame.apci_data, vec![0x81]);
}

#[test]
fn additional_info_must_fit_the_wire_length() {
    let wire = [0x11, 0x00, 0xbc, 0xe0, 0x12, 0x34, 0x56, 0x78, 0x00];
    let mut frame = CemiFrame::parse(&wire).expect("CemiFrame::parse(&wire) should succeed");
    frame.additional_info = vec![AdditionalInfo::new(1, vec![0xaa; 253])];
    let encoded = frame.serialize().expect("frame.serialize() should succeed");
    assert_eq!(encoded[1], u8::MAX);
    assert_eq!(
        CemiFrame::parse(&encoded)
            .expect("CemiFrame::parse(&encoded) should succeed")
            .additional_info,
        frame.additional_info
    );

    frame.additional_info[0].data.push(0xaa);
    assert!(frame.serialize().is_err());

    frame.additional_info = vec![
        AdditionalInfo::new(1, vec![0xaa; 127]),
        AdditionalInfo::new(2, vec![0xbb; 127]),
    ];
    assert!(frame.serialize().is_err());
}
