use super::{
    AuthorizeRequest, AuthorizeResponse, DeviceDescriptorRead, DeviceDescriptorResponse,
    FunctionPropertyCommand, FunctionPropertyExtCommand, FunctionPropertyExtStateRead,
    FunctionPropertyExtStateResponse, FunctionPropertyService, FunctionPropertyStateRead,
    FunctionPropertyStateResponse, IndividualAddressSerialRead, IndividualAddressSerialResponse,
    IndividualAddressSerialWrite, MemoryRead, MemoryResponse, MemoryWrite, PropertyDescriptionRead,
    PropertyDescriptionResponse, PropertyValueRead, PropertyValueResponse, PropertyValueWrite,
    RestartMasterReset, RestartMasterResetResponse, UserMemoryRead, UserMemoryResponse,
    UserMemoryWrite,
};

#[test]
fn authorize_request_debug_redacts_key() {
    let request = AuthorizeRequest { key: 0x1234_5678 };
    assert_eq!(
        format!("{request:?}"),
        "AuthorizeRequest { key: \"[REDACTED]\" }"
    );
}

#[test]
fn byte_conversions_decode_management_services_and_reject_invalid_data() {
    let memory = MemoryRead {
        address: 0x1234,
        count: 3,
    };
    let memory_bytes = memory.encode().expect("memory.encode() should succeed");
    assert_eq!(
        MemoryRead::try_from(memory_bytes.as_slice()).expect("test value should be available"),
        memory
    );
    assert!(MemoryRead::try_from(&memory_bytes[..2]).is_err());

    let authorization = AuthorizeRequest { key: 0x1234_5678 };
    let authorization_bytes = authorization.encode();
    assert_eq!(
        AuthorizeRequest::try_from(authorization_bytes.as_slice())
            .expect("test value should be available"),
        authorization
    );
    assert!(AuthorizeRequest::try_from(&authorization_bytes[..2]).is_err());

    let command = FunctionPropertyCommand {
        object_index: 2,
        property_id: 7,
        data: vec![0xaa],
    };
    let command_bytes = command.encode();
    assert_eq!(
        FunctionPropertyCommand::try_from(command_bytes.as_slice())
            .expect("test value should be available"),
        command
    );
    assert!(FunctionPropertyService::try_from(&command_bytes[..1]).is_err());
}

#[test]
fn function_property_service_dispatches_all_six_apci_codes() {
    for (apdu, expected) in [
        (&[0x02, 0xC7, 1, 2][..], 0),
        (&[0x02, 0xC8, 1, 2][..], 1),
        (&[0x02, 0xC9, 1, 2][..], 2),
        (&[0x01, 0xD4, 0, 1, 0, 0, 2][..], 3),
        (&[0x01, 0xD5, 0, 1, 0, 0, 2][..], 4),
        (&[0x01, 0xD6, 0, 1, 0, 0, 2, 0x42][..], 5),
    ] {
        let service = FunctionPropertyService::decode(apdu)
            .expect("FunctionPropertyService::decode(apdu) should succeed");
        let actual = match service {
            FunctionPropertyService::Command(_) => 0,
            FunctionPropertyService::StateRead(_) => 1,
            FunctionPropertyService::StateResponse(_) => 2,
            FunctionPropertyService::ExtCommand(_) => 3,
            FunctionPropertyService::ExtStateRead(_) => 4,
            FunctionPropertyService::ExtStateResponse(_) => 5,
        };
        assert_eq!(actual, expected);
    }
    assert!(FunctionPropertyService::decode(&[]).is_err());
    assert!(FunctionPropertyService::decode(&[0x01, 0xD7]).is_err());
}

