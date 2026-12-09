//! Configuration data and parsing.

#[cfg(feature = "secure")]
use super::{ConfigValidator, KeyringConfig, KeyringParser, ValidationResult};
#[cfg(feature = "secure")]
use crate::error::{ConfigurationError, Result};
#[cfg(feature = "secure")]
use std::path::Path;
use std::time::SystemTime;

/// Configuration data that can be parsed from various sources.
#[derive(Debug, Clone)]
pub struct Configuration {
    /// Security keyring data
    #[cfg(feature = "secure")]
    pub keyring: Option<KeyringConfig>,
    /// Additional metadata
    pub metadata: ConfigMetadata,
}

/// Metadata about the configuration source.
#[derive(Debug, Clone, Default)]
pub struct ConfigMetadata {
    /// Source file path
    pub source_path: Option<String>,
    /// Configuration format
    pub format: ConfigFormat,
    /// Parse timestamp
    pub parsed_at: Option<SystemTime>,
}

/// Supported configuration formats.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum ConfigFormat {
    /// No source format has been identified.
    #[default]
    Unknown,
    /// KNX keyring file (.knxkeys)
    Keyring,
}

impl Configuration {
    /// Create a new empty configuration.
    #[must_use]
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "secure")]
            keyring: None,
            metadata: ConfigMetadata::default(),
        }
    }

    /// Parse configuration from a file path.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::ParseError`] if the file extension is
    /// not `.knxkeys`, or the same errors as [`KeyringParser`] for its contents.
    #[cfg(feature = "secure")]
    pub async fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");

        let mut config = Self::new();
        config.metadata.source_path = Some(path.to_string_lossy().to_string());
        config.metadata.parsed_at = Some(SystemTime::now());

        match extension.to_lowercase().as_str() {
            "knxkeys" => {
                config.metadata.format = ConfigFormat::Keyring;
                let keyring = KeyringParser::parse_file(path).await?;
                config.keyring = Some(keyring);
            }
            _ => {
                return Err(ConfigurationError::ParseError {
                    file: path.to_string_lossy().to_string(),
                    reason: format!("Unsupported configuration file format: {extension}"),
                }
                .into());
            }
        }

        Ok(config)
    }

    /// Parse configuration from raw bytes with format hint.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::ValidationError`] if `format` is
    /// [`ConfigFormat::Unknown`], or the same errors as [`KeyringParser`]
    /// for `data`.
    #[cfg(feature = "secure")]
    pub fn from_bytes(data: &[u8], format: ConfigFormat) -> Result<Self> {
        let mut config = Self::new();
        config.metadata.format = format;
        config.metadata.parsed_at = Some(SystemTime::now());

        match format {
            ConfigFormat::Keyring => {
                let keyring = KeyringParser::parse_bytes(data)?;
                config.keyring = Some(keyring);
            }
            ConfigFormat::Unknown => {
                return Err(ConfigurationError::ValidationError {
                    details: "Cannot parse configuration with unknown format".to_string(),
                }
                .into());
            }
        }

        Ok(config)
    }

    /// Validate the configuration.
    #[cfg(feature = "secure")]
    pub fn validate(&self) -> ValidationResult {
        let validator = ConfigValidator::new();
        validator.validate(self)
    }

    /// Serialize the configuration to bytes.
    ///
    /// Keyring serialization writes security keys without encryption and
    /// omits the original signature; see [`KeyringParser::serialize`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationError::ValidationError`] if no keyring is loaded
    /// or if `format` is [`ConfigFormat::Unknown`].
    #[cfg(feature = "secure")]
    pub fn to_bytes(&self, format: ConfigFormat) -> Result<Vec<u8>> {
        match format {
            ConfigFormat::Keyring => {
                if let Some(ref keyring) = self.keyring {
                    Ok(KeyringParser::serialize(keyring))
                } else {
                    Err(ConfigurationError::ValidationError {
                        details: "No keyring data to serialize".to_string(),
                    }
                    .into())
                }
            }
            ConfigFormat::Unknown => Err(ConfigurationError::ValidationError {
                details: "Cannot serialize configuration with unknown format".to_string(),
            }
            .into()),
        }
    }
}

impl Default for Configuration {
    fn default() -> Self {
        Self::new()
    }
}
