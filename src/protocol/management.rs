//! Management APCI helpers for KNX device-addressed communication.
//!
//! The management services are carried over the connection-oriented transport
//! layer (`T_Data_Connected`, see [`crate::protocol::tpci_frame`]). They are used by
//! the bus probe to interrogate a device: the probe sends an
//! [`DeviceDescriptorRead`] and waits for the device to answer with a
//! [`DeviceDescriptorResponse`].
//!
//! Both services use the 10-bit APCI field that straddles the TPCI/APCI byte
//! (low 2 bits) and the following byte (high 2 bits + 6 data bits):
//!
//! ```text
//! byte0:  ?? ?? ?? ?? ?? ??  A9 A8     (A9..A8 = APCI high bits)
//! byte1:  A7 A6  D5 D4 D3 D2 D1 D0      (A7..A6 = APCI low bits, D5..D0 = data)
//! ```
//!
//! `A_DeviceDescriptor_Read` has the APCI code `0x0300` and
//! `A_DeviceDescriptor_Response` has the APCI code `0x0340`. The low six data
//! bits of the second byte carry the descriptor type.

use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::IndividualAddress;
use std::fmt::{Debug, Formatter};

/// KNX free-access key used when a device has no configured access key.
pub const FREE_ACCESS_KEY: u32 = 0xFFFF_FFFF;

/// 10-bit APCI service code for `A_DeviceDescriptor_Read`.
const APCI_DEVICE_DESCRIPTOR_READ: u16 = 0x0300;
/// 10-bit APCI service code for `A_DeviceDescriptor_Response`.
const APCI_DEVICE_DESCRIPTOR_RESPONSE: u16 = 0x0340;
/// Mask selecting the management APCI service bits within the 10-bit field,
/// leaving the low six descriptor/data bits clear.
const APCI_SERVICE_MASK: u16 = 0x03C0;
/// Mask selecting the descriptor (low six data bits) of the second APCI byte.
const DESCRIPTOR_MASK: u8 = 0x3F;
/// The constant high APCI byte (`A9..A8`) shared by both management services.
const APCI_HIGH_BYTE: u8 = 0x03;
/// The `A_DeviceDescriptor_Response` bits (`A7..A6`) of the second APCI byte.
const RESPONSE_BYTE_BITS: u8 = 0x40;

/// `A_DeviceDescriptor_Read` — request a device descriptor (APCI `0x0300`).
///
/// The probe sends this over `T_Data_Connected` to ask the addressed device
/// for its descriptor (descriptor type `0` is the mask-version descriptor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceDescriptorRead {
    /// Descriptor type (6-bit field; only the low six bits are significant).
    pub descriptor: u8,
}

impl DeviceDescriptorRead {
    /// Encode this read request into its two APCI bytes `[0x03, descriptor]`.
    ///
    /// The APCI code `0x0300` packs to a high byte of `0x03` and a low byte
    /// holding the descriptor in its low six bits.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let byte0 = ((APCI_DEVICE_DESCRIPTOR_READ >> 8) & 0x03) as u8;
        let byte1 = (APCI_DEVICE_DESCRIPTOR_READ as u8) | (self.descriptor & DESCRIPTOR_MASK);
        let result = vec![byte0, byte1];
        log_protocol!(
            LogLevel::Trace,
            "Management encode: {:?} \u{2192} {:02X?}",
            self,
            result
        );
        result
    }
}

const APCI_FUNCTION_PROPERTY_COMMAND: [u8; 2] = [0x02, 0xC7];
const APCI_FUNCTION_PROPERTY_STATE_READ: [u8; 2] = [0x02, 0xC8];
const APCI_FUNCTION_PROPERTY_STATE_RESPONSE: [u8; 2] = [0x02, 0xC9];
const APCI_FUNCTION_PROPERTY_EXT_COMMAND: [u8; 2] = [0x01, 0xD4];
const APCI_FUNCTION_PROPERTY_EXT_STATE_READ: [u8; 2] = [0x01, 0xD5];
const APCI_FUNCTION_PROPERTY_EXT_STATE_RESPONSE: [u8; 2] = [0x01, 0xD6];

fn encode_function_property_ext_header(
    interface_object_type: u16,
    object_instance: u16,
    property_id: u16,
) -> Result<[u8; 5]> {
    if object_instance > 0x0FFF || property_id > 0x0FFF {
        return Err(ProtocolError::InvalidFrame {
            details: "Function-property object instance or property ID exceeds 12 bits".to_owned(),
        }
        .into());
    }
    Ok([
        (interface_object_type >> 8) as u8,
        interface_object_type as u8,
        (object_instance >> 4) as u8,
        ((object_instance << 4) as u8) | (property_id >> 8) as u8,
        property_id as u8,
    ])
}

fn decode_function_property_ext_header(apci_bytes: &[u8]) -> (u16, u16, u16) {
    (
        u16::from_be_bytes([apci_bytes[2], apci_bytes[3]]),
        (u16::from(apci_bytes[4]) << 4) | u16::from(apci_bytes[5] >> 4),
        (u16::from(apci_bytes[5] & 0x0F) << 8) | u16::from(apci_bytes[6]),
    )
}

const APCI_INDIVIDUAL_ADDRESS_SERIAL_READ: [u8; 2] = [0x03, 0xDC];
const APCI_INDIVIDUAL_ADDRESS_SERIAL_RESPONSE: [u8; 2] = [0x03, 0xDD];

/// `A_IndividualAddressSerial_Read` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndividualAddressSerialRead {
    /// Six-byte serial number identifying the device.
    pub serial: [u8; 6],
}

impl IndividualAddressSerialRead {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        [APCI_INDIVIDUAL_ADDRESS_SERIAL_READ.as_slice(), &self.serial].concat()
    }
}

/// `A_IndividualAddressSerial_Response` response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndividualAddressSerialResponse {
    /// Six-byte serial number echoed by the device.
    pub serial: [u8; 6],
    /// Individual address reported for the serial number.
    pub address: IndividualAddress,
}