#[test]
fn function_property_request_codecs_round_trip_standard_and_extended_services() {
    let command = FunctionPropertyCommand {
        object_index: 2,
        property_id: 7,
        data: vec![0xAA],
    };
    assert_eq!(command.encode(), [0x02, 0xC7, 2, 7, 0xAA]);
    assert_eq!(
        FunctionPropertyCommand::decode(&command.encode()).expect("test value should be available"),
        command
    );

    let read = FunctionPropertyStateRead {
        object_index: 2,
        property_id: 7,
        data: vec![0xBB],
    };
    assert_eq!(read.encode(), [0x02, 0xC8, 2, 7, 0xBB]);
    assert_eq!(
        FunctionPropertyStateRead::decode(&read.encode()).expect("test value should be available"),
        read
    );

    let command = FunctionPropertyExtCommand {
        interface_object_type: 0x1234,
        object_instance: 0xABC,
        property_id: 0xDEF,
        data: vec![0x55],
    };
    assert_eq!(
        command.encode().expect("command.encode() should succeed"),
        [0x01, 0xD4, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x55]
    );
    assert_eq!(
        FunctionPropertyExtCommand::decode(
            &command.encode().expect("command.encode() should succeed")
        )
        .expect("test value should be available"),
        command
    );

    let read = FunctionPropertyExtStateRead {
        interface_object_type: 0x1234,
        object_instance: 0xABC,
        property_id: 0xDEF,
        data: vec![0x66],
    };
    assert_eq!(
        read.encode().expect("read.encode() should succeed"),
        [0x01, 0xD5, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x66]
    );
    assert_eq!(
        FunctionPropertyExtStateRead::decode(&read.encode().expect("read.encode() should succeed"))
            .expect("test value should be available"),
        read
    );

    assert!(FunctionPropertyCommand::decode(&[0x02, 0xC7, 1]).is_err());
    assert!(FunctionPropertyStateRead::decode(&[0x02, 0xC7, 1, 2]).is_err());
    assert!(FunctionPropertyExtCommand::decode(&[0x01, 0xD4, 1, 2, 3, 4]).is_err());
    assert!(FunctionPropertyExtStateRead::decode(&[0x01, 0xD4, 1, 2, 3, 4, 5]).is_err());
}

#[test]
fn function_property_state_response_distinguishes_missing_and_zero_return_codes() {
    let negative = FunctionPropertyStateResponse {
        object_index: 2,
        property_id: 7,
        return_code: None,
        data: vec![],
    };
    assert_eq!(
        negative.encode().expect("negative.encode() should succeed"),
        [0x02, 0xC9, 2, 7]
    );
    assert_eq!(
        FunctionPropertyStateResponse::decode(
            &negative.encode().expect("negative.encode() should succeed")
        )
        .expect("test value should be available"),
        negative
    );

    let success = FunctionPropertyStateResponse {
        return_code: Some(0),
        data: vec![0xAA],
        ..negative
    };
    assert_eq!(
        success.encode().expect("success.encode() should succeed"),
        [0x02, 0xC9, 2, 7, 0, 0xAA]
    );
    assert_eq!(
        FunctionPropertyStateResponse::decode(
            &success.encode().expect("success.encode() should succeed")
        )
        .expect("test value should be available"),
        success
    );
    assert!(
        FunctionPropertyStateResponse {
            return_code: None,
            data: vec![1],
            ..success
        }
        .encode()
        .is_err()
    );
    assert!(FunctionPropertyStateResponse::decode(&[0x02, 0xC9, 1]).is_err());
    assert!(FunctionPropertyStateResponse::decode(&[0x02, 0xC8, 1, 2]).is_err());
}

