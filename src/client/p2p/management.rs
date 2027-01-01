//! Management operations over a connected point-to-point link.

use super::{P2pAcknowledgement, P2pConnection, ProgrammingMode, WriteVerification};
use crate::error::{ProtocolError, Result};
use crate::protocol::management;
use crate::protocol::management::{
    AuthorizeRequest, AuthorizeResponse, DeviceDescriptorRead, DeviceDescriptorResponse,
    MemoryRead, MemoryResponse, MemoryWrite, PropertyDescriptionRead, PropertyDescriptionResponse,
    PropertyValueRead, PropertyValueResponse, PropertyValueWrite, RestartMasterReset,
    RestartMasterResetResponse, UserMemoryRead, UserMemoryResponse, UserMemoryWrite,
};
use std::time::Duration;

// APCI/count and the two-byte address, excluding the leading TPCI octet.
const MEMORY_HEADER_OCTETS: usize = 3;
// Extended APCI and the two-byte address, excluding the leading TPCI octet.
const USER_MEMORY_HEADER_OCTETS: usize = 4;
// Extended APCI and the property address, excluding the leading TPCI octet.
const PROPERTY_VALUE_HEADER_OCTETS: usize = 5;

fn property_elements_per_apdu(max_apdu_length: usize, element_size: usize) -> Result<u8> {
    let count = max_apdu_length
        .saturating_sub(PROPERTY_VALUE_HEADER_OCTETS)
        .checked_div(element_size)
        .unwrap_or(0)
        .min(15);
    if count == 0 {
        return Err(ProtocolError::InvalidFrame {
            details: "One property element does not fit within the APDU length limit".to_owned(),
        }
        .into());
    }
    Ok(count as u8)
}

/// One interface object and its discovered property descriptions.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScannedInterfaceObject {
    /// Index used to address this object on the device.
    pub object_index: u8,
    /// KNX interface object type reported by the device.
    pub object_type: u16,
    /// Property descriptions discovered for this object.
    pub properties: Vec<PropertyDescriptionResponse>,
}