impl IndividualAddressSerialResponse {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        [
            APCI_INDIVIDUAL_ADDRESS_SERIAL_RESPONSE.as_slice(),
            &self.serial,
            &self.address.raw().to_be_bytes(),
            &[0, 0],
        ]
        .concat()
    }

    /// Decode an individual-address serial response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the APDU is not 12 bytes
    /// long or its service code is not `0x03DD`.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() != 12 || apci_bytes[..2] != APCI_INDIVIDUAL_ADDRESS_SERIAL_RESPONSE {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected 12-byte IndividualAddressSerialResponse APCI 0x03DD, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        Ok(Self {
            serial: [
                apci_bytes[2],
                apci_bytes[3],
                apci_bytes[4],
                apci_bytes[5],
                apci_bytes[6],
                apci_bytes[7],
            ],
            address: IndividualAddress::from_raw(u16::from_be_bytes([
                apci_bytes[8],
                apci_bytes[9],
            ])),
        })
    }
}

const APCI_INDIVIDUAL_ADDRESS_SERIAL_WRITE: [u8; 2] = [0x03, 0xDE];

/// `A_IndividualAddressSerial_Write` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndividualAddressSerialWrite {
    /// Six-byte serial number identifying the target device.
    pub serial: [u8; 6],
    /// Individual address to assign to the device.
    pub address: IndividualAddress,
}

impl IndividualAddressSerialWrite {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        let mut apdu = APCI_INDIVIDUAL_ADDRESS_SERIAL_WRITE.to_vec();
        apdu.extend_from_slice(&self.serial);
        apdu.extend_from_slice(&self.address.raw().to_be_bytes());
        apdu.extend_from_slice(&[0, 0, 0, 0]);
        apdu
    }
}

/// Function-property command carrying function-specific parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyCommand {
    /// Index of the addressed interface object.
    pub object_index: u8,
    /// Function property identifier.
    pub property_id: u8,
    /// Function-specific command parameters.
    pub data: Vec<u8>,
}

/// Function-property state read request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyStateRead {
    /// Index of the addressed interface object.
    pub object_index: u8,
    /// Function property identifier.
    pub property_id: u8,
    /// Function-specific state-read parameters.
    pub data: Vec<u8>,
}

/// Extended function-property command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyExtCommand {
    /// Type of the addressed interface object.
    pub interface_object_type: u16,
    /// Object instance, encoded in twelve bits (`0..=4095`).
    pub object_instance: u16,
    /// Property identifier, encoded in twelve bits (`0..=4095`).
    pub property_id: u16,
    /// Function-specific command parameters.
    pub data: Vec<u8>,
}

/// Extended function-property state read request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyExtStateRead {
    /// Type of the addressed interface object.
    pub interface_object_type: u16,
    /// Object instance, encoded in twelve bits (`0..=4095`).
    pub object_instance: u16,
    /// Property identifier, encoded in twelve bits (`0..=4095`).
    pub property_id: u16,
    /// Function-specific state-read parameters.
    pub data: Vec<u8>,
}

/// Function-specific state response; None is the KNX negative response without a return code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyStateResponse {
    /// Index of the addressed interface object.
    pub object_index: u8,
    /// Function property identifier.
    pub property_id: u8,
    /// Function return code, or `None` for a negative response with no code.
    pub return_code: Option<u8>,
    /// Function-specific response data; must be empty when `return_code` is `None`.
    pub data: Vec<u8>,
}

/// Extended function-property response. Return codes stay raw because functions may define codes outside the generic enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionPropertyExtStateResponse {
    /// Type of the addressed interface object.
    pub interface_object_type: u16,
    /// Object instance, encoded in twelve bits (`0..=4095`).
    pub object_instance: u16,
    /// Property identifier, encoded in twelve bits (`0..=4095`).
    pub property_id: u16,
    /// Raw function-specific return code.
    pub return_code: u8,
    /// Function-specific response data.
    pub data: Vec<u8>,
}

/// One of the standard or extended function-property APDU services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FunctionPropertyService {
    /// Standard function-property command.
    Command(FunctionPropertyCommand),
    /// Standard function-property state read.
    StateRead(FunctionPropertyStateRead),
    /// Standard function-property state response.
    StateResponse(FunctionPropertyStateResponse),
    /// Extended function-property command.
    ExtCommand(FunctionPropertyExtCommand),
    /// Extended function-property state read.
    ExtStateRead(FunctionPropertyExtStateRead),
    /// Extended function-property state response.
    ExtStateResponse(FunctionPropertyExtStateResponse),
}

impl FunctionPropertyService {
    /// Decode one function-property APDU by its APCI service code.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is unknown
    /// or the selected function-property header is truncated.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        match apci_bytes.get(..2) {
            Some(code) if code == APCI_FUNCTION_PROPERTY_COMMAND => {
                FunctionPropertyCommand::decode(apci_bytes).map(Self::Command)
            }
            Some(code) if code == APCI_FUNCTION_PROPERTY_STATE_READ => {
                FunctionPropertyStateRead::decode(apci_bytes).map(Self::StateRead)
            }
            Some(code) if code == APCI_FUNCTION_PROPERTY_STATE_RESPONSE => {
                FunctionPropertyStateResponse::decode(apci_bytes).map(Self::StateResponse)
            }
            Some(code) if code == APCI_FUNCTION_PROPERTY_EXT_COMMAND => {
                FunctionPropertyExtCommand::decode(apci_bytes).map(Self::ExtCommand)
            }
            Some(code) if code == APCI_FUNCTION_PROPERTY_EXT_STATE_READ => {
                FunctionPropertyExtStateRead::decode(apci_bytes).map(Self::ExtStateRead)
            }
            Some(code) if code == APCI_FUNCTION_PROPERTY_EXT_STATE_RESPONSE => {
                FunctionPropertyExtStateResponse::decode(apci_bytes).map(Self::ExtStateResponse)
            }
            _ => Err(ProtocolError::InvalidFrame {
                details: "Unknown function-property APCI service".to_owned(),
            }
            .into()),
        }
    }
}

