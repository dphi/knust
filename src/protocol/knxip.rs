//! KNX/IP protocol message structures and handling.
//!
//! This module implements the KNX/IP protocol messages used for connection
//! establishment, data transmission, and connection management.

use crate::error::{KnxError, ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::address::IndividualAddress;
use std::net::{IpAddr, SocketAddr};

/// KNX/IP service types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
#[non_exhaustive]
pub enum ServiceType {
    /// Service code `0x0201`.
    SearchRequest = 0x0201,
    /// Service code `0x0202`.
    SearchResponse = 0x0202,
    /// Service code `0x0203`.
    DescriptionRequest = 0x0203,
    /// Service code `0x0204`.
    DescriptionResponse = 0x0204,
    /// Service code `0x0205`.
    ConnectRequest = 0x0205,
    /// Service code `0x0206`.
    ConnectResponse = 0x0206,
    /// Service code `0x0207`.
    ConnectionstateRequest = 0x0207,
    /// Service code `0x0208`.
    ConnectionstateResponse = 0x0208,
    /// Service code `0x0209`.
    DisconnectRequest = 0x0209,
    /// Service code `0x020A`.
    DisconnectResponse = 0x020A,
    /// Service code `0x020B`.
    SearchRequestExtended = 0x020B,
    /// Service code `0x020C`.
    SearchResponseExtended = 0x020C,
    /// Service code `0x0310`.
    DeviceConfigurationRequest = 0x0310,
    /// Service code `0x0311`.
    DeviceConfigurationAck = 0x0311,
    /// Service code `0x0420`.
    TunnellingRequest = 0x0420,
    /// Service code `0x0421`.
    TunnellingAck = 0x0421,
    /// Service code `0x0422`.
    TunnellingFeatureGet = 0x0422,
    /// Service code `0x0423`.
    TunnellingFeatureResponse = 0x0423,
    /// Service code `0x0424`.
    TunnellingFeatureSet = 0x0424,
    /// Service code `0x0425`.
    TunnellingFeatureInfo = 0x0425,
    /// Service code `0x0530`.
    RoutingIndication = 0x0530,
    /// Service code `0x0531`.
    RoutingLostMessage = 0x0531,
    /// Service code `0x0532`.
    RoutingBusy = 0x0532,
    /// Service code `0x0950`.
    SecureWrapper = 0x0950,
    /// Service code `0x0951`.
    SessionRequest = 0x0951,
    /// Service code `0x0952`.
    SessionResponse = 0x0952,
    /// Service code `0x0953`.
    SessionAuthenticate = 0x0953,
    /// Service code `0x0954`.
    SessionStatus = 0x0954,
    /// Service code `0x0955`.
    TimerNotify = 0x0955,
}

impl ServiceType {
    /// Convert a KNX/IP service code, returning `None` for an unknown code.
    #[must_use]
    pub fn from_u16(value: u16) -> Option<Self> {
        match value {
            0x0201 => Some(Self::SearchRequest),
            0x0202 => Some(Self::SearchResponse),
            0x0203 => Some(Self::DescriptionRequest),
            0x0204 => Some(Self::DescriptionResponse),
            0x0205 => Some(Self::ConnectRequest),
            0x0206 => Some(Self::ConnectResponse),
            0x0207 => Some(Self::ConnectionstateRequest),
            0x0208 => Some(Self::ConnectionstateResponse),
            0x0209 => Some(Self::DisconnectRequest),
            0x020A => Some(Self::DisconnectResponse),
            0x020B => Some(Self::SearchRequestExtended),
            0x020C => Some(Self::SearchResponseExtended),
            0x0310 => Some(Self::DeviceConfigurationRequest),
            0x0311 => Some(Self::DeviceConfigurationAck),
            0x0420 => Some(Self::TunnellingRequest),
            0x0421 => Some(Self::TunnellingAck),
            0x0422 => Some(Self::TunnellingFeatureGet),
            0x0423 => Some(Self::TunnellingFeatureResponse),
            0x0424 => Some(Self::TunnellingFeatureSet),
            0x0425 => Some(Self::TunnellingFeatureInfo),
            0x0530 => Some(Self::RoutingIndication),
            0x0531 => Some(Self::RoutingLostMessage),
            0x0532 => Some(Self::RoutingBusy),
            0x0950 => Some(Self::SecureWrapper),
            0x0951 => Some(Self::SessionRequest),
            0x0952 => Some(Self::SessionResponse),
            0x0953 => Some(Self::SessionAuthenticate),
            0x0954 => Some(Self::SessionStatus),
            0x0955 => Some(Self::TimerNotify),
            _ => None,
        }
    }
}

impl TryFrom<u16> for ServiceType {
    type Error = ProtocolError;

    fn try_from(value: u16) -> std::result::Result<Self, Self::Error> {
        Self::from_u16(value).ok_or_else(|| ProtocolError::InvalidFrame {
            details: format!("Unknown KNX/IP service type {value:#06x}"),
        })
    }
}

impl From<ServiceType> for u16 {
    fn from(value: ServiceType) -> Self {
        value as Self
    }
}

/// KNX/IP header structure
#[derive(Debug, Clone)]
pub struct KnxIpHeader {
    /// Header length in bytes; KNX/IP 1.0 uses six bytes.
    pub header_length: u8,
    /// KNX/IP protocol version byte; version 1.0 is `0x10`.
    pub protocol_version: u8,
    /// Service identified by the header.
    pub service_type: ServiceType,
    /// Total frame length in bytes, including the header.
    pub total_length: u16,
}

impl KnxIpHeader {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 6;

    /// Create a version 1.0 header for a body of the given length.
    ///
    /// # Panics
    ///
    /// Panics if the body and header exceed the 16-bit frame length limit.
    #[must_use]
    pub fn new(service_type: ServiceType, body_length: u16) -> Self {
        Self::try_new(service_type, usize::from(body_length))
            .expect("KNX/IP frame length must fit in 16 bits")
    }

    /// Create a version 1.0 header after checking the total frame length.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the body and header exceed
    /// the 16-bit frame length limit.
    pub fn try_new(service_type: ServiceType, body_length: usize) -> Result<Self> {
        let total_length = body_length
            .checked_add(Self::LENGTH)
            .and_then(|length| u16::try_from(length).ok())
            .ok_or_else(|| ProtocolError::InvalidFrame {
                details: format!(
                    "KNX/IP body length {body_length} exceeds the 16-bit frame length limit"
                ),
            })?;
        Ok(Self {
            header_length: Self::LENGTH as u8,
            protocol_version: 0x10,
            service_type,
            total_length,
        })
    }

    /// Parse a KNX/IP header from the beginning of `data`.
    ///
    /// This reads the declared total length but does not check it against the
    /// available bytes or validate the frame body.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::LENGTH`], the declared header length field is wrong, or the
    /// service type is unrecognized; returns
    /// [`ProtocolError::UnsupportedVersion`] if the protocol version isn't `0x10`.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            log_protocol!(
                LogLevel::Warn,
                "KNX/IP header too short: {} bytes",
                data.len()
            );
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Header too short: {} bytes", data.len()),
            }
            .into());
        }

        let header_length = data[0];
        let protocol_version = data[1];
        let service_type_raw = u16::from_be_bytes([data[2], data[3]]);
        let total_length = u16::from_be_bytes([data[4], data[5]]);

        if header_length != Self::LENGTH as u8 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Invalid header length: {header_length}"),
            }
            .into());
        }

        if protocol_version != 0x10 {
            log_protocol!(
                LogLevel::Warn,
                "KNX/IP unsupported version: 0x{:02X}",
                protocol_version
            );
            return Err(ProtocolError::UnsupportedVersion {
                version: protocol_version,
            }
            .into());
        }

        let Some(service_type) = ServiceType::from_u16(service_type_raw) else {
            log_protocol!(
                LogLevel::Warn,
                "KNX/IP unknown service type: 0x{:04X}",
                service_type_raw
            );
            return Err(ProtocolError::ParseError {
                offset: 2,
                reason: format!("Unknown service type: 0x{service_type_raw:04X}"),
            }
            .into());
        };

        log_protocol!(
            LogLevel::Trace,
            "KNX/IP header: service=0x{:04X} ({:?}) total_len={}",
            service_type_raw,
            service_type,
            total_length
        );

        Ok(Self {
            header_length,
            protocol_version,
            service_type,
            total_length,
        })
    }

    /// Encode the header fields as stored, without validating their consistency.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.push(self.header_length);
        data.push(self.protocol_version);
        data.extend_from_slice(&u16::from(self.service_type).to_be_bytes());
        data.extend_from_slice(&self.total_length.to_be_bytes());
        data
    }
}

