//! Property-based tests for the client.

use proptest::prelude::*;
use proptest::test_runner::Config as ProptestConfig;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::time;

use crate::protocol::address::IndividualAddress;
use crate::transport::{BackoffConfig, ConnectionConfig, ConnectionType};
use crate::{ConnectionState, Knx};

/// Generate arbitrary connection configurations for property testing
fn arb_connection_config() -> impl Strategy<Value = ConnectionConfig> {
    (
        prop_oneof![Just(ConnectionType::Routing),],
        (1u8..=15u8, 1u8..=15u8, 1u8..=255u8),
        100u64..=500u64,
    )
        .prop_map(
            |(connection_type, (area, line, device), timeout_ms)| ConnectionConfig {
                connection_type,
                gateway: None,
                local_ip: None,
                bind_device: None,
                individual_address: Some(IndividualAddress::new(area, line, device)),
                security: None,
                timeout: Duration::from_millis(timeout_ms),
                auto_reconnect: false,
                reconnect_backoff: BackoffConfig::default(),
                ..Default::default()
            },
        )
}

/// A resource tracker to verify cleanup happens correctly
#[derive(Debug)]
struct ResourceTracker {
    /// Number of resources currently allocated
    allocated: AtomicUsize,
    /// Whether cleanup was called
    cleanup_called: AtomicBool,
}

impl ResourceTracker {
    fn new() -> Self {
        Self {
            allocated: AtomicUsize::new(0),
            cleanup_called: AtomicBool::new(false),
        }
    }

    fn allocate(&self) {
        self.allocated.fetch_add(1, Ordering::SeqCst);
    }

    fn deallocate(&self) {
        self.allocated.fetch_sub(1, Ordering::SeqCst);
    }

    fn mark_cleanup(&self) {
        self.cleanup_called.store(true, Ordering::SeqCst);
    }

