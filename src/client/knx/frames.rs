//! Parsing incoming KNX/IP frames and building outgoing ones for [`Knx`].

#[cfg(feature = "secure")]
use crate::error::SecurityError;
use crate::error::{Result, TransportError};
use crate::log_application;
use crate::logging::LogLevel;
use crate::protocol::cemi::{CemiFrame, MessageCode};
use crate::protocol::knxip::KnxIpFrame;
use crate::protocol::{Address, Telegram};
#[cfg(feature = "secure")]
use crate::security::KeyRing;
use crate::transport::telegram_queue::TelegramQueue;
use crate::transport::{Connection, ReceiveRateLimiter, ReceiveResult, Tunnel};
use std::sync::Arc;
#[cfg(feature = "secure")]
use std::sync::atomic::AtomicU64;
#[cfg(feature = "secure")]
use tokio::sync::RwLock;
use tokio::sync::mpsc;

use super::Knx;
#[cfg(feature = "secure")]
use super::next_data_secure_sequence;
use super::{CemiConfirmationSlot, ConnectionControlEvent, ConnectionControlMessage};

impl Knx {
    #[allow(clippy::too_many_arguments)]
    /// Handle incoming KNX/IP frame based on service type (following Python pattern)
    pub(super) async fn handle_incoming_frame(
        frame_data: &[u8],
        telegram_queue: &TelegramQueue,
        control_tx: &mpsc::Sender<ConnectionControlMessage>,
        current_channel_id: Option<u8>,
        connection: &Arc<dyn Connection>,
        receive_limiter: Option<&ReceiveRateLimiter>,
        pending_cemi_confirmation: Option<&CemiConfirmationSlot>,
        #[cfg(feature = "secure")] data_secure_keyring: &RwLock<Option<KeyRing>>,
    ) -> Result<bool> {
        use crate::protocol::knxip::{KnxIpFrame, ServiceType};

        // Parse KNX/IP frame first
        let knx_frame = KnxIpFrame::parse(frame_data)?;

        log_application!(
            LogLevel::Trace,
            "Handling frame with service type: {:?}",
            knx_frame.header.service_type
        );

        // Dispatch based on service type (following Python pattern)
        match knx_frame.header.service_type {
            // Data frames containing CEMI telegrams
            ServiceType::TunnellingRequest => {
                Self::handle_tunnelling_request(
                    &knx_frame,
                    telegram_queue,
                    connection.as_ref(),
                    receive_limiter,
                    pending_cemi_confirmation,
                    #[cfg(feature = "secure")]
                    data_secure_keyring,
                )
                .await?;
                Ok(true)
            }
            ServiceType::RoutingIndication => {
                Self::handle_routing_indication(
                    &knx_frame,
                    telegram_queue,
                    receive_limiter,
                    #[cfg(feature = "secure")]
                    data_secure_keyring,
                )
                .await?;
                Ok(true)
            }

            // Control frames (no CEMI data)
            ServiceType::DisconnectRequest => {
                Self::handle_disconnect_request(
                    &knx_frame,
                    control_tx,
                    current_channel_id,
                    connection,
                )
                .await?;
                Ok(true)
            }
            ServiceType::DisconnectResponse => {
                Self::handle_disconnect_response(&knx_frame)?;
                Ok(true)
            }
            ServiceType::ConnectionstateRequest => {
                Self::handle_connectionstate_request(&knx_frame)?;
                Ok(true)
            }
            ServiceType::ConnectionstateResponse => {
                Self::handle_connectionstate_response(&knx_frame)?;
                Ok(true)
            }
            ServiceType::ConnectRequest => {
                Self::handle_connect_request(&knx_frame);
                Ok(true)
            }
            ServiceType::ConnectResponse => {
                Self::handle_connect_response(&knx_frame);
                Ok(true)
            }

            // Unsupported service types
            _ => {
                log_application!(
                    LogLevel::Debug,
                    "Service not implemented: {:?}",
                    knx_frame.header.service_type
                );
                Ok(false)
            }
        }
    }