/// Host Protocol Address Information (HPAI)
#[derive(Debug, Clone)]
pub struct Hpai {
    /// Host protocol code, such as [`Self::PROTOCOL_UDP`] or [`Self::PROTOCOL_TCP`].
    pub host_protocol_code: u8,
    /// Host address. Serialization supports IPv4; IPv6 becomes `0.0.0.0`.
    pub ip_addr: IpAddr,
    /// UDP or TCP port; zero is used for route-back endpoints.
    pub port: u16,
}

impl Hpai {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 8;
    /// HPAI protocol code for UDP over IPv4.
    pub const PROTOCOL_UDP: u8 = 0x01;
    /// HPAI protocol code for TCP over IPv4.
    pub const PROTOCOL_TCP: u8 = 0x02;

    /// Construct a UDP endpoint from a socket address.
    #[must_use]
    pub fn new(addr: SocketAddr) -> Self {
        Self {
            host_protocol_code: Self::PROTOCOL_UDP, // Default to UDP
            ip_addr: addr.ip(),
            port: addr.port(),
        }
    }

    /// UDP route-back HPAI (0.0.0.0:0): tells the gateway to reply to the
    /// source address of the received packet. Required when the client reaches
    /// the gateway across NAT/routing and cannot advertise a directly-reachable IP.
    #[must_use]
    pub fn new_with_route_back() -> Self {
        Self {
            host_protocol_code: Self::PROTOCOL_UDP,
            ip_addr: IpAddr::V4([0, 0, 0, 0].into()),
            port: 0,
        }
    }

