//! DPT 235.xxx - Tariff Active Energy

use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::dpt::DptValue;
use crate::protocol::dpt::{DptPayload, DptType, DptView};
use std::ops::RangeInclusive;

/// DPT 235.001 - Tariff Active Energy
///
/// Energy is measured in watt-hours. Encoded bytes are captured when the value
/// is constructed or decoded. Mutating public fields does not update
/// [`DptValue::as_bytes`]; construct a new value to encode changed fields.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TariffActiveEnergy {
    /// The tariff.
    pub tariff: u8,

    /// The energy.
    pub energy: i32,

    /// Whether tariff valid.
    pub tariff_valid: bool,

    /// Whether energy valid.
    pub energy_valid: bool,
    data: [u8; 6],
}

/// Validity of the energy and tariff components.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TariffEnergyValidity {
    /// Whether the energy component is valid.
    pub energy: bool,
    /// Whether the tariff component is valid.
    pub tariff: bool,
}

impl TariffActiveEnergy {
    /// Create a value with both energy and tariff marked valid.
    #[must_use]
    pub fn new(energy: i32, tariff: u8) -> Self {
        Self::new_with_validity(
            energy,
            tariff,
            TariffEnergyValidity {
                energy: true,
                tariff: true,
            },
        )
    }

    /// Encodes invalid fields as zero while retaining the supplied field values.
    #[must_use]
    pub fn new_with_validity(energy: i32, tariff: u8, validity: TariffEnergyValidity) -> Self {
        let energy_valid = validity.energy;
        let tariff_valid = validity.tariff;
        let energy_bytes = if energy_valid {
            energy.to_be_bytes()
        } else {
            [0, 0, 0, 0]
        };
        let encoded_tariff = if tariff_valid { tariff } else { 0 };
        let data = [
            energy_bytes[0],
            energy_bytes[1],
            energy_bytes[2],
            energy_bytes[3],
            encoded_tariff,
            (u8::from(!energy_valid) << 1) | u8::from(!tariff_valid),
        ];

        Self {
            tariff,
            energy,
            tariff_valid,
            energy_valid,
            data,
        }
    }
}

impl DptValue for TariffActiveEnergy {
    const DPT_NUMBER: &'static str = "235.001";
    const UNIT: Option<&'static str> = Some("Wh");
    const HA_DEVICE_CLASS: Option<&'static str> = Some("energy");
    const BYTE_LENGTH: usize = 6;

    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != Self::BYTE_LENGTH {
            return Err(ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: format!(
                    "Invalid length: expected {}, got {}",
                    Self::BYTE_LENGTH,
                    bytes.len()
                ),
            }
            .into());
        }
        let energy = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let tariff = bytes[4];
        let energy_valid = ((bytes[5] >> 1) & 0x01) == 0;
        let tariff_valid = (bytes[5] & 0x01) == 0;
        Ok(Self::new_with_validity(
            energy,
            tariff,
            TariffEnergyValidity {
                energy: energy_valid,
                tariff: tariff_valid,
            },
        ))
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::decode(bytes)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    fn value_range() -> RangeInclusive<f64> {
        f64::from(i32::MIN)..=f64::from(i32::MAX)
    }
}

impl std::fmt::Display for TariffActiveEnergy {
    /// Formats as `"<energy> Wh, tariff <tariff>"`; an invalid part is `-`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.energy_valid {
            write!(f, "{} Wh", self.energy)?;
        } else {
            f.write_str("- Wh")?;
        }
        if self.tariff_valid {
            write!(f, ", tariff {}", self.tariff)
        } else {
            f.write_str(", tariff -")
        }
    }
}

impl std::str::FromStr for TariffActiveEnergy {
    type Err = crate::error::KnxError;

    /// Parses the format produced by [`std::fmt::Display`].
    fn from_str(s: &str) -> Result<Self> {
        let bad = || -> crate::error::KnxError {
            ProtocolError::DptError {
                dpt_type: "235.001".into(),
                details: format!("cannot parse {s:?} (try \"1234 Wh, tariff 2\")"),
            }
            .into()
        };
        let (energy, tariff) = s.split_once(',').ok_or_else(bad)?;
        let energy = energy.trim().strip_suffix("Wh").ok_or_else(bad)?.trim();
        let tariff = tariff.trim().strip_prefix("tariff").ok_or_else(bad)?.trim();
        let validity = TariffEnergyValidity {
            energy: energy != "-",
            tariff: tariff != "-",
        };
        let energy = if validity.energy {
            energy.parse().map_err(|_| bad())?
        } else {
            0
        };
        let tariff = if validity.tariff {
            tariff.parse().map_err(|_| bad())?
        } else {
            0
        };
        Ok(Self::new_with_validity(energy, tariff, validity))
    }
}

/// A borrowed view of a DPT 235.001 tariff active energy payload.
#[derive(Debug, Clone, Copy)]
pub struct TariffActiveEnergyView<'payload>(&'payload [u8]);

impl<'payload> TariffActiveEnergyView<'payload> {
    /// Decode the borrowed payload.
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the length checked at construction.
    #[must_use]
    pub fn value(&self) -> TariffActiveEnergy {
        TariffActiveEnergy::decode(self.0).expect("validated tariff energy length")
    }

    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view; the length was checked by the caller.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    let view = TariffActiveEnergyView(bytes);
    let value = view.value();
    log_protocol!(
        LogLevel::Trace,
        "DPT {} decode: {} raw={:02X?}",
        dpt.number_str(),
        value,
        bytes
    );
    Ok(DptView::TariffActiveEnergy(view))
}

/// Encode a tariff active energy payload.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::TariffActiveEnergy(value) => Ok(value.as_bytes().to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form, such as `"1234 Wh, tariff 2"`.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::TariffActiveEnergy)
}
