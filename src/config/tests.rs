//! Tests for configuration parsing functionality.

use super::{ConfigFormat, Configuration};
#[cfg(feature = "secure")]
use super::{
    ConfigMetadata, ConfigValidator, KeyringConfig, KeyringDevice, KeyringInterface, KeyringParser,
    ValidationResult,
};
#[cfg(feature = "secure")]
use crate::config::keyring::{KeyringGroupAddress, KeyringMetadata};
#[cfg(feature = "secure")]
use crate::protocol::address::{IndividualAddress, RawGroupAddress};
#[cfg(feature = "secure")]
use crate::security::SecurityKey;
#[cfg(feature = "secure")]
use base64::Engine as _;
#[cfg(feature = "secure")]
use base64::engine::general_purpose::STANDARD as BASE64;
#[cfg(feature = "secure")]
use proptest::prelude::*;

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn test_configuration_new() {
        let config = Configuration::new();
        #[cfg(feature = "secure")]
        assert!(config.keyring.is_none());
        assert!(matches!(config.metadata.format, ConfigFormat::Unknown));
    }

    #[test]
    fn test_config_format_default() {
        let format = ConfigFormat::default();
        assert!(matches!(format, ConfigFormat::Unknown));
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_keyring_config_creation() {
        let keyring = KeyringConfig {
            metadata: KeyringMetadata {
                created: Some("2024-01-01".to_string()),
                creator: Some("Test".to_string()),
                project: Some("Test Project".to_string()),
                signature: None,
            },
            interfaces: vec![],
            devices: vec![],
            group_addresses: vec![],
        };

        assert_eq!(keyring.metadata.created, Some("2024-01-01".to_string()));
        assert_eq!(keyring.metadata.creator, Some("Test".to_string()));
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_keyring_xml_escaping_round_trip() {
        let name = r#"Office <A> & "B"'s lamp"#;
        let keyring = KeyringConfig {
            metadata: KeyringMetadata {
                created: None,
                creator: Some(name.to_string()),
                project: None,
                signature: None,
            },
            interfaces: vec![KeyringInterface {
                individual_address: "1.1.1".parse().expect("parse() should succeed"),
                interface_type: name.to_string(),
                host: "localhost".to_string(),
                user_id: 1,
                user_password: SecurityKey::new(vec![0; 16]),
                device_authentication: None,
                backbone_key: None,
                group_assignments: vec![],
            }],
            devices: vec![],
            group_addresses: vec![KeyringGroupAddress {
                address: RawGroupAddress::try_from_raw(1)
                    .expect("RawGroupAddress::try_from_raw(1) should succeed"),
                key: SecurityKey::new(vec![0u8; 16]),
                description: Some(name.to_string()),
            }],
        };

        let serialized = KeyringParser::serialize(&keyring);
        let parsed = KeyringParser::parse_bytes(&serialized)
            .expect("KeyringParser::parse_bytes(&serialized) should succeed");

        assert_eq!(parsed.metadata.creator.as_deref(), Some(name));
        assert_eq!(parsed.interfaces[0].interface_type, name);
        assert_eq!(parsed.group_addresses[0].description.as_deref(), Some(name));
    }

    #[cfg(feature = "secure")]
    #[test]
    fn keyring_config_builds_data_secure_runtime_keyring() {
        let xml = br#"<Keyring>
            <Interface IndividualAddress="1.1.1" Type="Tunneling" Host="localhost" UserID="1" UserPassword="00000000000000000000000000000000">
                <Group Address="0/0/1" Senders="1.1.2 1.1.3" />
            </Interface>
            <Device IndividualAddress="1.1.3" SequenceNumber="42" />
            <GroupAddress Address="0/0/1" Key="0102030405060708090a0b0c0d0e0f10" />
        </Keyring>"#;
        let config = KeyringParser::parse_bytes(xml)
            .expect("KeyringParser::parse_bytes(xml) should succeed");
        let keyring = config.to_data_secure_keyring();
        let group = RawGroupAddress::try_from_raw(1)
            .expect("RawGroupAddress::try_from_raw(1) should succeed");
        let sender_default: IndividualAddress =
            "1.1.2".parse().expect("\"1.1.2\".parse() should succeed");
        let sender_override: IndividualAddress =
            "1.1.3".parse().expect("\"1.1.3\".parse() should succeed");

        assert_eq!(
            keyring
                .group_key(&group)
                .expect("keyring.group_key(&group) should succeed")
                .as_bytes()[0],
            1
        );
        assert_eq!(keyring.sequence_number(&sender_default), Some(0));
        assert_eq!(keyring.sequence_number(&sender_override), Some(42));
    }

    #[cfg(feature = "secure")]
    #[test]
    fn password_protected_keyring_import_decrypts_group_keys() {
        let group_key: [u8; 16] = rand::random();
        let password = hex::encode(rand::random::<[u8; 8]>());
        let template = format!(
            r#"<Keyring Project="Fixture" CreatedBy="ETS" Created="2023-01-30T19:17:06" Signature="">
  <Interface IndividualAddress="4.0.1" Type="Tunneling" Host="4.0.0"><Group Address="1024" Senders="4.0.9 5.0.1" /><Group Address="1027" Senders="4.0.1" /></Interface>
  <GroupAddresses><Group Address="1024" Key="{}" /></GroupAddresses>
  <Devices><Device IndividualAddress="4.0.9" SequenceNumber="155806854915" /></Devices>
</Keyring>"#,
            BASE64.encode(group_key)
        );
        let sealed = KeyringParser::seal_for_test(&template, &password);
        let xml = sealed.as_bytes();
        let mut config = KeyringParser::parse_bytes_with_password(xml, &password)
            .expect("keyring should decrypt with its password");
        config.group_addresses.push(KeyringGroupAddress {
            address: "0/4/5".parse().expect("\"0/4/5\".parse() should succeed"),
            key: SecurityKey::new(vec![7; 16]),
            description: None,
        });
        let keyring = config.to_data_secure_keyring();
        let group = RawGroupAddress::try_from_raw(1024)
            .expect("RawGroupAddress::try_from_raw(1024) should succeed");
        let unassigned_group: RawGroupAddress =
            "0/4/5".parse().expect("\"0/4/5\".parse() should succeed");
        let sender: IndividualAddress = "4.0.9".parse().expect("\"4.0.9\".parse() should succeed");
        let restricted = config
            .to_data_secure_keyring_for("4.0.1".parse().expect("\"4.0.1\".parse() should succeed"));

        assert!(restricted.group_key(&group).is_some());
        assert!(restricted.group_key(&unassigned_group).is_none());
        assert_eq!(restricted.sequence_number(&sender), Some(155_806_854_915));
        assert_eq!(
            keyring
                .group_key(&group)
                .expect("keyring.group_key(&group) should succeed")
                .as_bytes(),
            &group_key
        );
        assert_eq!(keyring.sequence_number(&sender), Some(155_806_854_915));

        let round_trip = KeyringParser::parse_bytes(&KeyringParser::serialize(&config))
            .expect("KeyringParser::parse_bytes(&KeyringParser::seri... should succeed");
        assert_eq!(
            round_trip.interfaces[0].group_assignments[0].senders[0].to_string(),
            "4.0.9"
        );
        assert_eq!(round_trip.interfaces[0].group_assignments.len(), 2);
        assert_eq!(
            round_trip.interfaces[0].group_assignments[1]
                .address
                .to_string(),
            "0/4/3"
        );
        assert_eq!(round_trip.devices[0].sequence_number, 155_806_854_915);
        assert!(KeyringParser::parse_bytes(xml).is_err());
        let wrong_password = format!("{password}-wrong");
        assert!(KeyringParser::parse_bytes_with_password(xml, &wrong_password).is_err());
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_validation_result() {
        let result = ValidationResult {
            is_valid: true,
            errors: vec![],
            warnings: vec![],
        };

        assert!(result.is_ok());
        assert_eq!(result.error_count(), 0);
        assert_eq!(result.warning_count(), 0);
    }

    #[cfg(feature = "secure")]
    #[test]
    fn validation_messages_borrow_in_order() {
        use crate::config::validation::{ValidationCategory, ValidationError, ValidationWarning};

        let result = ValidationResult {
            is_valid: false,
            errors: vec![
                ValidationError {
                    category: ValidationCategory::Addressing,
                    message: "first".into(),
                    context: None,
                },
                ValidationError {
                    category: ValidationCategory::Security,
                    message: "second".into(),
                    context: None,
                },
            ],
            warnings: vec![ValidationWarning {
                category: ValidationCategory::Security,
                message: "warning".into(),
                context: None,
            }],
        };
        let errors = result.error_messages();
        assert_eq!(errors.len(), 2);
        assert_eq!(errors.collect::<Vec<_>>(), ["first", "second"]);
        assert_eq!(result.warning_messages().collect::<Vec<_>>(), ["warning"]);
        assert!(std::ptr::eq(
            result
                .error_messages()
                .next()
                .expect("next() should succeed"),
            result.errors[0].message.as_str()
        ));
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_debug_serialization() {
        // Create a simple keyring with project name
        let keyring = KeyringConfig {
            metadata: KeyringMetadata {
                created: None,
                creator: None,
                project: Some("test".to_string()),
                signature: None,
            },
            interfaces: vec![],
            devices: vec![],
            group_addresses: vec![],
        };

        // Serialize it
        let serialized = KeyringParser::serialize(&keyring);
        let xml_str = String::from_utf8(serialized.clone())
            .expect("String::from_utf8(serialized.clone()) should succeed");
        println!("Serialized XML: {xml_str}");

        // Parse it back
        let parsed = KeyringParser::parse_bytes(&serialized)
            .expect("KeyringParser::parse_bytes(&serialized) should succeed");
        println!("Original project: {:?}", keyring.metadata.project);
        println!("Parsed project: {:?}", parsed.metadata.project);

        assert_eq!(parsed.metadata.project, keyring.metadata.project);
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_config_validator_creation() {
        let _validator = ConfigValidator::new();
    }

    #[cfg(feature = "secure")]
    #[test]
    fn test_empty_configuration_validation() {
        let config = Configuration::new();
        let validator = ConfigValidator::new();
        let result = validator.validate(&config);

        assert!(result.is_valid);
        assert_eq!(result.errors.len(), 0);
    }
}

#[cfg(test)]
#[cfg(feature = "secure")]
mod property_tests {
    use super::*;

    // Property test for configuration parsing round trip
    proptest! {
        #[test]
        fn test_keyring_serialization_round_trip(
            created in prop::option::of("[0-9]{4}-[0-9]{2}-[0-9]{2}"),
            creator in prop::option::of("[A-Za-z ]{1,50}"),
            project_name in prop::option::of("[A-Za-z0-9 ]{1,50}"),
            interface_count in 0usize..5,
            device_count in 0usize..5,
            ga_count in 0usize..5,
        ) {
            // Create a keyring configuration
            let mut keyring = KeyringConfig {
                metadata: KeyringMetadata {
                    created,
                    creator,
                    project: project_name,
                    signature: None,
                },
                interfaces: vec![],
                devices: vec![],
                group_addresses: vec![],
            };

            // Add interfaces
            for i in 0..interface_count {
                let interface = KeyringInterface {
                    individual_address: IndividualAddress::new(1, 1, i as u8 + 1),
                    interface_type: "Tunneling".to_string(),
                    host: format!("192.168.1.{}", i + 100),
                    user_id: (i as u8 + 1).min(127),
                    user_password: SecurityKey::new(vec![i as u8; 16]),
                    device_authentication: None,
                    backbone_key: None,
                    group_assignments: vec![],
                };
                keyring.interfaces.push(interface);
            }

            // Add devices
            for i in 0..device_count {
                let device = KeyringDevice {
                    individual_address: IndividualAddress::new(2, 1, i as u8 + 1),
                    serial_number: Some(format!("SN{i:06}")),
                    tool_key: Some(SecurityKey::new(vec![i as u8; 16])),
                    management_password: None,
                    authentication_code: None,
                    sequence_number: 0,
                };
                keyring.devices.push(device);
            }

            // Add group addresses
            for i in 0..ga_count {
                let ga = KeyringGroupAddress {
                    address: RawGroupAddress::try_from_raw(i as u16 + 1).expect("RawGroupAddress::try_from_raw(i as u16 + 1) should succeed"),
                    key: SecurityKey::new(vec![i as u8; 16]),
                    description: Some(format!("Group {i}")),
                };
                keyring.group_addresses.push(ga);
            }

            // Serialize the keyring
            let serialized = KeyringParser::serialize(&keyring);

            // Parse it back
            let parsed = KeyringParser::parse_bytes(&serialized).expect("KeyringParser::parse_bytes(&serialized) should succeed");

            // Verify round trip integrity
            assert_eq!(parsed.metadata.created, keyring.metadata.created);
            assert_eq!(parsed.metadata.creator, keyring.metadata.creator);
            assert_eq!(parsed.metadata.project, keyring.metadata.project);
            assert_eq!(parsed.interfaces.len(), keyring.interfaces.len());
            assert_eq!(parsed.devices.len(), keyring.devices.len());
            assert_eq!(parsed.group_addresses.len(), keyring.group_addresses.len());

            // Verify interface data
            for (original, parsed) in keyring.interfaces.iter().zip(parsed.interfaces.iter()) {
                assert_eq!(original.individual_address, parsed.individual_address);
                assert_eq!(original.interface_type, parsed.interface_type);
                assert_eq!(original.host, parsed.host);
                assert_eq!(original.user_id, parsed.user_id);
                assert_eq!(original.user_password.as_bytes(), parsed.user_password.as_bytes());
            }

            // Verify device data
            for (original, parsed) in keyring.devices.iter().zip(parsed.devices.iter()) {
                assert_eq!(original.individual_address, parsed.individual_address);
                assert_eq!(original.serial_number, parsed.serial_number);
            }

            // Verify group address data
            for (original, parsed) in keyring.group_addresses.iter().zip(parsed.group_addresses.iter()) {
                assert_eq!(original.address, parsed.address);
                assert_eq!(original.key.as_bytes(), parsed.key.as_bytes());
                assert_eq!(original.description, parsed.description);
            }
        }
    }

    proptest! {
        #[test]
        fn test_configuration_validation_consistency(
            interface_count in 0usize..10,
            device_count in 0usize..10,
            duplicate_addresses in any::<bool>(),
        ) {
            // Create a configuration with potential validation issues
            let mut keyring = KeyringConfig {
                metadata: KeyringMetadata {
                    created: Some("2024-01-01".to_string()),
                    creator: Some("Test".to_string()),
                    project: Some("Test Project".to_string()),
                    signature: None,
                },
                interfaces: vec![],
                devices: vec![],
                group_addresses: vec![],
            };

            // Add interfaces
            for i in 0..interface_count {
                let addr_offset = if duplicate_addresses && i > 0 { 0 } else { i };
                let interface = KeyringInterface {
                    individual_address: IndividualAddress::new(1, 1, addr_offset as u8 + 1),
                    interface_type: "Tunneling".to_string(),
                    host: format!("192.168.1.{}", i + 100),
                    user_id: (i as u8 + 1).min(127),
                    user_password: SecurityKey::new(vec![1; 16]),
                    device_authentication: None,
                    backbone_key: None,
                    group_assignments: vec![],
                };
                keyring.interfaces.push(interface);
            }

            // Add devices
            for i in 0..device_count {
                let addr_offset = if duplicate_addresses && i > 0 { 0 } else { i };
                let device = KeyringDevice {
                    individual_address: IndividualAddress::new(2, 1, addr_offset as u8 + 1),
                    serial_number: Some(format!("SN{i:06}")),
                    tool_key: Some(SecurityKey::new(vec![1; 16])),
                    management_password: None,
                    authentication_code: None,
                    sequence_number: 0,
                };
                keyring.devices.push(device);
            }

            let config = Configuration {
                keyring: Some(keyring),
                metadata: ConfigMetadata::default(),
            };

            let validator = ConfigValidator::new();
            let result = validator.validate(&config);

            // If we have duplicate addresses, there should be validation errors
            if duplicate_addresses && (interface_count > 1 || device_count > 1) {
                assert!(!result.is_valid);
                assert!(result.error_count() > 0);
            } else {
                // Otherwise, validation should pass
                assert!(result.is_valid);
            }
        }
    }
}