/// `A_PropertyDescription_Response` — metadata for one interface-object property.
///
/// The `type_` and `access` octets are retained verbatim so unknown PDT values
/// and access bits remain available to callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyDescriptionResponse {
    /// Index of the interface object on the device.
    pub object_index: u8,
    /// Property identifier within the object.
    pub property_id: u8,
    /// Index of the property within the object’s property list.
    pub property_index: u8,
    /// Raw property data type and writable flag octet.
    pub type_: u8,
    /// Maximum element count; only the low twelve bits are encoded.
    pub max_count: u16,
    /// Raw access octet containing read and write access levels.
    pub access: u8,
}

/// `A_PropertyDescription_Read` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyDescriptionRead {
    /// Index of the interface object on the device.
    pub object_index: u8,
    /// Property identifier, or zero to address a property by its index.
    pub property_id: u8,
    /// Index of the property within the object’s property list.
    pub property_index: u8,
}

/// `A_PropertyValue_Read` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyValueRead {
    /// Index of the interface object on the device.
    pub object_index: u8,
    /// Identifier of the property within the object.
    pub property_id: u8,
    /// Number of elements, encoded in four bits (`0..=15`).
    pub count: u8,
    /// First element index, encoded in twelve bits (`0..=4095`).
    pub start_index: u16,
}

/// `A_PropertyValue_Response` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyValueResponse {
    /// Index of the interface object on the device.
    pub object_index: u8,
    /// Identifier of the property within the object.
    pub property_id: u8,
    /// Number of elements, encoded in four bits (`0..=15`).
    pub count: u8,
    /// First element index, encoded in twelve bits (`0..=4095`).
    pub start_index: u16,
    /// Encoded property element data.
    pub data: Vec<u8>,
}

/// `A_PropertyValue_Write` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyValueWrite {
    /// Index of the interface object on the device.
    pub object_index: u8,
    /// Identifier of the property within the object.
    pub property_id: u8,
    /// Number of elements, encoded in four bits (`0..=15`).
    pub count: u8,
    /// First element index, encoded in twelve bits (`0..=4095`).
    pub start_index: u16,
    /// Encoded property element data.
    pub data: Vec<u8>,
}

/// `A_Authorize_Request` carrying a device access key.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizeRequest {
    /// Device access key; use [`FREE_ACCESS_KEY`] for free access.
    pub key: u32,
}

impl Debug for AuthorizeRequest {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthorizeRequest")
            .field("key", &"[REDACTED]")
            .finish()
    }
}

/// `A_Authorize_Response` reporting the granted access level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorizeResponse {
    /// Access level returned by the device; lower values grant greater access.
    pub level: u8,
}

/// `A_Restart_Master_Reset` request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartMasterReset {
    /// Erase operation code for the master reset.
    pub erase_code: u8,
    /// Channel targeted by the reset operation.
    pub channel_number: u8,
}

/// `A_Restart_Response` confirming a Master Reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartMasterResetResponse {
    /// Device-reported result code; zero indicates success.
    pub error_code: u8,
    /// Processing time reported by the device.
    pub process_time: u16,
}

/// `A_Memory_Read` request for the 64 KiB memory address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRead {
    /// First address in the standard 16-bit memory space.
    pub address: u16,
    /// Requested byte count, encoded in six bits (`0..=63`).
    pub count: u8,
}

/// `A_Memory_Response` from the 64 KiB memory address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryResponse {
    /// First address in the standard 16-bit memory space.
    pub address: u16,
    /// Reported byte count, encoded in six bits (`0..=63`).
    pub count: u8,
    /// Returned bytes; the codec does not check their length against `count`.
    pub data: Vec<u8>,
}

/// `A_Memory_Write` request for the 64 KiB memory address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryWrite {
    /// First address in the standard 16-bit memory space.
    pub address: u16,
    /// Byte count, encoded in six bits (`0..=63`).
    pub count: u8,
    /// Bytes to write; the codec does not check their length against `count`.
    pub data: Vec<u8>,
}

/// `A_UserMemory_Read` request for the 1 MiB user-memory address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserMemoryRead {
    /// First address in the 20-bit user-memory space.
    pub address: u32,
    /// Requested byte count, encoded in four bits (`0..=15`).
    pub count: u8,
}

/// `A_UserMemory_Response` from the 1 MiB user-memory address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserMemoryResponse {
    /// First address in the 20-bit user-memory space.
    pub address: u32,
    /// Reported byte count, encoded in four bits (`0..=15`).
    pub count: u8,
    /// Returned bytes; the codec does not check their length against `count`.
    pub data: Vec<u8>,
}

/// `A_UserMemory_Write` request for the 1 MiB user-memory address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserMemoryWrite {
    /// First address in the 20-bit user-memory space.
    pub address: u32,
    /// Byte count, encoded in four bits (`0..=15`).
    pub count: u8,
    /// Bytes to write; the codec does not check their length against `count`.
    pub data: Vec<u8>,
}

/// `A_DeviceDescriptor_Response` — a device descriptor answer (APCI `0x0340`).
///
/// Sent by the device in reply to a [`DeviceDescriptorRead`]. It echoes the
/// descriptor type and carries the descriptor payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceDescriptorResponse {
    /// Descriptor type echoed from the request (6-bit field).
    pub descriptor: u8,
    /// Descriptor payload bytes that follow the two APCI bytes.
    pub data: Vec<u8>,
}