    /// Construct a TCP route-back endpoint with address `0.0.0.0:0`.
    #[must_use]
    pub fn new_with_tcp_route_back() -> Self {
        Self {
            host_protocol_code: Self::PROTOCOL_TCP,
            ip_addr: IpAddr::V4([0, 0, 0, 0].into()),
            port: 0,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::LENGTH`] or the declared structure length field is wrong.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("HPAI too short: {} bytes", data.len()),
            }
            .into());
        }

        let structure_length = data[0];
        let host_protocol_code = data[1];
        let ip_bytes = [data[2], data[3], data[4], data[5]];
        let port = u16::from_be_bytes([data[6], data[7]]);

        if structure_length != Self::LENGTH as u8 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Invalid HPAI length: {structure_length}"),
            }
            .into());
        }

        let ip_addr = IpAddr::V4(ip_bytes.into());

        Ok(Self {
            host_protocol_code,
            ip_addr,
            port,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.push(Self::LENGTH as u8);
        data.push(self.host_protocol_code);

        match self.ip_addr {
            IpAddr::V4(ip) => data.extend_from_slice(&ip.octets()),
            IpAddr::V6(_) => {
                // For now, only support IPv4
                data.extend_from_slice(&[0, 0, 0, 0]);
            }
        }

        data.extend_from_slice(&self.port.to_be_bytes());
        data
    }

    /// Return the endpoint as a socket address.
    #[must_use]
    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::new(self.ip_addr, self.port)
    }
}

/// Connection Request Information (CRI)
#[derive(Debug, Clone)]
pub struct ConnectionRequestInfo {
    /// Requested connection type, such as tunnelling or device management.
    pub connection_type: u8,
    /// Requested KNX layer for a tunnelling connection.
    pub knx_layer: u8,
    /// Reserved byte retained from the wire representation.
    pub reserved: u8,
    /// Optional individual address to request from the gateway. When set, the
    /// CRI is serialized in the 6-byte extended form carrying this address.
    pub individual_address: Option<IndividualAddress>,
}

impl ConnectionRequestInfo {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 4;
    /// Length of the extended CRI carrying a requested individual address.
    pub const EXTENDED_LENGTH: usize = 6;
    /// Connection type code for device management.
    pub const DEVICE_MANAGEMENT_CONNECTION: u8 = 0x03;
    /// Connection type code for tunnelling.
    pub const TUNNEL_CONNECTION: u8 = 0x04;
    /// Tunnelling layer code for the KNX link layer.
    pub const TUNNEL_LINKLAYER: u8 = 0x02;

    /// Create a link-layer tunnelling request without a requested individual address.
    #[must_use]
    pub fn new_with_tunnel() -> Self {
        Self {
            connection_type: Self::TUNNEL_CONNECTION,
            knx_layer: Self::TUNNEL_LINKLAYER,
            reserved: 0,
            individual_address: None,
        }
    }

    /// Build a CRI for a KNXnet/IP device-management connection.
    #[must_use]
    pub fn new_with_device_management() -> Self {
        Self {
            connection_type: Self::DEVICE_MANAGEMENT_CONNECTION,
            knx_layer: 0,
            reserved: 0,
            individual_address: None,
        }
    }

    /// # Errors
    ///
    /// Returns a parse error when the CRI length does not match its connection
    /// type or the input is truncated.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < 2 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("CRI too short: {} bytes", data.len()),
            }
            .into());
        }

        let structure_length = data[0] as usize;
        let connection_type = data[1];
        if data.len() < structure_length {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("CRI too short: {} bytes", data.len()),
            }
            .into());
        }

        if connection_type == Self::TUNNEL_CONNECTION
            && matches!(structure_length, Self::LENGTH | Self::EXTENDED_LENGTH)
        {
            let individual_address = if structure_length == Self::EXTENDED_LENGTH {
                Some(IndividualAddress::from_raw(u16::from_be_bytes([
                    data[4], data[5],
                ])))
            } else {
                None
            };
            return Ok(Self {
                connection_type,
                knx_layer: data[2],
                reserved: data[3],
                individual_address,
            });
        }

        if structure_length == 2 && connection_type != Self::TUNNEL_CONNECTION {
            return Ok(Self {
                connection_type,
                knx_layer: 0,
                reserved: 0,
                individual_address: None,
            });
        }

        Err(ProtocolError::ParseError {
            offset: 0,
            reason: format!(
                "Invalid CRI length {structure_length} for connection type 0x{connection_type:02X}"
            ),
        }
        .into())
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        if self.connection_type != Self::TUNNEL_CONNECTION {
            return vec![2, self.connection_type];
        }

        if let Some(addr) = self.individual_address {
            log_protocol!(
                LogLevel::Debug,
                "ConnectRequest: requesting address={}",
                addr
            );
            let [addr_high, addr_low] = addr.raw().to_be_bytes();
            return vec![
                Self::EXTENDED_LENGTH as u8,
                self.connection_type,
                self.knx_layer,
                self.reserved,
                addr_high,
                addr_low,
            ];
        }

        vec![
            Self::LENGTH as u8,
            self.connection_type,
            self.knx_layer,
            self.reserved,
        ]
    }
}

/// Connect Request message
#[derive(Debug, Clone)]
pub struct ConnectRequest {
    /// Endpoint for control messages and connection-state requests.
    pub control_endpoint: Hpai,
    /// Endpoint for tunnelling data.
    pub data_endpoint: Hpai,
    /// Connection type and optional requested individual address.
    pub cri: ConnectionRequestInfo,
}

impl ConnectRequest {
    /// Create a tunnelling request with explicit control and data endpoints.
    #[must_use]
    pub fn new(control_addr: SocketAddr, data_addr: SocketAddr) -> Self {
        Self {
            control_endpoint: Hpai::new(control_addr),
            data_endpoint: Hpai::new(data_addr),
            cri: ConnectionRequestInfo::new_with_tunnel(),
        }
    }

    /// Create a tunnelling request using TCP route-back endpoints.
    #[must_use]
    pub fn new_with_tcp_route_back() -> Self {
        Self {
            control_endpoint: Hpai::new_with_tcp_route_back(),
            data_endpoint: Hpai::new_with_tcp_route_back(),
            cri: ConnectionRequestInfo::new_with_tunnel(),
        }
    }

    /// UDP route-back `ConnectRequest` (0.0.0.0:0 endpoints): the gateway replies
    /// to the packet source. Needed for NAT/routed clients.
    #[must_use]
    pub fn new_with_route_back() -> Self {
        Self {
            control_endpoint: Hpai::new_with_route_back(),
            data_endpoint: Hpai::new_with_route_back(),
            cri: ConnectionRequestInfo::new_with_tunnel(),
        }
    }

    /// # Errors
    ///
    /// Returns the same errors as [`Hpai::parse`] and
    /// [`ConnectionRequestInfo::parse`], applied to the control endpoint,
    /// data endpoint, and CRI in sequence.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut offset = 0;

        let control_endpoint = Hpai::parse(&data[offset..])?;
        offset += Hpai::LENGTH;

        let data_endpoint = Hpai::parse(&data[offset..])?;
        offset += Hpai::LENGTH;

        let cri = ConnectionRequestInfo::parse(&data[offset..])?;

        Ok(Self {
            control_endpoint,
            data_endpoint,
            cri,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&self.control_endpoint.serialize());
        data.extend_from_slice(&self.data_endpoint.serialize());
        data.extend_from_slice(&self.cri.serialize());
        data
    }
}

/// Connect Response message
#[derive(Debug, Clone)]
pub struct ConnectResponse {
    /// Communication channel assigned by the gateway.
    pub channel_id: u8,
    /// Connection status code; zero indicates success.
    pub status: u8,
    /// Gateway endpoint for subsequent data messages.
    pub data_endpoint: Hpai,
    /// Raw connection response data, including its length and type bytes.
    pub crd: Vec<u8>,
    /// Individual address assigned by the gateway, parsed from a tunnel-connection CRD.
    pub assigned_address: Option<IndividualAddress>,
}

impl ConnectResponse {
    /// Status code indicating success.
    pub const STATUS_OK: u8 = 0x00;
    /// Status code for host protocol type error.
    pub const STATUS_ERROR_HOST_PROTOCOL_TYPE: u8 = 0x01;
    /// Status code for version not supported error.
    pub const STATUS_ERROR_VERSION_NOT_SUPPORTED: u8 = 0x02;
    /// Status code for sequence number error.
    pub const STATUS_ERROR_SEQUENCE_NUMBER: u8 = 0x04;
    /// Status code for general error.
    pub const STATUS_ERROR_GENERAL: u8 = 0x0F;
    /// Status code for connection id error.
    pub const STATUS_ERROR_CONNECTION_ID: u8 = 0x21;
    /// Status code for connection type error.
    pub const STATUS_ERROR_CONNECTION_TYPE: u8 = 0x22;
    /// Status code for connection option error.
    pub const STATUS_ERROR_CONNECTION_OPTION: u8 = 0x23;
    /// Status code for no more connections error.
    pub const STATUS_ERROR_NO_MORE_CONNECTIONS: u8 = 0x24;
    /// Status code for no more unique connections error.
    pub const STATUS_ERROR_NO_MORE_UNIQUE_CONNECTIONS: u8 = 0x25;
    /// Status code for data connection error.
    pub const STATUS_ERROR_DATA_CONNECTION: u8 = 0x26;
    /// Status code for knx connection error.
    pub const STATUS_ERROR_KNX_CONNECTION: u8 = 0x27;
    /// Status code for authorization error.
    pub const STATUS_ERROR_AUTHORIZATION: u8 = 0x28;
    /// Status code for tunnelling layer error.
    pub const STATUS_ERROR_TUNNELLING_LAYER: u8 = 0x29;
    /// Status code for no tunnelling address error.
    pub const STATUS_ERROR_NO_TUNNELLING_ADDRESS: u8 = 0x2D;
    /// Status code for connection in use error.
    pub const STATUS_ERROR_CONNECTION_IN_USE: u8 = 0x2E;

    /// Get human-readable description for status codes
    #[must_use]
    pub fn status_description(status: u8) -> &'static str {
        match status {
            Self::STATUS_OK => "OK",
            Self::STATUS_ERROR_HOST_PROTOCOL_TYPE => "Host protocol type not supported",
            Self::STATUS_ERROR_VERSION_NOT_SUPPORTED => "Version not supported",
            Self::STATUS_ERROR_SEQUENCE_NUMBER => "Sequence number error",
            Self::STATUS_ERROR_GENERAL => "General error",
            Self::STATUS_ERROR_CONNECTION_ID => "Connection ID error",
            Self::STATUS_ERROR_CONNECTION_TYPE => "Connection type not supported",
            Self::STATUS_ERROR_CONNECTION_OPTION => "Connection option not supported",
            Self::STATUS_ERROR_NO_MORE_CONNECTIONS => "No more connections available",
            Self::STATUS_ERROR_NO_MORE_UNIQUE_CONNECTIONS => "No more unique connections available",
            Self::STATUS_ERROR_DATA_CONNECTION => "Data connection error",
            Self::STATUS_ERROR_KNX_CONNECTION => "KNX connection error",
            Self::STATUS_ERROR_AUTHORIZATION => "Authorization error",
            Self::STATUS_ERROR_TUNNELLING_LAYER => "Tunnelling layer not supported",
            Self::STATUS_ERROR_NO_TUNNELLING_ADDRESS => "No tunnelling address available",
            Self::STATUS_ERROR_CONNECTION_IN_USE => "Connection address already in use",
            _ => "Unknown error",
        }
    }

    /// Get formatted error message for non-OK status
    #[must_use]
    pub fn error_message(&self) -> Option<String> {
        if self.status == Self::STATUS_OK {
            None
        } else {
            Some(format!(
                "Gateway rejected connection: {} (0x{:02X})",
                Self::status_description(self.status),
                self.status
            ))
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than 2
    /// bytes, or the same errors as [`Hpai::parse`] for the data endpoint.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < 2 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: "Connect response too short".to_string(),
            }
            .into());
        }

        let channel_id = data[0];
        let status = data[1];
        let mut offset = 2;

        if status != 0x00 {
            log_protocol!(
                LogLevel::Warn,
                "ConnectResponse: rejected status=0x{:02X}",
                status
            );
        }

        // Only parse data endpoint and CRD if status is OK (following Python Knx behavior)
        let (data_endpoint, crd) = if status == Self::STATUS_OK {
            // Parse data endpoint (HPAI)
            let data_endpoint = if data.len() > offset {
                let hpai = Hpai::parse(&data[offset..])?;
                offset += Hpai::LENGTH;
                hpai
            } else {
                return Err(ProtocolError::ParseError {
                    offset,
                    reason: "Missing data endpoint in connect response".to_string(),
                }
                .into());
            };

            // Parse CRD (Connect Response Data)
            let crd = if data.len() > offset {
                data[offset..].to_vec()
            } else {
                Vec::new()
            };

            (data_endpoint, crd)
        } else {
            // For error responses, use default values (no data endpoint or CRD)
            (
                Hpai {
                    host_protocol_code: Hpai::PROTOCOL_UDP,
                    ip_addr: IpAddr::V4([0, 0, 0, 0].into()),
                    port: 0,
                },
                Vec::new(),
            )
        };

        Ok(Self {
            channel_id,
            status,
            data_endpoint,
            assigned_address: Self::parse_assigned_address(&crd),
            crd,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::new();
        data.push(self.channel_id);
        data.push(self.status);
        data.extend_from_slice(&self.data_endpoint.serialize());
        data.extend_from_slice(&self.crd);
        data
    }

    /// Parse the individual address assigned by the gateway from the CRD.
    ///
    /// A tunnelling CRD has the layout `[structlen, 0x04 (TUNNEL_CONNECTION),
    /// addr_high, addr_low]`. Returns `None` for non-tunnel or too-short CRDs.
    fn parse_assigned_address(crd: &[u8]) -> Option<IndividualAddress> {
        if crd.len() >= 4 && crd[1] == ConnectionRequestInfo::TUNNEL_CONNECTION {
            let addr = IndividualAddress::from_raw(u16::from_be_bytes([crd[2], crd[3]]));
            log_protocol!(
                LogLevel::Debug,
                "ConnectResponse: assigned address={}",
                addr
            );
            Some(addr)
        } else {
            None
        }
    }

    /// Return whether the response indicates success.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == Self::STATUS_OK
    }
}

/// KNX/IP frame structure
#[derive(Debug, Clone)]
pub struct KnxIpFrame {
    /// KNX/IP frame header.
    pub header: KnxIpHeader,
    /// Encoded service body.
    pub body: Vec<u8>,
}

impl KnxIpFrame {
    /// Create a KNX/IP frame.
    ///
    /// # Panics
    ///
    /// Panics if the body and header exceed the 16-bit frame length limit. Use
    /// [`Self::try_new`] for lengths that have not already been validated.
    #[must_use]
    pub fn new(service_type: ServiceType, body: Vec<u8>) -> Self {
        Self::try_new(service_type, body).expect("KNX/IP frame length must fit in 16 bits")
    }

    /// Create a KNX/IP frame after checking its total length.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the body and header exceed
    /// the 16-bit frame length limit.
    pub fn try_new(service_type: ServiceType, body: Vec<u8>) -> Result<Self> {
        let header = KnxIpHeader::try_new(service_type, body.len())?;
        Ok(Self { header, body })
    }

    /// # Errors
    ///
    /// Returns the same errors as [`KnxIpHeader::parse`], plus
    /// [`ProtocolError::ParseError`] if the declared total length is shorter
    /// than the header or differs from the supplied frame length.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let header = KnxIpHeader::parse(data)?;
        let total_length = header.total_length as usize;
        if total_length < KnxIpHeader::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 4,
                reason: format!("Invalid KNX/IP total length: {total_length}"),
            }
            .into());
        }
        if data.len() != total_length {
            return Err(ProtocolError::ParseError {
                offset: 4,
                reason: format!(
                    "Frame length mismatch: expected {total_length} bytes, got {}",
                    data.len()
                ),
            }
            .into());
        }

        let body = data[KnxIpHeader::LENGTH..total_length].to_vec();

        log_protocol!(
            LogLevel::Trace,
            "KNX/IP frame: {:?} body_len={}",
            header.service_type,
            body.len()
        );

        Ok(Self { header, body })
    }

    /// Encode the stored header and body without recalculating the frame length.
    ///
    /// If either public field was modified, the caller must keep the header's
    /// total length consistent with the body before serializing.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = self.header.serialize();
        data.extend_from_slice(&self.body);
        data
    }
}

