//! Tests for the security layer.

use super::keys::{KeyRing, SecurityKey};
use super::primitives::{self, EcdhKeyPair};
use super::secure_session::{SecureSession, SecureSessionState, SessionConfig};
use crate::protocol::address::{IndividualAddress, RawGroupAddress};

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn security_debug_output_excludes_secret_fields() {
        let pair = EcdhKeyPair::generate();
        let pair_debug = format!("{pair:?}");
        assert!(pair_debug.contains("public_key"));
        assert!(!pair_debug.contains("private_key"));

        let user_password = crate::security::generate_password();
        let device_auth_password = crate::security::generate_password();
        let config = SessionConfig {
            user_password: user_password.clone(),
            device_auth_password: Some(device_auth_password.clone()),
            ..SessionConfig::default()
        };
        let config_debug = format!("{config:?}");
        assert!(!config_debug.contains(&user_password));
        assert!(!config_debug.contains(&device_auth_password));

        let session = SecureSession::new(&config);
        let session_debug = format!("{session:?}");
        assert!(!session_debug.contains("password"));
        assert!(!session_debug.contains("session_key"));
        assert!(!session_debug.contains(&user_password));
        assert!(!session_debug.contains(&device_auth_password));

        let key = SecurityKey::new(vec![17, 34, 51, 68]);
        assert!(!format!("{key:?}").contains("17, 34, 51, 68"));
    }

    #[test]
    fn test_byte_pad() {
        // Empty data
        assert_eq!(primitives::byte_pad(&[], 16), vec![0u8; 0]);

        // Already aligned
        let data = vec![1u8; 16];
        assert_eq!(primitives::byte_pad(&data, 16), data);

        // Needs padding
        let data = vec![1u8; 10];
        let padded = primitives::byte_pad(&data, 16);
        assert_eq!(padded.len(), 16);
        assert_eq!(&padded[..10], &data[..]);
        assert_eq!(&padded[10..], &[0u8; 6]);
    }

    #[test]
    fn test_bytes_xor() {
        let a = vec![0xFF, 0x00, 0xAA, 0x55];
        let b = vec![0x0F, 0xF0, 0x55, 0xAA];
        let result =
            primitives::bytes_xor(&a, &b).expect("primitives::bytes_xor(&a, &b) should succeed");
        assert_eq!(result, vec![0xF0, 0xF0, 0xFF, 0xFF]);
    }

    #[test]
    fn test_bytes_xor_length_mismatch() {
        let a = vec![0xFF, 0x00];
        let b = vec![0x0F];
        assert!(primitives::bytes_xor(&a, &b).is_err());
    }

    #[test]
    fn test_sha256_hash() {
        // Test vector: SHA256("") = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
        let hash = primitives::sha256_hash(&[]);
        assert_eq!(hash.len(), 32);
        assert_eq!(
            hex::encode(hash),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_derive_device_authentication_password() {
        // Test that derivation produces consistent results
        let password = crate::security::generate_password();
        let derived1 = primitives::derive_device_authentication_password(&password);
        let derived2 = primitives::derive_device_authentication_password(&password);
        assert_eq!(derived1, derived2);
        assert_eq!(derived1.len(), 16);
    }

    #[test]
    fn test_derive_user_password() {
        // Test that derivation produces consistent results
        let password = crate::security::generate_password();
        let derived1 = primitives::derive_user_password(&password);
        let derived2 = primitives::derive_user_password(&password);
        assert_eq!(derived1, derived2);
        assert_eq!(derived1.len(), 16);
    }

    #[test]
    fn test_ecdh_key_pair_generation() {
        let key_pair = EcdhKeyPair::generate();
        assert_eq!(key_pair.public_key.len(), 32);
    }

    #[test]
    fn test_ecdh_key_exchange() {
        let alice = EcdhKeyPair::generate();
        let bob = EcdhKeyPair::generate();

        let alice_shared = alice
            .exchange(&bob.public_key)
            .expect("alice.exchange(&bob.public_key) should succeed");
        let bob_shared = bob
            .exchange(&alice.public_key)
            .expect("bob.exchange(&alice.public_key) should succeed");

        assert_eq!(alice_shared, bob_shared);
        assert_eq!(alice_shared.len(), 32);
    }

    #[test]
    fn ecdh_rejects_noncontributory_public_keys() {
        let pair = EcdhKeyPair::generate();
        let mut one = [0; 32];
        one[0] = 1;

        for public_key in [[0; 32], one] {
            assert!(matches!(
                pair.exchange(&public_key),
                Err(crate::error::KnxError::Security(
                    crate::error::SecurityError::CryptographicError { .. }
                ))
            ));
        }
    }

    #[tokio::test]
    async fn handshake_rejects_noncontributory_peer_keys() {
        let config = SessionConfig::default();
        let mut client = SecureSession::new(&config);
        let mut server = SecureSession::new(&config);
        client.initialize().await;
        server.initialize().await;

        assert!(
            client
                .process_session_response(42, &[0; 32], &[])
                .await
                .is_err()
        );
        assert!(server.process_session_request(&[0; 32], 42).await.is_err());
        assert_eq!(client.session_id(), 0);
        assert_eq!(server.session_id(), 0);
        assert!(client.encrypt_frame(&[]).await.is_err());
        assert!(server.encrypt_frame(&[]).await.is_err());
    }

    #[tokio::test]
    async fn reinitialization_discards_the_previous_session_key() {
        let config = SessionConfig::default();
        let mut session = SecureSession::new(&config);
        session.initialize().await;
        let peer = EcdhKeyPair::generate();
        session
            .process_session_request(&peer.public_key, 42)
            .await
            .expect("session .process_session_request(&peer.public_k... should succeed");
        session
            .complete_authentication(0)
            .await
            .expect("session.complete_authentication(0).await should succeed");
        let frame = session
            .encrypt_frame(&[1, 2, 3])
            .await
            .expect("session.encrypt_frame(&[1, 2, 3]).await should succeed");

        session.initialize().await;

        assert_eq!(session.session_id(), 0);
        assert_eq!(session.state().await, SecureSessionState::Handshaking);
        assert!(session.encrypt_frame(&[1, 2, 3]).await.is_err());
        assert!(session.decrypt_frame(&frame).await.is_err());
    }

    #[test]
    fn test_security_key_from_hex() {
        let key = SecurityKey::from_hex("00112233445566778899aabbccddeeff")
            .expect("SecurityKey::from_hex(\"00112233445566778899aabb... should succeed");
        assert_eq!(key.len(), 16);
        assert_eq!(key.as_bytes()[0], 0x00);
        assert_eq!(key.as_bytes()[15], 0xff);
    }

    #[test]
    fn security_key_from_str_uses_hex_parser_without_exposing_key() {
        let key = "01:23:ab:cd"
            .parse::<SecurityKey>()
            .expect("\"01:23:ab:cd\".parse::<SecurityKey>() should succeed");
        assert_eq!(key.as_bytes(), &[0x01, 0x23, 0xab, 0xcd]);
        assert_eq!(format!("{key:?}"), "SecurityKey([4 bytes])");
        assert!("not-hex".parse::<SecurityKey>().is_err());
    }

    #[test]
    fn test_security_key_from_hex_with_separators() {
        let key = SecurityKey::from_hex("00:11:22:33:44:55:66:77:88:99:aa:bb:cc:dd:ee:ff")
            .expect("SecurityKey::from_hex(\"00:11:22:33:44:55:66:77:... should succeed");
        assert_eq!(key.len(), 16);
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[tokio::test]
    async fn test_secure_session_creation() {
        let config = SessionConfig {
            user_id: 1,
            user_password: crate::security::generate_password(),
            device_auth_password: Some(crate::security::generate_password()),
            keepalive_interval: 60,
        };

        let session = SecureSession::new(&config);
        assert_eq!(session.session_id(), 0);
        assert_eq!(session.state().await, SecureSessionState::Uninitialized);
    }

    #[tokio::test]
    async fn test_secure_session_initialize() {
        let config = SessionConfig::default();
        let mut session = SecureSession::new(&config);

        let public_key = session.initialize().await;
        assert_eq!(public_key.len(), 32);
        assert_eq!(session.state().await, SecureSessionState::Handshaking);
    }

    #[tokio::test]
    async fn test_secure_session_close() {
        let config = SessionConfig::default();
        let mut session = SecureSession::new(&config);
        session.initialize().await;

        session.close().await;
        assert_eq!(session.state().await, SecureSessionState::Closed);
    }

    // The full SessionRequest/Response/Authenticate/Status handshake and the
    // SecureWrapper frame format have never been exercised end to end before
    // (only individual primitives were unit-tested) — this is the first
    // real test of it, driving both the pre-existing client-side methods
    // (`process_session_response`, `generate_authenticate_mac`) and the new
    // server-side methods (`process_session_request`,
    // `verify_authenticate_mac`) against each other directly, with no
    // sockets involved.
    #[tokio::test]
    async fn secure_handshake_and_frame_round_trip_between_two_sessions() {
        let device_auth_password = crate::security::generate_password();
        let user_password = crate::security::generate_password();

        let client_config = SessionConfig {
            user_id: 1,
            user_password: user_password.clone(),
            device_auth_password: Some(device_auth_password.clone()),
            keepalive_interval: 60,
        };
        let server_config = client_config.clone();

        let mut client = SecureSession::new(&client_config);
        let mut server = SecureSession::new(&server_config);

        // 1. Client builds SessionRequest (its public key).
        let client_pub: [u8; 32] = client
            .initialize()
            .await
            .try_into()
            .expect("client.initialize().await.try_into() should succeed");

        // 2. Server processes it: assigns a session_id, derives the session
        // key, and generates the device-auth MAC for SessionResponse.
        let server_pub: [u8; 32] = server
            .initialize()
            .await
            .try_into()
            .expect("server.initialize().await.try_into() should succeed");
        let session_id = 42u16;
        let response_mac = server
            .process_session_request(&client_pub, session_id)
            .await
            .expect("server .process_session_request(&client_pub, se... should succeed");

        // 3. Client processes SessionResponse: verifies the device-auth MAC,
        // derives the same session key, and generates its
        // SessionAuthenticate MAC.
        let auth_mac = client
            .process_session_response(session_id, &server_pub, &response_mac)
            .await
            .expect("client .process_session_response(session_id, &s... should succeed");

        // 4. Server verifies SessionAuthenticate.
        let ok = server
            .verify_authenticate_mac(&client_pub, client_config.user_id, &auth_mac)
            .await
            .expect("server .verify_authenticate_mac(&client_pub, cl... should succeed");
        assert!(ok, "server should accept a valid SessionAuthenticate MAC");

        // 5. Client completes on SessionStatus = OK.
        client
            .complete_authentication(0x00)
            .await
            .expect("client.complete_authentication(0x00).await should succeed");

        assert!(client.is_authenticated().await);
        assert!(server.is_authenticated().await);

        // 6. Both sides now hold the same session key — frames round-trip
        // in both directions.
        let plain = b"hello secure knx".to_vec();
        let encrypted_by_client = client
            .encrypt_frame(&plain)
            .await
            .expect("client.encrypt_frame(&plain).await should succeed");
        assert_eq!(encrypted_by_client[8..14], [0; 6]);
        let mut tampered = encrypted_by_client.clone();
        *tampered
            .last_mut()
            .expect("tampered.last_mut() should succeed") ^= 1;
        assert!(server.decrypt_frame(&tampered).await.is_err());
        let decrypted_by_server = server
            .decrypt_frame(&encrypted_by_client)
            .await
            .expect("server.decrypt_frame(&encrypted_by_client).await should succeed");
        assert_eq!(decrypted_by_server, plain);
        assert!(server.decrypt_frame(&encrypted_by_client).await.is_err());
        let next = client
            .encrypt_frame(&plain)
            .await
            .expect("client.encrypt_frame(&plain).await should succeed");
        assert_eq!(
            server
                .decrypt_frame(&next)
                .await
                .expect("await should succeed"),
            plain
        );

        let plain2 = b"reply from server".to_vec();
        let encrypted_by_server = server
            .encrypt_frame(&plain2)
            .await
            .expect("server.encrypt_frame(&plain2).await should succeed");
        let decrypted_by_client = client
            .decrypt_frame(&encrypted_by_server)
            .await
            .expect("client.decrypt_frame(&encrypted_by_server).await should succeed");
        assert_eq!(decrypted_by_client, plain2);
    }

    #[tokio::test]
    async fn secure_handshake_rejects_wrong_user_password() {
        let device_auth_password = crate::security::generate_password();

        let client_config = SessionConfig {
            user_id: 1,
            user_password: crate::security::generate_password(),
            device_auth_password: Some(device_auth_password.clone()),
            keepalive_interval: 60,
        };
        let server_config = SessionConfig {
            user_id: 1,
            user_password: crate::security::generate_password(),
            device_auth_password: Some(device_auth_password),
            keepalive_interval: 60,
        };

        let mut client = SecureSession::new(&client_config);
        let mut server = SecureSession::new(&server_config);

        let client_pub: [u8; 32] = client
            .initialize()
            .await
            .try_into()
            .expect("client.initialize().await.try_into() should succeed");
        let server_pub: [u8; 32] = server
            .initialize()
            .await
            .try_into()
            .expect("server.initialize().await.try_into() should succeed");
        let session_id = 7u16;
        let response_mac = server
            .process_session_request(&client_pub, session_id)
            .await
            .expect("server .process_session_request(&client_pub, se... should succeed");
        let auth_mac = client
            .process_session_response(session_id, &server_pub, &response_mac)
            .await
            .expect("client .process_session_response(session_id, &s... should succeed");

        let ok = server
            .verify_authenticate_mac(&client_pub, client_config.user_id, &auth_mac)
            .await
            .expect("server .verify_authenticate_mac(&client_pub, cl... should succeed");
        assert!(
            !ok,
            "server must reject a SessionAuthenticate MAC signed with the wrong user password"
        );
    }

    #[tokio::test]
    async fn secure_handshake_rejects_wrong_device_auth_password() {
        let client_config = SessionConfig {
            user_id: 1,
            user_password: crate::security::generate_password(),
            device_auth_password: Some(crate::security::generate_password()),
            keepalive_interval: 60,
        };
        let server_config = SessionConfig {
            user_id: 1,
            user_password: crate::security::generate_password(),
            device_auth_password: Some(crate::security::generate_password()),
            keepalive_interval: 60,
        };

        let mut client = SecureSession::new(&client_config);
        let mut server = SecureSession::new(&server_config);

        let client_pub: [u8; 32] = client
            .initialize()
            .await
            .try_into()
            .expect("client.initialize().await.try_into() should succeed");
        let server_pub: [u8; 32] = server
            .initialize()
            .await
            .try_into()
            .expect("server.initialize().await.try_into() should succeed");
        let response_mac = server
            .process_session_request(&client_pub, 1)
            .await
            .expect("server .process_session_request(&client_pub, 1)... should succeed");

        let result = client
            .process_session_response(1, &server_pub, &response_mac)
            .await;
        assert!(
            result.is_err(),
            "client must reject a SessionResponse signed with the wrong device-auth password"
        );
    }
}

#[cfg(test)]
mod keyring_tests {
    use super::*;

    #[test]
    fn test_keyring_group_keys() {
        let mut keyring = KeyRing::new();
        let addr = RawGroupAddress::from_parts(1, 2, 3)
            .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed");
        let key = SecurityKey::new(vec![0u8; 16]);

        keyring.add_group_key(addr, key);

        assert!(keyring.is_group_secured(&addr));
        assert!(keyring.group_key(&addr).is_some());
        assert_eq!(keyring.group_key_count(), 1);
    }

    #[test]
    fn test_keyring_sequence_validation() {
        let mut keyring = KeyRing::new();
        let addr = IndividualAddress::new(1, 2, 3);

        assert!(keyring.validate_sequence(addr, 100).is_err());
        keyring.set_sequence_number(addr, 99);

        // First sequence after the configured baseline should succeed
        assert!(keyring.validate_sequence(addr, 100).is_ok());

        // Higher sequence should succeed
        assert!(keyring.validate_sequence(addr, 200).is_ok());

        // Lower sequence should fail (replay attack)
        assert!(keyring.validate_sequence(addr, 150).is_err());

        // Equal sequence should fail
        assert!(keyring.validate_sequence(addr, 200).is_err());
    }
}

/// Property-based tests for security layer
#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::collection;
    use proptest::prelude::*;

    // For any secure session and valid data, encrypting then decrypting
    // should produce the original data.
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        #[test]
        fn prop_encrypt_decrypt_round_trip(
            payload in collection::vec(any::<u8>(), 1..256),
            key in collection::vec(any::<u8>(), 16..=16),
        ) {
            // Test CTR encryption/decryption round trip
            let counter_0 = [0u8; 16];
            let mac_input = [0u8; 16];

            let primitives::CtrOutput {
                payload: encrypted,
                mac: encrypted_mac,
            } = primitives::encrypt_ctr(&key, &counter_0, &mac_input, &payload).expect("primitives::encrypt_ctr(&key, &counter_0, &mac_... should succeed");
            let primitives::CtrOutput {
                payload: decrypted,
                mac: decrypted_mac,
            } = primitives::decrypt_ctr(&key, &counter_0, &encrypted_mac, &encrypted).expect("primitives::decrypt_ctr(&key, &counter_0, &encr... should succeed");

            prop_assert_eq!(decrypted, payload, "Decrypted data should match original");
            prop_assert_eq!(
                decrypted_mac.as_slice(),
                &mac_input[..],
                "Decrypted MAC should match original"
            );
        }

        #[test]
        fn prop_xor_self_inverse(data in collection::vec(any::<u8>(), 1..64)) {
            // XOR with same data twice should return original
            let xored = primitives::bytes_xor(&data, &data).expect("primitives::bytes_xor(&data, &data) should succeed");
            prop_assert!(xored.iter().all(|&b| b == 0), "XOR with self should be all zeros");
        }

        #[test]
        fn prop_xor_commutative(
            a in collection::vec(any::<u8>(), 16..=16),
            b in collection::vec(any::<u8>(), 16..=16),
        ) {
            let ab = primitives::bytes_xor(&a, &b).expect("primitives::bytes_xor(&a, &b) should succeed");
            let ba = primitives::bytes_xor(&b, &a).expect("primitives::bytes_xor(&b, &a) should succeed");
            prop_assert_eq!(ab, ba, "XOR should be commutative");
        }

        #[test]
        fn prop_byte_pad_alignment(
            data in collection::vec(any::<u8>(), 0..100),
            block_size in 1usize..32,
        ) {
            let padded = primitives::byte_pad(&data, block_size);
            prop_assert_eq!(padded.len() % block_size, 0, "Padded length should be multiple of block size");
            prop_assert!(padded.len() >= data.len(), "Padded data should not be shorter");
            prop_assert_eq!(&padded[..data.len()], &data[..], "Original data should be preserved");
        }
    }

    // Separate proptest block for expensive key derivation operations
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(5))]

        #[test]
        fn prop_key_derivation_deterministic(password in "[a-zA-Z0-9]{1,32}") {
            let derived1 = primitives::derive_user_password(&password);
            let derived2 = primitives::derive_user_password(&password);
            prop_assert_eq!(&derived1, &derived2, "Key derivation should be deterministic");
            prop_assert_eq!(derived1.len(), 16, "Derived key should be 16 bytes");
        }
    }

    // Separate proptest block for expensive ECDH operations
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10))]

        #[test]
        fn prop_ecdh_shared_secret_symmetric(_seed in any::<u64>()) {
            // Generate two key pairs
            let alice = EcdhKeyPair::generate();
            let bob = EcdhKeyPair::generate();

            // Both parties should derive the same shared secret
            let alice_shared = alice.exchange(&bob.public_key).expect("alice.exchange(&bob.public_key) should succeed");
            let bob_shared = bob.exchange(&alice.public_key).expect("bob.exchange(&alice.public_key) should succeed");

            prop_assert_eq!(&alice_shared, &bob_shared, "ECDH shared secrets should match");
            prop_assert_eq!(alice_shared.len(), 32, "Shared secret should be 32 bytes");
        }
    }
}
#[test]
fn public_connection_configuration_debug_omits_passwords() {
    let device_password = "device-credential-fixture";
    let user_password = "user-credential-fixture";
    let session = crate::security::SessionConfig {
        user_password: user_password.to_string(),
        device_auth_password: Some(device_password.to_string()),
        ..Default::default()
    };
    let connection = crate::transport::ConnectionConfig {
        security: Some(crate::transport::SecurityConfig::new(
            device_password,
            user_password,
        )),
        ..Default::default()
    };
    for debug in [format!("{session:?}"), format!("{connection:?}")] {
        assert!(!debug.contains(device_password));
        assert!(!debug.contains(user_password));
    }
}

#[test]
fn secure_tunnel_options_reject_reserved_users_and_invalid_keepalive_intervals() {
    use crate::transport::SecurityConfig;
    use std::time::Duration;

    let device_password = crate::security::generate_password();
    let user_password = crate::security::generate_password();
    let security = SecurityConfig::new(&device_password, &user_password);
    for id in [0, 128, 255] {
        assert!(security.clone().with_user_id(id).is_err());
    }
    for id in [1, 2, 127] {
        assert!(security.clone().with_user_id(id).is_ok());
    }
    for interval in [Duration::ZERO, Duration::from_millis(15_001)] {
        assert!(security.clone().with_keepalive_interval(interval).is_err());
    }
    assert!(
        security
            .with_keepalive_interval(Duration::from_secs(15))
            .is_ok()
    );
}

#[test]
fn mac_rejects_additional_data_that_does_not_fit_length_prefix() {
    let key = [0; 16];
    let block = [0; 16];
    let largest = vec![0; usize::from(u16::MAX)];
    assert!(primitives::calculate_mac_cbc(&key, &largest, &[], &block).is_ok());
    let oversized = vec![0; usize::from(u16::MAX) + 1];
    assert!(primitives::calculate_mac_cbc(&key, &oversized, &[], &block).is_err());
}