#[test]
fn function_property_ext_response_preserves_unknown_codes_and_checks_header() {
    let response = FunctionPropertyExtStateResponse {
        interface_object_type: 0x1234,
        object_instance: 0xABC,
        property_id: 0xDEF,
        return_code: 0x42,
        data: vec![0x10, 0x20],
    };
    let encoded = response.encode().expect("response.encode() should succeed");
    assert_eq!(
        encoded,
        [0x01, 0xD6, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x42, 0x10, 0x20]
    );
    assert_eq!(
        FunctionPropertyExtStateResponse::decode(&encoded)
            .expect("FunctionPropertyExtStateResponse::decode(&encoded) should succeed"),
        response
    );
    assert!(FunctionPropertyExtStateResponse::decode(&[0x01, 0xD6, 0, 1, 2, 3, 4]).is_err());
    assert!(
        FunctionPropertyExtStateResponse {
            object_instance: 0x1000,
            ..response
        }
        .encode()
        .is_err()
    );
}

#[test]
fn device_descriptor_read_encodes_to_apci_0x0300() {
    assert_eq!(
        DeviceDescriptorRead { descriptor: 0 }.encode(),
        vec![0x03, 0x00]
    );
    assert_eq!(
        DeviceDescriptorRead { descriptor: 0x3F }.encode(),
        vec![0x03, 0x3F]
    );
}

#[test]
fn device_descriptor_read_masks_descriptor_to_six_bits() {
    assert_eq!(
        DeviceDescriptorRead { descriptor: 0xFF }.encode(),
        vec![0x03, 0x3F]
    );
}

#[test]
fn device_descriptor_response_round_trip() {
    let response = DeviceDescriptorResponse {
        descriptor: 0,
        data: vec![0x07, 0xB0],
    };
    let encoded = response.encode();
    assert_eq!(encoded, vec![0x03, 0x40, 0x07, 0xB0]);
    assert_eq!(
        DeviceDescriptorResponse::decode(&encoded)
            .expect("DeviceDescriptorResponse::decode(&encoded) should succeed"),
        response
    );
}

#[test]
fn device_descriptor_response_decodes_known_bytes() {
    let decoded = DeviceDescriptorResponse::decode(&[0x03, 0x40, 0x07, 0xB0])
        .expect("DeviceDescriptorResponse::decode(&[0x03, 0x40, ... should succeed");
    assert_eq!(decoded.descriptor, 0);
    assert_eq!(decoded.data, vec![0x07, 0xB0]);
}

#[test]
fn device_descriptor_response_preserves_descriptor_bits() {
    let decoded = DeviceDescriptorResponse::decode(&[0x03, 0x42])
        .expect("DeviceDescriptorResponse::decode(&[0x03, 0x42]) should succeed");
    assert_eq!(decoded.descriptor, 0x02);
    assert_eq!(decoded.data, [] as [u8; 0]);
}

#[test]
fn device_descriptor_response_rejects_non_0x0340_pattern() {
    assert!(DeviceDescriptorResponse::decode(&[0x03, 0x00]).is_err());
    assert!(DeviceDescriptorResponse::decode(&[0x00, 0x40]).is_err());
}

#[test]
fn device_descriptor_response_rejects_short_input() {
    assert!(DeviceDescriptorResponse::decode(&[]).is_err());
    assert!(DeviceDescriptorResponse::decode(&[0x03]).is_err());
}

#[test]
fn property_description_response_round_trip_and_accessors() {
    let response = PropertyDescriptionResponse {
        object_index: 1,
        property_id: 2,
        property_index: 3,
        type_: 0xB5,
        max_count: 0x123,
        access: 0xA7,
    };
    let encoded = response.encode();
    assert_eq!(encoded, [0x03, 0xD9, 1, 2, 3, 0xB5, 0x01, 0x23, 0xA7]);
    assert_eq!(
        PropertyDescriptionResponse::decode(&encoded)
            .expect("PropertyDescriptionResponse::decode(&encoded) should succeed"),
        response
    );
    assert!(response.writable());
    assert_eq!(response.pdt(), 0x35);
    assert_eq!(response.read_level(), 0x0A);
    assert_eq!(response.write_level(), 0x07);
}