/// `SessionRequest` message (service type 0x0951) — first message of a KNX IP
/// Secure session handshake: the client's control endpoint and ECDH public key.
#[derive(Debug, Clone)]
pub struct SessionRequest {
    /// Endpoint used for control messages.
    pub control_endpoint: Hpai,
    /// ECDH public key.
    pub public_key: [u8; 32],
}

impl SessionRequest {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = Hpai::LENGTH + 32;

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::LENGTH`], or the same errors as [`Hpai::parse`] for the
    /// control endpoint.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("SessionRequest too short: {} bytes", data.len()),
            }
            .into());
        }
        let control_endpoint = Hpai::parse(data)?;
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&data[Hpai::LENGTH..Self::LENGTH]);
        Ok(Self {
            control_endpoint,
            public_key,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = self.control_endpoint.serialize();
        data.extend_from_slice(&self.public_key);
        data
    }
}

/// `SessionResponse` message (service type 0x0952) — the server's session ID,
/// ECDH public key, and device-authentication MAC.
#[derive(Debug, Clone)]
pub struct SessionResponse {
    /// Identifier assigned to the secure session.
    pub session_id: u16,
    /// ECDH public key.
    pub public_key: [u8; 32],
    /// Message authentication code.
    pub mac: [u8; 16],
}

impl SessionResponse {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2 + 32 + 16;

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than [`Self::LENGTH`].
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("SessionResponse too short: {} bytes", data.len()),
            }
            .into());
        }
        let session_id = u16::from_be_bytes([data[0], data[1]]);
        let mut public_key = [0u8; 32];
        public_key.copy_from_slice(&data[2..34]);
        let mut mac = [0u8; 16];
        mac.copy_from_slice(&data[34..50]);
        Ok(Self {
            session_id,
            public_key,
            mac,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.extend_from_slice(&self.session_id.to_be_bytes());
        data.extend_from_slice(&self.public_key);
        data.extend_from_slice(&self.mac);
        data
    }
}

/// `SessionAuthenticate` message (service type 0x0953) — the client's user ID
/// and authentication MAC, proving it knows the user password.
#[derive(Debug, Clone)]
pub struct SessionAuthenticate {
    /// User identifier used for authentication.
    pub user_id: u8,
    /// Message authentication code.
    pub mac: [u8; 16],
}

impl SessionAuthenticate {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2 + 16;

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than [`Self::LENGTH`].
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("SessionAuthenticate too short: {} bytes", data.len()),
            }
            .into());
        }
        // data[0] is reserved
        let user_id = data[1];
        let mut mac = [0u8; 16];
        mac.copy_from_slice(&data[2..18]);
        Ok(Self { user_id, mac })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.push(0x00); // reserved
        data.push(self.user_id);
        data.extend_from_slice(&self.mac);
        data
    }
}

/// `SessionStatus` message (service type 0x0954) — completes or fails the
/// secure session handshake.
#[derive(Debug, Clone)]
pub struct SessionStatus {
    /// Status code reported by the peer.
    pub status: u8,
}

impl SessionStatus {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2;
    /// Status code indicating success.
    pub const STATUS_OK: u8 = 0x00;
    /// Status code indicating authentication failure.
    pub const STATUS_AUTH_FAILED: u8 = 0x01;
    /// Status code for a session keepalive.
    pub const STATUS_KEEPALIVE: u8 = 0x04;

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than [`Self::LENGTH`].
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("SessionStatus too short: {} bytes", data.len()),
            }
            .into());
        }
        Ok(Self { status: data[0] })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        vec![self.status, 0x00]
    }

    /// Return whether the response indicates success.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == Self::STATUS_OK
    }
}

/// A multicast timer notification carried by KNX IP Secure routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerNotify {
    timer: [u8; 6],
    /// Serial number of the sending device.
    pub serial_number: [u8; 6],
    /// Message tag carried by the notification.
    pub message_tag: [u8; 2],
    /// Message authentication code.
    pub mac: [u8; 16],
}

impl TimerNotify {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 30;

    /// Create a notification with a 48-bit timer value in milliseconds.
    ///
    /// # Errors
    /// Returns [`ProtocolError::InvalidFrame`] if `timer_value` exceeds 48 bits.
    pub fn try_new(
        timer_value: u64,
        serial_number: [u8; 6],
        message_tag: [u8; 2],
        mac: [u8; 16],
    ) -> Result<Self> {
        if timer_value >= 1 << 48 {
            return Err(ProtocolError::InvalidFrame {
                details: "TimerNotify timer exceeds 48 bits".into(),
            }
            .into());
        }
        let [_, _, timer @ ..] = timer_value.to_be_bytes();
        Ok(Self {
            timer,
            serial_number,
            message_tag,
            mac,
        })
    }

    /// Return the 48-bit timer value in milliseconds.
    #[must_use]
    pub fn timer_value(self) -> u64 {
        let mut bytes = [0; 8];
        bytes[2..].copy_from_slice(&self.timer);
        u64::from_be_bytes(bytes)
    }

    /// Decode the wire format. Authentication requires the routing backbone key.
    ///
    /// # Errors
    /// Returns [`ProtocolError::ParseError`] if the body is not exactly 30 bytes.
    pub fn parse(data: &[u8]) -> Result<Self> {
        let body: [u8; Self::LENGTH] = data.try_into().map_err(|_| ProtocolError::ParseError {
            offset: 0,
            reason: format!(
                "Expected a 30-byte TimerNotify body, got {} bytes",
                data.len()
            ),
        })?;
        let [
            t0,
            t1,
            t2,
            t3,
            t4,
            t5,
            s0,
            s1,
            s2,
            s3,
            s4,
            s5,
            m0,
            m1,
            mac @ ..,
        ] = body;
        Ok(Self {
            timer: [t0, t1, t2, t3, t4, t5],
            serial_number: [s0, s1, s2, s3, s4, s5],
            message_tag: [m0, m1],
            mac,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.extend_from_slice(&self.timer);
        data.extend_from_slice(&self.serial_number);
        data.extend_from_slice(&self.message_tag);
        data.extend_from_slice(&self.mac);
        data
    }
}

/// `ConnectionState` Request message (service type 0x0207).
/// Used for heartbeat: client sends this every 60s to verify connection is alive.
#[derive(Debug, Clone)]
pub struct ConnectionstateRequest {
    /// Identifier of the communication channel.
    pub communication_channel_id: u8,
    /// Endpoint used for control messages.
    pub control_endpoint: Hpai,
}

impl ConnectionstateRequest {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2 + Hpai::LENGTH;

    /// Create a connection-state request for a channel and control endpoint.
    #[must_use]
    pub fn new(communication_channel_id: u8, control_endpoint: Hpai) -> Self {
        Self {
            communication_channel_id,
            control_endpoint,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::LENGTH`], or the same errors as [`Hpai::parse`] for the
    /// control endpoint.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Connectionstate request too short: {} bytes", data.len()),
            }
            .into());
        }

        let communication_channel_id = data[0];
        // data[1] is reserved
        let control_endpoint = Hpai::parse(&data[2..])?;

        Ok(Self {
            communication_channel_id,
            control_endpoint,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.push(self.communication_channel_id);
        data.push(0x00); // Reserved byte
        data.extend_from_slice(&self.control_endpoint.serialize());
        data
    }
}

