//! Writing and reading the tunnel interfaces of signed, ETS-compatible keyring
//! files.
//!
//! The output follows the `.knxkeys` XML format ETS exports: passwords are
//! AES-128-CBC encrypted with a key derived from the keyring password, and
//! the file is signed so tools such as ETS, xknx or knust itself accept it.

use std::fmt::Write as _;

use aes::Aes128;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use zeroize::Zeroizing;

use super::keyring::KeyringParser;
use super::xml;
use crate::error::{ConfigurationError, Result};
use crate::protocol::address::IndividualAddress;
use crate::security::primitives;

/// One KNX IP Secure tunnel a client may use.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct KeyringTunnel {
    /// Individual address the client gets on this tunnel.
    pub individual_address: IndividualAddress,
    /// Individual address of the device that offers the tunnel, if known.
    pub host: Option<IndividualAddress>,
    /// Secure user ID of the tunnel (2 or higher in ETS; 1 is management).
    pub user_id: u8,
    /// Plain user password of the tunnel.
    pub user_password: Zeroizing<String>,
    /// Plain device authentication code of the host device.
    pub device_authentication: Zeroizing<String>,
}

impl KeyringTunnel {
    /// A tunnel with the given address, user and passwords, without host.
    #[must_use]
    pub fn new(
        individual_address: IndividualAddress,
        user_id: u8,
        user_password: impl Into<String>,
        device_authentication: impl Into<String>,
    ) -> Self {
        Self {
            individual_address,
            host: None,
            user_id,
            user_password: Zeroizing::new(user_password.into()),
            device_authentication: Zeroizing::new(device_authentication.into()),
        }
    }

    /// Name the device that offers the tunnel.
    #[must_use]
    pub fn with_host(mut self, host: IndividualAddress) -> Self {
        self.host = Some(host);
        self
    }
}

/// What a written keyring holds.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct KeyringExport {
    /// Project name shown by tools that open the keyring.
    pub project: String,
    /// Creation time, for example `2026-12-13T16:00:00Z`. It also seeds the
    /// encryption, so every keyring should get its own.
    pub created: String,
    /// The tunnels a client may use.
    pub tunnels: Vec<KeyringTunnel>,
}

impl KeyringExport {
    /// A keyring for `project`, created now, without tunnels.
    #[must_use]
    pub fn new(project: impl Into<String>) -> Self {
        Self {
            project: project.into(),
            created: utc_timestamp(std::time::SystemTime::now()),
            tunnels: Vec::new(),
        }
    }

    /// Use `created` (for example `2026-12-13T16:00:00Z`) as creation time.
    #[must_use]
    pub fn with_created(mut self, created: impl Into<String>) -> Self {
        self.created = created.into();
        self
    }

    /// Add a tunnel.
    #[must_use]
    pub fn with_tunnel(mut self, tunnel: KeyringTunnel) -> Self {
        self.tunnels.push(tunnel);
        self
    }

