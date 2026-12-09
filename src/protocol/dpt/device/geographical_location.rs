//! DPT 255.001 geographical location.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Geographical coordinates in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeographicalLocation {
    /// Longitude from -180 to 180 degrees.
    pub longitude: f32,
    /// Latitude from -90 to 90 degrees.
    pub latitude: f32,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "255.001".into(),
        details: "Expected longitude -180..=180 and latitude -90..=90".into(),
    }
    .into()
}
impl GeographicalLocation {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 8]> {
        if !(-180.0..=180.0).contains(&self.longitude) || !(-90.0..=90.0).contains(&self.latitude) {
            return Err(bad());
        }
        let x = self.longitude.to_be_bytes();
        let y = self.latitude.to_be_bytes();
        Ok([x[0], x[1], x[2], x[3], y[0], y[1], y[2], y[3]])
    }
    pub(in crate::protocol::dpt) fn decode(b: [u8; 8]) -> Result<Self> {
        let value = Self {
            longitude: f32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            latitude: f32::from_be_bytes([b[4], b[5], b[6], b[7]]),
        };
        value.encode()?;
        Ok(value)
    }
}
impl Display for GeographicalLocation {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{}", self.longitude, self.latitude)
    }
}
impl std::str::FromStr for GeographicalLocation {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let (lon, lat) = s.split_once(',').ok_or_else(bad)?;
        let value = Self {
            longitude: lon.trim().parse().map_err(|_| bad())?,
            latitude: lat.trim().parse().map_err(|_| bad())?,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 255.001 geographical location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DPTGeographicalLocation([u8; 8]);
impl DPTGeographicalLocation {
    ///
    /// # Errors
    ///
    /// Returns an error if longitude is outside -180..=180 or latitude is outside -90..=90.
    /// Non-finite values are rejected.
    pub fn try_new(value: GeographicalLocation) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> GeographicalLocation {
        GeographicalLocation::decode(self.0).expect("validated coordinates")
    }
}
impl TryFrom<GeographicalLocation> for DPTGeographicalLocation {
    type Error = KnxError;

    fn try_from(value: GeographicalLocation) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTGeographicalLocation {
    const DPT_NUMBER: &'static str = "255.001";
    const BYTE_LENGTH: usize = 8;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let raw = bytes.try_into().map_err(|_| bad())?;
        GeographicalLocation::decode(raw)?;
        Ok(Self(raw))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        GeographicalLocation::decode(self.0).map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTGeographicalLocation> for GeographicalLocation {
    fn resolve(self, _: DptType) -> Result<DPTGeographicalLocation> {
        DPTGeographicalLocation::try_new(self)
    }
}

/// Borrowed view of an encoded DPT 255.001 payload.
#[derive(Debug, Clone, Copy)]
pub struct GeographicalLocationView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> GeographicalLocationView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> GeographicalLocation {
        GeographicalLocation::decode(self.0.try_into().expect("validated length"))
            .expect("validated coordinates")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::device::geographical_location::GeographicalLocation::decode(
        bytes.try_into().expect("validated length"),
    )?;
    Ok(DptView::GeographicalLocation(GeographicalLocationView(
        bytes,
    )))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::GeographicalLocation(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::GeographicalLocation)
}