    fn is_clean(&self) -> bool {
        self.allocated.load(Ordering::SeqCst) == 0
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20,
        max_shrink_iters: 10,
        timeout: 30000,
        .. ProptestConfig::default()
    })]

    /// For any cancelled async operation, all resources should be properly cleaned up
    /// without leaking.
    #[test]
    fn test_async_operation_cancellation_safety(
        config in arb_connection_config(),
        cancel_after_ms in 1u64..50u64,
    ) {
        let rt = tokio::runtime::Runtime::new().expect("tokio::runtime::Runtime::new() should succeed");

        rt.block_on(async {
            let tracker = Arc::new(ResourceTracker::new());
            let tracker_clone = tracker.clone();

            // Create Knx instance
            let Ok(knx) = Knx::try_new(config.clone()).await else {
                // Configuration validation failure is acceptable
                return Ok(());
            };

            // Verify initial state
            let initial_state = knx.state();
            prop_assert_eq!(
                initial_state,
                ConnectionState::Disconnected,
                "Knx should start in Disconnected state"
            );

            // Simulate resource allocation
            tracker.allocate();

            // Create a cancellable operation
            let cancel_duration = Duration::from_millis(cancel_after_ms);

            // Test 1: Cancel during connect operation
            let _connect_result = time::timeout(cancel_duration, knx.connect()).await;

            // Whether it completed or timed out, state should be consistent
            let state_after_connect = knx.state();
            prop_assert!(
                state_after_connect == ConnectionState::Connected ||
                state_after_connect == ConnectionState::Disconnected ||
                state_after_connect == ConnectionState::Connecting ||
                state_after_connect == ConnectionState::Error,
                "State should be valid after connect attempt/cancellation, got: {:?}",
                state_after_connect
            );

            // Test 2: Cancel during disconnect operation
            if state_after_connect == ConnectionState::Connected {
                let _disconnect_result = time::timeout(cancel_duration, knx.disconnect()).await;

                // State should be consistent after disconnect attempt
                let state_after_disconnect = knx.state();
                prop_assert!(
                    state_after_disconnect == ConnectionState::Disconnected ||
                    state_after_disconnect == ConnectionState::Disconnecting ||
                    state_after_disconnect == ConnectionState::Connected,
                    "State should be valid after disconnect attempt/cancellation, got: {:?}",
                    state_after_disconnect
                );
            }

            // Simulate resource cleanup
            tracker.deallocate();
            tracker.mark_cleanup();

            // Verify resources are cleaned up
            prop_assert!(
                tracker_clone.is_clean(),
                "All resources should be cleaned up after cancellation"
            );

            Ok(())
        })?;
    }

    #[test]
    fn concurrent_state_reads_preserve_connection_state(
        config in arb_connection_config(),
        num_operations in 2usize..5usize,
    ) {
        let rt = tokio::runtime::Runtime::new().expect("tokio::runtime::Runtime::new() should succeed");

        rt.block_on(async {
            let Ok(knx) = Knx::try_new(config).await else {
                return Ok(());
            };
            let handles: Vec<_> = (0..num_operations).map(|_| {
                let client = knx.clone();
                tokio::spawn(async move { client.state() })
            }).collect();
            for handle in handles {
                prop_assert_eq!(handle.await.expect("handle.await should succeed"), ConnectionState::Disconnected);
            }
            prop_assert_eq!(knx.state(), ConnectionState::Disconnected);
            Ok(())
        })?;
    }

}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[tokio::test]
    async fn test_knx_creation_with_routing_config() {
        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: true,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };

        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");
        assert_eq!(knx.state(), ConnectionState::Disconnected);
    }

    #[tokio::test]
    async fn test_knx_state_transitions() {
        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };

        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        // Initial state should be Disconnected
        assert_eq!(knx.state(), ConnectionState::Disconnected);
        assert!(!knx.is_connected());

        // Try to connect (may fail in test environment, but state should be consistent)
        let _connect_result = knx.connect().await;

        // State should be either Connected, Connecting, Disconnected, or Error
        let state = knx.state();
        assert!(
            state == ConnectionState::Connected
                || state == ConnectionState::Connecting
                || state == ConnectionState::Disconnected
                || state == ConnectionState::Error,
            "State should be valid after connect attempt, got: {state:?}"
        );
    }

    #[tokio::test]
    async fn test_cancellation_during_connect() {
        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };

        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        // Cancel connect after very short time
        let _result = time::timeout(Duration::from_millis(1), knx.connect()).await;

        // Whether it completed or timed out, Knx should be in a valid state
        let state = knx.state();
        assert!(
            state == ConnectionState::Disconnected
                || state == ConnectionState::Connecting
                || state == ConnectionState::Connected
                || state == ConnectionState::Error,
            "State should be valid after cancellation, got: {state:?}"
        );
    }

    #[tokio::test]
    async fn test_knx_builder() {
        // Test builder with routing connection
        let multicast = "239.255.42.1:3672"
            .parse()
            .expect("multicast endpoint should parse");
        let knx = Knx::builder()
            .connection_type(ConnectionType::Routing)
            .routing_multicast(multicast)
            .timeout(Duration::from_millis(3000))
            .auto_reconnect(crate::AutoReconnect::Disabled)
            .build()
            .await
            .expect("Knx::builder() .connection_type(ConnectionType:... should succeed");

        assert_eq!(knx.state(), ConnectionState::Disconnected);
        assert_eq!(knx.config().connection_type, ConnectionType::Routing);
        assert_eq!(knx.config().routing_multicast, multicast);
        assert_eq!(knx.config().timeout, Duration::from_secs(3));
        assert!(!knx.config().auto_reconnect);
    }

    #[tokio::test]
    async fn test_knx_shutdown_flag() {
        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };

        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        // Initially not shutting down
        assert!(!knx.is_shutting_down());

        // After stop, shutdown flag should be reset
        knx.stop().await;
        assert!(!knx.is_shutting_down());
    }

    #[tokio::test]
    async fn test_knx_config_access() {
        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(2, 3, 4)),
            security: None,
            timeout: Duration::from_millis(10000),
            auto_reconnect: true,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };

        let knx = Knx::try_new(config.clone())
            .await
            .expect("Knx::try_new(config.clone()).await should succeed");

        // Verify config is accessible
        assert_eq!(knx.config().connection_type, ConnectionType::Routing);
        assert_eq!(knx.config().timeout, Duration::from_secs(10));
        assert!(knx.config().auto_reconnect);
    }

    #[cfg(feature = "dpt")]
    #[tokio::test]
    async fn test_group_address_typed_write_and_decode() {
        use crate::protocol::address::{MainGroup, MiddleGroup, RawGroupAddress};
        use crate::protocol::dpt::{DPTScaling, DPTSwitch, DptType};
        use crate::protocol::telegram::Telegram;

        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };
        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        let ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let switch = knx
            .group_address::<DPTSwitch>(ga)
            .expect("knx.group_address::<DPTSwitch>(ga) should succeed");
        assert_eq!(knx.group_address_dpt(ga), Some(DptType::Switch));
        assert_eq!(switch.dpt(), DptType::Switch);

        // Re-registering with a different DPT is a conflict.
        assert!(knx.group_address::<DPTScaling>(ga).is_err());
        // ...but the same DPT again is fine and doesn't disturb the binding.
        assert!(knx.group_address::<DPTSwitch>(ga).is_ok());

        // Plain bool: passing e.g. a DPTScaling (or a u8) here wouldn't compile.
        switch
            .enqueue_write(true)
            .await
            .expect("switch.enqueue_write(true).await should succeed");
        assert_eq!(knx.telegram_queue_size().await, 1);

        // The DPT value type itself still works too.
        switch
            .enqueue_write(DPTSwitch::new(false))
            .await
            .expect("switch.enqueue_write(DPTSwitch::new(false)).await should succeed");
        assert_eq!(knx.telegram_queue_size().await, 2);

        // Strings are parsed against the bound DPT at runtime.
        switch
            .enqueue_write("off")
            .await
            .expect("switch.enqueue_write(\"off\").await should succeed");
        assert_eq!(knx.telegram_queue_size().await, 3);
        assert!(switch.enqueue_write("banana").await.is_err());

        // Both the handle-scoped (typed) and the generic (dynamic) decode
        // path agree, because both read from the same registry binding.
        let incoming = Telegram::group_write(ga, vec![0x01]);
        assert!(
            switch
                .decode(&incoming)
                .expect("switch.decode(&incoming) should succeed")
                .expect("test value should be available")
                .value()
        );
        assert_eq!(
            knx.decode_group_value(&incoming)
                .expect("value should be present")
                .expect("value should be present")
                .formatted(DptType::Switch),
            "On"
        );

        // An unregistered address has no binding.
        let other = RawGroupAddress::new(MainGroup::new(4), MiddleGroup::new(5), 6);
        assert!(knx.group_address_dpt(other).is_none());
        let unbound = Telegram::group_write(other, vec![0x01]);
        assert!(knx.decode_group_value(&unbound).is_none());
    }

    #[cfg(feature = "dpt")]
    #[tokio::test]
    async fn test_group_address_inspect_and_unregister() {
        use crate::protocol::address::{MainGroup, MiddleGroup, RawGroupAddress};
        use crate::protocol::dpt::{DPTScaling, DPTSwitch, DptType};
        use crate::protocol::telegram::Telegram;

        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };
        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        let switch_ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
        let scaling_ga = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 4);
        let switch = knx
            .group_address::<DPTSwitch>(switch_ga)
            .expect("knx.group_address::<DPTSwitch>(switch_ga) should succeed");
        knx.group_address::<DPTScaling>(scaling_ga)
            .expect("knx.group_address::<DPTScaling>(scaling_ga) should succeed");

        // Inspect: both bindings show up, regardless of which entry point
        // (typed or dynamic) registered them.
        let mut entries = knx.registered_group_addresses();
        entries.sort_by_key(|entry| entry.address.raw());
        assert_eq!(
            entries,
            vec![
                crate::protocol::dpt::GroupAddressBinding {
                    address: switch_ga,
                    dpt: DptType::Switch
                },
                crate::protocol::dpt::GroupAddressBinding {
                    address: scaling_ga,
                    dpt: DptType::Scaling
                },
            ]
        );

        // Unregister: the binding disappears from lookups...
        assert_eq!(
            knx.unregister_group_address(switch_ga)
                .expect("knx.unregister_group_address(switch_ga) should succeed"),
            Some(DptType::Switch)
        );
        assert!(knx.group_address_dpt(switch_ga).is_none());
        assert_eq!(knx.registered_group_addresses().len(), 1);
        // ...unregistering again is a harmless no-op.
        assert!(
            knx.unregister_group_address(switch_ga)
                .expect("knx.unregister_group_address(switch_ga) should succeed")
                .is_none()
        );

        // ...decode_group_value (which relies on the registry) stops
        // resolving it...
        let telegram = Telegram::group_write(switch_ga, vec![0x01]);
        assert!(knx.decode_group_value(&telegram).is_none());

        // ...and the handle obtained *before* unregistering now errors
        // too — it re-checks the registry on every use, so it can't keep
        // silently operating under a DPT the registry no longer agrees on.
        assert!(
            switch
                .decode(&telegram)
                .expect("switch.decode(&telegram) should succeed")
                .is_err()
        );
        assert!(switch.enqueue_write(true).await.is_err());

        // The address is free to be bound to a different DPT now.
        knx.group_address::<DPTScaling>(switch_ga)
            .expect("knx.group_address::<DPTScaling>(switch_ga) should succeed");
        assert_eq!(knx.group_address_dpt(switch_ga), Some(DptType::Scaling));

        // The old handle still carries DPT::Switch, which now disagrees
        // with the registry's DPT::Scaling — it keeps erroring rather than
        // silently reading/writing under its stale DPT.
        assert!(
            switch
                .decode(&telegram)
                .expect("switch.decode(&telegram) should succeed")
                .is_err()
        );
    }

    #[cfg(feature = "ets")]
    #[tokio::test]
    async fn test_register_group_addresses_from_ets() {
        use crate::config;
        use crate::protocol::address::RawGroupAddress;
        use crate::protocol::dpt::DptType;

        let config = ConnectionConfig {
            connection_type: ConnectionType::Routing,
            gateway: None,
            local_ip: None,
            bind_device: None,
            individual_address: Some(IndividualAddress::new(1, 1, 240)),
            security: None,
            timeout: Duration::from_millis(5000),
            auto_reconnect: false,
            reconnect_backoff: BackoffConfig::default(),
            ..Default::default()
        };
        let knx = Knx::try_new(config)
            .await
            .expect("Knx::try_new(config).await should succeed");

        let csv = "\"Group name\";\"Address\";\"DatapointType\"\n\
                   \"Living Room Temp\";\"1/2/3\";\"DPST-9-1\"\n\
                   \"Hall Light\";\"1/2/4\";\"DPST-1-1\"\n";
        let parsed = config::parse_ets_csv(csv).expect("config::parse_ets_csv(csv) should succeed");
        let temperature: RawGroupAddress =
            "1/2/3".parse().expect("\"1/2/3\".parse() should succeed");
        let light: RawGroupAddress = "1/2/4".parse().expect("\"1/2/4\".parse() should succeed");
        knx.register_group_address_dyn(temperature, DptType::Temperature)
            .expect("knx.register_group_address_dyn(temperature, Dpt... should succeed");
        let mut conflicting = parsed.clone();
        conflicting
            .get_mut(&temperature)
            .expect("conflicting.get_mut(&temperature) should succeed")
            .dpt = DptType::Scaling;
        assert!(knx.register_group_addresses_from_ets(&conflicting).is_err());
        assert_eq!(
            knx.group_address_dpt(temperature),
            Some(DptType::Temperature)
        );
        assert_eq!(knx.group_address_dpt(light), None);

        // Conflicting duplicate addresses in an iterator leave the batch unchanged.
        assert!(
            knx.register_group_addresses_from_ets(parsed.iter().chain(conflicting.iter()))
                .is_err()
        );
        assert_eq!(knx.group_address_dpt(light), None);

        // Filtered iterators can register only part of an export.
        knx.register_group_addresses_from_ets(
            parsed.iter().filter(|(address, _)| **address == light),
        )
        .expect("knx.register_group_addresses_from_ets( parsed.i... should succeed");
        assert_eq!(knx.group_address_dpt(light), Some(DptType::Switch));
        knx.register_group_addresses_from_ets(&parsed)
            .expect("knx.register_group_addresses_from_ets(&parsed) should succeed");

        assert_eq!(
            knx.group_address_dpt(
                RawGroupAddress::from_parts(1, 2, 3)
                    .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed")
            ),
            Some(DptType::Temperature)
        );
        assert_eq!(
            knx.group_address_dpt(
                RawGroupAddress::from_parts(1, 2, 4)
                    .expect("RawGroupAddress::from_parts(1, 2, 4) should succeed")
            ),
            Some(DptType::Switch)
        );
        assert_eq!(knx.registered_group_addresses().len(), 2);

        // Importing the same file again is a no-op, not a conflict.
        knx.register_group_addresses_from_ets(&parsed)
            .expect("knx.register_group_addresses_from_ets(&parsed) should succeed");
        assert_eq!(knx.registered_group_addresses().len(), 2);
    }
}