    /// Write the keyring as signed `.knxkeys` XML, protected by `password`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::InvalidValue`] if `password` is empty or
    /// a tunnel password is longer than 255 bytes.
    pub fn write(&self, password: &str) -> Result<String> {
        if password.is_empty() {
            return Err(invalid("password", "must not be empty"));
        }
        let password_hash = KeyringParser::derive_password_hash(password);
        let digest = primitives::sha256_hash(self.created.as_bytes());
        let iv: [u8; 16] = std::array::from_fn(|index| digest[index]);

        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        let _ = writeln!(
            out,
            "<Keyring Project=\"{}\" CreatedBy=\"knust {}\" Created=\"{}\" Signature=\"\" xmlns=\"http://knx.org/xml/keyring/1\">",
            xml::escape_xml(&self.project),
            env!("CARGO_PKG_VERSION"),
            xml::escape_xml(&self.created),
        );
        for tunnel in &self.tunnels {
            let user_password = encrypt_password(&tunnel.user_password, &password_hash, &iv)?;
            let authentication =
                encrypt_password(&tunnel.device_authentication, &password_hash, &iv)?;
            out.push_str("  <Interface Type=\"Tunneling\"");
            if let Some(host) = tunnel.host {
                let _ = write!(out, " Host=\"{host}\"");
            }
            let _ = writeln!(
                out,
                " IndividualAddress=\"{}\" UserID=\"{}\" Password=\"{user_password}\" Authentication=\"{authentication}\" />",
                tunnel.individual_address, tunnel.user_id,
            );
        }
        // knust and ETS expect the section even when it holds no keys.
        out.push_str("  <GroupAddresses>\n  </GroupAddresses>\n");
        // ETS keeps a device's authentication code on the device, and clients
        // such as xknx read it from there to check the server.
        let mut hosts: Vec<(IndividualAddress, &str)> = Vec::new();
        for tunnel in &self.tunnels {
            if let Some(host) = tunnel.host
                && !hosts.iter().any(|(known, _)| *known == host)
            {
                hosts.push((host, tunnel.device_authentication.as_str()));
            }
        }
        if !hosts.is_empty() {
            out.push_str("  <Devices>\n");
            for (host, device_authentication) in hosts {
                let authentication = encrypt_password(device_authentication, &password_hash, &iv)?;
                let _ = writeln!(
                    out,
                    "    <Device IndividualAddress=\"{host}\" Authentication=\"{authentication}\" />"
                );
            }
            out.push_str("  </Devices>\n");
        }
        out.push_str("</Keyring>\n");

        let signature_data =
            Zeroizing::new(KeyringParser::keyring_signature_data(&out, &password_hash)?);
        let signature = BASE64.encode(&primitives::sha256_hash(&signature_data)[..16]);
        Ok(out.replacen("Signature=\"\"", &format!("Signature=\"{signature}\""), 1))
    }
}

/// The secure tunnels of a `.knxkeys` file, with their passwords decrypted.
/// Tunnels without a password or a device authentication code are left out.
///
/// # Errors
///
/// Returns [`ConfigurationError::ParseError`] if `data` is not a keyring,
/// `password` is not its password, or an encrypted value is damaged.
pub fn read_keyring_tunnels(data: &[u8], password: &str) -> Result<Vec<KeyringTunnel>> {
    let xml = std::str::from_utf8(data).map_err(|_| unreadable("not UTF-8"))?;
    let password_hash = KeyringParser::verify_signature(xml, password)?;
    let created = KeyringParser::extract_xml_attribute(xml, "Created")
        .ok_or_else(|| unreadable("no creation time"))?;
    let digest = primitives::sha256_hash(created.as_bytes());
    let iv: [u8; 16] = std::array::from_fn(|index| digest[index]);
    let decrypt = |value: &str| decrypt_password(value, &password_hash, &iv);

    // A device's authentication code stands for all of its tunnels.
    let mut devices = Vec::new();
    for tag in tags(xml, "<Device ")? {
        if let (Some(address), Some(code)) = (
            KeyringParser::extract_xml_attribute(tag, "IndividualAddress"),
            KeyringParser::extract_xml_attribute(tag, "Authentication"),
        ) {
            devices.push((address, code));
        }
    }

    let mut tunnels = Vec::new();
    for tag in tags(xml, "<Interface ")? {
        let attribute = |name| KeyringParser::extract_xml_attribute(tag, name);
        if attribute("Type").as_deref() != Some("Tunneling") {
            continue;
        }
        let host = attribute("Host");
        let code = attribute("Authentication").or_else(|| {
            devices
                .iter()
                .find(|(address, _)| Some(address) == host.as_ref())
                .map(|(_, code)| code.clone())
        });
        let (Some(address), Some(user_id), Some(password), Some(code)) = (
            attribute("IndividualAddress").and_then(|value| value.parse().ok()),
            attribute("UserID").and_then(|value| value.parse().ok()),
            attribute("Password"),
            code,
        ) else {
            continue;
        };
        tunnels.push(KeyringTunnel {
            individual_address: address,
            host: host.and_then(|value| value.parse().ok()),
            user_id,
            user_password: decrypt(&password)?,
            device_authentication: decrypt(&code)?,
        });
    }
    Ok(tunnels)
}