/// `ConnectionState` Response message (service type 0x0208).
/// Status 0x00 = OK, connection is alive.
#[derive(Debug, Clone)]
pub struct ConnectionstateResponse {
    /// Identifier of the communication channel.
    pub communication_channel_id: u8,
    /// Status code reported by the peer.
    pub status: u8,
}

impl ConnectionstateResponse {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2;
    /// Status code indicating success.
    pub const STATUS_OK: u8 = 0x00;

    /// Create a connection-state response for a channel and status.
    #[must_use]
    pub fn new(communication_channel_id: u8, status: u8) -> Self {
        Self {
            communication_channel_id,
            status,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than [`Self::LENGTH`].
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Connectionstate response too short: {} bytes", data.len()),
            }
            .into());
        }

        let communication_channel_id = data[0];
        let status = data[1];

        Ok(Self {
            communication_channel_id,
            status,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        vec![self.communication_channel_id, self.status]
    }

    /// Return whether the response indicates success.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == Self::STATUS_OK
    }
}

/// Disconnect Request message
#[derive(Debug, Clone)]
pub struct DisconnectRequest {
    /// Identifier of the communication channel.
    pub communication_channel_id: u8,
    /// Endpoint used for control messages.
    pub control_endpoint: Hpai,
}

impl DisconnectRequest {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2 + Hpai::LENGTH;

