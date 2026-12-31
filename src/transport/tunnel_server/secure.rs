//! KNX IP Secure handshakes and authenticated tunnel dispatch.

use super::{ClientLink, TunnelAddresses, TunnelServer};
use crate::error::{Result, TransportError};
use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::knxip::{
    DisconnectRequest, Hpai, KnxIpFrame, ServiceType, SessionAuthenticate, SessionRequest,
    SessionResponse, SessionStatus,
};
use crate::security::{SecureSession, SessionConfig};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

/// A pending or established KNX IP Secure session for one peer, plus the
/// client's ECDH public key (needed again to verify `SessionAuthenticate`).
pub(in crate::transport) struct SecureSessionEntry {
    session: tokio::sync::Mutex<SecureSession>,
    client_public_key: [u8; 32],
    /// The user the client authenticated as, once it has.
    user_id: std::sync::Mutex<Option<u8>>,
}

impl SecureSessionEntry {
    pub(in crate::transport) fn user_id(&self) -> Option<u8> {
        *self.user_id.lock().expect("secure user lock poisoned")
    }
}

impl TunnelServer {
    /// Bind a tunneling server that requires KNX IP Secure: clients must
    /// complete the SessionRequest/Response/Authenticate/Status handshake
    /// (using the device-auth/user credentials in `security`) before any
    /// tunneling frame is accepted; a plain (unwrapped) `ConnectRequest` is
    /// rejected.
    // TODO: no independent secure client has completed a real handshake against this server.
    /// # Errors
    ///
    /// Returns [`TransportError::SocketError`] if binding the UDP or TCP
    /// listener on `addr` fails.
    pub async fn bind_secure(
        addr: SocketAddr,
        addresses: impl Into<TunnelAddresses>,
        security: SessionConfig,
    ) -> Result<Arc<Self>> {
        Self::bind_with_security(addr, addresses.into(), Some(security)).await
    }

    pub(in crate::transport) async fn handle_session_request(
        &self,
        body: &[u8],
        link: ClientLink,
    ) -> Result<()> {
        let Some(security) = &self.secure_config else {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: SessionRequest from {} but endpoint is not secure-configured",
                link.peer_addr()
            );
            return Ok(());
        };
        let request = SessionRequest::parse(body)?;

        let mut session = SecureSession::new(security);
        let server_public_key: [u8; 32] = session.initialize().await.try_into().map_err(|_| {
            TransportError::InvalidConfiguration {
                details: "ECDH public key was not 32 bytes".to_string(),
            }
        })?;
        let session_id = self.next_secure_session_id.fetch_add(1, Ordering::SeqCst);
        let mac_vec = session
            .process_session_request(&request.public_key, session_id)
            .await?;
        let mut mac = [0u8; 16];
        mac.copy_from_slice(&mac_vec);

        let response = SessionResponse {
            session_id,
            public_key: server_public_key,
            mac,
        };
        link.send_frame(
            &KnxIpFrame::new(ServiceType::SessionResponse, response.serialize()).serialize(),
        )
        .await?;

