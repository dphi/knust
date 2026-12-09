//! CEMI (Common External Message Interface) frame handling.
//!
//! This module provides zero-copy parsing and serialization of CEMI frames
//! according to the KNX specification. CEMI frames are the standard format
//! for KNX telegrams transmitted over KNX/IP networks.

use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::{Component, LogLevel, Timer};
use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
#[cfg(test)]
use crate::protocol::address::{MainGroup, MiddleGroup};
use crate::protocol::{Priority, Telegram, TelegramType};

/// CEMI frame structure with all required fields
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiFrame {
    /// Message code indicating frame type
    pub message_code: MessageCode,

    /// Additional information fields
    pub additional_info: Vec<AdditionalInfo>,

    /// Control field with frame properties
    pub control_field: ControlField,

    /// Decoded Ctrl2 metadata for extended frames; occupies no additional wire byte.
    pub extended_control_field: Option<ExtendedControlField>,

    /// Source individual address
    pub source_addr: IndividualAddress,

    /// Destination address (group or individual)
    pub dest_addr: Address,

    /// Data length (NPDU length)
    pub data_length: u8,

    /// Transport Protocol Control Information
    pub tpci: u8,

    /// Application Protocol Control Information / Data
    pub apci_data: Vec<u8>,
}

impl CemiFrame {
    /// Parse a CEMI frame from raw bytes into owned fields.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is truncated, has an
    /// unsupported message code, or has an inconsistent additional-info or
    /// APCI/data length; returns [`ProtocolError::InvalidAddress`] if a
    /// source or destination address field is malformed.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let timer = Timer::start(Component::Protocol, "cemi_parse");
        log_protocol!(LogLevel::Debug, "Parsing CEMI frame ({} bytes)", data.len());

        // Log complete raw data at trace level
        if !data.is_empty() {
            let hex_data = data
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            log_protocol!(LogLevel::Trace, "Raw CEMI data: {}", hex_data);
        }