#[test]
fn property_description_response_masks_count_and_preserves_unknown_pdt() {
    let encoded = [0x03, 0xD9, 0, 1, 2, 0xFF, 0xF1, 0x23, 0x4D];
    let decoded = PropertyDescriptionResponse::decode(&encoded)
        .expect("PropertyDescriptionResponse::decode(&encoded) should succeed");
    assert_eq!(decoded.max_count, 0x0123);
    assert_eq!(decoded.pdt(), 0x3F);
    assert_eq!(decoded.type_, 0xFF);
    assert_eq!(
        decoded.encode(),
        [0x03, 0xD9, 0, 1, 2, 0xFF, 0x01, 0x23, 0x4D]
    );
}

#[test]
fn property_description_response_rejects_wrong_service_and_length() {
    assert!(PropertyDescriptionResponse::decode(&[0x03, 0xD8, 0, 1, 2, 3, 0, 1, 0]).is_err());
    assert!(PropertyDescriptionResponse::decode(&[0x03, 0xD9]).is_err());
    assert!(PropertyDescriptionResponse::decode(&[0x03, 0xD9, 0, 1, 2, 3, 0, 1, 0, 0]).is_err());
}

#[test]
fn property_description_read_round_trip_and_validation() {
    let read = PropertyDescriptionRead {
        object_index: 1,
        property_id: 2,
        property_index: 3,
    };
    let encoded = read.encode();
    assert_eq!(encoded, [0x03, 0xD8, 1, 2, 3]);
    assert_eq!(
        PropertyDescriptionRead::decode(&encoded)
            .expect("PropertyDescriptionRead::decode(&encoded) should succeed"),
        read
    );
    assert!(PropertyDescriptionRead::decode(&[0x03, 0xD9, 1, 2, 3]).is_err());
    assert!(PropertyDescriptionRead::decode(&[0x03, 0xD8, 1, 2]).is_err());
    assert!(PropertyDescriptionRead::decode(&[0x03, 0xD8, 1, 2, 3, 4]).is_err());
}

#[test]
fn property_value_read_encodes_count_and_full_12_bit_index() {
    let read = PropertyValueRead {
        object_index: 1,
        property_id: 2,
        count: 15,
        start_index: 0x0FFF,
    };
    let encoded = read.encode().expect("read.encode() should succeed");
    assert_eq!(encoded, [0x03, 0xD5, 1, 2, 0xFF, 0xFF]);
    assert_eq!(
        PropertyValueRead::decode(&encoded)
            .expect("PropertyValueRead::decode(&encoded) should succeed"),
        read
    );
    assert!(PropertyValueRead::decode(&[0x03, 0xD5, 1, 2, 0xFF, 0xFF, 0]).is_err());
}

#[test]
fn property_value_response_and_write_round_trip() {
    let response = PropertyValueResponse {
        object_index: 1,
        property_id: 2,
        count: 2,
        start_index: 0x123,
        data: vec![0xAA, 0xBB],
    };
    let encoded_response = response.encode().expect("response.encode() should succeed");
    assert_eq!(encoded_response, [0x03, 0xD6, 1, 2, 0x21, 0x23, 0xAA, 0xBB]);
    assert_eq!(
        PropertyValueResponse::decode(&encoded_response)
            .expect("PropertyValueResponse::decode(&encoded_response) should succeed"),
        response
    );

    let write = PropertyValueWrite {
        object_index: 3,
        property_id: 4,
        count: 1,
        start_index: 0xABC,
        data: vec![0x55],
    };
    let encoded_write = write.encode().expect("write.encode() should succeed");
    assert_eq!(encoded_write, [0x03, 0xD7, 3, 4, 0x1A, 0xBC, 0x55]);
    assert_eq!(
        PropertyValueWrite::decode(&encoded_write)
            .expect("PropertyValueWrite::decode(&encoded_write) should succeed"),
        write
    );
}

