//! KNXnet/IP tunnelling v2 feature services (`TUNNELLING_FEATURE_GET` and
//! `TUNNELLING_FEATURE_SET`) on tunnel channels.
//!
//! Feature frames share the sequence counter of tunnelling requests, so the
//! server must consume and acknowledge them even for features it does not
//! support. Otherwise every later tunnelling request fails its sequence check.

use super::{ClientSession, TunnelServer};
use crate::error::Result;
use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::knxip::{ServiceType, TunnellingAck, TunnellingFeature};
use std::sync::Arc;

/// cEMI bit in the supported EMI types bit set.
const EMI_TYPES_CEMI: u16 = 0x0004;
/// Active EMI type value for cEMI.
const ACTIVE_EMI_CEMI: u8 = 0x03;

impl TunnelServer {
    /// Acknowledge a feature get or set and answer it with a
    /// `TUNNELLING_FEATURE_RESPONSE`. Features are read-only.
    pub(super) async fn handle_tunnelling_feature(
        self: &Arc<Self>,
        service_type: ServiceType,
        body: &[u8],
        session: &Arc<ClientSession>,
    ) -> Result<()> {
        let request = TunnellingFeature::parse(body)?;
        let ack = TunnellingAck::new_with_ok_status(
            request.communication_channel_id,
            request.sequence_counter,
        );
        self.send_tunnel_ack(ack, &session.link).await?;
        let (return_code, data) = if service_type == ServiceType::TunnellingFeatureGet {
            self.feature_value(session, request.feature_id)
        } else {
            (TunnellingFeature::RETURN_ACCESS_READ_ONLY, Vec::new())
        };
        let server = self.clone();
        let session = session.clone();
        tokio::spawn(async move {
            let sent = server
                .send_to_session(&session, ServiceType::TunnellingFeatureResponse, |seq| {
                    TunnellingFeature {
                        communication_channel_id: session.channel_id,
                        sequence_counter: seq,
                        feature_id: request.feature_id,
                        return_code,
                        data,
                    }
                    .serialize()
                })
                .await;
            if let Err(error) = sent {
                log_transport!(
                    LogLevel::Warn,
                    "TunnelServer: failed to send feature response: {}",
                    error
                );
            }
        });
        Ok(())
    }
    /// Return a feature value, or "command invalid" when it is unavailable.
    fn feature_value(&self, session: &ClientSession, feature_id: u8) -> (u8, Vec<u8>) {
        let value = match feature_id {
            TunnellingFeature::SUPPORTED_EMI_TYPE => Some(EMI_TYPES_CEMI.to_be_bytes().to_vec()),
            TunnellingFeature::BUS_CONNECTION_STATUS => {
                self.bus_connected().map(|status| vec![u8::from(status)])
            }
            TunnellingFeature::ACTIVE_EMI_TYPE => Some(vec![ACTIVE_EMI_CEMI]),
            TunnellingFeature::INTERFACE_INDIVIDUAL_ADDRESS => session
                .tunnel
                .as_ref()
                .map(|lease| u16::from(lease.address).to_be_bytes().to_vec()),
            TunnellingFeature::MAX_APDU_LENGTH => {
                Some(u16::from(self.max_apdu_length()).to_be_bytes().to_vec())
            }
            TunnellingFeature::INTERFACE_FEATURE_INFO_ENABLE => Some(vec![0]),
            _ => None,
        };
        match value {
            Some(data) => (TunnellingFeature::RETURN_SUCCESS, data),
            None => (TunnellingFeature::RETURN_COMMAND_INVALID, Vec::new()),
        }
    }
}
