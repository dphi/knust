//! `knust keyring`: write a signed `.knxkeys` keyring for a secure tunnel.

use std::path::PathBuf;

use clap::Args;
use knust::config::{KeyringExport, KeyringTunnel};
use knust::protocol::address::IndividualAddress;

/// Write a signed `.knxkeys` keyring for one KNX IP Secure tunnel.
///
/// Passwords that are not given are generated and printed once to standard
/// error, together with the tunnel settings for the server.
#[derive(Args)]
pub(super) struct Options {
    /// Individual address clients get on the tunnel.
    #[arg(long)]
    tunnel_address: IndividualAddress,
    /// Individual address of the device that offers the tunnel.
    #[arg(long)]
    host: Option<IndividualAddress>,
    /// Secure user ID of the tunnel (1 is reserved for management).
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..))]
    user_id: u8,
    /// Project name stored in the keyring.
    #[arg(long, default_value = "knust")]
    project: String,
    /// Password that protects the keyring.
    #[arg(long, env = "KNX_KEYRING_PASSWORD", hide_env_values = true)]
    keyring_password: Option<String>,
    /// User password of the tunnel.
    #[arg(long, env = "KNX_TUNNEL_PASSWORD", hide_env_values = true)]
    user_password: Option<String>,
    /// Device authentication code of the host.
    #[arg(long, env = "KNX_DEVICE_AUTH_PASSWORD", hide_env_values = true)]
    device_auth_password: Option<String>,
    /// Write the keyring here instead of to standard output.
    #[arg(long, short)]
    output: Option<PathBuf>,
}

/// A given value, or a generated one that is reported once.
fn given_or_generated(value: Option<String>, name: &str, generated: &mut Vec<String>) -> String {
    value.unwrap_or_else(|| {
        let password = knust::security::generate_password();
        generated.push(format!("{name} = {password}"));
        password
    })
}

pub(super) fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let mut generated = Vec::new();
    let keyring_password =
        given_or_generated(options.keyring_password, "keyring password", &mut generated);
    let user_password = given_or_generated(options.user_password, "user password", &mut generated);
    let device_auth_password = given_or_generated(
        options.device_auth_password,
        "device authentication password",
        &mut generated,
    );

    let mut tunnel = KeyringTunnel::new(
        options.tunnel_address,
        options.user_id,
        user_password,
        device_auth_password,
    );
    if let Some(host) = options.host {
        tunnel = tunnel.with_host(host);
    }
    let keyring = KeyringExport::new(options.project)
        .with_tunnel(tunnel)
        .write(&keyring_password)?;

    match &options.output {
        Some(path) => std::fs::write(path, &keyring)?,
        None => print!("{keyring}"),
    }
    if !generated.is_empty() {
        eprintln!("Generated (shown once, store them securely):");
        for line in &generated {
            eprintln!("  {line}");
        }
        eprintln!("  user id = {}", options.user_id);
    }
    Ok(())
}