        if data.is_empty() {
            log_protocol!(LogLevel::Error, "Empty CEMI frame received");
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Empty CEMI frame".to_string(),
            }
            .into());
        }

        if data.len() < 2 {
            log_protocol!(
                LogLevel::Error,
                "CEMI frame too short: {} bytes (minimum 2)",
                data.len()
            );
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "CEMI frame too short (minimum 2 bytes)".to_string(),
            }
            .into());
        }

        let message_code = MessageCode::from_u8(data[0])?;
        let additional_info_len = data[1] as usize;

        log_protocol!(
            LogLevel::Trace,
            "CEMI message code: {:?}, additional info length: {}",
            message_code,
            additional_info_len
        );

        // Check if we have enough data for additional info
        if data.len() < 2 + additional_info_len {
            let error_msg = format!(
                "Not enough data for additional info (need {}, have {})",
                additional_info_len,
                data.len() - 2
            );
            log_protocol!(LogLevel::Error, "{}", error_msg);
            return Err(ProtocolError::ParseError {
                offset: 1,
                reason: error_msg,
            }
            .into());
        }

        // Parse additional info fields
        let mut additional_info = Vec::new();
        let mut offset = 2;
        let additional_info_end = offset + additional_info_len;

        if additional_info_len > 0 {
            log_protocol!(
                LogLevel::Trace,
                "Parsing {} bytes of additional info",
                additional_info_len
            );
        }

        while offset < additional_info_end {
            if offset + 1 >= data.len() {
                log_protocol!(
                    LogLevel::Error,
                    "Incomplete additional info field at offset {}",
                    offset
                );
                return Err(ProtocolError::ParseError {
                    offset,
                    reason: "Incomplete additional info field".to_string(),
                }
                .into());
            }

            let info_type = data[offset];
            let info_len = data[offset + 1] as usize;

            if offset + 2 + info_len > additional_info_end {
                log_protocol!(
                    LogLevel::Error,
                    "Additional info field extends beyond declared length"
                );
                return Err(ProtocolError::ParseError {
                    offset: offset + 1,
                    reason: "Additional info field extends beyond declared length".to_string(),
                }
                .into());
            }

            let info_data = data[offset + 2..offset + 2 + info_len].to_vec();
            additional_info.push(AdditionalInfo {
                info_type,
                data: info_data,
            });

            log_protocol!(
                LogLevel::Trace,
                "Parsed additional info: type=0x{:02x}, length={}",
                info_type,
                info_len
            );

            offset += 2 + info_len;
        }

        // Now parse the main CEMI frame
        // We need at least: control field (2) + source (2) + dest (2) + data_length (1) = 7 bytes minimum
        if data.len() < offset + 7 {
            return Err(ProtocolError::ParseError {
                offset,
                reason: "Not enough data for CEMI frame header".to_string(),
            }
            .into());
        }

        // Parse 2-byte control field (flags) as per KNX specification
        let flags = u16::from_be_bytes([data[offset], data[offset + 1]]);
        log_protocol!(
            LogLevel::Trace,
            "CEMI control flags: 0x{:04X} (bytes: {:02X} {:02X})",
            flags,
            data[offset],
            data[offset + 1]
        );
        let control_field = ControlField::from_flags(flags);
        offset += 2;

        // Ctrl2 is already part of flags for both standard and extended frames.
        let ext_ctrl = ExtendedControlField::from_u8(flags as u8);
        if ext_ctrl.extended_frame_format != 0 {
            return Err(ProtocolError::ParseError {
                offset: offset - 1,
                reason: "Unsupported cEMI extended frame format".to_string(),
            }
            .into());
        }
        let extended_control_field =
            (control_field.frame_type == FrameType::Extended).then_some(ext_ctrl);

        // Parse source address
        if offset + 1 >= data.len() {
            return Err(ProtocolError::ParseError {
                offset,
                reason: "Missing source address".to_string(),
            }
            .into());
        }
        let source_raw = u16::from_be_bytes([data[offset], data[offset + 1]]);
        let source_addr = IndividualAddress::from_raw(source_raw);
        log_protocol!(
            LogLevel::Trace,
            "CEMI source address: {} (raw: 0x{:04X})",
            source_addr,
            source_raw
        );
        offset += 2;

        // Parse destination address
        if offset + 1 >= data.len() {
            return Err(ProtocolError::ParseError {
                offset,
                reason: "Missing destination address".to_string(),
            }
            .into());
        }
        let dest_raw = u16::from_be_bytes([data[offset], data[offset + 1]]);

        // Use the address type from the control field flags
        let dest_addr = if control_field.destination_address_type == AddressType::Group {
            let group_addr = RawGroupAddress::try_from_raw(dest_raw).map_err(|e| {
                ProtocolError::InvalidAddress {
                    address: format!("0x{dest_raw:04X}"),
                    reason: e.to_string(),
                }
            })?;
            log_protocol!(
                LogLevel::Trace,
                "CEMI destination address: {} (raw: 0x{:04X}, type: Group)",
                group_addr,
                dest_raw
            );
            Address::Group(group_addr)
        } else {
            let individual_addr = IndividualAddress::from_raw(dest_raw);
            log_protocol!(
                LogLevel::Trace,
                "CEMI destination address: {} (raw: 0x{:04X}, type: Individual)",
                individual_addr,
                dest_raw
            );
            Address::Individual(individual_addr)
        };
        offset += 2;

        // Parse data length
        if offset >= data.len() {
            log_protocol!(
                LogLevel::Error,
                "Missing data length field at offset {}",
                offset
            );
            return Err(ProtocolError::ParseError {
                offset,
                reason: "Missing data length field".to_string(),
            }
            .into());
        }
        let data_length = data[offset];
        offset += 1;

        log_protocol!(LogLevel::Trace, "CEMI data length: {}", data_length);

        // Validate data length. The CEMI NPDU length counts APCI/data bytes;
        // the leading TPCI octet is present when data_length is non-zero.
        let zero_length_control_tpci = data_length == 0
            && matches!(
                message_code,
                MessageCode::LDataReq | MessageCode::LDataInd | MessageCode::LDataCon
            )
            && data.get(offset).is_some_and(|tpci| {
                matches!(
                    super::TpciFrame::decode(*tpci),
                    super::TpciFrame::Connect
                        | super::TpciFrame::Disconnect
                        | super::TpciFrame::Ack { .. }
                        | super::TpciFrame::Nak { .. }
                )
            });
        let tpdu_length = if data_length == 0 {
            usize::from(zero_length_control_tpci)
        } else {
            data_length as usize + 1
        };
        if data.len() < offset + tpdu_length {
            let error_msg = format!(
                "Not enough data for payload (need {}, have {})",
                tpdu_length,
                data.len() - offset
            );
            log_protocol!(LogLevel::Error, "{}", error_msg);
            return Err(ProtocolError::ParseError {
                offset,
                reason: error_msg,
            }
            .into());
        }

        if data.len() != offset + tpdu_length {
            return Err(ProtocolError::ParseError {
                offset: offset + tpdu_length,
                reason: format!(
                    "CEMI payload length mismatch: expected {} bytes, got {}",
                    tpdu_length,
                    data.len() - offset
                ),
            }
            .into());
        }

        // Parse TPCI and APCI/Data
        let mut tpci = 0u8;
        let mut apci_data = Vec::new();

        if data_length > 0 {
            tpci = data[offset];
            offset += 1;
            apci_data = data[offset..offset + data_length as usize].to_vec();
        } else if zero_length_control_tpci {
            tpci = data[offset];
        }

        let frame = CemiFrame {
            message_code,
            additional_info,
            control_field,
            extended_control_field,
            source_addr,
            dest_addr,
            data_length,
            tpci,
            apci_data,
        };

        log::debug!(
            target: "protocol",
            "CEMI parsed: code=0x{:02x}, src={}, dst={}, payload={} bytes",
            message_code.to_u8(),
            source_addr,
            match dest_addr {
                Address::Group(addr) => addr.to_string(),
                Address::Individual(addr) => addr.to_string(),
            },
            data_length as usize
        );

        timer.finish_with_message(&format!(
            "CEMI frame parsed: {} -> {}",
            source_addr,
            match dest_addr {
                Address::Group(addr) => addr.to_string(),
                Address::Individual(addr) => addr.to_string(),
            }
        ));

        Ok(frame)
    }

    /// Serialize the CEMI frame to bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] when the hop count cannot be
    /// represented by the three-bit Ctrl2 field, the declared APDU length does
    /// not match its data, or the additional-info fields exceed 255 bytes.
    pub fn serialize(&self) -> Result<Vec<u8>> {
        if self.control_field.hop_count > 7 {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "CEMI hop count must be in 0..=7, got {}",
                    self.control_field.hop_count
                ),
            }
            .into());
        }
        if self.apci_data.len() != usize::from(self.data_length) {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "CEMI APDU length mismatch: header says {}, payload has {} bytes",
                    self.data_length,
                    self.apci_data.len()
                ),
            }
            .into());
        }
        let additional_info_len = self.additional_info.iter().try_fold(0usize, |total, info| {
            total.checked_add(info.data.len())?.checked_add(2)
        });
        if !matches!(additional_info_len, Some(len) if u8::try_from(len).is_ok()) {
            return Err(ProtocolError::InvalidFrame {
                details: "CEMI additional info exceeds the 255-byte wire limit".to_owned(),
            }
            .into());
        }

        let timer = Timer::start(Component::Protocol, "cemi_serialize");
        log_protocol!(
            LogLevel::Debug,
            "Serializing CEMI frame: {} -> {}",
            self.source_addr,
            match self.dest_addr {
                Address::Group(addr) => addr.to_string(),
                Address::Individual(addr) => addr.to_string(),
            }
        );

        let mut result = Vec::new();
        result.push(self.message_code.to_u8());

        let additional_info_data: Vec<u8> = self
            .additional_info
            .iter()
            .flat_map(|info| {
                let mut info_bytes = vec![info.info_type, info.data.len() as u8];
                info_bytes.extend_from_slice(&info.data);
                info_bytes
            })
            .collect();

        result.push(additional_info_data.len() as u8);
        result.extend_from_slice(&additional_info_data);

        log_protocol!(
            LogLevel::Trace,
            "CEMI additional info: {} bytes",
            additional_info_data.len()
        );

        // Standard APDUs fit in 15 octets; longer ones use extended frames.
        let mut flags = self.control_field.to_flags();
        if self.data_length > 14 {
            flags &= !0x8000;
        } else {
            flags |= 0x8000;
        }
        result.extend_from_slice(&flags.to_be_bytes());
        result.extend_from_slice(&self.source_addr.raw().to_be_bytes());

        match self.dest_addr {
            Address::Group(addr) => result.extend_from_slice(&addr.raw().to_be_bytes()),
            Address::Individual(addr) => result.extend_from_slice(&addr.raw().to_be_bytes()),
        }

        result.push(self.data_length);
        if self.data_length > 0 {
            result.push(self.tpci);
            result.extend_from_slice(&self.apci_data);
        } else if matches!(
            super::TpciFrame::decode(self.tpci),
            super::TpciFrame::Connect
                | super::TpciFrame::Disconnect
                | super::TpciFrame::Ack { .. }
                | super::TpciFrame::Nak { .. }
        ) {
            result.push(self.tpci);
        }

        log_protocol!(
            LogLevel::Debug,
            "CEMI frame serialized: {} bytes",
            result.len()
        );
        timer.finish_with_message(&format!("CEMI frame serialized ({} bytes)", result.len()));

        Ok(result)
    }

    pub(crate) fn from_telegram(telegram: &Telegram, message_code: MessageCode) -> Self {
        let mut frame = Self::new(
            message_code,
            telegram.source,
            telegram.destination,
            telegram.encode_apdu(),
        );
        frame.control_field.priority = telegram.priority;
        if matches!(
            telegram.telegram_type,
            TelegramType::IndividualData | TelegramType::IndividualControl
        ) {
            frame.tpci = telegram.tpci;
        }
        frame
    }

    /// Create a new CEMI frame with minimal required fields
    #[must_use]
    pub fn new(
        message_code: MessageCode,
        source_addr: IndividualAddress,
        dest_addr: Address,
        data: Vec<u8>,
    ) -> Self {
        let destination_address_type = match dest_addr {
            Address::Group(_) => AddressType::Group,
            Address::Individual(_) => AddressType::Individual,
        };

        // Use standard frame format with proper flags
        let control_field = ControlField {
            frame_type: FrameType::Standard,
            repeat: false,
            system_broadcast: false,
            priority: Priority::Normal,
            ack_request: false,
            confirm: false,
            destination_address_type,
            hop_count: 6,
        };

        let extended_control_field = None;

        let data_length = data.len() as u8;
        let (tpci, apci_data) = if data.is_empty() {
            (0, Vec::new())
        } else {
            (0x00, data) // Default TPCI for data frames
        };

        CemiFrame {
            message_code,
            additional_info: Vec::new(),
            control_field,
            extended_control_field,
            source_addr,
            dest_addr,
            data_length,
            tpci,
            apci_data,
        }
    }
}