impl DeviceDescriptorResponse {
    /// Encode this response into its APCI bytes `[0x03, 0x40 | descriptor, data..]`.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut result = Vec::with_capacity(self.data.len() + 2);
        result.push(APCI_HIGH_BYTE);
        result.push(RESPONSE_BYTE_BITS | (self.descriptor & DESCRIPTOR_MASK));
        result.extend_from_slice(&self.data);
        log_protocol!(
            LogLevel::Trace,
            "Management encode: {:?} \u{2192} {} bytes",
            self,
            result.len()
        );
        result
    }

    /// Decode a device descriptor response from its APCI bytes.
    ///
    /// The first two bytes must match the `A_DeviceDescriptor_Response` APCI
    /// pattern (`0x0340` once the low six data bits are masked off). The
    /// descriptor is taken from the low six bits of the second byte and the
    /// remaining bytes form [`DeviceDescriptorResponse::data`].
    ///
    /// # Errors
    ///
    /// Returns a [`ProtocolError::InvalidFrame`] if fewer than two bytes are
    /// supplied or if the APCI pattern is not a device descriptor response.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 2 {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "DeviceDescriptorResponse needs at least 2 APCI bytes, got {}",
                    apci_bytes.len()
                ),
            }
            .into());
        }

        let byte0 = apci_bytes[0];
        let byte1 = apci_bytes[1];
        let apci = (u16::from(byte0 & 0x03) << 8) | u16::from(byte1);
        log_protocol!(
            LogLevel::Trace,
            "Management decode: apci=0x{:04X} len={}",
            apci,
            apci_bytes.len()
        );

        if (apci & APCI_SERVICE_MASK) != APCI_DEVICE_DESCRIPTOR_RESPONSE {
            log_protocol!(
                LogLevel::Warn,
                "Management: not a DeviceDescriptorResponse (apci=0x{:04X})",
                apci
            );
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected DeviceDescriptorResponse APCI 0x{APCI_DEVICE_DESCRIPTOR_RESPONSE:04X}, \
                     got 0x{apci:04X}"
                ),
            }
            .into());
        }

        Ok(Self {
            descriptor: byte1 & DESCRIPTOR_MASK,
            data: apci_bytes[2..].to_vec(),
        })
    }
}

impl PropertyDescriptionResponse {
    /// Encode the response as APCI bytes, including service `0x03D9`.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut result = Vec::with_capacity(9);
        result.extend_from_slice(&[
            0x03,
            0xD9,
            self.object_index,
            self.property_id,
            self.property_index,
            self.type_,
        ]);
        result.extend_from_slice(&(self.max_count & 0x0FFF).to_be_bytes());
        result.push(self.access);
        result
    }

    /// Decode a nine-byte `A_PropertyDescription_Response` APCI frame.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for a different APCI service or
    /// a frame whose length is not exactly nine bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() != 9 || apci_bytes[..2] != [0x03, 0xD9] {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected 9-byte PropertyDescriptionResponse APCI 0x03D9, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }

        Ok(Self {
            object_index: apci_bytes[2],
            property_id: apci_bytes[3],
            property_index: apci_bytes[4],
            type_: apci_bytes[5],
            max_count: u16::from_be_bytes([apci_bytes[6], apci_bytes[7]]) & 0x0FFF,
            access: apci_bytes[8],
        })
    }

    /// Whether the property is writable.
    #[must_use]
    pub const fn writable(self) -> bool {
        self.type_ & 0x80 != 0
    }

    /// Raw six-bit property data type code, including reserved codes.
    #[must_use]
    pub const fn pdt(self) -> u8 {
        self.type_ & 0x3F
    }

    /// Required read access level.
    #[must_use]
    pub const fn read_level(self) -> u8 {
        self.access >> 4
    }

    /// Required write access level.
    #[must_use]
    pub const fn write_level(self) -> u8 {
        self.access & 0x0F
    }
}

const APCI_PROPERTY_VALUE_READ: u8 = 0xD5;
const APCI_PROPERTY_VALUE_RESPONSE: u8 = 0xD6;
const APCI_PROPERTY_VALUE_WRITE: u8 = 0xD7;

const APCI_MEMORY_READ: u8 = 0x00;
const APCI_MEMORY_RESPONSE: u8 = 0x40;
const APCI_MEMORY_WRITE: u8 = 0x80;
const APCI_USER_MEMORY_READ: u8 = 0xC0;
const APCI_USER_MEMORY_RESPONSE: u8 = 0xC1;
const APCI_USER_MEMORY_WRITE: u8 = 0xC2;

fn encode_memory(service: u8, address: u16, count: u8, data: &[u8]) -> Result<Vec<u8>> {
    if count > 0x3F {
        return Err(ProtocolError::InvalidFrame {
            details: format!("Memory element count {count} exceeds 63"),
        }
        .into());
    }
    let mut result = vec![0x02, service | count, (address >> 8) as u8, address as u8];
    result.extend_from_slice(data);
    Ok(result)
}

fn decode_memory(apdu: &[u8], service: u8, read: bool) -> Result<(u16, u8, &[u8])> {
    if apdu.len() < 4 || apdu[0] != 0x02 || apdu[1] & 0xC0 != service || (read && apdu.len() != 4) {
        return Err(ProtocolError::InvalidFrame {
            details: format!("Malformed memory APCI service 0x02{service:02X}"),
        }
        .into());
    }
    Ok((
        u16::from_be_bytes([apdu[2], apdu[3]]),
        apdu[1] & 0x3F,
        &apdu[4..],
    ))
}

fn encode_user_memory(service: u8, address: u32, count: u8, data: &[u8]) -> Result<Vec<u8>> {
    if address > 0x0F_FFFF || count > 0x0F {
        return Err(ProtocolError::InvalidFrame {
            details: format!("User memory address {address} or count {count} is out of range"),
        }
        .into());
    }
    let mut result = vec![
        0x02,
        service,
        (((address >> 16) as u8) << 4) | count,
        (address >> 8) as u8,
        address as u8,
    ];
    result.extend_from_slice(data);
    Ok(result)
}

fn decode_user_memory(apdu: &[u8], service: u8, read: bool) -> Result<(u32, u8, &[u8])> {
    if apdu.len() < 5 || apdu[..2] != [0x02, service] || (read && apdu.len() != 5) {
        return Err(ProtocolError::InvalidFrame {
            details: format!("Malformed user memory APCI service 0x02{service:02X}"),
        }
        .into());
    }
    Ok((
        (u32::from(apdu[2] & 0xF0) << 12) | u32::from_be_bytes([0, 0, apdu[3], apdu[4]]),
        apdu[2] & 0x0F,
        &apdu[5..],
    ))
}

impl AuthorizeRequest {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut apdu = vec![0x03, 0xD1, 0];
        apdu.extend_from_slice(&self.key.to_be_bytes());
        apdu
    }

    /// Decode an authorization request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the APDU is not 7 bytes
    /// long or its service code is not `0x03D1`.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        if apdu.len() != 7 || apdu[..2] != [0x03, 0xD1] {
            return Err(ProtocolError::InvalidFrame {
                details: "Expected 7-byte AuthorizeRequest APCI 0x03D1".to_owned(),
            }
            .into());
        }
        Ok(Self {
            key: u32::from_be_bytes([apdu[3], apdu[4], apdu[5], apdu[6]]),
        })
    }
}

