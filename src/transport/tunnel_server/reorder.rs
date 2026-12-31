//! Short receive-side reorder buffer for tunnelling sequence numbers.
//!
//! KNXnet/IP sequence numbers are per communication channel. UDP datagrams
//! can arrive out of order, so the receiver keeps early UDP frames for
//! [`REORDER_TIMEOUT`] so a late predecessor can still put the stream back in
//! order. TCP delivers in order and does not use receive sequence validation.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{ClientLink, ClientSession, ClientSessionKind, TunnelServer};
use crate::error::{ProtocolError, Result};
use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::knxip::{
    DisconnectRequest, Hpai, KnxIpFrame, ServiceType, TunnellingAck, TunnellingFeature,
    TunnellingRequest,
};
use crate::transport::tunnel::SequenceValidationResult;

/// How long an early frame waits for its missing predecessor.
pub(super) const REORDER_TIMEOUT: Duration = Duration::from_secs(2);
/// Bound the memory one client can use while a gap is open.
const MAX_BUFFERED_FRAMES: usize = 64;

#[derive(Debug, Clone)]
struct BufferedFrame {
    service_type: ServiceType,
    sequence: u8,
    body: Vec<u8>,
}

/// Frames that arrived before their predecessor, plus the one timer that
/// guards the whole gap.
#[derive(Debug, Default)]
pub(super) struct ReorderBuffer {
    frames: BTreeMap<u8, BufferedFrame>,
    timer_generation: u64,
    timer_active: bool,
}

impl TunnelServer {
    /// Validate the sequence of a service that consumes tunnelling sequence
    /// numbers, process it, and buffer it when its predecessor is still missing.
    pub(super) async fn handle_sequenced_frame(
        self: &Arc<Self>,
        frame: KnxIpFrame,
        link: ClientLink,
    ) -> Result<()> {
        if frame.body.len() < 3 {
            return Err(ProtocolError::ParseError {
                offset: 0,
                reason: format!(
                    "Sequenced tunnelling frame too short: {} bytes",
                    frame.body.len()
                ),
            }
            .into());
        }
        let service_type = frame.header.service_type;
        let channel_id = frame.body[1];
        let sequence = frame.body[2];
        let kind = match service_type {
            ServiceType::TunnellingRequest
            | ServiceType::TunnellingFeatureGet
            | ServiceType::TunnellingFeatureSet => ClientSessionKind::Tunnel,
            ServiceType::DeviceConfigurationRequest => ClientSessionKind::DeviceManagement,
            _ => return Ok(()),
        };
        match service_type {
            ServiceType::TunnellingRequest | ServiceType::DeviceConfigurationRequest => {
                TunnellingRequest::parse(&frame.body)?;
            }
            ServiceType::TunnellingFeatureGet | ServiceType::TunnellingFeatureSet => {
                let feature = TunnellingFeature::parse(&frame.body)?;
                if (service_type == ServiceType::TunnellingFeatureGet && !feature.data.is_empty())
                    || (service_type == ServiceType::TunnellingFeatureSet
                        && feature.data.is_empty())
                {
                    return Err(ProtocolError::ParseError {
                        offset: TunnellingFeature::HEADER_LENGTH + 2,
                        reason: "Invalid tunnelling feature request data length".to_owned(),
                    }
                    .into());
                }
            }
            _ => return Ok(()),
        }
        let Some(session) = self.data_session(channel_id, &link, kind).await else {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: {:?} for unknown channel {}",
                service_type,
                channel_id
            );
            return Ok(());
        };
        session.touch();

        // TCP preserves frame order and does not use sequence validation.
        if matches!(session.link, ClientLink::Tcp { .. }) {
            return self
                .dispatch_sequenced_frame(service_type, frame.body, session)
                .await;
        }