impl TryFrom<&[u8]> for CemiFrame {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyInfo {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::decode(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyReadRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::decode(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyReadResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::decode(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyWriteRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::decode(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyWriteResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::decode(data)
    }
}

impl TryFrom<&[u8]> for CemiPropertyInfoIndication {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

/// CEMI message codes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageCode {
    /// `L_Data.req` - Data request
    LDataReq,

    /// `L_Data.con` - Data confirmation
    LDataCon,

    /// `L_Data.ind` - Data indication
    LDataInd,

    /// `L_Busmon.ind` - Bus monitor indication
    LBusmonInd,

    /// `L_Raw.req` - Raw request
    LRawReq,

    /// `L_Raw.ind` - Raw indication
    LRawInd,

    /// `L_Raw.con` - Raw confirmation
    LRawCon,

    /// `M_PropRead.req` - Property read request
    MPropReadReq,

    /// `M_PropRead.con` - Property read confirmation
    MPropReadCon,

    /// `M_PropWrite.req` - Property write request
    MPropWriteReq,

    /// `M_PropWrite.con` - Property write confirmation
    MPropWriteCon,

    /// `M_PropInfo.ind` - Property information indication
    MPropInfoInd,
}

impl MessageCode {
    fn from_u8(value: u8) -> Result<Self> {
        match value {
            0x11 => Ok(MessageCode::LDataReq),
            0x2E => Ok(MessageCode::LDataCon),
            0x29 => Ok(MessageCode::LDataInd),
            0x2B => Ok(MessageCode::LBusmonInd),
            0x10 => Ok(MessageCode::LRawReq),
            0x2D => Ok(MessageCode::LRawInd),
            0x2F => Ok(MessageCode::LRawCon),
            0xFC => Ok(MessageCode::MPropReadReq),
            0xFB => Ok(MessageCode::MPropReadCon),
            0xF6 => Ok(MessageCode::MPropWriteReq),
            0xF5 => Ok(MessageCode::MPropWriteCon),
            0xF7 => Ok(MessageCode::MPropInfoInd),
            _ => Err(ProtocolError::CemiError {
                message: format!("Unknown message code: 0x{value:02X}"),
            }
            .into()),
        }
    }

    /// Return the message code used in the cEMI wire format.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            MessageCode::LDataReq => 0x11,
            MessageCode::LDataCon => 0x2E,
            MessageCode::LDataInd => 0x29,
            MessageCode::LBusmonInd => 0x2B,
            MessageCode::LRawReq => 0x10,
            MessageCode::LRawInd => 0x2D,
            MessageCode::LRawCon => 0x2F,
            MessageCode::MPropReadReq => 0xFC,
            MessageCode::MPropReadCon => 0xFB,
            MessageCode::MPropWriteReq => 0xF6,
            MessageCode::MPropWriteCon => 0xF5,
            MessageCode::MPropInfoInd => 0xF7,
        }
    }
}

impl TryFrom<u8> for MessageCode {
    type Error = KnxError;