impl AuthorizeResponse {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        vec![0x03, 0xD2, self.level]
    }

    /// Decode an authorization response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the APDU is not 3 bytes
    /// long or its service code is not `0x03D2`.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        if apdu.len() != 3 || apdu[..2] != [0x03, 0xD2] {
            return Err(ProtocolError::InvalidFrame {
                details: "Expected 3-byte AuthorizeResponse APCI 0x03D2".to_owned(),
            }
            .into());
        }
        Ok(Self { level: apdu[2] })
    }
}

impl RestartMasterReset {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        vec![0x03, 0x81, self.erase_code, self.channel_number]
    }

    /// Decode a master-reset request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the APDU is not 4 bytes
    /// long or its service code is not `0x0381`.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        if apdu.len() != 4 || apdu[..2] != [0x03, 0x81] {
            return Err(ProtocolError::InvalidFrame {
                details: "Expected 4-byte RestartMasterReset APCI 0x0381".to_owned(),
            }
            .into());
        }
        Ok(Self {
            erase_code: apdu[2],
            channel_number: apdu[3],
        })
    }
}

impl RestartMasterResetResponse {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        vec![
            0x03,
            0xA1,
            self.error_code,
            (self.process_time >> 8) as u8,
            self.process_time as u8,
        ]
    }

    /// Decode a master-reset response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the APDU is not 5 bytes
    /// long or its service code is not `0x03A1`.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        if apdu.len() != 5 || apdu[..2] != [0x03, 0xA1] {
            return Err(ProtocolError::InvalidFrame {
                details: "Expected 5-byte RestartMasterResetResponse APCI 0x03A1".to_owned(),
            }
            .into());
        }
        Ok(Self {
            error_code: apdu[2],
            process_time: u16::from_be_bytes([apdu[3], apdu[4]]),
        })
    }
}

impl MemoryRead {
    /// Encode this memory read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 63.
    pub fn encode(self) -> Result<Vec<u8>> {
        encode_memory(APCI_MEMORY_READ, self.address, self.count, &[])
    }

    /// Decode this memory read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is not exactly 4 bytes long.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, _) = decode_memory(apdu, APCI_MEMORY_READ, /* read */ true)?;
        Ok(Self { address, count })
    }
}

impl MemoryResponse {
    /// Encode this memory response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 63.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_memory(APCI_MEMORY_RESPONSE, self.address, self.count, &self.data)
    }

    /// Decode this memory response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 4 bytes long.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, data) =
            decode_memory(apdu, APCI_MEMORY_RESPONSE, /* read */ false)?;
        Ok(Self {
            address,
            count,
            data: data.to_vec(),
        })
    }
}

impl MemoryWrite {
    /// Encode this memory write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 63.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_memory(APCI_MEMORY_WRITE, self.address, self.count, &self.data)
    }

    /// Decode this memory write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 4 bytes long.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, data) = decode_memory(apdu, APCI_MEMORY_WRITE, /* read */ false)?;
        Ok(Self {
            address,
            count,
            data: data.to_vec(),
        })
    }
}

impl UserMemoryRead {
    /// Encode this user-memory read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the address exceeds 20 bits or the count exceeds 15.
    pub fn encode(self) -> Result<Vec<u8>> {
        encode_user_memory(APCI_USER_MEMORY_READ, self.address, self.count, &[])
    }

    /// Decode this user-memory read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is not exactly 5 bytes long.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, _) =
            decode_user_memory(apdu, APCI_USER_MEMORY_READ, /* read */ true)?;
        Ok(Self { address, count })
    }
}

impl UserMemoryResponse {
    /// Encode a user-memory response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the address exceeds 20 bits
    /// or the count exceeds 15.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_user_memory(
            APCI_USER_MEMORY_RESPONSE,
            self.address,
            self.count,
            &self.data,
        )
    }

    /// Decode a user-memory response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than five bytes.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, data) =
            decode_user_memory(apdu, APCI_USER_MEMORY_RESPONSE, /* read */ false)?;
        Ok(Self {
            address,
            count,
            data: data.to_vec(),
        })
    }
}

impl UserMemoryWrite {
    /// Encode this user-memory write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the address exceeds 20 bits or the count exceeds 15.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_user_memory(APCI_USER_MEMORY_WRITE, self.address, self.count, &self.data)
    }

    /// Decode this user-memory write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 5 bytes long.
    pub fn decode(apdu: &[u8]) -> Result<Self> {
        let (address, count, data) =
            decode_user_memory(apdu, APCI_USER_MEMORY_WRITE, /* read */ false)?;
        Ok(Self {
            address,
            count,
            data: data.to_vec(),
        })
    }
}

fn encode_property_value(
    service: u8,
    object_index: u8,
    property_id: u8,
    count: u8,
    start_index: u16,
    data: &[u8],
) -> Result<Vec<u8>> {
    if count > 0x0F || start_index > 0x0FFF {
        return Err(ProtocolError::InvalidFrame {
            details: format!(
                "Property value count {count} or start index {start_index} is out of range"
            ),
        }
        .into());
    }

    let mut result = Vec::with_capacity(6 + data.len());
    result.extend_from_slice(&[
        APCI_HIGH_BYTE,
        service,
        object_index,
        property_id,
        (count << 4) | ((start_index >> 8) as u8),
        start_index as u8,
    ]);
    result.extend_from_slice(data);
    Ok(result)
}

fn decode_property_value(apci_bytes: &[u8], service: u8) -> Result<(u8, u8, u8, u16, &[u8])> {
    if apci_bytes.len() < 6 || apci_bytes[0] != APCI_HIGH_BYTE || apci_bytes[1] != service {
        return Err(ProtocolError::InvalidFrame {
            details: format!(
                "Expected PropertyValue APCI 0x03{service:02X} with at least 6 bytes, got {} bytes",
                apci_bytes.len()
            ),
        }
        .into());
    }

    let count_and_index = apci_bytes[4];
    Ok((
        apci_bytes[2],
        apci_bytes[3],
        count_and_index >> 4,
        (u16::from(count_and_index & 0x0F) << 8) | u16::from(apci_bytes[5]),
        &apci_bytes[6..],
    ))
}