    /// Handle `TunnellingRequest` frame (contains CEMI data)
    pub(super) async fn handle_tunnelling_request(
        knx_frame: &KnxIpFrame,
        telegram_queue: &TelegramQueue,
        connection: &dyn Connection,
        receive_limiter: Option<&ReceiveRateLimiter>,
        pending_cemi_confirmation: Option<&CemiConfirmationSlot>,
        #[cfg(feature = "secure")] data_secure_keyring: &RwLock<Option<KeyRing>>,
    ) -> Result<()> {
        use crate::protocol::knxip::{TunnellingAck, TunnellingRequest};
        use crate::transport::{SequenceValidationResult, Tunnel};

        // Parse TunnellingRequest
        let tunnelling_request = TunnellingRequest::parse(&knx_frame.body)?;

        log_application!(
            LogLevel::Debug,
            "Received TunnellingRequest: channel={}, sequence={}, cemi_len={}",
            tunnelling_request.communication_channel_id,
            tunnelling_request.sequence_counter,
            tunnelling_request.raw_cemi.len()
        );

        // Foreign-channel traffic must not ACK, consume sequence numbers or deliver.
        if let Some(tunnel) = connection.as_any().downcast_ref::<Tunnel>()
            && (tunnel.channel_id() == 0
                || tunnelling_request.communication_channel_id != tunnel.channel_id())
        {
            return Ok(());
        }

        // Validate sequence number if this is a tunneling connection
        let sequence_result =
            if let Some(tunneling_conn) = connection.as_any().downcast_ref::<Tunnel>() {
                tunneling_conn.validate_sequence_number(tunnelling_request.sequence_counter)
            } else {
                // For non-tunneling connections (shouldn't happen), just process
                SequenceValidationResult::Valid
            };

        // Send appropriate acknowledgment based on sequence validation
        match sequence_result {
            SequenceValidationResult::Valid => {
                // Send positive ACK
                if let Some(tunneling_conn) = connection.as_any().downcast_ref::<Tunnel>()
                    && let Err(e) = tunneling_conn
                        .send_tunnelling_ack(
                            tunnelling_request.communication_channel_id,
                            tunnelling_request.sequence_counter,
                            TunnellingAck::STATUS_OK,
                        )
                        .await
                {
                    log_application!(LogLevel::Warn, "Failed to send TunnellingAck: {}", e);
                }

                let frame = CemiFrame::parse(&tunnelling_request.raw_cemi)?;
                if frame.message_code == MessageCode::LDataCon {
                    if let Some(pending) = pending_cemi_confirmation {
                        let mut pending =
                            pending.lock().expect("pending confirmation lock poisoned");
                        if pending.as_ref().is_some_and(|pending| {
                            pending.request.dest_addr == frame.dest_addr
                                && pending.request.tpci == frame.tpci
                                && pending.request.apci_data == frame.apci_data
                        }) && let Some(pending) = pending.take()
                        {
                            let result = if frame.control_field.confirm {
                                Err(TransportError::NegativeConfirmation.into())
                            } else {
                                Ok(())
                            };
                            let _ = pending.result.send(result);
                        }
                    }
                    return Ok(());
                }

                // Parse CEMI and enqueue telegram for processing
                #[cfg(feature = "secure")]
                let telegram =
                    Self::frame_to_telegram_with_security(frame, data_secure_keyring).await?;
                #[cfg(not(feature = "secure"))]
                let telegram = crate::protocol::telegram::Telegram::from_cemi_frame(frame)?;

                log_application!(
                    LogLevel::Debug,
                    "Parsed valid tunnelling telegram: {} -> {}",
                    telegram.source,
                    match &telegram.destination {
                        Address::Group(addr) => addr.to_string(),
                        Address::Individual(addr) => addr.to_string(),
                    }
                );

                // Enqueue incoming telegram for processing
                if let Some(limiter) = receive_limiter {
                    match limiter.try_send(telegram) {
                        ReceiveResult::Sent => {}
                        ReceiveResult::DroppedQueueFull | ReceiveResult::DroppedThrottled(_) => {
                            log_application!(
                                LogLevel::Debug,
                                "Incoming telegram dropped by receive limiter"
                            );
                        }
                    }
                } else if let Err(e) = telegram_queue.enqueue_incoming(telegram).await {
                    log_application!(
                        LogLevel::Warn,
                        "Failed to enqueue tunnelling telegram: {}",
                        e
                    );
                }
            }
            SequenceValidationResult::Duplicate => {
                // Send positive ACK but don't process (duplicate frame)
                if let Some(tunneling_conn) = connection.as_any().downcast_ref::<Tunnel>()
                    && let Err(e) = tunneling_conn
                        .send_tunnelling_ack(
                            tunnelling_request.communication_channel_id,
                            tunnelling_request.sequence_counter,
                            TunnellingAck::STATUS_OK,
                        )
                        .await
                {
                    log_application!(
                        LogLevel::Warn,
                        "Failed to send TunnellingAck for duplicate: {}",
                        e
                    );
                }

                log_application!(
                    LogLevel::Debug,
                    "Received duplicate TunnellingRequest (sequence one less than expected). Acknowledging but discarding."
                );
            }
            SequenceValidationResult::Invalid { expected, received } => {
                // Send sequence error ACK and don't process
                if let Some(tunneling_conn) = connection.as_any().downcast_ref::<Tunnel>()
                    && let Err(e) = tunneling_conn
                        .send_tunnelling_ack(
                            tunnelling_request.communication_channel_id,
                            tunnelling_request.sequence_counter,
                            TunnellingAck::STATUS_ERROR_SEQUENCE_NUMBER,
                        )
                        .await
                {
                    log_application!(
                        LogLevel::Warn,
                        "Failed to send sequence error TunnellingAck: {}",
                        e
                    );
                }

                log_application!(
                    LogLevel::Warn,
                    "Received TunnellingRequest with invalid sequence number: expected {}, received {}. Discarding frame.",
                    expected,
                    received
                );

                // According to KNX specification, we should drop the frame
                // The gateway should repeat the frame or disconnect if ACK is not received
            }
        }

        Ok(())
    }