    fn try_from(value: u8) -> Result<Self> {
        Self::from_u8(value)
    }
}

impl From<MessageCode> for u8 {
    fn from(value: MessageCode) -> Self {
        value.to_u8()
    }
}

/// KNXnet/IP cEMI property addressing fields shared by `M_Prop` requests and responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CemiPropertyInfo {
    /// KNX interface-object type identifier.
    pub object_type: u16,
    /// Instance of the interface object on the device.
    pub object_instance: u8,
    /// Property identifier within the object.
    pub property_id: u8,
    /// Number of elements, encoded in four bits (`0..=15`).
    pub number_of_elements: u8,
    /// First element index, encoded in twelve bits (`0..=4095`).
    pub start_index: u16,
}

impl CemiPropertyInfo {
    const LENGTH: usize = 6;

    /// Encode the fixed six-byte property header.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the element count exceeds 15
    /// or the start index exceeds 4095.
    pub fn encode(self) -> Result<[u8; Self::LENGTH]> {
        if self.number_of_elements > 0x0F || self.start_index > 0x0FFF {
            return Err(ProtocolError::InvalidFrame {
                details: "cEMI property element count or start index is out of range".into(),
            }
            .into());
        }
        let index = (u16::from(self.number_of_elements) << 12) | self.start_index;
        Ok([
            (self.object_type >> 8) as u8,
            self.object_type as u8,
            self.object_instance,
            self.property_id,
            (index >> 8) as u8,
            index as u8,
        ])
    }

    /// Decode a fixed six-byte property header.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `bytes` is not exactly six bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: bytes.len(),
                reason: format!(
                    "Expected six-byte cEMI property header, got {}",
                    bytes.len()
                ),
            }
            .into());
        }
        let index = u16::from_be_bytes([bytes[4], bytes[5]]);
        Ok(Self {
            object_type: u16::from_be_bytes([bytes[0], bytes[1]]),
            object_instance: bytes[2],
            property_id: bytes[3],
            number_of_elements: (index >> 12) as u8,
            start_index: index & 0x0FFF,
        })
    }
}

/// `M_PropRead.req` cEMI message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiPropertyReadRequest {
    pub property: CemiPropertyInfo,
}