impl PropertyValueRead {
    /// Encode the request as APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 15 or the
    /// start index exceeds 4095.
    pub fn encode(self) -> Result<Vec<u8>> {
        encode_property_value(
            APCI_PROPERTY_VALUE_READ,
            self.object_index,
            self.property_id,
            self.count,
            self.start_index,
            &[],
        )
    }

    /// Decode a property value read request from APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong,
    /// the header is incomplete, or trailing data is present.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        let (object_index, property_id, count, start_index, data) =
            decode_property_value(apci_bytes, APCI_PROPERTY_VALUE_READ)?;
        if !data.is_empty() {
            return Err(ProtocolError::InvalidFrame {
                details: "PropertyValueRead must not contain data".to_owned(),
            }
            .into());
        }
        Ok(Self {
            object_index,
            property_id,
            count,
            start_index,
        })
    }
}

impl PropertyValueResponse {
    /// Encode the response as APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 15 or the
    /// start index exceeds 4095.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_property_value(
            APCI_PROPERTY_VALUE_RESPONSE,
            self.object_index,
            self.property_id,
            self.count,
            self.start_index,
            &self.data,
        )
    }

    /// Decode a property value response from APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong or
    /// the six-byte header is incomplete.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        let (object_index, property_id, count, start_index, data) =
            decode_property_value(apci_bytes, APCI_PROPERTY_VALUE_RESPONSE)?;
        Ok(Self {
            object_index,
            property_id,
            count,
            start_index,
            data: data.to_vec(),
        })
    }
}

impl PropertyValueWrite {
    /// Encode the request as APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the count exceeds 15 or the
    /// start index exceeds 4095.
    pub fn encode(&self) -> Result<Vec<u8>> {
        encode_property_value(
            APCI_PROPERTY_VALUE_WRITE,
            self.object_index,
            self.property_id,
            self.count,
            self.start_index,
            &self.data,
        )
    }

    /// Decode a property value write from APCI bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong or
    /// the six-byte header is incomplete.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        let (object_index, property_id, count, start_index, data) =
            decode_property_value(apci_bytes, APCI_PROPERTY_VALUE_WRITE)?;
        Ok(Self {
            object_index,
            property_id,
            count,
            start_index,
            data: data.to_vec(),
        })
    }
}

impl FunctionPropertyCommand {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut result = APCI_FUNCTION_PROPERTY_COMMAND.to_vec();
        result.extend_from_slice(&[self.object_index, self.property_id]);
        result.extend_from_slice(&self.data);
        result
    }

    /// Decode a function-property command.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 4 bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 4 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_COMMAND {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyCommand APCI 0x02C7, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        Ok(Self {
            object_index: apci_bytes[2],
            property_id: apci_bytes[3],
            data: apci_bytes[4..].to_vec(),
        })
    }
}

impl FunctionPropertyStateRead {
    /// Encode this management message as an APDU.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut result = APCI_FUNCTION_PROPERTY_STATE_READ.to_vec();
        result.extend_from_slice(&[self.object_index, self.property_id]);
        result.extend_from_slice(&self.data);
        result
    }

    /// Decode a function-property state-read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 4 bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 4 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_STATE_READ {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyStateRead APCI 0x02C8, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        Ok(Self {
            object_index: apci_bytes[2],
            property_id: apci_bytes[3],
            data: apci_bytes[4..].to_vec(),
        })
    }
}

impl FunctionPropertyExtCommand {
    /// Encode an extended function-property command.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the object instance or
    /// property ID exceeds 4095.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let header = encode_function_property_ext_header(
            self.interface_object_type,
            self.object_instance,
            self.property_id,
        )?;
        let mut result = APCI_FUNCTION_PROPERTY_EXT_COMMAND.to_vec();
        result.extend_from_slice(&header);
        result.extend_from_slice(&self.data);
        Ok(result)
    }

    /// Decode an extended function-property command.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 7 bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 7 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_EXT_COMMAND {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyExtCommand APCI 0x01D4, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        let (interface_object_type, object_instance, property_id) =
            decode_function_property_ext_header(apci_bytes);
        Ok(Self {
            interface_object_type,
            object_instance,
            property_id,
            data: apci_bytes[7..].to_vec(),
        })
    }
}

impl FunctionPropertyExtStateRead {
    /// Encode an extended function-property state-read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the object instance or
    /// property ID exceeds 4095.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let header = encode_function_property_ext_header(
            self.interface_object_type,
            self.object_instance,
            self.property_id,
        )?;
        let mut result = APCI_FUNCTION_PROPERTY_EXT_STATE_READ.to_vec();
        result.extend_from_slice(&header);
        result.extend_from_slice(&self.data);
        Ok(result)
    }

    /// Decode an extended function-property state-read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than 7 bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 7 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_EXT_STATE_READ {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyExtStateRead APCI 0x01D5, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        let (interface_object_type, object_instance, property_id) =
            decode_function_property_ext_header(apci_bytes);
        Ok(Self {
            interface_object_type,
            object_instance,
            property_id,
            data: apci_bytes[7..].to_vec(),
        })
    }
}

impl FunctionPropertyStateResponse {
    /// Encode `A_FunctionPropertyState_Response`.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if data is present without a
    /// return code.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let Some(return_code) = self.return_code else {
            if !self.data.is_empty() {
                return Err(ProtocolError::InvalidFrame {
                    details: "Function-property data requires a return code".to_owned(),
                }
                .into());
            }
            return Ok(vec![
                APCI_FUNCTION_PROPERTY_STATE_RESPONSE[0],
                APCI_FUNCTION_PROPERTY_STATE_RESPONSE[1],
                self.object_index,
                self.property_id,
            ]);
        };
        let mut result = vec![
            APCI_FUNCTION_PROPERTY_STATE_RESPONSE[0],
            APCI_FUNCTION_PROPERTY_STATE_RESPONSE[1],
            self.object_index,
            self.property_id,
            return_code,
        ];
        result.extend_from_slice(&self.data);
        Ok(result)
    }

    /// Decode `A_FunctionPropertyState_Response`; a four-byte response has no return code.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than four bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 4 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_STATE_RESPONSE {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyStateResponse APCI 0x02C9, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        let (return_code, data) = if apci_bytes.len() == 4 {
            (None, Vec::new())
        } else {
            (Some(apci_bytes[4]), apci_bytes[5..].to_vec())
        };
        Ok(Self {
            object_index: apci_bytes[2],
            property_id: apci_bytes[3],
            return_code,
            data,
        })
    }
}