    /// Handle `RoutingIndication` frame (contains CEMI data)
    pub(super) async fn handle_routing_indication(
        knx_frame: &KnxIpFrame,
        telegram_queue: &TelegramQueue,
        receive_limiter: Option<&ReceiveRateLimiter>,
        #[cfg(feature = "secure")] data_secure_keyring: &RwLock<Option<KeyRing>>,
    ) -> Result<()> {
        // RoutingIndication format: [cemi_data...]
        let cemi_data = &knx_frame.body;
        let frame = CemiFrame::parse(cemi_data)?;
        if frame.message_code == MessageCode::LDataCon {
            return Ok(());
        }
        #[cfg(feature = "secure")]
        let telegram = Self::frame_to_telegram_with_security(frame, data_secure_keyring).await?;
        #[cfg(not(feature = "secure"))]
        let telegram = crate::protocol::telegram::Telegram::from_cemi_frame(frame)?;

        log_application!(
            LogLevel::Debug,
            "Parsed routing telegram: {} -> {}",
            telegram.source,
            match &telegram.destination {
                Address::Group(addr) => addr.to_string(),
                Address::Individual(addr) => addr.to_string(),
            }
        );

        // Enqueue incoming telegram for processing (through limiter if available)
        if let Some(limiter) = receive_limiter {
            match limiter.try_send(telegram) {
                ReceiveResult::Sent => {}
                ReceiveResult::DroppedQueueFull | ReceiveResult::DroppedThrottled(_) => {
                    log_application!(
                        LogLevel::Debug,
                        "Incoming telegram dropped by receive limiter"
                    );
                }
            }
        } else if let Err(e) = telegram_queue.enqueue_incoming(telegram).await {
            log_application!(LogLevel::Warn, "Failed to enqueue routing telegram: {}", e);
        }

        Ok(())
    }

    /// Handle `DisconnectRequest` frame (control frame)
    /// Reply with a channel error for foreign requests; disconnect only our channel.
    pub(super) async fn handle_disconnect_request(
        knx_frame: &KnxIpFrame,
        control_tx: &mpsc::Sender<ConnectionControlMessage>,
        current_channel_id: Option<u8>,
        connection: &Arc<dyn Connection>,
    ) -> Result<()> {
        use crate::protocol::knxip::{
            DisconnectRequest, DisconnectResponse, KnxIpFrame, ServiceType,
        };

        log_application!(
            LogLevel::Warn,
            "Received DisconnectRequest from tunnelling server"
        );

        // Parse DisconnectRequest body
        if knx_frame.body.len() < DisconnectRequest::LENGTH {
            log_application!(
                LogLevel::Error,
                "DisconnectRequest body too short: {} bytes",
                knx_frame.body.len()
            );
            return Ok(());
        }

        let disconnect_request = DisconnectRequest::parse(&knx_frame.body)?;

        log_application!(
            LogLevel::Debug,
            "DisconnectRequest: channel_id={}, control_endpoint={:?}",
            disconnect_request.communication_channel_id,
            disconnect_request.control_endpoint
        );

        let is_our_channel =
            current_channel_id == Some(disconnect_request.communication_channel_id);

        if is_our_channel {
            // Send event to send DisconnectResponse
            if let Err(e) = control_tx
                .send(ConnectionControlMessage {
                    event: ConnectionControlEvent::SendDisconnectResponse {
                        channel_id: disconnect_request.communication_channel_id,
                    },
                    connection: connection.clone(),
                })
                .await
            {
                log_application!(
                    LogLevel::Warn,
                    "Failed to send DisconnectResponse event: {}",
                    e
                );
            }

            // Send tunnel lost event to trigger reconnection
            if let Err(e) = control_tx
                .send(ConnectionControlMessage {
                    event: ConnectionControlEvent::TunnelLost {
                        channel_id: disconnect_request.communication_channel_id,
                        reason: "DisconnectRequest received from server".to_string(),
                    },
                    connection: connection.clone(),
                })
                .await
            {
                log_application!(LogLevel::Warn, "Failed to send TunnelLost event: {}", e);
            }
        } else {
            log_application!(
                LogLevel::Warn,
                "Received DisconnectRequest for different channel {} (our channel: {:?})",
                disconnect_request.communication_channel_id,
                current_channel_id
            );
            let response = DisconnectResponse::new(
                disconnect_request.communication_channel_id,
                DisconnectResponse::STATUS_ERROR_CONNECTION_ID,
            );
            connection
                .send(
                    &KnxIpFrame::new(ServiceType::DisconnectResponse, response.serialize())
                        .serialize(),
                )
                .await?;
        }

        Ok(())
    }