impl CemiPropertyReadRequest {
    /// Encode a property read request.
    ///
    /// # Errors
    ///
    /// Returns the header validation error from [`CemiPropertyInfo::encode`].
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![MessageCode::MPropReadReq.to_u8()];
        bytes.extend_from_slice(&self.property.encode()?);
        Ok(bytes)
    }

    /// Decode a property read request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if the message code is wrong or
    /// the property header is not exactly six bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.first() != Some(&MessageCode::MPropReadReq.to_u8()) {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Expected M_PropRead.req".into(),
            }
            .into());
        }
        Ok(Self {
            property: CemiPropertyInfo::decode(&bytes[1..])?,
        })
    }
}

/// `M_PropRead.con` cEMI message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiPropertyReadResponse {
    /// Property address and number of elements returned.
    pub property: CemiPropertyInfo,
    /// Encoded property data; empty for an error response.
    pub data: Vec<u8>,
    /// cEMI error code when the element count is zero.
    pub error_code: Option<u8>,
}

impl CemiPropertyReadResponse {
    /// Encode a property read confirmation.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the property header is out
    /// of range, an error response contains data or lacks an error code, or a
    /// successful response lacks data or includes an error code.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![MessageCode::MPropReadCon.to_u8()];
        bytes.extend_from_slice(&self.property.encode()?);
        if self.property.number_of_elements == 0 {
            let Some(error_code) = self.error_code else {
                return Err(ProtocolError::InvalidFrame {
                    details: "cEMI property read error response needs an error code".into(),
                }
                .into());
            };
            if !self.data.is_empty() {
                return Err(ProtocolError::InvalidFrame {
                    details: "cEMI property read error response cannot contain data".into(),
                }
                .into());
            }
            bytes.push(error_code);
        } else {
            if self.error_code.is_some() || self.data.is_empty() {
                return Err(ProtocolError::InvalidFrame {
                    details: "cEMI property read response needs data and no error code".into(),
                }
                .into());
            }
            bytes.extend_from_slice(&self.data);
        }
        Ok(bytes)
    }

    /// Decode a property read confirmation.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if the message code or length is
    /// invalid, an error response lacks its error byte, or a successful
    /// response contains no data.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.first() != Some(&MessageCode::MPropReadCon.to_u8()) || bytes.len() < 7 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Invalid M_PropRead.con frame".into(),
            }
            .into());
        }
        let property = CemiPropertyInfo::decode(&bytes[1..7])?;
        if property.number_of_elements == 0 {
            if bytes.len() != 8 {
                return Err(ProtocolError::ParseError {
                    offset: bytes.len(),
                    reason: "M_PropRead.con error response must carry one error code".into(),
                }
                .into());
            }
            Ok(Self {
                property,
                data: Vec::new(),
                error_code: Some(bytes[7]),
            })
        } else if bytes.len() == 7 {
            Err(ProtocolError::ParseError {
                offset: bytes.len(),
                reason: "M_PropRead.con response has no data".into(),
            }
            .into())
        } else {
            Ok(Self {
                property,
                data: bytes[7..].to_vec(),
                error_code: None,
            })
        }
    }
}

/// `M_PropWrite.req` cEMI message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiPropertyWriteRequest {
    /// Property address and number of elements to write.
    pub property: CemiPropertyInfo,
    /// Encoded element data; a write request requires at least one byte.
    pub data: Vec<u8>,
}

impl CemiPropertyWriteRequest {
    /// Encode a property write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the property header is out
    /// of range, the element count is zero, or the data is empty.
    pub fn encode(&self) -> Result<Vec<u8>> {
        if self.data.is_empty() || self.property.number_of_elements == 0 {
            return Err(ProtocolError::InvalidFrame {
                details: "cEMI property write request needs elements and data".into(),
            }
            .into());
        }
        let mut bytes = vec![MessageCode::MPropWriteReq.to_u8()];
        bytes.extend_from_slice(&self.property.encode()?);
        bytes.extend_from_slice(&self.data);
        Ok(bytes)
    }

    /// Decode a property write request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if the message code is wrong,
    /// the header or data is missing, or the element count is zero.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.first() != Some(&MessageCode::MPropWriteReq.to_u8()) || bytes.len() <= 7 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Invalid M_PropWrite.req frame".into(),
            }
            .into());
        }
        let property = CemiPropertyInfo::decode(&bytes[1..7])?;
        if property.number_of_elements == 0 {
            return Err(ProtocolError::ParseError {
                offset: 5,
                reason: "M_PropWrite.req cannot have zero elements".into(),
            }
            .into());
        }
        Ok(Self {
            property,
            data: bytes[7..].to_vec(),
        })
    }
}

/// `M_PropWrite.con` cEMI message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiPropertyWriteResponse {
    /// Property address and element count in the confirmation.
    pub property: CemiPropertyInfo,
    /// Optional cEMI error byte supplied by the device.
    pub error_code: Option<u8>,
}