impl FunctionPropertyExtStateResponse {
    /// Encode `A_FunctionPropertyExtState_Response`.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the object instance or
    /// property ID exceeds 4095.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let header = encode_function_property_ext_header(
            self.interface_object_type,
            self.object_instance,
            self.property_id,
        )?;
        let mut result = APCI_FUNCTION_PROPERTY_EXT_STATE_RESPONSE.to_vec();
        result.extend_from_slice(&header);
        result.push(self.return_code);
        result.extend_from_slice(&self.data);
        Ok(result)
    }

    /// Decode `A_FunctionPropertyExtState_Response`, preserving function-specific return codes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the service code is wrong
    /// or the APDU is shorter than eight bytes.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() < 8 || apci_bytes[..2] != APCI_FUNCTION_PROPERTY_EXT_STATE_RESPONSE {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected FunctionPropertyExtStateResponse APCI 0x01D6, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }
        let (interface_object_type, object_instance, property_id) =
            decode_function_property_ext_header(apci_bytes);
        Ok(Self {
            interface_object_type,
            object_instance,
            property_id,
            return_code: apci_bytes[7],
            data: apci_bytes[8..].to_vec(),
        })
    }
}

impl PropertyDescriptionRead {
    /// Encode the request as APCI bytes, including service `0x03D8`.
    #[must_use]
    pub fn encode(self) -> Vec<u8> {
        vec![
            APCI_HIGH_BYTE,
            0xD8,
            self.object_index,
            self.property_id,
            self.property_index,
        ]
    }

    /// Decode a five-byte `A_PropertyDescription_Read` APCI frame.
    ///
    /// # Errors
    ///
    /// Returns `ProtocolError::InvalidFrame` for a different service or length.
    pub fn decode(apci_bytes: &[u8]) -> Result<Self> {
        if apci_bytes.len() != 5 || apci_bytes[..2] != [APCI_HIGH_BYTE, 0xD8] {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Expected 5-byte PropertyDescriptionRead APCI 0x03D8, got {} bytes",
                    apci_bytes.len()
                ),
            }
            .into());
        }

        Ok(Self {
            object_index: apci_bytes[2],
            property_id: apci_bytes[3],
            property_index: apci_bytes[4],
        })
    }
}

impl TryFrom<&[u8]> for IndividualAddressSerialResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyService {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for DeviceDescriptorResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for PropertyDescriptionResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for AuthorizeRequest {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for AuthorizeResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for RestartMasterReset {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for RestartMasterResetResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for MemoryRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for MemoryResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for MemoryWrite {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for UserMemoryRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for UserMemoryResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for UserMemoryWrite {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for PropertyValueRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for PropertyValueResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for PropertyValueWrite {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyCommand {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyStateRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyExtCommand {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyExtStateRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyStateResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for FunctionPropertyExtStateResponse {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

impl TryFrom<&[u8]> for PropertyDescriptionRead {
    type Error = KnxError;