impl P2pConnection {
    /// Read a single property-value range over this P2P session.
    ///
    /// # Errors
    ///
    /// Returns an encoding or request error, or [`ProtocolError::InvalidFrame`]
    /// if the response is malformed or identifies a different property range.
    pub async fn read_property_value(
        &mut self,
        request: PropertyValueRead,
        timeout: Duration,
    ) -> Result<PropertyValueResponse> {
        let response = self
            .request(request.encode()?, [0x03, 0xD6], timeout)
            .await?;
        let response = PropertyValueResponse::decode(&response)?;
        if response.object_index != request.object_index
            || response.property_id != request.property_id
            || response.start_index != request.start_index
        {
            return Err(ProtocolError::InvalidFrame {
                details: "PropertyValueResponse does not match the requested object, property, and start index".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Read a property value range, splitting it into APDUs that fit the negotiated limit.
    ///
    /// `max_apdu_length` excludes the leading TPCI octet.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid range or APDU limit,
    /// or for inconsistent response counts or data lengths. Individual reads can
    /// also fail; see [`Self::read_property_value`].
    pub async fn read_property_values(
        &mut self,
        request: PropertyValueRead,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        if max_apdu_length <= PROPERTY_VALUE_HEADER_OCTETS || request.count == 0 {
            return Err(ProtocolError::InvalidFrame {
                details: "Property read requires an APDU large enough for one data byte and a positive element count"
                    .to_owned(),
            }
            .into());
        }
        if request.start_index == 0 && request.count != 1 {
            return Err(ProtocolError::InvalidFrame {
                details: "Property element-count query at index 0 requires count 1".to_owned(),
            }
            .into());
        }
        if u32::from(request.start_index) + u32::from(request.count) - 1 > 0x0FFF {
            return Err(ProtocolError::InvalidFrame {
                details: "Property read range exceeds the 12-bit start index".to_owned(),
            }
            .into());
        }

        let mut data = Vec::new();
        let mut current_index = request.start_index;
        let mut remaining = request.count;
        let mut max_elements_per_chunk = 1;
        let mut element_size = None;

        while remaining > 0 {
            let chunk_count = remaining.min(max_elements_per_chunk);
            let response = self
                .read_property_value(
                    PropertyValueRead {
                        object_index: request.object_index,
                        property_id: request.property_id,
                        count: chunk_count,
                        start_index: current_index,
                    },
                    timeout,
                )
                .await?;
            if response.count != chunk_count {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Property read requested {chunk_count} elements at index {current_index}, got {}",
                        response.count
                    ),
                }
                .into());
            }
            let response_size = response.data.len();
            if let Some(element_size) = element_size {
                if response_size != usize::from(chunk_count) * element_size {
                    return Err(ProtocolError::InvalidFrame {
                        details:
                            "Property read response data length does not match its element count"
                                .to_owned(),
                    }
                    .into());
                }
            } else {
                if response_size == 0 {
                    return Err(ProtocolError::InvalidFrame {
                        details: "Property read returned empty data for one element".to_owned(),
                    }
                    .into());
                }
                element_size = Some(response_size);
                max_elements_per_chunk =
                    property_elements_per_apdu(max_apdu_length, response_size)?;
            }
            data.extend(response.data);
            remaining -= chunk_count;
            current_index += u16::from(chunk_count);
        }

        Ok(data)
    }

    /// Write a single property-value range over this P2P session.
    ///
    /// # Errors
    ///
    /// Returns an encoding or request error, or [`ProtocolError::InvalidFrame`]
    /// if the response is malformed or identifies a different property range.
    pub async fn write_property_value(
        &mut self,
        request: PropertyValueWrite,
        timeout: Duration,
    ) -> Result<PropertyValueResponse> {
        let response = self
            .request(request.encode()?, [0x03, 0xD6], timeout)
            .await?;
        let response = PropertyValueResponse::decode(&response)?;
        if response.object_index != request.object_index
            || response.property_id != request.property_id
            || response.start_index != request.start_index
        {
            return Err(ProtocolError::InvalidFrame {
                details: "PropertyValueResponse does not match the requested object, property, and start index".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Switch programming mode through Device Object property `PID_PROGMODE` (54).
    ///
    /// Use this property-based procedure for Realisation Type 1 devices.
    /// With [`WriteVerification::Verify`], the response must echo the requested value.
    ///
    /// # Errors
    ///
    /// Returns errors from [`Self::write_property_value`] or
    /// [`ProtocolError::InvalidFrame`] if the response count is incorrect or
    /// verification is requested and the value is not echoed.
    pub async fn switch_programming_mode_property(
        &mut self,
        enabled: ProgrammingMode,
        verify: WriteVerification,
        timeout: Duration,
    ) -> Result<()> {
        let value = u8::from(enabled == ProgrammingMode::Enabled);
        let response = self
            .write_property_value(
                PropertyValueWrite {
                    object_index: 0,
                    property_id: 54,
                    count: 1,
                    start_index: 1,
                    data: vec![value],
                },
                timeout,
            )
            .await?;
        if response.count != 1 {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Programming-mode property write returned count {}",
                    response.count
                ),
            }
            .into());
        }
        if verify == WriteVerification::Verify && response.data != [value] {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Programming-mode write response did not echo {value}: {:?}",
                    response.data
                ),
            }
            .into());
        }
        Ok(())
    }

    /// Verify a property value range by reading it back and comparing its bytes.
    ///
    /// # Errors
    ///
    /// Returns errors from [`Self::read_property_values`] or
    /// [`ProtocolError::InvalidFrame`] if the returned bytes differ from `expected`.
    pub async fn verify_property_values(
        &mut self,
        request: PropertyValueRead,
        expected: &[u8],
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<()> {
        if self
            .read_property_values(request, max_apdu_length, timeout)
            .await?
            != expected
        {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Property verification failed for object {} property {} at index {}",
                    request.object_index, request.property_id, request.start_index
                ),
            }
            .into());
        }
        Ok(())
    }

    /// Write a property value range, splitting it into APDUs that fit the negotiated limit.
    ///
    /// Index zero may be used to reset an array property. As with other
    /// writes, the caller is responsible for supplying the correct value.
    /// `max_apdu_length` excludes the leading TPCI octet.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid range, APDU limit,
    /// element data, or response count. Individual writes can also fail; see
    /// [`Self::write_property_value`].
    pub async fn write_property_values(
        &mut self,
        request: PropertyValueWrite,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<()> {
        self.write_property_values_inner(request, max_apdu_length, timeout, false, None)
            .await
    }

    /// Write a property range and check each response against the sent data.
    ///
    /// This checks the response echo; it does not perform a separate read-back.
    /// A mismatch stops the write before subsequent chunks are sent.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::write_property_values`], or
    /// [`ProtocolError::InvalidFrame`] if a response differs from the sent data.
    pub async fn write_property_values_verify_echo(
        &mut self,
        request: PropertyValueWrite,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<()> {
        self.write_property_values_inner(request, max_apdu_length, timeout, true, None)
            .await
    }

    /// Write a property range and collect the data returned by each response.
    ///
    /// Responses are concatenated in request order. Devices may return empty
    /// data; use [`Self::write_property_values_verify_echo`] to check an echo.
    /// If a later chunk fails, earlier writes may already have taken effect.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::write_property_values`].
    pub async fn write_property_values_with_response(
        &mut self,
        request: PropertyValueWrite,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        let mut responses = Vec::new();
        self.write_property_values_inner(
            request,
            max_apdu_length,
            timeout,
            false,
            Some(&mut responses),
        )
        .await?;
        Ok(responses)
    }

    async fn write_property_values_inner(
        &mut self,
        request: PropertyValueWrite,
        max_apdu_length: usize,
        timeout: Duration,
        verify_echo: bool,
        mut responses: Option<&mut Vec<u8>>,
    ) -> Result<()> {
        if max_apdu_length == 0 || request.count == 0 {
            return Err(ProtocolError::InvalidFrame {
                details: "Property write requires a positive APDU length and count".to_owned(),
            }
            .into());
        }
        if u32::from(request.start_index) + u32::from(request.count) - 1 > 0x0FFF {
            return Err(ProtocolError::InvalidFrame {
                details: "Property write range exceeds the 12-bit start index".to_owned(),
            }
            .into());
        }
        let element_count = usize::from(request.count);
        if request.data.is_empty() || !request.data.len().is_multiple_of(element_count) {
            return Err(ProtocolError::InvalidFrame {
                details:
                    "Property write data must contain an equal, nonzero byte count per element"
                        .to_owned(),
            }
            .into());
        }
        let element_size = request.data.len() / element_count;
        let max_elements_per_chunk = property_elements_per_apdu(max_apdu_length, element_size)?;

        let mut current_index = request.start_index;
        let mut remaining = request.count;
        let mut data_offset = 0;
        while remaining > 0 {
            let chunk_count = remaining.min(max_elements_per_chunk);
            let chunk_size = usize::from(chunk_count) * element_size;
            let response = self
                .write_property_value(
                    PropertyValueWrite {
                        object_index: request.object_index,
                        property_id: request.property_id,
                        count: chunk_count,
                        start_index: current_index,
                        data: request.data[data_offset..data_offset + chunk_size].to_vec(),
                    },
                    timeout,
                )
                .await?;
            if response.count != chunk_count {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Property write requested {chunk_count} elements at index {current_index}, got {}",
                        response.count
                    ),
                }
                .into());
            }
            if verify_echo && response.data != request.data[data_offset..data_offset + chunk_size] {
                return Err(ProtocolError::InvalidFrame {
                    details: format!("Property write response differs at index {current_index}"),
                }
                .into());
            }
            if let Some(responses) = &mut responses {
                responses.extend_from_slice(&response.data);
            }
            current_index += u16::from(chunk_count);
            remaining -= chunk_count;
            data_offset += chunk_size;
        }

        Ok(())
    }

    /// Read one range from the standard 64 KiB memory address space.
    ///
    /// # Errors
    ///
    /// Returns an encoding or request error, or [`ProtocolError::InvalidFrame`]
    /// if the response is malformed or has a different address.
    pub async fn read_memory(
        &mut self,
        request: MemoryRead,
        timeout: Duration,
    ) -> Result<MemoryResponse> {
        let response = self
            .request(request.encode()?, [0x02, 0x40], timeout)
            .await?;
        let response = MemoryResponse::decode(&response)?;
        if response.address != request.address {
            return Err(ProtocolError::InvalidFrame {
                details: "MemoryResponse address does not match the request".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Write one range to the standard 64 KiB memory address space.
    ///
    /// Memory writes have a transport acknowledgement but no application response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid count, data length,
    /// or address range, or an error from encoding or sending the request.
    pub async fn write_memory(&mut self, request: MemoryWrite) -> Result<()> {
        if request.count == 0
            || request.data.len() != usize::from(request.count)
            || request.data.len() > 0x1_0000 - usize::from(request.address)
        {
            return Err(ProtocolError::InvalidFrame {
                details: "Memory write data, count, or address range is invalid".to_owned(),
            }
            .into());
        }
        self.send_data(request.encode()?, P2pAcknowledgement::Wait)
            .await
    }

    /// Switch programming mode through memory address 0x60 (Realisation Type 2).
    ///
    /// Preserves the other bits and toggles the parity bit when the mode changes.
    /// [`WriteVerification::Verify`] reads the byte back after the write.
    ///
    /// # Errors
    ///
    /// Returns errors from [`Self::read_memory`] or [`Self::write_memory`], or
    /// [`ProtocolError::InvalidFrame`] if the initial read or optional read-back
    /// does not contain the expected byte.
    pub async fn switch_programming_mode_memory(
        &mut self,
        enabled: ProgrammingMode,
        verify: WriteVerification,
        timeout: Duration,
    ) -> Result<()> {
        let response = self
            .read_memory(
                MemoryRead {
                    address: 0x0060,
                    count: 1,
                },
                timeout,
            )
            .await?;
        if response.count != 1 || response.data.len() != 1 {
            return Err(ProtocolError::InvalidFrame {
                details: "Programming-mode memory read must return one byte".to_owned(),
            }
            .into());
        }
        let current = response.data[0];
        if (current & 1 != 0) == (enabled == ProgrammingMode::Enabled) {
            return Ok(());
        }
        let value = current ^ 0x81;
        self.write_memory(MemoryWrite {
            address: 0x0060,
            count: 1,
            data: vec![value],
        })
        .await?;
        if verify == WriteVerification::Verify {
            let response = self
                .read_memory(
                    MemoryRead {
                        address: 0x0060,
                        count: 1,
                    },
                    timeout,
                )
                .await?;
            if response.count != 1 || response.data != [value] {
                return Err(ProtocolError::InvalidFrame {
                    details: format!("Programming-mode read-back returned {:?}", response.data),
                }
                .into());
            }
        }
        Ok(())
    }

    /// Read one range from the 1 MiB user-memory address space.
    ///
    /// # Errors
    ///
    /// Returns an encoding or request error, or [`ProtocolError::InvalidFrame`]
    /// if the response is malformed or has a different address.
    pub async fn read_user_memory(
        &mut self,
        request: UserMemoryRead,
        timeout: Duration,
    ) -> Result<UserMemoryResponse> {
        let response = self
            .request(request.encode()?, [0x02, 0xC1], timeout)
            .await?;
        let response = UserMemoryResponse::decode(&response)?;
        if response.address != request.address {
            return Err(ProtocolError::InvalidFrame {
                details: "UserMemoryResponse address does not match the request".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Write one range to the 1 MiB user-memory address space.
    ///
    /// Memory writes have a transport acknowledgement but no application response.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid count, data length,
    /// or address range, or an error from encoding or sending the request.
    pub async fn write_user_memory(&mut self, request: UserMemoryWrite) -> Result<()> {
        if request.count == 0
            || request.data.len() != usize::from(request.count)
            || request.address > 0x0F_FFFF
            || request.data.len() > 0x10_0000 - request.address as usize
        {
            return Err(ProtocolError::InvalidFrame {
                details: "User memory write data, count, or address range is invalid".to_owned(),
            }
            .into());
        }
        self.send_data(request.encode()?, P2pAcknowledgement::Wait)
            .await
    }

    /// Read a standard-memory range in response-sized chunks.
    ///
    /// `max_apdu_length` excludes the leading TPCI octet.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid count, APDU limit,
    /// address range, or response length. Individual reads can also fail; see
    /// [`Self::read_memory`].
    pub async fn read_memory_range(
        &mut self,
        address: u16,
        count: usize,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        if count == 0
            || max_apdu_length <= MEMORY_HEADER_OCTETS
            || count > 0x1_0000 - usize::from(address)
        {
            return Err(ProtocolError::InvalidFrame {
                details: "Memory read count, APDU length, or address range is invalid".to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - MEMORY_HEADER_OCTETS).min(63);
        let mut data = Vec::with_capacity(count);
        let mut current_address = usize::from(address);
        while data.len() < count {
            let chunk_count = (count - data.len()).min(chunk_limit);
            let response = self
                .read_memory(
                    MemoryRead {
                        address: current_address as u16,
                        count: chunk_count as u8,
                    },
                    timeout,
                )
                .await?;
            if usize::from(response.count) != chunk_count || response.data.len() != chunk_count {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Memory read at 0x{current_address:04X} requested {chunk_count} bytes, got {}",
                        response.count
                    ),
                }
                .into());
            }
            data.extend(response.data);
            current_address += chunk_count;
        }
        Ok(data)
    }

    /// Read a user-memory range in response-sized chunks.
    ///
    /// `max_apdu_length` excludes the leading TPCI octet.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for an invalid count, APDU limit,
    /// address range, or response length. Individual reads can also fail; see
    /// [`Self::read_user_memory`].
    pub async fn read_user_memory_range(
        &mut self,
        address: u32,
        count: usize,
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        if count == 0
            || max_apdu_length <= USER_MEMORY_HEADER_OCTETS
            || address > 0x10_0000
            || count > 0x10_0000 - address as usize
        {
            return Err(ProtocolError::InvalidFrame {
                details: "User memory read count, APDU length, or address range is invalid"
                    .to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - USER_MEMORY_HEADER_OCTETS).min(15);
        let mut data = Vec::with_capacity(count);
        let mut current_address = address;
        while data.len() < count {
            let chunk_count = (count - data.len()).min(chunk_limit);
            let response = self
                .read_user_memory(
                    UserMemoryRead {
                        address: current_address,
                        count: chunk_count as u8,
                    },
                    timeout,
                )
                .await?;
            if usize::from(response.count) != chunk_count || response.data.len() != chunk_count {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "User memory read at 0x{current_address:05X} requested {chunk_count} bytes, got {}",
                        response.count
                    ),
                }
                .into());
            }
            data.extend(response.data);
            current_address += chunk_count as u32;
        }
        Ok(data)
    }

    /// Compare a standard-memory range with expected data without writing it.
    /// Returns `false` at the first mismatching chunk, without reading further.
    ///
    /// # Errors
    ///
    /// Returns an error for empty data or if the range cannot be read; see
    /// [`Self::read_memory_range`].
    pub async fn verify_memory_range(
        &mut self,
        address: u16,
        expected: &[u8],
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<bool> {
        if expected.is_empty()
            || max_apdu_length <= MEMORY_HEADER_OCTETS
            || expected.len() > 0x1_0000 - usize::from(address)
        {
            return Err(ProtocolError::InvalidFrame {
                details: "Memory read count, APDU length, or address range is invalid".to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - MEMORY_HEADER_OCTETS).min(63);
        for (index, chunk) in expected.chunks(chunk_limit).enumerate() {
            let current_address = usize::from(address) + index * chunk_limit;
            let response = self
                .read_memory(
                    MemoryRead {
                        address: current_address as u16,
                        count: chunk.len() as u8,
                    },
                    timeout,
                )
                .await?;
            if usize::from(response.count) != chunk.len() || response.data.len() != chunk.len() {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Memory read at 0x{current_address:04X} requested {} bytes, got {}",
                        chunk.len(),
                        response.count
                    ),
                }
                .into());
            }
            if response.data != chunk {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Compare a user-memory range with expected data without writing it.
    /// Returns `false` at the first mismatching chunk, without reading further.
    ///
    /// # Errors
    ///
    /// Returns an error for empty data or if the range cannot be read; see
    /// [`Self::read_user_memory_range`].
    pub async fn verify_user_memory_range(
        &mut self,
        address: u32,
        expected: &[u8],
        max_apdu_length: usize,
        timeout: Duration,
    ) -> Result<bool> {
        if expected.is_empty()
            || max_apdu_length <= USER_MEMORY_HEADER_OCTETS
            || address > 0x10_0000
            || expected.len() > 0x10_0000 - address as usize
        {
            return Err(ProtocolError::InvalidFrame {
                details: "User memory read count, APDU length, or address range is invalid"
                    .to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - USER_MEMORY_HEADER_OCTETS).min(15);
        for (index, chunk) in expected.chunks(chunk_limit).enumerate() {
            let current_address = address + (index * chunk_limit) as u32;
            let response = self
                .read_user_memory(
                    UserMemoryRead {
                        address: current_address,
                        count: chunk.len() as u8,
                    },
                    timeout,
                )
                .await?;
            if usize::from(response.count) != chunk.len() || response.data.len() != chunk.len() {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "User memory read at 0x{current_address:05X} requested {} bytes, got {}",
                        chunk.len(),
                        response.count
                    ),
                }
                .into());
            }
            if response.data != chunk {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Write a standard-memory range in bounded chunks, optionally reading each back.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for invalid data, APDU limit,
    /// address range, or a mismatched read-back. Individual operations can also
    /// fail; see [`Self::write_memory`] and [`Self::read_memory_range`].
    pub async fn write_memory_range(
        &mut self,
        address: u16,
        data: &[u8],
        max_apdu_length: usize,
        verify: WriteVerification,
        timeout: Duration,
    ) -> Result<()> {
        if data.is_empty()
            || max_apdu_length <= MEMORY_HEADER_OCTETS
            || data.len() > 0x1_0000 - usize::from(address)
        {
            return Err(ProtocolError::InvalidFrame {
                details: "Memory write data, APDU length, or address range is invalid".to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - MEMORY_HEADER_OCTETS).min(63);
        let mut offset = 0;
        while offset < data.len() {
            let chunk = &data[offset..(offset + chunk_limit).min(data.len())];
            let current_address = usize::from(address) + offset;
            self.write_memory(MemoryWrite {
                address: current_address as u16,
                count: chunk.len() as u8,
                data: chunk.to_vec(),
            })
            .await?;
            if verify == WriteVerification::Verify
                && self
                    .read_memory_range(
                        current_address as u16,
                        chunk.len(),
                        max_apdu_length,
                        timeout,
                    )
                    .await?
                    != chunk
            {
                return Err(ProtocolError::InvalidFrame {
                    details: format!("Memory verification failed at 0x{current_address:04X}"),
                }
                .into());
            }
            offset += chunk.len();
        }
        Ok(())
    }

    /// Write a user-memory range in bounded chunks, optionally reading each back.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] for invalid data, APDU limit,
    /// address range, or a mismatched read-back. Individual operations can also
    /// fail; see [`Self::write_user_memory`] and [`Self::read_user_memory_range`].
    pub async fn write_user_memory_range(
        &mut self,
        address: u32,
        data: &[u8],
        max_apdu_length: usize,
        verify: WriteVerification,
        timeout: Duration,
    ) -> Result<()> {
        if data.is_empty()
            || max_apdu_length <= USER_MEMORY_HEADER_OCTETS
            || address > 0x10_0000
            || data.len() > 0x10_0000 - address as usize
        {
            return Err(ProtocolError::InvalidFrame {
                details: "User memory write data, APDU length, or address range is invalid"
                    .to_owned(),
            }
            .into());
        }
        let chunk_limit = (max_apdu_length - USER_MEMORY_HEADER_OCTETS).min(15);
        let mut offset = 0;
        while offset < data.len() {
            let chunk = &data[offset..(offset + chunk_limit).min(data.len())];
            let current_address = address + offset as u32;
            self.write_user_memory(UserMemoryWrite {
                address: current_address,
                count: chunk.len() as u8,
                data: chunk.to_vec(),
            })
            .await?;
            if verify == WriteVerification::Verify
                && self
                    .read_user_memory_range(current_address, chunk.len(), max_apdu_length, timeout)
                    .await?
                    != chunk
            {
                return Err(ProtocolError::InvalidFrame {
                    details: format!("User memory verification failed at 0x{current_address:05X}"),
                }
                .into());
            }
            offset += chunk.len();
        }
        Ok(())
    }

    /// Read metadata for one interface-object property over this P2P session.
    ///
    /// # Errors
    ///
    /// Returns a request error or [`ProtocolError::InvalidFrame`] if the response
    /// is malformed or does not identify the requested object and property.
    pub async fn read_property_description(
        &mut self,
        request: PropertyDescriptionRead,
        timeout: Duration,
    ) -> Result<PropertyDescriptionResponse> {
        let response = self
            .request(request.encode(), [0x03, 0xD9], timeout)
            .await?;
        let response = PropertyDescriptionResponse::decode(&response)?;
        if response.object_index != request.object_index
            || (request.property_id != 0 && response.property_id != request.property_id)
            || response.property_index != request.property_index
        {
            return Err(ProtocolError::InvalidFrame {
                details: "PropertyDescriptionResponse does not match the requested object, property, and index".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Authorize this P2P session with a device access key.
    ///
    /// # Errors
    ///
    /// Returns a request error or an error decoding the authorization response.
    pub async fn authorize(&mut self, key: u32, timeout: Duration) -> Result<AuthorizeResponse> {
        let response = self
            .request(AuthorizeRequest { key }.encode(), [0x03, 0xD2], timeout)
            .await?;
        AuthorizeResponse::decode(&response)
    }

    /// Try free access and the configured key, returning the better access level.
    ///
    /// # Errors
    ///
    /// Returns an error if either call to [`Self::authorize`] fails.
    pub async fn authorize_best(&mut self, client_key: u32, timeout: Duration) -> Result<u8> {
        let free_level = self
            .authorize(management::FREE_ACCESS_KEY, timeout)
            .await?
            .level;
        let client_level = self.authorize(client_key, timeout).await?.level;
        Ok(free_level.min(client_level))
    }

    /// Read one device descriptor over this P2P session.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if `descriptor` exceeds six bits or
    /// the response is malformed or identifies a different descriptor. Sending
    /// the request or waiting for the response can also fail.
    pub async fn read_device_descriptor(
        &mut self,
        descriptor: u8,
        timeout: Duration,
    ) -> Result<DeviceDescriptorResponse> {
        if descriptor > 0x3F {
            return Err(ProtocolError::InvalidFrame {
                details: format!("Device descriptor type {descriptor} exceeds six bits"),
            }
            .into());
        }
        let response = self
            .request(
                DeviceDescriptorRead { descriptor }.encode(),
                [0x03, 0x40],
                timeout,
            )
            .await?;
        let response = DeviceDescriptorResponse::decode(&response)?;
        if response.descriptor != descriptor {
            return Err(ProtocolError::InvalidFrame {
                details: "DeviceDescriptorResponse type does not match the request".to_owned(),
            }
            .into());
        }
        Ok(response)
    }

    /// Confirm device management access and return the device mask version.
    ///
    /// # Errors
    ///
    /// Returns errors from [`Self::read_device_descriptor`] or
    /// [`ProtocolError::InvalidFrame`] if its data is not two bytes long.
    pub async fn read_mask_version(&mut self, timeout: Duration) -> Result<u16> {
        let response = self.read_device_descriptor(0, timeout).await?;
        if response.data.len() != 2 {
            return Err(ProtocolError::InvalidFrame {
                details: "Mask version descriptor must contain two bytes".to_owned(),
            }
            .into());
        }
        Ok(u16::from_be_bytes([response.data[0], response.data[1]]))
    }

    /// Switch programming mode using the mechanism associated with the mask version.
    ///
    /// Unknown mask versions return an error without writing to the device.
    ///
    /// # Errors
    ///
    /// Returns an error if the mask version is unknown or if reading it or switching
    /// the mode fails. See [`Self::read_mask_version`],
    /// [`Self::switch_programming_mode_memory`], and
    /// [`Self::switch_programming_mode_property`].
    pub async fn switch_programming_mode(
        &mut self,
        enabled: ProgrammingMode,
        verify: WriteVerification,
        timeout: Duration,
    ) -> Result<()> {
        let mask = self.read_mask_version(timeout).await?;
        match mask {
            0x0010..=0x0013
            | 0x0020
            | 0x0021
            | 0x0025
            | 0x0700
            | 0x0701
            | 0x0705
            | 0x0900
            | 0x0910..=0x0912
            | 0x091a
            | 0x1011..=0x1013
            | 0x1900
            | 0x5705 => {
                self.switch_programming_mode_memory(enabled, verify, timeout)
                    .await
            }
            0x0300 | 0x07b0 | 0x17b0 | 0x2705 | 0x27b0 | 0x2920 | 0x57b0 => {
                self.switch_programming_mode_property(enabled, verify, timeout)
                    .await
            }
            _ => Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Programming-mode location is unknown for mask version {mask:04X}"
                ),
            }
            .into()),
        }
    }

    /// Send an unconfirmed basic restart to the connected device.
    ///
    /// The device can restart before acknowledging the telegram and the P2P
    /// link may stop working. Close the connection after this operation.
    ///
    /// # Errors
    ///
    /// Returns an error if sending the restart telegram fails. The restart itself
    /// is unconfirmed.
    pub async fn restart(&mut self) -> Result<()> {
        self.send_data(vec![0x03, 0x80], P2pAcknowledgement::Skip)
            .await
    }

    /// Perform a confirmed Master Reset on the connected device.
    ///
    /// Wait at least the returned `process_time` before sending another request.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::InvalidFrame`] if the erase code is outside 1..=8,
    /// the response is malformed, or the device reports a reset error. Sending
    /// the request or waiting for the response can also fail.
    pub async fn master_reset(
        &mut self,
        erase_code: u8,
        channel_number: u8,
        timeout: Duration,
    ) -> Result<RestartMasterResetResponse> {
        if !(1..=8).contains(&erase_code) {
            return Err(ProtocolError::InvalidFrame {
                details: format!("Master Reset erase code {erase_code} is not defined"),
            }
            .into());
        }
        let response = self
            .request(
                RestartMasterReset {
                    erase_code,
                    channel_number,
                }
                .encode(),
                [0x03, 0xA1],
                timeout,
            )
            .await?;
        let response = RestartMasterResetResponse::decode(&response)?;
        if response.error_code != 0 {
            return Err(ProtocolError::InvalidFrame {
                details: format!(
                    "Master Reset failed with error code 0x{:02X}",
                    response.error_code
                ),
            }
            .into());
        }
        Ok(response)
    }

    /// Discover interface objects and their property descriptions on this device.
    ///
    /// # Errors
    ///
    /// Returns an error if a property read fails, an object type is not two bytes,
    /// or an object or property list has no terminator.
    pub async fn scan_interface_objects(
        &mut self,
        timeout: Duration,
    ) -> Result<Vec<ScannedInterfaceObject>> {
        let mut objects = Vec::new();
        for object_index in 0..=u8::MAX {
            let first_property = self
                .read_property_description(
                    PropertyDescriptionRead {
                        object_index,
                        property_id: 0,
                        property_index: 0,
                    },
                    timeout,
                )
                .await?;
            if first_property.property_id == 0 {
                return Ok(objects);
            }

            let object_type = self
                .read_property_values(
                    PropertyValueRead {
                        object_index,
                        property_id: 1,
                        count: 1,
                        start_index: 1,
                    },
                    15,
                    timeout,
                )
                .await?;
            if object_type.len() != 2 {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Object type for interface object {object_index} must be two bytes"
                    ),
                }
                .into());
            }

            let mut properties = vec![first_property];
            let mut found_property_end = false;
            for property_index in 1..=u8::MAX {
                let property = self
                    .read_property_description(
                        PropertyDescriptionRead {
                            object_index,
                            property_id: 0,
                            property_index,
                        },
                        timeout,
                    )
                    .await?;
                if property.property_id == 0 {
                    found_property_end = true;
                    break;
                }
                properties.push(property);
            }
            if !found_property_end {
                return Err(ProtocolError::InvalidFrame {
                    details: format!(
                        "Property list for interface object {object_index} has no terminator"
                    ),
                }
                .into());
            }
            objects.push(ScannedInterfaceObject {
                object_index,
                object_type: u16::from_be_bytes([object_type[0], object_type[1]]),
                properties,
            });
            if object_index == u8::MAX {
                return Err(ProtocolError::InvalidFrame {
                    details: "Interface object list has no terminator".to_owned(),
                }
                .into());
            }
        }
        Err(ProtocolError::InvalidFrame {
            details: "Interface object scan ended without a terminator".to_owned(),
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::property_elements_per_apdu;

    #[test]
    fn property_chunk_size_requires_one_complete_element() {
        assert!(property_elements_per_apdu(5, 1).is_err());
        assert!(property_elements_per_apdu(6, 2).is_err());
        assert!(property_elements_per_apdu(15, 0).is_err());
        assert_eq!(property_elements_per_apdu(6, 1).expect("one byte fits"), 1);
        assert_eq!(
            property_elements_per_apdu(9, 2).expect("two elements fit"),
            2
        );
        assert_eq!(
            property_elements_per_apdu(100, 1).expect("protocol count limit"),
            15
        );
    }
}