impl CemiPropertyWriteResponse {
    /// Encode a property write confirmation.
    ///
    /// # Errors
    ///
    /// Returns the header validation error from [`CemiPropertyInfo::encode`].
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![MessageCode::MPropWriteCon.to_u8()];
        bytes.extend_from_slice(&self.property.encode()?);
        if let Some(error_code) = self.error_code {
            bytes.push(error_code);
        }
        Ok(bytes)
    }

    /// Decode a property write confirmation.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if the message code is wrong or
    /// the confirmation is not seven or eight bytes long.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.first() != Some(&MessageCode::MPropWriteCon.to_u8())
            || !(7..=8).contains(&bytes.len())
        {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Invalid M_PropWrite.con frame".into(),
            }
            .into());
        }
        Ok(Self {
            property: CemiPropertyInfo::decode(&bytes[1..7])?,
            error_code: bytes.get(7).copied(),
        })
    }
}

/// A spontaneous property read response announced by a KNXnet/IP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CemiPropertyInfoIndication {
    pub object_type: u16,
    pub object_instance: u8,
    pub property_id: u8,
    /// Number of elements, encoded in four bits (0 through 15).
    pub element_count: u8,
    /// First element index, encoded in twelve bits (0 through 4095).
    pub start_index: u16,
    /// Raw property bytes following the fixed header.
    pub data: Vec<u8>,
}

impl CemiPropertyInfoIndication {
    /// Decode a complete `M_PropInfo.ind` cEMI message.
    ///
    /// # Errors
    ///
    /// Returns `ProtocolError::ParseError` if the message code is not
    /// `M_PropInfo.ind` or the fixed property header is truncated.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.first() != Some(&MessageCode::MPropInfoInd.to_u8()) {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Expected M_PropInfo.ind".to_string(),
            }
            .into());
        }
        if bytes.len() < 7 {
            return Err(ProtocolError::ParseError {
                offset: bytes.len(),
                reason: "Truncated M_PropInfo.ind property header".to_string(),
            }
            .into());
        }

        let element_index = u16::from_be_bytes([bytes[5], bytes[6]]);
        Ok(Self {
            object_type: u16::from_be_bytes([bytes[1], bytes[2]]),
            object_instance: bytes[3],
            property_id: bytes[4],
            element_count: (element_index >> 12) as u8,
            start_index: element_index & 0x0fff,
            data: bytes[7..].to_vec(),
        })
    }

    /// Encode this property indication as a complete cEMI message.
    ///
    /// # Errors
    ///
    /// Returns `ProtocolError::InvalidFrame` if the element count or start
    /// index do not fit their wire fields.
    pub fn serialize(&self) -> Result<Vec<u8>> {
        if self.element_count > 0x0f || self.start_index > 0x0fff {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "M_PropInfo.ind element count/index out of range: {}/{}",
                    self.element_count, self.start_index
                ),
            }
            .into());
        }

        let mut bytes = Vec::with_capacity(7 + self.data.len());
        bytes.push(MessageCode::MPropInfoInd.to_u8());
        bytes.extend_from_slice(&self.object_type.to_be_bytes());
        bytes.push(self.object_instance);
        bytes.push(self.property_id);
        let element_index = (u16::from(self.element_count) << 12) | self.start_index;
        bytes.extend_from_slice(&element_index.to_be_bytes());
        bytes.extend_from_slice(&self.data);
        Ok(bytes)
    }
}

/// Frame type enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameType {
    /// Extended frame (0)
    Extended,
    /// Standard frame (1)
    Standard,
}

/// Address type enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressType {
    /// Individual address (0)
    Individual,
    /// Group address (1)
    Group,
}

/// CEMI control field
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlField {
    /// Frame type (0 = extended, 1 = standard)
    pub frame_type: FrameType,

    /// Repeat flag
    pub repeat: bool,

    /// System broadcast
    pub system_broadcast: bool,

    /// Priority (0 = system, 1 = normal, 2 = urgent, 3 = low)
    pub priority: Priority,

    /// Acknowledge request
    pub ack_request: bool,

    /// Confirm flag
    pub confirm: bool,

    /// Destination address type (0 = individual, 1 = group)
    pub destination_address_type: AddressType,

    /// Hop count (0-7)
    pub hop_count: u8,
}

impl ControlField {
    #[cfg(test)]
    fn from_u8(value: u8) -> Self {
        let frame_type = if (value & 0x80) != 0 {
            FrameType::Standard
        } else {
            FrameType::Extended
        };

        let repeat = (value & 0x20) != 0;
        let system_broadcast = (value & 0x10) != 0;

        let priority = Priority::from_u8(value >> 2);

        let ack_request = (value & 0x02) != 0;
        let confirm = (value & 0x01) != 0;

        // For standard frames, we need to determine destination address type from context
        // For extended frames, it will be overridden from the extended control field
        ControlField {
            frame_type,
            repeat,
            system_broadcast,
            priority,
            ack_request,
            confirm,
            destination_address_type: AddressType::Group, // Default, will be updated
            hop_count: 6,                                 // Default hop count
        }
    }

