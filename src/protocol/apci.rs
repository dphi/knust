//! APCI helpers for KNX application-layer group communication.
//!

use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;

/// Selects how a group-value payload is encoded in the APCI data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadEncoding {
    /// Pack the low six bits of a one-byte payload into the APCI; longer payloads stay separate.
    Compact,
    /// Keep the payload in separate octets after the APCI.
    Separate,
}
/// KNX group value APCI service.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum GroupValueService {
    /// `A_GroupValue_Read` with no payload.
    Read,
    /// `A_GroupValue_Response` carrying a DPT payload.
    Response(Vec<u8>),
    /// `A_GroupValue_Write` carrying a DPT payload.
    Write(Vec<u8>),
}

/// A group-value service borrowing its payload for encoding.
#[derive(Debug)]
pub(super) enum GroupValueServiceRef<'payload> {
    Read,
    Response(&'payload [u8]),
    Write(&'payload [u8]),
}

impl GroupValueServiceRef<'_> {
    pub(super) fn encode(self, encoding: PayloadEncoding) -> Vec<u8> {
        let result = match self {
            Self::Read => vec![0x00],
            Self::Response(payload) => encode_payload(0x40, payload, encoding),
            Self::Write(payload) => encode_payload(0x80, payload, encoding),
        };
        log_protocol!(
            LogLevel::Trace,
            "APCI encode: {:?} \u{2192} {} bytes",
            self,
            result.len()
        );
        result
    }
}

impl GroupValueService {
    /// Encode this group service into CEMI APCI/data bytes.
    ///
    /// Single-byte payloads use compact encoding. For octet DPTs, call
    /// [`Self::encode_with_payload_encoding`] with [`PayloadEncoding::Separate`].
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_with_payload_encoding(PayloadEncoding::Compact)
    }

    /// Encode with the selected payload layout.
    /// Compact encoding is only appropriate for DPT 1–3.
    #[must_use]
    pub fn encode_with_payload_encoding(&self, encoding: PayloadEncoding) -> Vec<u8> {
        let service = match self {
            Self::Read => GroupValueServiceRef::Read,
            Self::Response(payload) => GroupValueServiceRef::Response(payload),
            Self::Write(payload) => GroupValueServiceRef::Write(payload),
        };
        service.encode(encoding)
    }

    /// Decode a group service from CEMI TPCI and APCI/data bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if `apci_data` is empty, the service
    /// is unsupported, a read has a payload, or a multi-octet response or
    /// write also sets compact payload bits.
    pub fn decode(tpci: u8, apci_data: &[u8]) -> Result<Self> {
        match GroupValueKind::decode(tpci, apci_data)? {
            GroupValueKind::Read => Ok(Self::Read),
            GroupValueKind::Response => Ok(Self::Response(decode_payload(apci_data))),
            GroupValueKind::Write => Ok(Self::Write(decode_payload(apci_data))),
        }
    }

    /// Borrow the DPT payload for write/response services.
    #[must_use]
    pub fn payload(&self) -> Option<&[u8]> {
        match self {
            Self::Read => None,
            Self::Response(payload) | Self::Write(payload) => Some(payload),
        }
    }
}

/// Validate the service without allocating a second copy of an owned frame.
pub(super) enum GroupValueKind {
    Read,
    Response,
    Write,
}