#[test]
fn authorize_apci_codecs_match_wire_vectors_without_debugging_the_key() {
    let request = AuthorizeRequest { key: 0x1234_5678 };
    let encoded = request.encode();
    assert_eq!(encoded, [0x03, 0xD1, 0, 0x12, 0x34, 0x56, 0x78]);
    assert_eq!(
        AuthorizeRequest::decode(&encoded)
            .expect("AuthorizeRequest::decode(&encoded) should succeed")
            .key,
        request.key
    );

    let response = AuthorizeResponse { level: 2 };
    assert_eq!(response.encode(), [0x03, 0xD2, 2]);
    assert_eq!(
        AuthorizeResponse::decode(&response.encode()).expect("test value should be available"),
        response
    );
    assert!(AuthorizeRequest::decode(&[0x03, 0xD1]).is_err());
    assert!(AuthorizeResponse::decode(&[0x03, 0xD1, 2]).is_err());
}

#[test]
fn master_reset_apci_codecs_match_wire_vectors() {
    let request = RestartMasterReset {
        erase_code: 1,
        channel_number: 7,
    };
    assert_eq!(request.encode(), [0x03, 0x81, 1, 7]);
    assert_eq!(
        RestartMasterReset::decode(&[0x03, 0x81, 1, 7])
            .expect("RestartMasterReset::decode(&[0x03, 0x81, 1, 7]) should succeed"),
        request
    );

    let response = RestartMasterResetResponse {
        error_code: 0,
        process_time: 0x1234,
    };
    assert_eq!(response.encode(), [0x03, 0xA1, 0, 0x12, 0x34]);
    assert_eq!(
        RestartMasterResetResponse::decode(&response.encode())
            .expect("test value should be available"),
        response
    );
    assert!(RestartMasterReset::decode(&[0x03, 0x80]).is_err());
    assert!(RestartMasterResetResponse::decode(&[0x03, 0xA1]).is_err());
}

#[test]
fn memory_and_user_memory_apci_codecs_match_wire_vectors() {
    let read = MemoryRead {
        address: 0x1234,
        count: 3,
    };
    assert_eq!(
        read.encode().expect("read.encode() should succeed"),
        [0x02, 0x03, 0x12, 0x34]
    );
    assert_eq!(
        MemoryRead::decode(&[0x02, 0x03, 0x12, 0x34])
            .expect("MemoryRead::decode(&[0x02, 0x03, 0x12, 0x34]) should succeed"),
        read
    );
    let response = MemoryResponse {
        address: 0x1234,
        count: 2,
        data: vec![0xAA, 0xBB],
    };
    let encoded = response.encode().expect("response.encode() should succeed");
    assert_eq!(encoded, [0x02, 0x42, 0x12, 0x34, 0xAA, 0xBB]);
    assert_eq!(
        MemoryResponse::decode(&encoded).expect("MemoryResponse::decode(&encoded) should succeed"),
        response
    );
    let write = MemoryWrite {
        address: 0x1234,
        count: 2,
        data: vec![0xAA, 0xBB],
    };
    let encoded = write.encode().expect("write.encode() should succeed");
    assert_eq!(encoded, [0x02, 0x82, 0x12, 0x34, 0xAA, 0xBB]);
    assert_eq!(
        MemoryWrite::decode(&encoded).expect("MemoryWrite::decode(&encoded) should succeed"),
        write
    );

    let user_read = UserMemoryRead {
        address: 0xABCDE,
        count: 3,
    };
    let encoded = user_read
        .encode()
        .expect("user_read.encode() should succeed");
    assert_eq!(encoded, [0x02, 0xC0, 0xA3, 0xBC, 0xDE]);
    assert_eq!(
        UserMemoryRead::decode(&encoded).expect("UserMemoryRead::decode(&encoded) should succeed"),
        user_read
    );
    let user_response = UserMemoryResponse {
        address: 0xABCDE,
        count: 2,
        data: vec![0xAA, 0xBB],
    };
    let encoded = user_response
        .encode()
        .expect("user_response.encode() should succeed");
    assert_eq!(encoded, [0x02, 0xC1, 0xA2, 0xBC, 0xDE, 0xAA, 0xBB]);
    assert_eq!(
        UserMemoryResponse::decode(&encoded)
            .expect("UserMemoryResponse::decode(&encoded) should succeed"),
        user_response
    );
    let user_write = UserMemoryWrite {
        address: 0xABCDE,
        count: 2,
        data: vec![0xAA, 0xBB],
    };
    let encoded = user_write
        .encode()
        .expect("user_write.encode() should succeed");
    assert_eq!(encoded, [0x02, 0xC2, 0xA2, 0xBC, 0xDE, 0xAA, 0xBB]);
    assert_eq!(
        UserMemoryWrite::decode(&encoded)
            .expect("UserMemoryWrite::decode(&encoded) should succeed"),
        user_write
    );
}

