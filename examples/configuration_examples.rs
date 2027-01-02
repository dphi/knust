//! Configuration examples for Knx.
//!
//! This example demonstrates various ways to configure Knx for different
//! use cases, including connection types, device setup, and advanced options.

use knust::protocol::{MainGroup, MiddleGroup, RawGroupAddress};
use knust::transport::{BackoffConfig, SecurityConfig};
use knust::{Component, ConnectionConfig, ConnectionType, Knx, LogLevel, LoggingConfig};

// Linear connect -> demonstrate -> report walkthrough; splitting it up would
// add indirection without making the flow clearer.
#[allow(clippy::too_many_lines)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    println!("⚙️  Knx Configuration Examples");
    println!("===============================");

    // Example 1: Basic Tunneling Configuration
    println!("\n🔌 Example 1: Basic Tunneling Configuration");
    println!("--------------------------------------------");

    let basic_config = ConnectionConfig {
        connection_type: ConnectionType::Tunneling,
        gateway: Some(
            "192.168.1.100:3671"
                .parse()
                .expect("example gateway address is valid"),
        ),
        local_ip: None, // Auto-detect
        bind_device: None,
        individual_address: Some("1.1.240".parse()?),
        security: None,
        timeout: std::time::Duration::from_millis(5000),
        auto_reconnect: true,
        reconnect_backoff: BackoffConfig::default(),
        ..Default::default()
    };

    println!("📋 Basic Tunneling Configuration:");
    println!("   Connection type: {:?}", basic_config.connection_type);
    println!("   Gateway: {:?}", basic_config.gateway);
    println!(
        "   Individual address: {}",
        basic_config
            .individual_address
            .map_or_else(|| "automatic".to_string(), |address| address.to_string())
    );
    println!("   Timeout: {:?}", basic_config.timeout);
    println!("   Auto-reconnect: {}", basic_config.auto_reconnect);

    let _basic_knx = Knx::try_new(basic_config).await?;
    println!("✅ Basic Knx instance created");

    // Example 2: Routing Configuration
    println!("\n📡 Example 2: Multicast Routing Configuration");
    println!("----------------------------------------------");

    let routing_config = ConnectionConfig {
        bind_device: None,
        connection_type: ConnectionType::Routing,
        gateway: None,
        local_ip: Some(
            "192.168.1.50"
                .parse()
                .expect("example interface address is valid"),
        ), // Specify interface
        individual_address: Some("1.1.241".parse()?),
        security: None,
        timeout: std::time::Duration::from_millis(3000),
        auto_reconnect: false, // Routing doesn't need reconnection
        reconnect_backoff: BackoffConfig::default(),
        ..Default::default()
    };

    println!("📋 Routing Configuration:");
    println!("   Connection type: {:?}", routing_config.connection_type);
    println!("   Local IP: {:?}", routing_config.local_ip);
    println!(
        "   Individual address: {}",
        routing_config
            .individual_address
            .map_or_else(|| "automatic".to_string(), |address| address.to_string())
    );
    println!("   Auto-reconnect: {}", routing_config.auto_reconnect);

    let _routing_knx = Knx::try_new(routing_config).await?;
    println!("✅ Routing Knx instance created");

    // Example 3: Advanced Configuration with Custom Backoff
    println!("\n⚡ Example 3: Advanced Configuration with Custom Backoff");
    println!("--------------------------------------------------------");

    let custom_backoff = BackoffConfig {
        initial_delay_ms: 500, // Start with 500ms delay
        max_delay_ms: 60000,   // Max 60 seconds
        multiplier: 1.5,       // Increase by 50% each time
        max_attempts: 15,      // Try up to 15 times
    };

    let advanced_config = ConnectionConfig {
        bind_device: None,
        connection_type: ConnectionType::Tunneling,
        gateway: Some(
            "192.168.1.100:3671"
                .parse()
                .expect("example gateway address is valid"),
        ),
        local_ip: Some(
            "192.168.1.50"
                .parse()
                .expect("example interface address is valid"),
        ),
        individual_address: Some("1.1.242".parse()?),
        security: None,
        timeout: std::time::Duration::from_millis(8000),
        auto_reconnect: true,
        reconnect_backoff: custom_backoff,
        ..Default::default()
    };

    println!("📋 Advanced Configuration:");
    println!("   Timeout: {:?}", advanced_config.timeout);
    println!(
        "   Backoff initial delay: {}ms",
        advanced_config.reconnect_backoff.initial_delay_ms
    );
    println!(
        "   Backoff max delay: {}ms",
        advanced_config.reconnect_backoff.max_delay_ms
    );
    println!(
        "   Backoff multiplier: {}",
        advanced_config.reconnect_backoff.multiplier
    );
    println!(
        "   Max reconnect attempts: {}",
        advanced_config.reconnect_backoff.max_attempts
    );

    let _advanced_knx = Knx::try_new(advanced_config).await?;
    println!("✅ Advanced Knx instance created");

    // Example 4: Secure Configuration
    println!("\n🔐 Example 4: Secure Tunneling Configuration");
    println!("---------------------------------------------");

    let security_config =
        SecurityConfig::new("DeviceAuthPassword123!", "SecurePassword123!").with_user_id(2)?;

    let secure_config = ConnectionConfig {
        connection_type: ConnectionType::SecureTunneling,
        gateway: Some(
            "192.168.1.100:3671"
                .parse()
                .expect("example gateway address is valid"),
        ),
        local_ip: None,
        bind_device: None,
        individual_address: Some("1.1.243".parse()?),
        security: Some(security_config),
        timeout: std::time::Duration::from_secs(15),
        auto_reconnect: true,
        reconnect_backoff: BackoffConfig {
            initial_delay_ms: 2000, // Longer initial delay for secure connections
            max_delay_ms: 120_000,  // Max 2 minutes
            multiplier: 2.0,
            max_attempts: 10,
        },
        ..Default::default()
    };

    println!("📋 Secure Configuration:");
    println!("   Connection type: {:?}", secure_config.connection_type);
    println!("   Security: Enabled");
    println!("   Extended timeout: {:?}", secure_config.timeout);

    let _secure_knx = Knx::try_new(secure_config).await?;
    println!("✅ Secure Knx instance created");

    // Example 5: Group Address Layout
    println!("\n💡 Example 5: Group Address Layout Examples");
    println!("--------------------------------------------");
    println!("There's no built-in device layer, but Knx::group_address gives you a");
    println!("compile-time-typed, DPT-checked handle per address (write/read/decode) —");
    println!("see examples/custom_devices.rs for composing those into device structs.");

    println!("💡 Living Room Main Light:");
    println!(
        "   Switch: {}",
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 1)
    );
    println!(
        "   Brightness: {}",
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 2)
    );
    println!(
        "   Color: {}",
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3)
    );

    println!("💡 Hallway Light (switch only):");
    println!(
        "   Switch: {}",
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(3), 1)
    );

    println!("🌡️  Living Room Temperature (DPT 9.001):");
    println!(
        "   Address: {}",
        RawGroupAddress::new(MainGroup::new(2), MiddleGroup::new(1), 1)
    );

    println!("💧 Living Room Humidity (DPT 9.007):");
    println!(
        "   Address: {}",
        RawGroupAddress::new(MainGroup::new(2), MiddleGroup::new(1), 2)
    );

    // Example 6: Logging Configuration
    println!("\n📝 Example 6: Logging Configuration");
    println!("-----------------------------------");

    let mut logging_config = LoggingConfig::new();

    // Set component-specific log levels
    logging_config.set_default_level(LogLevel::Info);
    logging_config.set_component_level(Component::Transport, LogLevel::Debug);
    logging_config.set_component_level(Component::Protocol, LogLevel::Trace);
    logging_config.set_component_level(Component::Device, LogLevel::Info);
    logging_config.set_component_level(Component::Security, LogLevel::Debug);
    logging_config.set_component_level(Component::Application, LogLevel::Info);

    // Enable advanced logging features
    logging_config.set_protocol_events(knust::ProtocolEventLogging::Enabled);
    logging_config.set_hex_dump(knust::HexDumpLogging::Enabled);
    logging_config.set_max_hex_dump_size(128);

    println!("📋 Logging Configuration:");
    println!("   Default level: {:?}", LogLevel::Info);
    println!("   Transport: {:?}", LogLevel::Debug);
    println!("   Protocol: {:?} (with hex dumps)", LogLevel::Trace);
    println!("   Device: {:?}", LogLevel::Info);
    println!("   Security: {:?}", LogLevel::Debug);
    println!("   Protocol events: Enabled");
    println!("   Hex dump size: 128 bytes");

    // Example 7: Builder Pattern Configuration
    println!("\n🏗️  Example 7: Builder Pattern Configuration");
    println!("---------------------------------------------");

    let _builder_knx = Knx::builder()
        .connection_type(ConnectionType::Tunneling)
        .gateway("192.168.1.100:3671".parse()?)
        .individual_address("1.1.244".parse()?)
        .timeout(std::time::Duration::from_millis(7000))
        .auto_reconnect(knust::AutoReconnect::Enabled)
        .build()
        .await?;

    println!("📋 Builder Pattern Configuration:");
    println!("   ✅ Fluent API for easy configuration");
    println!("   ✅ Type-safe parameter validation");
    println!("   ✅ Default values for optional parameters");
    println!("   ✅ Compile-time configuration validation");

    println!("\n✅ Configuration examples completed!");
    println!("\n📚 Configuration Summary:");
    println!("   • Basic tunneling for point-to-point connections");
    println!("   • Multicast routing for broadcast communication");
    println!("   • Advanced reconnection strategies");
    println!("   • Secure connections with authentication");
    println!("   • Device configuration for lights and sensors");
    println!("   • Comprehensive logging setup");
    println!("   • Builder pattern for fluent configuration");
    println!();
    println!("💡 Best Practices:");
    println!("   • Use tunneling for reliable point-to-point connections");
    println!("   • Use routing for monitoring multiple devices");
    println!("   • Configure appropriate timeouts for your network");
    println!("   • Enable auto-reconnect for production deployments");
    println!("   • Use secure connections for sensitive installations");
    println!("   • Set component-specific log levels for debugging");

    Ok(())
}