impl GroupValueKind {
    pub(super) fn decode(tpci: u8, apci_data: &[u8]) -> Result<Self> {
        let first_apci = apci_data
            .first()
            .copied()
            .ok_or_else(|| ProtocolError::DptError {
                dpt_type: "APCI".to_string(),
                details: "Missing APCI data".to_string(),
            })?;
        let service = (u16::from(tpci & 0x03) << 8) | u16::from(first_apci & 0xC0);
        log_protocol!(
            LogLevel::Trace,
            "APCI decode: service=0x{:04X} data_len={}",
            service,
            apci_data.len()
        );

        if matches!(service, 0x0040 | 0x0080) && apci_data.len() > 1 && first_apci & 0x3F != 0 {
            return Err(ProtocolError::DptError {
                dpt_type: "APCI".to_string(),
                details: "Multi-octet group payload has nonzero compact data bits".to_string(),
            }
            .into());
        }

        match service {
            0x0000 if first_apci == 0 && apci_data.len() == 1 => Ok(Self::Read),
            0x0000 => Err(ProtocolError::DptError {
                dpt_type: "APCI".to_string(),
                details: "Malformed GroupValueRead APCI data".to_string(),
            }
            .into()),
            0x0040 => Ok(Self::Response),
            0x0080 => Ok(Self::Write),
            _ => {
                log_protocol!(
                    LogLevel::Warn,
                    "APCI: unsupported service 0x{:04X}",
                    service
                );
                Err(ProtocolError::DptError {
                    dpt_type: "APCI".to_string(),
                    details: format!("Unsupported group value APCI service: 0x{service:04X}"),
                }
                .into())
            }
        }
    }
}

fn encode_payload(service_bits: u8, payload: &[u8], encoding: PayloadEncoding) -> Vec<u8> {
    if encoding == PayloadEncoding::Compact && payload.len() <= 1 {
        vec![service_bits | (payload.first().copied().unwrap_or(0) & 0x3F)]
    } else {
        let mut apci_data = Vec::with_capacity(payload.len() + 1);
        apci_data.push(service_bits);
        apci_data.extend_from_slice(payload);
        apci_data
    }
}

fn decode_payload(apci_data: &[u8]) -> Vec<u8> {
    if apci_data.len() == 1 {
        vec![apci_data[0] & 0x3F]
    } else {
        apci_data[1..].to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::{GroupValueService, PayloadEncoding};

    #[test]
    fn group_value_read_encodes_to_single_zero_apci() {
        assert_eq!(GroupValueService::Read.encode(), vec![0x00]);
    }

    #[test]
    fn group_value_write_binary_round_trip() {
        let encoded = GroupValueService::Write(vec![1]).encode();
        assert_eq!(encoded, vec![0x81]);
        assert_eq!(
            GroupValueService::decode(0x00, &encoded)
                .expect("GroupValueService::decode(0x00, &encoded) should succeed"),
            GroupValueService::Write(vec![1])
        );
    }

    #[test]
    fn payload_encoding_selects_compact_or_separate_octets() {
        let service = GroupValueService::Write(vec![0x21]);
        assert_eq!(
            service.encode_with_payload_encoding(PayloadEncoding::Compact),
            [0xa1]
        );
        assert_eq!(
            service.encode_with_payload_encoding(PayloadEncoding::Separate),
            [0x80, 0x21]
        );

        let multi_byte = GroupValueService::Write(vec![0x21, 0x42]);
        assert_eq!(
            multi_byte.encode_with_payload_encoding(PayloadEncoding::Compact),
            [0x80, 0x21, 0x42]
        );
        assert_eq!(
            multi_byte.encode_with_payload_encoding(PayloadEncoding::Separate),
            [0x80, 0x21, 0x42]
        );
    }

    #[test]
    fn group_value_response_array_round_trip() {
        let encoded = GroupValueService::Response(vec![0x0c, 0x3f]).encode();
        assert_eq!(encoded, vec![0x40, 0x0c, 0x3f]);
        assert_eq!(
            GroupValueService::decode(0x00, &encoded)
                .expect("GroupValueService::decode(0x00, &encoded) should succeed"),
            GroupValueService::Response(vec![0x0c, 0x3f])
        );
    }

    #[test]
    fn group_value_read_rejects_reserved_bits_and_trailing_payload() {
        assert!(GroupValueService::decode(0x00, &[0x01]).is_err());
        assert!(GroupValueService::decode(0x00, &[0x00, 0x01]).is_err());
    }

    #[test]
    fn group_value_response_and_write_reject_compact_bits_with_octet_payloads() {
        assert!(GroupValueService::decode(0x00, &[0x41, 0xAA]).is_err());
        assert!(GroupValueService::decode(0x00, &[0x81, 0xAA]).is_err());
    }
}
