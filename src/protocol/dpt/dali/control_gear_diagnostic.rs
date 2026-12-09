//! DPT 237.600 DALI control gear diagnostics.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// DALI control gear address and diagnostic flags for DPT 237.600.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DALIControlGearDiagnostic {
    /// Group address 0 through 15 or device address 0 through 63.
    pub address: u8,
    /// Whether `address` identifies a group rather than a device.
    pub group: bool,
    /// Whether the value requests a diagnostic read.
    pub read_request: bool,
    /// Lamp failure flag.
    pub lamp_failure: bool,
    /// Ballast failure flag.
    pub ballast_failure: bool,
    /// Converter error flag.
    pub converter_error: bool,
}
fn bad(details: &str) -> KnxError {
    ProtocolError::DptError {
        dpt_type: "237.600".into(),
        details: details.into(),
    }
    .into()
}
impl DALIControlGearDiagnostic {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 2]> {
        if self.address > if self.group { 15 } else { 63 } {
            return Err(bad("DALI address out of range"));
        }
        Ok([
            u8::from(self.lamp_failure)
                | u8::from(self.ballast_failure) << 1
                | u8::from(self.converter_error) << 2,
            self.address | u8::from(self.group) << 6 | u8::from(self.read_request) << 7,
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 2]) -> Result<Self> {
        let value = Self {
            address: raw[1] & 63,
            group: raw[1] & 64 != 0,
            read_request: raw[1] & 128 != 0,
            lamp_failure: raw[0] & 1 != 0,
            ballast_failure: raw[0] & 2 != 0,
            converter_error: raw[0] & 4 != 0,
        };
        value.encode()?;
        Ok(value)
    }
}
impl Display for DALIControlGearDiagnostic {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{},{},{},{},{},{}",
            self.address,
            self.group,
            self.read_request,
            self.lamp_failure,
            self.ballast_failure,
            self.converter_error
        )
    }
}
impl std::str::FromStr for DALIControlGearDiagnostic {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let err = || bad("Expected address,group,read,lamp,ballast,converter");
        let mut p = s.split(',').map(str::trim);
        let v = Self {
            address: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
            group: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
            read_request: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
            lamp_failure: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
            ballast_failure: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
            converter_error: p.next().ok_or_else(err)?.parse().map_err(|_| err())?,
        };
        if p.next().is_some() {
            return Err(err());
        }
        v.encode()?;
        Ok(v)
    }
}
/// Encoded DPT 237.600 DALI control gear diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTDALIControlGearDiagnostic([u8; 2]);
impl DPTDALIControlGearDiagnostic {
    ///
    /// # Errors
    ///
    /// Returns an error if the DALI address exceeds 15 for a group or 63 for a device.
    pub fn try_new(value: DALIControlGearDiagnostic) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> DALIControlGearDiagnostic {
        DALIControlGearDiagnostic::decode(self.0).expect("validated address")
    }
}
impl TryFrom<DALIControlGearDiagnostic> for DPTDALIControlGearDiagnostic {
    type Error = KnxError;

    fn try_from(value: DALIControlGearDiagnostic) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTDALIControlGearDiagnostic {
    const DPT_NUMBER: &'static str = "237.600";
    const BYTE_LENGTH: usize = 2;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad("Expected two bytes"))?;
        DALIControlGearDiagnostic::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        DALIControlGearDiagnostic::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTDALIControlGearDiagnostic> for DALIControlGearDiagnostic {
    fn resolve(self, _: DptType) -> Result<DPTDALIControlGearDiagnostic> {
        DPTDALIControlGearDiagnostic::try_new(self)
    }
}

/// Borrowed view of a validated DPT 237.600 diagnostic payload.
#[derive(Debug, Clone, Copy)]
pub struct DALIControlGearDiagnosticView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> DALIControlGearDiagnosticView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> DALIControlGearDiagnostic {
        DALIControlGearDiagnostic::decode([self.0[0], self.0[1]]).expect("validated address")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::dali::control_gear_diagnostic::DALIControlGearDiagnostic::decode([
        bytes[0], bytes[1],
    ])?;
    Ok(DptView::DALIControlGearDiagnostic(
        DALIControlGearDiagnosticView(bytes),
    ))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::DALIControlGearDiagnostic(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::DALIControlGearDiagnostic)
}