    /// Create a disconnect request for a channel and control endpoint.
    #[must_use]
    pub fn new(communication_channel_id: u8, control_endpoint: Hpai) -> Self {
        Self {
            communication_channel_id,
            control_endpoint,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::LENGTH`], or the same errors as [`Hpai::parse`] for the
    /// control endpoint.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Disconnect request too short: {} bytes", data.len()),
            }
            .into());
        }

        let communication_channel_id = data[0];
        // data[1] is reserved
        let control_endpoint = Hpai::parse(&data[2..])?;

        Ok(Self {
            communication_channel_id,
            control_endpoint,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::LENGTH);
        data.push(self.communication_channel_id);
        data.push(0x00); // Reserved byte
        data.extend_from_slice(&self.control_endpoint.serialize());
        data
    }
}

/// Disconnect Response message
#[derive(Debug, Clone)]
pub struct DisconnectResponse {
    /// Identifier of the communication channel.
    pub communication_channel_id: u8,
    /// Status code reported by the peer.
    pub status: u8,
}

impl DisconnectResponse {
    /// Length in bytes of the standard wire representation.
    pub const LENGTH: usize = 2;
    /// Status code indicating success.
    pub const STATUS_OK: u8 = 0x00;
    /// Status code for connection id error.
    pub const STATUS_ERROR_CONNECTION_ID: u8 = 0x21;

    /// Create a disconnect response for a channel and status.
    #[must_use]
    pub fn new(communication_channel_id: u8, status: u8) -> Self {
        Self {
            communication_channel_id,
            status,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than [`Self::LENGTH`].
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Disconnect response too short: {} bytes", data.len()),
            }
            .into());
        }

        let communication_channel_id = data[0];
        let status = data[1];

        Ok(Self {
            communication_channel_id,
            status,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        vec![self.communication_channel_id, self.status]
    }

    /// Return whether the response indicates success.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == Self::STATUS_OK
    }
}

/// Tunnelling Request message
#[derive(Debug, Clone)]
pub struct TunnellingRequest {
    /// Communication channel assigned during connection setup.
    pub communication_channel_id: u8,
    /// Sequence number used to match the tunnelling acknowledgment.
    pub sequence_counter: u8,
    /// Encoded cEMI frame carried after the tunnelling header.
    pub raw_cemi: Vec<u8>,
}

impl TunnellingRequest {
    /// Length in bytes of the tunnelling header.
    pub const HEADER_LENGTH: usize = 4;

    /// Create a tunnelling request carrying encoded cEMI data.
    #[must_use]
    pub fn new(communication_channel_id: u8, sequence_counter: u8, raw_cemi: Vec<u8>) -> Self {
        Self {
            communication_channel_id,
            sequence_counter,
            raw_cemi,
        }
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::HEADER_LENGTH`] or the declared structure length field is wrong.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::HEADER_LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Tunnelling request too short: {} bytes", data.len()),
            }
            .into());
        }

        let structure_length = data[0];
        if structure_length != Self::HEADER_LENGTH as u8 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Invalid tunnelling request header length: {structure_length}"),
            }
            .into());
        }

        let communication_channel_id = data[1];
        let sequence_counter = data[2];
        // data[3] is reserved
        let raw_cemi = data[Self::HEADER_LENGTH..].to_vec();

        log_protocol!(
            LogLevel::Trace,
            "TunnellingRequest: channel={} seq={} cemi_len={}",
            communication_channel_id,
            sequence_counter,
            raw_cemi.len()
        );

        Ok(Self {
            communication_channel_id,
            sequence_counter,
            raw_cemi,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(Self::HEADER_LENGTH + self.raw_cemi.len());
        data.push(Self::HEADER_LENGTH as u8);
        data.push(self.communication_channel_id);
        data.push(self.sequence_counter);
        data.push(0x00); // Reserved
        data.extend_from_slice(&self.raw_cemi);
        data
    }
}

/// Tunnelling Acknowledgment message
#[derive(Debug, Clone)]
pub struct TunnellingAck {
    /// Communication channel of the acknowledged request.
    pub communication_channel_id: u8,
    /// Sequence number copied from the acknowledged request.
    pub sequence_counter: u8,
    /// Acknowledgment status; [`Self::STATUS_OK`] indicates success.
    pub status_code: u8,
}

impl TunnellingAck {
    /// Length in bytes of the acknowledgment body.
    pub const BODY_LENGTH: usize = 4;
    /// Status code indicating success.
    pub const STATUS_OK: u8 = 0x00;
    /// Status code for host protocol type error.
    pub const STATUS_ERROR_HOST_PROTOCOL_TYPE: u8 = 0x01;
    /// Status code for version not supported error.
    pub const STATUS_ERROR_VERSION_NOT_SUPPORTED: u8 = 0x02;
    /// Status code for sequence number error.
    pub const STATUS_ERROR_SEQUENCE_NUMBER: u8 = 0x04;
    /// Status code for connection id error.
    pub const STATUS_ERROR_CONNECTION_ID: u8 = 0x21;
    /// Status code for connection type error.
    pub const STATUS_ERROR_CONNECTION_TYPE: u8 = 0x22;
    /// Status code for connection option error.
    pub const STATUS_ERROR_CONNECTION_OPTION: u8 = 0x23;
    /// Status code for no more connections error.
    pub const STATUS_ERROR_NO_MORE_CONNECTIONS: u8 = 0x24;

    /// Create a tunnelling acknowledgment with the given status.
    #[must_use]
    pub fn new(communication_channel_id: u8, sequence_counter: u8, status_code: u8) -> Self {
        Self {
            communication_channel_id,
            sequence_counter,
            status_code,
        }
    }

    /// Create a successful tunnelling acknowledgment.
    #[must_use]
    pub fn new_with_ok_status(communication_channel_id: u8, sequence_counter: u8) -> Self {
        Self::new(communication_channel_id, sequence_counter, Self::STATUS_OK)
    }

    /// Create a tunnelling acknowledgment reporting a sequence error.
    #[must_use]
    pub fn new_with_sequence_error(communication_channel_id: u8, sequence_counter: u8) -> Self {
        Self::new(
            communication_channel_id,
            sequence_counter,
            Self::STATUS_ERROR_SEQUENCE_NUMBER,
        )
    }

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than
    /// [`Self::BODY_LENGTH`] or the declared structure length field is wrong.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::BODY_LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Tunnelling ack too short: {} bytes", data.len()),
            }
            .into());
        }

        let structure_length = data[0];
        if structure_length != Self::BODY_LENGTH as u8 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Invalid tunnelling ack body length: {structure_length}"),
            }
            .into());
        }

        let communication_channel_id = data[1];
        let sequence_counter = data[2];
        let status_code = data[3];

        Ok(Self {
            communication_channel_id,
            sequence_counter,
            status_code,
        })
    }

    /// Serialize this structure into its KNX/IP wire representation.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        vec![
            Self::BODY_LENGTH as u8,
            self.communication_channel_id,
            self.sequence_counter,
            self.status_code,
        ]
    }

    /// Return whether the response indicates success.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status_code == Self::STATUS_OK
    }

    /// Get human-readable description for status codes
    #[must_use]
    pub fn status_description(&self) -> &'static str {
        match self.status_code {
            Self::STATUS_OK => "OK",
            Self::STATUS_ERROR_HOST_PROTOCOL_TYPE => "Host protocol type not supported",
            Self::STATUS_ERROR_VERSION_NOT_SUPPORTED => "Version not supported",
            Self::STATUS_ERROR_SEQUENCE_NUMBER => "Sequence number error",
            Self::STATUS_ERROR_CONNECTION_ID => "Connection ID error",
            Self::STATUS_ERROR_CONNECTION_TYPE => "Connection type not supported",
            Self::STATUS_ERROR_CONNECTION_OPTION => "Connection option not supported",
            Self::STATUS_ERROR_NO_MORE_CONNECTIONS => "No more connections available",
            _ => "Unknown error",
        }
    }
}

/// Tunnelling feature frame (KNXnet/IP tunnelling v2): the body of
/// `TUNNELLING_FEATURE_GET`, `_RESPONSE`, `_SET` and `_INFO`.
///
/// These frames share the tunnelling connection header, and with it the
/// sequence counter of `TUNNELLING_REQUEST` frames on the same channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnellingFeature {
    /// Communication channel assigned during connection setup.
    pub communication_channel_id: u8,
    /// Sequence number shared with tunnelling requests on the channel.
    pub sequence_counter: u8,
    /// Interface feature identifier, for example [`Self::MAX_APDU_LENGTH`].
    pub feature_id: u8,
    /// Return code in responses; reserved (zero) in other feature frames.
    pub return_code: u8,
    /// Feature value; empty in a `TUNNELLING_FEATURE_GET`.
    pub data: Vec<u8>,
}