    fn from_flags(flags: u16) -> Self {
        // Parse the 2-byte CEMI control field according to KNX specification
        // Byte 1 (high byte): Frame type, repeat, broadcast, priority, ack, confirm
        // Byte 0 (low byte): destination address type, hop count, extended frame format

        let high_byte = (flags >> 8) as u8;
        let low_byte = flags as u8;

        let frame_type = if (high_byte & 0x80) != 0 {
            FrameType::Standard
        } else {
            FrameType::Extended
        };

        let repeat = (high_byte & 0x20) == 0; // Note: 0 = repeat, 1 = do not repeat
        let system_broadcast = (high_byte & 0x10) == 0; // Note: 0 = system broadcast, 1 = broadcast

        let priority = Priority::from_u8(high_byte >> 2);

        let ack_request = (high_byte & 0x02) != 0;
        let confirm = (high_byte & 0x01) != 0;

        // Parse destination address type from low byte
        let destination_address_type = if (low_byte & 0x80) != 0 {
            AddressType::Group
        } else {
            AddressType::Individual
        };

        // Parse hop count from low byte (bits 6-4)
        let hop_count = (low_byte >> 4) & 0x07;

        ControlField {
            frame_type,
            repeat,
            system_broadcast,
            priority,
            ack_request,
            confirm,
            destination_address_type,
            hop_count,
        }
    }

    #[cfg(test)]
    fn to_u8(self) -> u8 {
        let mut result = 0u8;

        if self.frame_type == FrameType::Standard {
            result |= 0x80;
        }
        if self.repeat {
            result |= 0x20;
        }
        if self.system_broadcast {
            result |= 0x10;
        }

        result |= self.priority.to_u8() << 2;

        if self.ack_request {
            result |= 0x02;
        }
        if self.confirm {
            result |= 0x01;
        }

        result
    }

    fn to_flags(self) -> u16 {
        // Convert to 2-byte CEMI control field format
        let mut high_byte = 0u8;
        let mut low_byte = 0u8;

        // High byte
        if self.frame_type == FrameType::Standard {
            high_byte |= 0x80;
        }
        if !self.repeat {
            // Note: inverted logic
            high_byte |= 0x20;
        }
        if !self.system_broadcast {
            // Note: inverted logic
            high_byte |= 0x10;
        }

        high_byte |= self.priority.to_u8() << 2;

        if self.ack_request {
            high_byte |= 0x02;
        }
        if self.confirm {
            high_byte |= 0x01;
        }

        // Low byte
        if self.destination_address_type == AddressType::Group {
            low_byte |= 0x80;
        }

        low_byte |= (self.hop_count & 0x07) << 4;

        (u16::from(high_byte) << 8) | u16::from(low_byte)
    }
}

/// Decoded Ctrl2 metadata for extended frames; occupies no additional wire byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedControlField {
    /// Destination address type (0 = individual, 1 = group)
    pub destination_address_type: AddressType,

    /// Hop count (0-7)
    pub hop_count: u8,

    /// Extended frame format (0-15)
    pub extended_frame_format: u8,
}

impl ExtendedControlField {
    fn from_u8(value: u8) -> Self {
        let destination_address_type = if (value & 0x80) != 0 {
            AddressType::Group
        } else {
            AddressType::Individual
        };

        let hop_count = (value >> 4) & 0x07;
        let extended_frame_format = value & 0x0F;

        ExtendedControlField {
            destination_address_type,
            hop_count,
            extended_frame_format,
        }
    }

    #[cfg(test)]
    fn to_u8(self) -> u8 {
        let mut result = 0u8;

        if self.destination_address_type == AddressType::Group {
            result |= 0x80;
        }

        result |= (self.hop_count & 0x07) << 4;
        result |= self.extended_frame_format & 0x0F;

        result
    }
}

/// Additional information field
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdditionalInfo {
    /// Information type
    pub info_type: u8,

    /// Information data
    pub data: Vec<u8>,
}

impl AdditionalInfo {
    /// Create a new additional info field
    #[must_use]
    pub fn new(info_type: u8, data: Vec<u8>) -> Self {
        Self { info_type, data }
    }

    /// Get the total length of this additional info field (including header)
    #[must_use]
    pub fn total_length(&self) -> usize {
        2 + self.data.len() // type + length + data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn property_header_try_from_uses_wire_decoder() {
        let bytes = [0, 1, 2, 3, 0x10, 4];
        let decoded = CemiPropertyInfo::try_from(bytes.as_slice()).unwrap();
        assert_eq!(decoded.encode().unwrap(), bytes);
        assert!(CemiPropertyInfo::try_from(&bytes[..5]).is_err());
        assert!(CemiPropertyInfoIndication::try_from(&bytes[..]).is_err());
    }