        let sequence_result = {
            let mut buffer = session
                .recv_reorder
                .lock()
                .expect("receive reorder lock poisoned");
            let result = session.validate_recv_seq(sequence);
            if matches!(result, SequenceValidationResult::Valid) && buffer.timer_active {
                buffer.timer_active = false;
                buffer.timer_generation = buffer.timer_generation.wrapping_add(1);
            }
            result
        };
        match sequence_result {
            SequenceValidationResult::Valid => {
                let result = self
                    .dispatch_sequenced_frame(service_type, frame.body, session.clone())
                    .await;
                self.drain_sequenced_frames(session).await;
                result?;
            }
            SequenceValidationResult::Duplicate => {
                self.dispatch_duplicate_frame(service_type, frame.body, session, sequence)
                    .await?;
            }
            SequenceValidationResult::Invalid { expected, received } => {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: buffering {:?} on channel {} for up to {} s \
                     (expected {}, got {})",
                    service_type,
                    channel_id,
                    REORDER_TIMEOUT.as_secs(),
                    expected,
                    received
                );
                self.buffer_sequenced_frame(service_type, sequence, frame.body, &session);
            }
        }
        Ok(())
    }

    /// Run the normal handler for a frame whose sequence is now in order.
    async fn dispatch_sequenced_frame(
        self: &Arc<Self>,
        service_type: ServiceType,
        body: Vec<u8>,
        session: Arc<ClientSession>,
    ) -> Result<()> {
        match service_type {
            ServiceType::TunnellingRequest => self.handle_tunnelling_request(&body, session).await,
            ServiceType::TunnellingFeatureGet | ServiceType::TunnellingFeatureSet => {
                self.handle_tunnelling_feature(service_type, &body, &session)
                    .await
            }
            ServiceType::DeviceConfigurationRequest => {
                self.handle_device_configuration_request(&body, session)
                    .await
            }
            _ => Ok(()),
        }
    }

    async fn dispatch_duplicate_frame(
        self: &Arc<Self>,
        service_type: ServiceType,
        body: Vec<u8>,
        session: Arc<ClientSession>,
        sequence: u8,
    ) -> Result<()> {
        match service_type {
            ServiceType::TunnellingRequest => {
                let request = TunnellingRequest::parse(&body)?;
                let ack =
                    TunnellingAck::new_with_ok_status(request.communication_channel_id, sequence);
                self.send_tunnel_ack(ack, &session.link).await?;
                let server = self.clone();
                let raw_cemi = request.raw_cemi;
                tokio::spawn(async move {
                    if let Err(error) = server.send_cemi_confirmation(&session, &raw_cemi).await {
                        log_transport!(
                            LogLevel::Warn,
                            "TunnelServer: failed to resend L_Data.con: {}",
                            error
                        );
                    }
                });
            }
            ServiceType::TunnellingFeatureGet | ServiceType::TunnellingFeatureSet => {
                let ack = TunnellingAck::new_with_ok_status(session.channel_id, sequence);
                self.send_tunnel_ack(ack, &session.link).await?;
            }
            ServiceType::DeviceConfigurationRequest => {
                self.handle_duplicate_device_configuration(&body, session)
                    .await?;
            }
            _ => {}
        }
        Ok(())
    }

    fn buffer_sequenced_frame(
        self: &Arc<Self>,
        service_type: ServiceType,
        sequence: u8,
        body: Vec<u8>,
        session: &Arc<ClientSession>,
    ) {
        let timer_generation = {
            let mut buffer = session
                .recv_reorder
                .lock()
                .expect("receive reorder lock poisoned");
            if buffer.frames.len() >= MAX_BUFFERED_FRAMES {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: reorder buffer full on channel {}, dropping {:?}",
                    session.channel_id,
                    service_type
                );
                return;
            }
            buffer.frames.entry(sequence).or_insert(BufferedFrame {
                service_type,
                sequence,
                body,
            });
            if buffer.timer_active {
                None
            } else {
                buffer.timer_active = true;
                buffer.timer_generation = buffer.timer_generation.wrapping_add(1);
                Some(buffer.timer_generation)
            }
        };
        if let Some(timer_generation) = timer_generation {
            self.arm_reorder_timer(session, timer_generation);
        }
    }

    fn arm_reorder_timer(self: &Arc<Self>, session: &Arc<ClientSession>, generation: u64) {
        let server = Arc::downgrade(self);
        let session = Arc::downgrade(session);
        tokio::spawn(async move {
            tokio::time::sleep(REORDER_TIMEOUT).await;
            let (Some(server), Some(session)) = (server.upgrade(), session.upgrade()) else {
                return;
            };
            server.expire_reorder_gap(session, generation).await;
        });
    }

    /// Process buffered frames now that their predecessor arrived.
    async fn drain_sequenced_frames(self: &Arc<Self>, session: Arc<ClientSession>) {
        loop {
            let frame = {
                let mut buffer = session
                    .recv_reorder
                    .lock()
                    .expect("receive reorder lock poisoned");
                let expected = session.recv_seq.load(Ordering::SeqCst);
                let Some(frame) = buffer.frames.remove(&expected) else {
                    break;
                };
                session
                    .recv_seq
                    .store(expected.wrapping_add(1), Ordering::SeqCst);
                if buffer.frames.is_empty() {
                    buffer.timer_active = false;
                    buffer.timer_generation = buffer.timer_generation.wrapping_add(1);
                }
                frame
            };
            log_transport!(
                LogLevel::Debug,
                "TunnelServer: processing buffered sequence {} on channel {}",
                frame.sequence,
                session.channel_id
            );
            if let Err(error) = self
                .dispatch_sequenced_frame(frame.service_type, frame.body, session.clone())
                .await
            {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: buffered frame error on channel {}: {}",
                    session.channel_id,
                    error
                );
            }
        }
        let generation = {
            let mut buffer = session
                .recv_reorder
                .lock()
                .expect("receive reorder lock poisoned");
            if buffer.frames.is_empty() || buffer.timer_active {
                None
            } else {
                buffer.timer_active = true;
                buffer.timer_generation = buffer.timer_generation.wrapping_add(1);
                Some(buffer.timer_generation)
            }
        };
        if let Some(generation) = generation {
            self.arm_reorder_timer(&session, generation);
        }
    }

    async fn expire_reorder_gap(
        self: &Arc<Self>,
        session: Arc<ClientSession>,
        timer_generation: u64,
    ) {
        let expected = session.recv_seq.load(Ordering::SeqCst);
        {
            let mut buffer = session
                .recv_reorder
                .lock()
                .expect("receive reorder lock poisoned");
            if !buffer.timer_active || buffer.timer_generation != timer_generation {
                return;
            }
            buffer.timer_active = false;
            buffer.timer_generation = buffer.timer_generation.wrapping_add(1);
            if buffer.frames.is_empty() {
                return;
            }
            buffer.frames.clear();
        }

        self.drop_session(
            session,
            format!(
                "sequence {expected} did not arrive within {} s",
                REORDER_TIMEOUT.as_secs()
            ),
        )
        .await;
    }

    /// Remove a channel and tell its client to reconnect.
    async fn drop_session(self: &Arc<Self>, session: Arc<ClientSession>, reason: String) {
        let channel_id = session.channel_id;
        let removed = {
            let mut sessions = self.sessions.write().await;
            if sessions
                .get(&channel_id)
                .is_some_and(|candidate| Arc::ptr_eq(candidate, &session))
            {
                sessions.remove(&channel_id);
                true
            } else {
                false
            }
        };
        if !removed {
            return;
        }
        log_transport!(
            LogLevel::Warn,
            "TunnelServer: {} on channel {}; disconnecting client",
            reason,
            channel_id
        );
        self.send_disconnect_request(&session).await;
        #[cfg(feature = "secure")]
        self.secure_sessions
            .write()
            .await
            .remove(&session.control_link.session_peer());
    }

    /// Tell a client that its channel is gone so it can reconnect.
    pub(super) async fn send_disconnect_request(&self, session: &ClientSession) {
        let control_endpoint = match session.control_link {
            ClientLink::Udp { .. } => Hpai::new(self.local_addr),
            ClientLink::Tcp { .. } => Hpai {
                host_protocol_code: Hpai::PROTOCOL_TCP,
                ip_addr: self.local_addr.ip(),
                port: self.local_addr.port(),
            },
        };
        let request = DisconnectRequest::new(session.channel_id, control_endpoint);
        let frame =
            KnxIpFrame::new(ServiceType::DisconnectRequest, request.serialize()).serialize();
        if let Err(error) = self.send_session_frame(&frame, &session.control_link).await {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: failed to send disconnect for channel {}: {}",
                session.channel_id,
                error
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_buffer_starts_empty() {
        let buffer = ReorderBuffer::default();
        assert!(buffer.frames.is_empty());
        assert!(!buffer.timer_active);
    }
}