        self.secure_sessions.write().await.insert(
            link.session_peer(),
            Arc::new(SecureSessionEntry {
                session: tokio::sync::Mutex::new(session),
                client_public_key: request.public_key,
                user_id: std::sync::Mutex::new(None),
            }),
        );
        Ok(())
    }

    async fn handle_session_authenticate(
        &self,
        body: &[u8],
        link: ClientLink,
        entry: &SecureSessionEntry,
    ) -> Result<()> {
        let auth = SessionAuthenticate::parse(body)?;
        let peer = link.peer_addr();
        // A refused attempt gets the same answer as a wrong password.
        let allowed = self
            .auth_limiter
            .try_attempt(peer.ip(), auth.user_id, Instant::now());
        let mut session = entry.session.lock().await;
        let ok = allowed
            && match self.access() {
                // The application knows the users; check the one the client names.
                Some(access) => match access.user_password(auth.user_id) {
                    Some(password) => {
                        session.select_user(auth.user_id, &password);
                        session
                            .verify_authenticate_mac(
                                &entry.client_public_key,
                                auth.user_id,
                                &auth.mac,
                            )
                            .await?
                    }
                    None => false,
                },
                None => {
                    session
                        .verify_authenticate_mac(&entry.client_public_key, auth.user_id, &auth.mac)
                        .await?
                }
            };
        if ok {
            self.auth_limiter.succeeded(peer.ip(), auth.user_id);
            *entry.user_id.lock().expect("secure user lock poisoned") = Some(auth.user_id);
        }

        let status = if ok {
            SessionStatus::STATUS_OK
        } else {
            SessionStatus::STATUS_AUTH_FAILED
        };
        let response = SessionStatus { status };
        let frame = KnxIpFrame::new(ServiceType::SessionStatus, response.serialize()).serialize();
        link.send_frame(&session.encrypt_frame(&frame).await?)
            .await?;
        drop(session);

        if ok {
            log_transport!(
                LogLevel::Info,
                "TunnelServer: secure session established with {}",
                peer
            );
        } else {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: secure authentication {} for {}",
                if allowed { "failed" } else { "rate limited" },
                peer
            );
            self.secure_sessions
                .write()
                .await
                .remove(&link.session_peer());
        }
        Ok(())
    }

    /// Serialize secure sequence assignment and delivery on each session.
    /// Close every session `user_id` is logged in with and return how many
    /// there were. Other users stay connected. Use this after a user's
    /// password changed or the user was removed.
    pub async fn disconnect_user(&self, user_id: u8) -> usize {
        let peers: HashSet<_> = self
            .secure_sessions
            .read()
            .await
            .iter()
            .filter(|(_, entry)| entry.user_id() == Some(user_id))
            .map(|(peer, _)| *peer)
            .collect();
        let channels: Vec<_> = {
            let mut sessions = self.sessions.write().await;
            let ids: Vec<u8> = sessions
                .iter()
                .filter(|(_, session)| peers.contains(&session.link.session_peer()))
                .map(|(id, _)| *id)
                .collect();
            ids.iter().filter_map(|id| sessions.remove(id)).collect()
        };
        // Tell the clients while their secure session can still encrypt.
        for channel in &channels {
            let control = match channel.link {
                ClientLink::Udp { .. } => Hpai::new_with_route_back(),
                ClientLink::Tcp { .. } => Hpai::new_with_tcp_route_back(),
            };
            let request = DisconnectRequest::new(channel.channel_id, control);
            if let Err(error) = self
                .send_reply(
                    ServiceType::DisconnectRequest,
                    &request.serialize(),
                    &channel.link,
                )
                .await
            {
                log_transport!(
                    LogLevel::Debug,
                    "TunnelServer: could not tell {} to disconnect: {}",
                    channel.link.peer_addr(),
                    error
                );
            }
        }
        let mut secure_sessions = self.secure_sessions.write().await;
        for peer in &peers {
            secure_sessions.remove(peer);
        }
        channels.len()
    }

    pub(in crate::transport) async fn send_session_frame(
        &self,
        frame: &[u8],
        link: &ClientLink,
    ) -> Result<()> {
        if self.secure_config.is_none() {
            return link.send_frame(frame).await;
        }
        let entry = self
            .secure_sessions
            .read()
            .await
            .get(&link.session_peer())
            .cloned()
            .ok_or(TransportError::ConnectionClosed)?;
        let session = entry.session.lock().await;
        if !session.is_authenticated().await {
            return Err(TransportError::ConnectionClosed.into());
        }
        let wrapped = session.encrypt_frame(frame).await?;
        link.send_frame(&wrapped).await
    }

    pub(in crate::transport) async fn handle_secure_wrapper(
        self: &Arc<Self>,
        data: &[u8],
        link: ClientLink,
    ) -> Result<()> {
        let peer = link.peer_addr();
        let entry = self
            .secure_sessions
            .read()
            .await
            .get(&link.session_peer())
            .cloned();
        let Some(entry) = entry else {
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: SecureWrapper from {} with no established secure session",
                peer
            );
            return Ok(());
        };
        let session = entry.session.lock().await;
        let plaintext = session.decrypt_frame(data).await?;
        let authenticated = session.is_authenticated().await;
        drop(session);
        let inner = KnxIpFrame::parse(&plaintext)?;
        if !authenticated {
            if inner.header.service_type == ServiceType::SessionAuthenticate {
                self.handle_session_authenticate(&inner.body, link, &entry)
                    .await?;
                return Ok(());
            }
            log_transport!(
                LogLevel::Warn,
                "TunnelServer: SecureWrapper from {} rejected — session not yet authenticated",
                peer
            );
            return Ok(());
        }
        self.dispatch_plain_frame(inner, link, /* was_encrypted= */ true)
            .await
    }
}