    /// Handle `DisconnectResponse` frame (control frame)
    /// Handle `DisconnectResponse` frame (control frame)
    pub(super) fn handle_disconnect_response(knx_frame: &KnxIpFrame) -> Result<()> {
        use crate::protocol::knxip::DisconnectResponse;

        log_application!(LogLevel::Debug, "Received DisconnectResponse from server");

        // Parse DisconnectResponse body
        if knx_frame.body.len() < DisconnectResponse::LENGTH {
            log_application!(
                LogLevel::Error,
                "DisconnectResponse body too short: {} bytes",
                knx_frame.body.len()
            );
            return Ok(());
        }

        let disconnect_response = DisconnectResponse::parse(&knx_frame.body)?;

        log_application!(
            LogLevel::Debug,
            "DisconnectResponse: channel_id={}, status=0x{:02X}",
            disconnect_response.communication_channel_id,
            disconnect_response.status
        );

        // State lifecycle managed by caller
        if disconnect_response.is_success() {
            log_application!(LogLevel::Info, "Disconnect acknowledged by server");
        } else {
            log_application!(
                LogLevel::Warn,
                "Disconnect failed with status: 0x{:02X}",
                disconnect_response.status
            );
        }

        Ok(())
    }

    /// Handle `ConnectionstateRequest` frame (control frame)
    pub(super) fn handle_connectionstate_request(knx_frame: &KnxIpFrame) -> Result<()> {
        log_application!(
            LogLevel::Debug,
            "Received ConnectionstateRequest from server"
        );

        let request = crate::protocol::knxip::ConnectionstateRequest::parse(&knx_frame.body)?;
        log_application!(
            LogLevel::Debug,
            "ConnectionstateRequest: channel_id={}, control_endpoint={:?}",
            request.communication_channel_id,
            request.control_endpoint
        );
        // Response handled by transport layer heartbeat monitor

        Ok(())
    }

    /// Handle `ConnectionstateResponse` frame (control frame)
    pub(super) fn handle_connectionstate_response(knx_frame: &KnxIpFrame) -> Result<()> {
        log_application!(
            LogLevel::Debug,
            "Received ConnectionstateResponse from server"
        );

        let response = crate::protocol::knxip::ConnectionstateResponse::parse(&knx_frame.body)?;
        log_application!(
            LogLevel::Debug,
            "ConnectionstateResponse: channel_id={}, status=0x{:02X}",
            response.communication_channel_id,
            response.status
        );
        // State tracking handled by heartbeat monitor

        Ok(())
    }

    /// Handle `ConnectRequest` frame (control frame)
    pub(super) fn handle_connect_request(knx_frame: &KnxIpFrame) {
        log_application!(LogLevel::Debug, "Received ConnectRequest from client");

        // As a client, we typically don't receive ConnectRequest (that's for servers)
        // Just log it for debugging purposes
        log_application!(
            LogLevel::Trace,
            "ConnectRequest body: {} bytes",
            knx_frame.body.len()
        );
    }

    /// Handle `ConnectResponse` frame (control frame)
    pub(super) fn handle_connect_response(knx_frame: &KnxIpFrame) {
        log_application!(LogLevel::Debug, "Received ConnectResponse from server");

        // ConnectResponse is typically handled during the connect() handshake
        // If we receive it here, it's likely a duplicate or unexpected response
        log_application!(
            LogLevel::Trace,
            "ConnectResponse body: {} bytes",
            knx_frame.body.len()
        );
    }