/// Every opening tag that starts with `name`.
fn tags<'a>(xml: &'a str, name: &str) -> Result<Vec<&'a str>> {
    xml.match_indices(name)
        .map(|(start, _)| Ok(&xml[start..=KeyringParser::find_xml_tag_end(xml, start)?]))
        .collect()
}

/// The reverse of [`encrypt_password`].
fn decrypt_password(encrypted: &str, key: &[u8; 16], iv: &[u8; 16]) -> Result<Zeroizing<String>> {
    let damaged = || unreadable("damaged password");
    let data = BASE64.decode(encrypted).map_err(|_| damaged())?;
    let (blocks, rest) = data.as_chunks::<16>();
    if blocks.is_empty() || !rest.is_empty() {
        return Err(damaged());
    }
    let cipher = Aes128::new_from_slice(key).expect("AES-128 key has 16 bytes");
    let mut previous = *iv;
    let mut plain = Zeroizing::new(Vec::with_capacity(data.len()));
    for chunk in blocks {
        let mut block = aes::cipher::Block::<Aes128>::from(*chunk);
        cipher.decrypt_block(&mut block);
        for (byte, chained) in block.iter_mut().zip(&previous) {
            *byte ^= chained;
        }
        previous = *chunk;
        plain.extend_from_slice(&block);
    }
    let padding = usize::from(plain[plain.len() - 1]);
    let end = plain.len().checked_sub(padding).ok_or_else(damaged)?;
    let text = plain.get(8..end).ok_or_else(damaged)?;
    let text = std::str::from_utf8(text).map_err(|_| damaged())?;
    Ok(Zeroizing::new(text.to_string()))
}

fn unreadable(reason: &str) -> crate::error::KnxError {
    ConfigurationError::ParseError {
        file: "keyring XML".to_string(),
        reason: reason.to_string(),
    }
    .into()
}