#[test]
fn memory_codecs_reject_invalid_services_lengths_and_fields() {
    assert!(MemoryRead::decode(&[0x02, 0x03, 0x12]).is_err());
    assert!(MemoryRead::decode(&[0x02, 0x43, 0x12, 0x34]).is_err());
    assert!(MemoryResponse::decode(&[0x02, 0x02, 0x12, 0x34]).is_err());
    assert!(
        MemoryRead {
            address: 0,
            count: 64
        }
        .encode()
        .is_err()
    );
    assert!(UserMemoryRead::decode(&[0x02, 0xC1, 0, 0, 0]).is_err());
    assert!(
        UserMemoryRead {
            address: 0x10_0000,
            count: 1,
        }
        .encode()
        .is_err()
    );
    assert!(
        UserMemoryRead {
            address: 0,
            count: 16,
        }
        .encode()
        .is_err()
    );
}

#[test]
fn property_value_codecs_reject_out_of_range_fields_and_malformed_frames() {
    assert!(
        PropertyValueRead {
            object_index: 0,
            property_id: 1,
            count: 16,
            start_index: 0,
        }
        .encode()
        .is_err()
    );
    assert!(
        PropertyValueRead {
            object_index: 0,
            property_id: 1,
            count: 1,
            start_index: 4096,
        }
        .encode()
        .is_err()
    );
    assert!(PropertyValueResponse::decode(&[0x03, 0xD5, 0, 1, 0x10, 0]).is_err());
    assert!(PropertyValueWrite::decode(&[0x03, 0xD7, 0, 1, 0x10]).is_err());
}

#[test]
fn individual_address_serial_read_and_response_match_wire_layout() {
    let serial = [1, 2, 3, 4, 5, 6];
    assert_eq!(
        IndividualAddressSerialRead { serial }.encode(),
        [0x03, 0xDC, 1, 2, 3, 4, 5, 6]
    );
    let response = IndividualAddressSerialResponse {
        serial,
        address: crate::protocol::IndividualAddress::new(1, 2, 3),
    };
    let encoded = [0x03, 0xDD, 1, 2, 3, 4, 5, 6, 0x12, 0x03, 0, 0];
    assert_eq!(response.encode(), encoded);
    assert_eq!(
        IndividualAddressSerialResponse::decode(&encoded)
            .expect("IndividualAddressSerialResponse::decode(&encoded) should succeed"),
        response
    );
    assert!(IndividualAddressSerialResponse::decode(&encoded[..11]).is_err());
}

#[test]
fn individual_address_serial_write_matches_wire_layout() {
    let request = IndividualAddressSerialWrite {
        serial: [1, 2, 3, 4, 5, 6],
        address: crate::protocol::IndividualAddress::new(1, 2, 3),
    };
    assert_eq!(
        request.encode(),
        [0x03, 0xDE, 1, 2, 3, 4, 5, 6, 0x12, 0x03, 0, 0, 0, 0]
    );
}