impl TunnellingFeature {
    /// Length in bytes of the connection header.
    pub const HEADER_LENGTH: usize = 4;
    /// Supported EMI types (2-byte bit set).
    pub const SUPPORTED_EMI_TYPE: u8 = 0x01;
    /// Device descriptor type 0 of the host device (2 bytes).
    pub const DEVICE_DESCRIPTOR_TYPE_0: u8 = 0x02;
    /// Bus connection status (1 byte).
    pub const BUS_CONNECTION_STATUS: u8 = 0x03;
    /// KNX manufacturer code of the host device (2 bytes).
    pub const MANUFACTURER_CODE: u8 = 0x04;
    /// Active EMI type (1 byte).
    pub const ACTIVE_EMI_TYPE: u8 = 0x05;
    /// Individual address of the tunnel (2 bytes).
    pub const INTERFACE_INDIVIDUAL_ADDRESS: u8 = 0x06;
    /// Maximum APDU length (2 bytes).
    pub const MAX_APDU_LENGTH: u8 = 0x07;
    /// Enables the `TUNNELLING_FEATURE_INFO` service (1 byte).
    pub const INTERFACE_FEATURE_INFO_ENABLE: u8 = 0x08;
    /// Return code: success.
    pub const RETURN_SUCCESS: u8 = 0x00;
    /// Return code: the feature or command is not supported.
    pub const RETURN_COMMAND_INVALID: u8 = 0xF2;
    /// Return code: the feature cannot be written.
    pub const RETURN_ACCESS_READ_ONLY: u8 = 0xFB;

    /// # Errors
    ///
    /// Returns [`ProtocolError::ParseError`] if `data` is shorter than the
    /// connection header plus feature identifier, or the declared structure
    /// length is wrong.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < Self::HEADER_LENGTH + 2 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Tunnelling feature frame too short: {} bytes", data.len()),
            }
            .into());
        }
        if usize::from(data[0]) != Self::HEADER_LENGTH {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!("Invalid tunnelling feature header length: {}", data[0]),
            }
            .into());
        }
        Ok(Self {
            communication_channel_id: data[1],
            sequence_counter: data[2],
            feature_id: data[Self::HEADER_LENGTH],
            return_code: data[Self::HEADER_LENGTH + 1],
            data: data[Self::HEADER_LENGTH + 2..].to_vec(),
        })
    }

    /// Serialize this structure into its KNX/IP wire representation, padding
    /// the feature value to an even length.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::HEADER_LENGTH + 3 + self.data.len());
        out.extend_from_slice(&[
            Self::HEADER_LENGTH as u8,
            self.communication_channel_id,
            self.sequence_counter,
            0x00,
            self.feature_id,
            self.return_code,
        ]);
        out.extend_from_slice(&self.data);
        if self.data.len() % 2 == 1 {
            out.push(0x00);
        }
        out
    }
}

impl TryFrom<&[u8]> for KnxIpHeader {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for Hpai {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for ConnectionRequestInfo {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for ConnectRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for ConnectResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for KnxIpFrame {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for SessionRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for SessionResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for SessionAuthenticate {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for SessionStatus {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for TimerNotify {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for ConnectionstateRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for ConnectionstateResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for DisconnectRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for DisconnectResponse {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for TunnellingRequest {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

impl TryFrom<&[u8]> for TunnellingAck {
    type Error = KnxError;