    #[test]
    fn cemi_try_from_matches_parser_for_valid_and_invalid_bytes() {
        let data = [0x11, 0x00, 0xbc, 0xe0, 0x12, 0x34, 0x56, 0x78, 0x00];
        let parsed = CemiFrame::parse(&data).unwrap();
        assert_eq!(CemiFrame::try_from(data.as_slice()).unwrap(), parsed);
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
            let parsed = MessageCode::from_u8(byte).unwrap();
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
        let wire = frame.serialize().unwrap();
        assert_eq!(wire[0], 0xF7);
        assert_eq!(CemiFrame::parse(&wire).unwrap(), frame);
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
        let read_wire = read.encode().unwrap();
        assert_eq!(read_wire, [0xFC, 0x00, 0x29, 1, 9, 0x20, 3]);
        assert_eq!(CemiPropertyReadRequest::decode(&read_wire).unwrap(), read);

        let read_response = CemiPropertyReadResponse {
            property,
            data: vec![0xAA, 0xBB],
            error_code: None,
        };
        let read_response_wire = read_response.encode().unwrap();
        assert_eq!(
            read_response_wire,
            [0xFB, 0x00, 0x29, 1, 9, 0x20, 3, 0xAA, 0xBB]
        );
        assert_eq!(
            CemiPropertyReadResponse::decode(&read_response_wire).unwrap(),
            read_response
        );

        let write = CemiPropertyWriteRequest {
            property,
            data: vec![0xAA, 0xBB],
        };
        let write_wire = write.encode().unwrap();
        assert_eq!(write_wire, [0xF6, 0x00, 0x29, 1, 9, 0x20, 3, 0xAA, 0xBB]);
        assert_eq!(
            CemiPropertyWriteRequest::decode(&write_wire).unwrap(),
            write
        );

        let write_response = CemiPropertyWriteResponse {
            property,
            error_code: None,
        };
        let write_response_wire = write_response.encode().unwrap();
        assert_eq!(write_response_wire, [0xF5, 0x00, 0x29, 1, 9, 0x20, 3]);
        assert_eq!(
            CemiPropertyWriteResponse::decode(&write_response_wire).unwrap(),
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
        let wire = error.encode().unwrap();
        assert_eq!(wire, [0xFB, 0x00, 0x29, 1, 9, 0, 0, 0x0B]);
        assert_eq!(CemiPropertyReadResponse::decode(&wire).unwrap(), error);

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
        let indication = CemiPropertyInfoIndication::parse(&wire).unwrap();

        assert_eq!(indication.object_type, 0);
        assert_eq!(indication.object_instance, 1);
        assert_eq!(indication.property_id, 0x36);
        assert_eq!(indication.element_count, 1);
        assert_eq!(indication.start_index, 1);
        assert_eq!(indication.data, [0x00, 0xC5, 0, 0, 0, 0]);
        assert_eq!(indication.serialize().unwrap(), wire);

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
            let mut telegram = Telegram::group_write("1/2/3".parse().unwrap(), vec![1]);
            telegram.source = IndividualAddress::new(1, 1, 1);
            telegram.priority = priority;
            for service in [MessageCode::LDataReq, MessageCode::LDataInd] {
                let wire = CemiFrame::from_telegram(&telegram, service)
                    .serialize()
                    .unwrap();
                assert_eq!((wire[2] >> 2) & 3, bits);
                let received = CemiFrame::parse(&wire).unwrap();
                assert_eq!(received.control_field.priority, priority);
                assert_eq!(
                    Telegram::from_cemi_frame(received).unwrap().priority,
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
        let dest =
            Address::Group(RawGroupAddress::try_from_raw(0x1234).expect("Valid test address"));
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

        let frame = CemiFrame::parse(&data).unwrap();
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
        let mut frame =
            CemiFrame::parse(&[0x11, 0x00, 0xBC, 0xE0, 0x12, 0x34, 0x56, 0x78, 0x00]).unwrap();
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
                let frame = CemiFrame::parse(&wire).unwrap();
                assert_eq!(frame.tpci, tpci);
                assert_eq!(frame.serialize().unwrap(), wire);
            }
        }
    }

    #[test]
    fn rejects_apdu_length_mismatch_and_u8_overflow() {
        let source = IndividualAddress::new(1, 1, 1);
        let destination = Address::Group(RawGroupAddress::try_from_raw(1).unwrap());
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
            let frame = CemiFrame::parse(&wire).unwrap();
            assert_eq!(frame.source_addr.raw(), 0x1234);
            assert_eq!(
                frame.dest_addr,
                Address::Group(RawGroupAddress::try_from_raw(0x5678).unwrap())
            );
            assert_eq!(frame.apci_data.len(), usize::from(length));
            assert_eq!(frame.serialize().unwrap(), wire);
            let mut frame = frame;
            frame.control_field.frame_type = FrameType::Standard;
            assert_eq!(frame.serialize().unwrap(), wire);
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

        let frame = CemiFrame::parse(&data).unwrap();
        assert_eq!(frame.additional_info.len(), 1);
        assert_eq!(frame.additional_info[0].info_type, 0x01);
        assert_eq!(frame.additional_info[0].data, vec![0xAA, 0xBB]);
        assert_eq!(frame.data_length, 1);
        assert_eq!(frame.apci_data, vec![0x81]);
    }

    #[test]
    fn additional_info_must_fit_the_wire_length() {
        let wire = [0x11, 0x00, 0xbc, 0xe0, 0x12, 0x34, 0x56, 0x78, 0x00];
        let mut frame = CemiFrame::parse(&wire).unwrap();
        frame.additional_info = vec![AdditionalInfo::new(1, vec![0xaa; 253])];
        let encoded = frame.serialize().unwrap();
        assert_eq!(encoded[1], u8::MAX);
        assert_eq!(
            CemiFrame::parse(&encoded).unwrap().additional_info,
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
}