    #[cfg(all(test, feature = "secure"))]
    pub(super) async fn parse_cemi_to_telegram_with_security(
        cemi_data: &[u8],
        data_secure_keyring: &RwLock<Option<KeyRing>>,
    ) -> Result<Telegram> {
        Self::frame_to_telegram_with_security(CemiFrame::parse(cemi_data)?, data_secure_keyring)
            .await
    }

    /// Turns an already parsed frame into a telegram, decrypting Data Secure
    /// frames and rejecting plaintext for secured groups.
    #[cfg(feature = "secure")]
    pub(super) async fn frame_to_telegram_with_security(
        mut frame: CemiFrame,
        data_secure_keyring: &RwLock<Option<KeyRing>>,
    ) -> Result<Telegram> {
        let is_data_secure = frame.tpci & 0x03 == 0x03 && frame.apci_data.first() == Some(&0xF1);
        if is_data_secure {
            let mut keyring = data_secure_keyring.write().await;
            let keyring = keyring
                .as_mut()
                .ok_or_else(|| SecurityError::InvalidCredentials {
                    details: "Data Secure frame received without group keys".to_string(),
                })?;
            frame = crate::security::decrypt_group_frame(keyring, &frame)?;
        } else if let Address::Group(destination) = frame.dest_addr
            && data_secure_keyring
                .read()
                .await
                .as_ref()
                .is_some_and(|keys| keys.is_group_secured(&destination))
        {
            return Err(SecurityError::AuthenticationFailed {
                reason: format!("Plaintext telegram for secured group {destination}"),
            }
            .into());
        }
        Telegram::from_cemi_frame(frame)
    }

    #[cfg(test)]
    pub(super) fn parse_cemi_to_telegram(cemi_data: &[u8]) -> Result<Telegram> {
        crate::protocol::telegram::Telegram::from_cemi_frame(CemiFrame::parse(cemi_data)?)
    }

    pub(super) fn cemi_frame_for_telegram(
        telegram: &Telegram,
        connection: &dyn Connection,
    ) -> CemiFrame {
        use crate::protocol::cemi::{CemiFrame, MessageCode};

        let message_code = if connection.as_any().is::<Tunnel>() {
            MessageCode::LDataReq
        } else {
            MessageCode::LDataInd
        };
        CemiFrame::from_telegram(telegram, message_code)
    }

    pub(super) fn serialize_outgoing_cemi(
        cemi: CemiFrame,
        connection: &dyn Connection,
    ) -> Result<Vec<u8>> {
        use crate::protocol::knxip::{KnxIpFrame, ServiceType, TunnellingRequest};

        let raw_cemi = cemi.serialize()?;
        if let Some(tunneling_conn) = connection.as_any().downcast_ref::<Tunnel>() {
            let tunnelling_request = TunnellingRequest::new(
                tunneling_conn.channel_id(),
                tunneling_conn.next_sequence(),
                raw_cemi,
            );
            return Ok(KnxIpFrame::try_new(
                ServiceType::TunnellingRequest,
                tunnelling_request.serialize(),
            )?
            .serialize());
        }
        Ok(KnxIpFrame::try_new(ServiceType::RoutingIndication, raw_cemi)?.serialize())
    }

    #[cfg(feature = "secure")]
    pub(super) async fn build_outgoing_frame_with_security(
        telegram: &Telegram,
        connection: &dyn Connection,
        keyring: &RwLock<Option<KeyRing>>,
        sequence: &AtomicU64,
    ) -> Result<Vec<u8>> {
        let mut cemi = Self::cemi_frame_for_telegram(telegram, connection);
        if let Address::Group(destination) = telegram.destination {
            let keyring = keyring.read().await;
            if let Some(keys) = keyring
                .as_ref()
                .filter(|keys| keys.group_key(&destination).is_some())
            {
                let sequence_number = next_data_secure_sequence(sequence)?;
                cemi = crate::security::encrypt_group_frame(keys, &cemi, sequence_number)?;
            }
        }
        Self::serialize_outgoing_cemi(cemi, connection)
    }

    #[cfg(any(test, not(feature = "secure")))]
    pub(super) fn build_outgoing_frame_for_connection(
        telegram: &Telegram,
        connection: &dyn Connection,
    ) -> Result<Vec<u8>> {
        Self::serialize_outgoing_cemi(
            Self::cemi_frame_for_telegram(telegram, connection),
            connection,
        )
    }
}
