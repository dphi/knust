//! Example: answering `GroupValueRead` requests with a `GroupValueResponse`.
//!
//! `value_reader.rs` covers the client side (send a `GroupValueRead`, wait
//! for the response). This is the other side: acting as the device that
//! *answers* one. knust has no built-in "device" abstraction for this (same
//! philosophy as `custom_devices.rs`) — register a callback, check the
//! telegram is actually a `GroupValueRead` for your address, and reply through
//! a typed [`GroupAddress`].
//!
//! The typed handle checks the DPT before queueing a response. Freshness, staleness,
//! races with other responders — none of that is this example's job.

use std::sync::Arc;
use tokio::sync::RwLock;

use knust::client::callbacks::{OutgoingTelegrams, TelegramCallbackFn, TelegramFilter};
use knust::protocol::address::{MainGroup, MiddleGroup, RawGroupAddress};
use knust::protocol::dpt::DPTTemperature;
use knust::protocol::telegram::{Telegram, TelegramType};
use knust::{ConnectionConfig, ConnectionType, GroupAddress, Knx};

/// Answers every `GroupValueRead` for `address` with whatever `current`
/// holds at the time.
struct Responder {
    address: GroupAddress<DPTTemperature>,
    current: Arc<RwLock<f32>>,
}

#[async_trait::async_trait]
impl TelegramCallbackFn for Responder {
    async fn call(&self, telegram: &Telegram) {
        // Only react to an actual read request — a write or another
        // device's response for the same address must not trigger one of
        // our own. (`OutgoingTelegrams::Exclude` below already keeps this from
        // seeing our own response; this check is the second, independent
        // guard against ever answering the wrong thing.)
        if telegram.telegram_type != TelegramType::GroupValueRead {
            return;
        }

        let value = *self.current.read().await;

        if let Err(e) = self.address.enqueue_response(value).await {
            eprintln!("  failed to queue GroupValueResponse: {e}");
        } else {
            println!("  queued response with {value:.1}°C");
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    let config = ConnectionConfig {
        connection_type: ConnectionType::Routing,
        individual_address: Some("1.1.240".parse()?),
        ..Default::default()
    };
    let knx = Knx::try_new(config).await?;
    knx.connect().await?;
    knx.start().await?;

    let address = RawGroupAddress::new(MainGroup::new(2), MiddleGroup::new(1), 1);
    let group = knx.group_address::<DPTTemperature>(address)?;
    // Shared with the registered callback — a real sensor driver would
    // write to this on every new reading.
    let current = Arc::new(RwLock::new(21.5));

    let responder = knx
        .register_telegram_callback_filtered(
            Responder {
                address: group,
                current: current.clone(),
            },
            TelegramFilter::GroupAddresses(vec![address]),
            OutgoingTelegrams::Exclude,
        )
        .await;

    println!("Responder ready — will answer GroupValueRead on {address} with 21.5°C");
    println!("(needs another device on a real bus to send the read request to observe this)");

    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    // Simulate a real sensor driver reporting a new reading.
    *current.write().await = 22.1;
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    // Break the callback's reference to the client before shutdown.
    knx.unregister_callback(responder).await;
    knx.disconnect().await?;
    println!("Read responder example completed successfully!");
    Ok(())
}