    fn try_from(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AuthorizeRequest, AuthorizeResponse, DeviceDescriptorRead, DeviceDescriptorResponse,
        FunctionPropertyCommand, FunctionPropertyExtCommand, FunctionPropertyExtStateRead,
        FunctionPropertyExtStateResponse, FunctionPropertyService, FunctionPropertyStateRead,
        FunctionPropertyStateResponse, IndividualAddressSerialRead,
        IndividualAddressSerialResponse, IndividualAddressSerialWrite, MemoryRead, MemoryResponse,
        MemoryWrite, PropertyDescriptionRead, PropertyDescriptionResponse, PropertyValueRead,
        PropertyValueResponse, PropertyValueWrite, RestartMasterReset, RestartMasterResetResponse,
        UserMemoryRead, UserMemoryResponse, UserMemoryWrite,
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
        let memory_bytes = memory.encode().unwrap();
        assert_eq!(
            MemoryRead::try_from(memory_bytes.as_slice()).unwrap(),
            memory
        );
        assert!(MemoryRead::try_from(&memory_bytes[..2]).is_err());

        let authorization = AuthorizeRequest { key: 0x1234_5678 };
        let authorization_bytes = authorization.encode();
        assert_eq!(
            AuthorizeRequest::try_from(authorization_bytes.as_slice()).unwrap(),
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
            FunctionPropertyCommand::try_from(command_bytes.as_slice()).unwrap(),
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
            let service = FunctionPropertyService::decode(apdu).unwrap();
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
            FunctionPropertyCommand::decode(&command.encode()).unwrap(),
            command
        );

        let read = FunctionPropertyStateRead {
            object_index: 2,
            property_id: 7,
            data: vec![0xBB],
        };
        assert_eq!(read.encode(), [0x02, 0xC8, 2, 7, 0xBB]);
        assert_eq!(
            FunctionPropertyStateRead::decode(&read.encode()).unwrap(),
            read
        );

        let command = FunctionPropertyExtCommand {
            interface_object_type: 0x1234,
            object_instance: 0xABC,
            property_id: 0xDEF,
            data: vec![0x55],
        };
        assert_eq!(
            command.encode().unwrap(),
            [0x01, 0xD4, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x55]
        );
        assert_eq!(
            FunctionPropertyExtCommand::decode(&command.encode().unwrap()).unwrap(),
            command
        );

        let read = FunctionPropertyExtStateRead {
            interface_object_type: 0x1234,
            object_instance: 0xABC,
            property_id: 0xDEF,
            data: vec![0x66],
        };
        assert_eq!(
            read.encode().unwrap(),
            [0x01, 0xD5, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x66]
        );
        assert_eq!(
            FunctionPropertyExtStateRead::decode(&read.encode().unwrap()).unwrap(),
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
        assert_eq!(negative.encode().unwrap(), [0x02, 0xC9, 2, 7]);
        assert_eq!(
            FunctionPropertyStateResponse::decode(&negative.encode().unwrap()).unwrap(),
            negative
        );

        let success = FunctionPropertyStateResponse {
            return_code: Some(0),
            data: vec![0xAA],
            ..negative
        };
        assert_eq!(success.encode().unwrap(), [0x02, 0xC9, 2, 7, 0, 0xAA]);
        assert_eq!(
            FunctionPropertyStateResponse::decode(&success.encode().unwrap()).unwrap(),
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
        let encoded = response.encode().unwrap();
        assert_eq!(
            encoded,
            [0x01, 0xD6, 0x12, 0x34, 0xAB, 0xCD, 0xEF, 0x42, 0x10, 0x20]
        );
        assert_eq!(
            FunctionPropertyExtStateResponse::decode(&encoded).unwrap(),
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
            DeviceDescriptorResponse::decode(&encoded).unwrap(),
            response
        );
    }

    #[test]
    fn device_descriptor_response_decodes_known_bytes() {
        let decoded = DeviceDescriptorResponse::decode(&[0x03, 0x40, 0x07, 0xB0]).unwrap();
        assert_eq!(decoded.descriptor, 0);
        assert_eq!(decoded.data, vec![0x07, 0xB0]);
    }

    #[test]
    fn device_descriptor_response_preserves_descriptor_bits() {
        let decoded = DeviceDescriptorResponse::decode(&[0x03, 0x42]).unwrap();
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
            PropertyDescriptionResponse::decode(&encoded).unwrap(),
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
        let decoded = PropertyDescriptionResponse::decode(&encoded).unwrap();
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
        assert!(
            PropertyDescriptionResponse::decode(&[0x03, 0xD9, 0, 1, 2, 3, 0, 1, 0, 0]).is_err()
        );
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
        assert_eq!(PropertyDescriptionRead::decode(&encoded).unwrap(), read);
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
        let encoded = read.encode().unwrap();
        assert_eq!(encoded, [0x03, 0xD5, 1, 2, 0xFF, 0xFF]);
        assert_eq!(PropertyValueRead::decode(&encoded).unwrap(), read);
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
        let encoded_response = response.encode().unwrap();
        assert_eq!(encoded_response, [0x03, 0xD6, 1, 2, 0x21, 0x23, 0xAA, 0xBB]);
        assert_eq!(
            PropertyValueResponse::decode(&encoded_response).unwrap(),
            response
        );

        let write = PropertyValueWrite {
            object_index: 3,
            property_id: 4,
            count: 1,
            start_index: 0xABC,
            data: vec![0x55],
        };
        let encoded_write = write.encode().unwrap();
        assert_eq!(encoded_write, [0x03, 0xD7, 3, 4, 0x1A, 0xBC, 0x55]);
        assert_eq!(PropertyValueWrite::decode(&encoded_write).unwrap(), write);
    }

    #[test]
    fn authorize_apci_codecs_match_wire_vectors_without_debugging_the_key() {
        let request = AuthorizeRequest { key: 0x1234_5678 };
        let encoded = request.encode();
        assert_eq!(encoded, [0x03, 0xD1, 0, 0x12, 0x34, 0x56, 0x78]);
        assert_eq!(AuthorizeRequest::decode(&encoded).unwrap().key, request.key);

        let response = AuthorizeResponse { level: 2 };
        assert_eq!(response.encode(), [0x03, 0xD2, 2]);
        assert_eq!(
            AuthorizeResponse::decode(&response.encode()).unwrap(),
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
            RestartMasterReset::decode(&[0x03, 0x81, 1, 7]).unwrap(),
            request
        );

        let response = RestartMasterResetResponse {
            error_code: 0,
            process_time: 0x1234,
        };
        assert_eq!(response.encode(), [0x03, 0xA1, 0, 0x12, 0x34]);
        assert_eq!(
            RestartMasterResetResponse::decode(&response.encode()).unwrap(),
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
        assert_eq!(read.encode().unwrap(), [0x02, 0x03, 0x12, 0x34]);
        assert_eq!(MemoryRead::decode(&[0x02, 0x03, 0x12, 0x34]).unwrap(), read);
        let response = MemoryResponse {
            address: 0x1234,
            count: 2,
            data: vec![0xAA, 0xBB],
        };
        let encoded = response.encode().unwrap();
        assert_eq!(encoded, [0x02, 0x42, 0x12, 0x34, 0xAA, 0xBB]);
        assert_eq!(MemoryResponse::decode(&encoded).unwrap(), response);
        let write = MemoryWrite {
            address: 0x1234,
            count: 2,
            data: vec![0xAA, 0xBB],
        };
        let encoded = write.encode().unwrap();
        assert_eq!(encoded, [0x02, 0x82, 0x12, 0x34, 0xAA, 0xBB]);
        assert_eq!(MemoryWrite::decode(&encoded).unwrap(), write);

        let user_read = UserMemoryRead {
            address: 0xABCDE,
            count: 3,
        };
        let encoded = user_read.encode().unwrap();
        assert_eq!(encoded, [0x02, 0xC0, 0xA3, 0xBC, 0xDE]);
        assert_eq!(UserMemoryRead::decode(&encoded).unwrap(), user_read);
        let user_response = UserMemoryResponse {
            address: 0xABCDE,
            count: 2,
            data: vec![0xAA, 0xBB],
        };
        let encoded = user_response.encode().unwrap();
        assert_eq!(encoded, [0x02, 0xC1, 0xA2, 0xBC, 0xDE, 0xAA, 0xBB]);
        assert_eq!(UserMemoryResponse::decode(&encoded).unwrap(), user_response);
        let user_write = UserMemoryWrite {
            address: 0xABCDE,
            count: 2,
            data: vec![0xAA, 0xBB],
        };
        let encoded = user_write.encode().unwrap();
        assert_eq!(encoded, [0x02, 0xC2, 0xA2, 0xBC, 0xDE, 0xAA, 0xBB]);
        assert_eq!(UserMemoryWrite::decode(&encoded).unwrap(), user_write);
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
            IndividualAddressSerialResponse::decode(&encoded).unwrap(),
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
}