    fn try_from(data: &[u8]) -> Result<Self> {
        Self::parse(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_conversions_preserve_parser_behavior() {
        let endpoint = Hpai::new(
            "192.0.2.1:3671"
                .parse()
                .expect("\"192.0.2.1:3671\".parse() should succeed"),
        );
        let encoded_endpoint = endpoint.serialize();
        assert_eq!(
            Hpai::try_from(encoded_endpoint.as_slice())
                .expect("value should be present")
                .serialize(),
            encoded_endpoint
        );
        assert!(Hpai::try_from(&encoded_endpoint[..2]).is_err());

        let body = TunnellingAck::new_with_ok_status(2, 7).serialize();
        assert_eq!(
            TunnellingAck::try_from(body.as_slice())
                .expect("value should be present")
                .serialize(),
            body
        );
        assert!(TunnellingAck::try_from(&body[..2]).is_err());

        let frame = KnxIpFrame::new(ServiceType::TunnellingAck, body).serialize();
        assert_eq!(
            KnxIpFrame::try_from(frame.as_slice())
                .expect("test value should be available")
                .serialize(),
            frame
        );
        assert!(KnxIpFrame::try_from(&frame[..5]).is_err());
    }

    #[test]
    fn frame_construction_checks_the_full_16_bit_length() {
        let max_body = usize::from(u16::MAX) - KnxIpHeader::LENGTH;
        let frame = KnxIpFrame::try_new(ServiceType::SearchRequest, vec![0; max_body])
            .expect("KnxIpFrame::try_new(ServiceType::SearchRequest,... should succeed");
        assert_eq!(frame.header.total_length, u16::MAX);
        assert_eq!(frame.serialize().len(), usize::from(u16::MAX));
        assert!(KnxIpFrame::try_new(ServiceType::SearchRequest, vec![0; max_body + 1]).is_err());
        assert!(KnxIpFrame::try_new(ServiceType::SearchRequest, vec![0; 1 << 16]).is_err());
        assert!(KnxIpHeader::try_new(ServiceType::SearchRequest, usize::MAX).is_err());
    }

    #[test]
    fn tunnelling_features_match_wire_vectors() {
        for (body, feature) in [
            (
                vec![4, 1, 23, 0, 3, 0],
                TunnellingFeature {
                    communication_channel_id: 1,
                    sequence_counter: 23,
                    feature_id: TunnellingFeature::BUS_CONNECTION_STATUS,
                    return_code: 0,
                    data: Vec::new(),
                },
            ),
            (
                vec![4, 1, 23, 0, 8, 0, 1, 0],
                TunnellingFeature {
                    communication_channel_id: 1,
                    sequence_counter: 23,
                    feature_id: TunnellingFeature::INTERFACE_FEATURE_INFO_ENABLE,
                    return_code: 0,
                    data: vec![1, 0],
                },
            ),
        ] {
            assert_eq!(
                TunnellingFeature::parse(&body).expect("feature body should parse"),
                feature
            );
            assert_eq!(feature.serialize(), body);
        }
        assert!(TunnellingFeature::parse(&[4, 1, 23]).is_err());
        assert!(TunnellingFeature::parse(&[3, 1, 23, 0, 3, 0]).is_err());
    }

    #[test]
    fn service_type_conversions_preserve_known_wire_codes() {
        for raw in u16::MIN..=u16::MAX {
            let known = matches!(raw, 0x0201..=0x020c | 0x0310..=0x0311 | 0x0420..=0x0425 | 0x0530..=0x0532 | 0x0950..=0x0955);
            let service = ServiceType::from_u16(raw);
            assert_eq!(service.is_some(), known, "service code {raw:#06x}");
            assert_eq!(ServiceType::try_from(raw).ok(), service);
            if let Some(service) = service {
                assert_eq!(u16::from(service), raw);
            }
        }
    }

    /// Build a status-OK `ConnectResponse` body: `channel_id`, status, HPAI, then CRD.
    fn connect_response_body(crd: &[u8]) -> Vec<u8> {
        let mut body = vec![0x01, ConnectResponse::STATUS_OK];
        // Data endpoint HPAI (8 bytes): UDP 192.168.1.10:3671
        body.extend_from_slice(&[0x08, 0x01, 192, 168, 1, 10, 0x0E, 0x57]);
        body.extend_from_slice(crd);
        body
    }

    #[test]
    fn connect_response_parses_tunnel_assigned_address() {
        // Tunnelling CRD: [structlen, 0x04 (TUNNEL_CONNECTION), addr_high, addr_low].
        // 1.1.5 -> raw 0x1105.
        let crd = [0x04, 0x04, 0x11, 0x05];
        let resp = ConnectResponse::parse(&connect_response_body(&crd))
            .expect("ConnectResponse::parse(&connect_response_body(&... should succeed");
        assert_eq!(resp.assigned_address, Some(IndividualAddress::new(1, 1, 5)));
    }

    #[test]
    fn connect_response_non_tunnel_crd_yields_none() {
        // Connection type 0x03 (device management) is not a tunnel CRD.
        let crd = [0x04, 0x03, 0x11, 0x05];
        let resp = ConnectResponse::parse(&connect_response_body(&crd))
            .expect("ConnectResponse::parse(&connect_response_body(&... should succeed");
        assert_eq!(resp.assigned_address, None);
    }

    #[test]
    fn connect_response_short_crd_yields_none() {
        // CRD shorter than 4 bytes cannot contain an address.
        let crd = [0x02, 0x04];
        let resp = ConnectResponse::parse(&connect_response_body(&crd))
            .expect("ConnectResponse::parse(&connect_response_body(&... should succeed");
        assert_eq!(resp.assigned_address, None);
    }

    /// The last 4 bytes of a serialized `ConnectRequest` are the CRI; isolate them
    /// by stripping the two leading 8-byte HPAI structures.
    fn cri_bytes(req: &ConnectRequest) -> Vec<u8> {
        let full = req.serialize();
        full[Hpai::LENGTH * 2..].to_vec()
    }

    #[test]
    fn connect_request_default_cri_is_four_bytes() {
        let addr: SocketAddr = "192.168.1.10:3671"
            .parse()
            .expect("\"192.168.1.10:3671\".parse() should succeed");
        let req = ConnectRequest::new(addr, addr);
        assert!(req.cri.individual_address.is_none());
        assert_eq!(cri_bytes(&req), vec![0x04, 0x04, 0x02, 0x00]);
    }

    #[test]
    fn device_management_cri_uses_two_byte_connection_type() {
        let addr: SocketAddr = "192.168.1.10:3671"
            .parse()
            .expect("\"192.168.1.10:3671\".parse() should succeed");
        let mut req = ConnectRequest::new(addr, addr);
        req.cri = ConnectionRequestInfo::new_with_device_management();
        let cri = cri_bytes(&req);
        assert_eq!(cri, [0x02, 0x03]);

        let parsed = ConnectionRequestInfo::parse(&cri)
            .expect("ConnectionRequestInfo::parse(&cri) should succeed");
        assert_eq!(
            parsed.connection_type,
            ConnectionRequestInfo::DEVICE_MANAGEMENT_CONNECTION
        );
        assert_eq!(parsed.serialize(), cri);
    }

    #[test]
    fn connect_request_extended_cri_carries_requested_address() {
        // 1.1.5 -> raw 0x1105.
        let addr: SocketAddr = "192.168.1.10:3671"
            .parse()
            .expect("\"192.168.1.10:3671\".parse() should succeed");
        let mut req = ConnectRequest::new(addr, addr);
        req.cri.individual_address = Some(IndividualAddress::new(1, 1, 5));
        let cri = cri_bytes(&req);
        assert_eq!(cri, vec![0x06, 0x04, 0x02, 0x00, 0x11, 0x05]);
        assert_eq!(
            ConnectionRequestInfo::parse(&cri)
                .expect("value should be present")
                .individual_address,
            Some(IndividualAddress::new(1, 1, 5))
        );
    }

    #[test]
    fn session_request_round_trips() {
        let addr: SocketAddr = "192.168.1.10:3671"
            .parse()
            .expect("\"192.168.1.10:3671\".parse() should succeed");
        let req = SessionRequest {
            control_endpoint: Hpai::new(addr),
            public_key: [7u8; 32],
        };
        let parsed = SessionRequest::parse(&req.serialize())
            .expect("SessionRequest::parse(&req.serialize()) should succeed");
        assert_eq!(parsed.control_endpoint.socket_addr(), addr);
        assert_eq!(parsed.public_key, req.public_key);
    }

    #[test]
    fn session_response_round_trips() {
        let resp = SessionResponse {
            session_id: 42,
            public_key: [9u8; 32],
            mac: [1u8; 16],
        };
        let parsed = SessionResponse::parse(&resp.serialize())
            .expect("SessionResponse::parse(&resp.serialize()) should succeed");
        assert_eq!(parsed.session_id, 42);
        assert_eq!(parsed.public_key, resp.public_key);
        assert_eq!(parsed.mac, resp.mac);
    }

    #[test]
    fn session_authenticate_round_trips() {
        let auth = SessionAuthenticate {
            user_id: 3,
            mac: [2u8; 16],
        };
        let parsed = SessionAuthenticate::parse(&auth.serialize())
            .expect("SessionAuthenticate::parse(&auth.serialize()) should succeed");
        assert_eq!(parsed.user_id, 3);
        assert_eq!(parsed.mac, auth.mac);
    }

    #[test]
    fn session_status_places_the_code_before_the_reserved_byte() {
        let status = SessionStatus {
            status: SessionStatus::STATUS_AUTH_FAILED,
        };
        assert_eq!(status.serialize(), [0x01, 0x00]);
        let parsed = SessionStatus::parse(&[0x01, 0x00])
            .expect("SessionStatus::parse(&[0x01, 0x00]) should succeed");
        assert_eq!(parsed.status, SessionStatus::STATUS_AUTH_FAILED);
    }

    #[test]
    fn timer_notify_matches_the_wire_layout_and_checks_lengths() {
        let packet =
            hex::decode("061009550024010203040506112233445566aabb00112233445566778899aabbccddeeff")
                .expect("hex::decode(\"0610095500240102030405061122334455... should succeed");
        let frame = KnxIpFrame::parse(&packet).expect("KnxIpFrame::parse(&packet) should succeed");
        assert_eq!(frame.header.service_type, ServiceType::TimerNotify);
        let notification = TimerNotify::parse(&frame.body)
            .expect("TimerNotify::parse(&frame.body) should succeed");
        assert_eq!(notification.timer_value(), 0x0102_0304_0506);
        assert_eq!(
            notification.serial_number,
            [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]
        );
        assert_eq!(notification.message_tag, [0xaa, 0xbb]);
        assert_eq!(notification.serialize(), frame.body);
        assert_eq!(
            TimerNotify::try_new(
                notification.timer_value(),
                notification.serial_number,
                notification.message_tag,
                notification.mac
            )
            .expect("value should be present"),
            notification
        );
        assert!(TimerNotify::try_new(1 << 48, [0; 6], [0; 2], [0; 16]).is_err());
        assert!(TimerNotify::parse(&frame.body[..29]).is_err());
        assert!(TimerNotify::parse(&[0; 31]).is_err());
    }

    #[test]
    fn knxip_frame_rejects_invalid_total_lengths_and_trailing_bytes() {
        let mut frame = KnxIpFrame::new(ServiceType::DescriptionRequest, vec![]).serialize();

        frame[4..6].copy_from_slice(&5_u16.to_be_bytes());
        assert!(KnxIpFrame::parse(&frame).is_err());

        frame[4..6].copy_from_slice(&7_u16.to_be_bytes());
        assert!(KnxIpFrame::parse(&frame).is_err());

        frame[4..6].copy_from_slice(&6_u16.to_be_bytes());
        frame.push(0);
        assert!(KnxIpFrame::parse(&frame).is_err());
    }
}