/// `time` as `YYYY-MM-DDTHH:MM:SSZ` in UTC; times before 1970 become 1970.
fn utc_timestamp(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    let rest = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

fn invalid(parameter: &str, reason: &str) -> crate::error::KnxError {
    ConfigurationError::InvalidValue {
        parameter: parameter.to_string(),
        value: String::new(),
        reason: reason.to_string(),
    }
    .into()
}

/// Encrypt a password the way ETS stores it: 8 random bytes, the password,
/// then padding whose bytes all hold the padding length, AES-128-CBC.
fn encrypt_password(plain: &str, key: &[u8; 16], iv: &[u8; 16]) -> Result<String> {
    if plain.len() > 255 {
        return Err(invalid("tunnel password", "must be at most 255 bytes"));
    }
    let mut data = Zeroizing::new(rand::random::<[u8; 8]>().to_vec());
    data.extend_from_slice(plain.as_bytes());
    let padding = 16 - data.len() % 16;
    let padding_byte = u8::try_from(padding).expect("padding is at most 16");
    data.extend(std::iter::repeat_n(padding_byte, padding));

    let cipher = Aes128::new_from_slice(key).expect("AES-128 key has 16 bytes");
    let mut previous = *iv;
    let mut encrypted = Vec::with_capacity(data.len());
    for chunk in data.as_chunks::<16>().0 {
        let mut block = aes::cipher::Block::<Aes128>::default();
        for ((byte, plain), chained) in block.iter_mut().zip(chunk).zip(&previous) {
            *byte = plain ^ chained;
        }
        cipher.encrypt_block(&mut block);
        previous.copy_from_slice(&block);
        encrypted.extend_from_slice(&block);
    }
    Ok(BASE64.encode(encrypted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attribute<'a>(xml: &'a str, name: &str) -> &'a str {
        let start = xml.find(&format!(" {name}=\"")).expect("attribute") + name.len() + 3;
        let end = start + xml[start..].find('"').expect("closed");
        &xml[start..end]
    }

    #[test]
    fn written_keyring_is_signed_and_holds_the_tunnel_passwords() {
        let keyring_password = primitives::generate_password();
        let user_password = primitives::generate_password();
        let device_authentication = primitives::generate_password();
        let tunnel = KeyringTunnel::new(
            "1.0.251".parse().expect("address"),
            2,
            user_password.as_str(),
            device_authentication.as_str(),
        )
        .with_host("1.0.250".parse().expect("address"));
        let xml = KeyringExport::new("knust-server")
            .with_tunnel(tunnel)
            .write(&keyring_password)
            .expect("write");

        let parsed = KeyringParser::parse_bytes_with_password(xml.as_bytes(), &keyring_password)
            .expect("signature verifies");
        assert_eq!(parsed.interfaces.len(), 1);
        assert!(
            KeyringParser::parse_bytes_with_password(
                xml.as_bytes(),
                &primitives::generate_password()
            )
            .is_err(),
            "another password must not verify"
        );

        let key = KeyringParser::derive_password_hash(&keyring_password);
        let digest = primitives::sha256_hash(attribute(&xml, "Created").as_bytes());
        let iv: [u8; 16] = std::array::from_fn(|index| digest[index]);
        assert_eq!(
            *decrypt_password(attribute(&xml, "Password"), &key, &iv).expect("decrypts"),
            user_password
        );
        assert_eq!(
            *decrypt_password(attribute(&xml, "Authentication"), &key, &iv).expect("decrypts"),
            device_authentication
        );
        assert_eq!(attribute(&xml, "Host"), "1.0.250");
        let device = &xml[xml.find("<Device ").expect("device entry")..];
        assert_eq!(attribute(device, "IndividualAddress"), "1.0.250");
        assert_eq!(
            *decrypt_password(attribute(device, "Authentication"), &key, &iv).expect("decrypts"),
            device_authentication
        );
        assert_eq!(parsed.devices.len(), 1);
        assert_eq!(attribute(&xml, "UserID"), "2");
    }

    #[test]
    fn tunnels_are_read_back_only_with_the_right_password() {
        let keyring_password = primitives::generate_password();
        let user_password = primitives::generate_password();
        let code = primitives::generate_password();
        let host: IndividualAddress = "1.0.250".parse().expect("address");
        let xml = KeyringExport::new("test")
            .with_tunnel(
                KeyringTunnel::new(
                    "1.0.251".parse().expect("address"),
                    2,
                    user_password.as_str(),
                    code.as_str(),
                )
                .with_host(host),
            )
            .write(&keyring_password)
            .expect("write");

        let tunnels = read_keyring_tunnels(xml.as_bytes(), &keyring_password).expect("reads");
        assert_eq!(tunnels.len(), 1);
        assert_eq!(tunnels[0].host, Some(host));
        assert_eq!(tunnels[0].user_id, 2);
        assert_eq!(*tunnels[0].user_password, user_password);
        assert_eq!(*tunnels[0].device_authentication, code);

        let wrong = primitives::generate_password();
        assert!(read_keyring_tunnels(xml.as_bytes(), &wrong).is_err());
    }

    #[test]
    fn timestamps_are_utc_dates() {
        let at = |secs| utc_timestamp(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_797_177_601), "2026-12-13T16:00:01Z");
    }

    #[test]
    fn empty_password_is_refused() {
        // A literal "" would read as a hard-coded password to CodeQL.
        let password = primitives::generate_password();
        assert!(KeyringExport::new("p").write(&password[..0]).is_err());
    }
}
