//! DPT 243.600 xyY colour transition.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Decoded DPT 243.600 xyY color transition.
///
/// `None` for color or brightness means that component is not supplied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XYYColorTransition {
    /// Fade time encoded in tenths, from 0 through 6553.5.
    pub fade_time: f64,
    /// Optional x and y chromaticity coordinates, each from 0 through 1.
    pub color: Option<(f64, f64)>,

    /// The brightness.
    pub brightness: Option<u8>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "243.600".into(),
        details: "Invalid xyY transition".into(),
    }
    .into()
}
impl XYYColorTransition {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 8]> {
        if !(0.0..=6553.5).contains(&self.fade_time) {
            return Err(bad());
        }
        let fade = (self.fade_time * 10.0).round_ties_even() as u16;
        let (x, y) = match self.color {
            None => (0, 0),
            Some((x, y)) if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) => (
                (x * 65535.0).round_ties_even() as u16,
                (y * 65535.0).round_ties_even() as u16,
            ),
            _ => return Err(bad()),
        };
        let f = fade.to_be_bytes();
        let x = x.to_be_bytes();
        let y = y.to_be_bytes();
        Ok([
            f[0],
            f[1],
            x[0],
            x[1],
            y[0],
            y[1],
            self.brightness.unwrap_or(0),
            u8::from(self.color.is_some()) << 1 | u8::from(self.brightness.is_some()),
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 8]) -> Self {
        let axis = |a, b| {
            (f64::from(u16::from_be_bytes([a, b])) / 65535.0 * 100_000.0).round_ties_even()
                / 100_000.0
        };
        Self {
            fade_time: f64::from(u16::from_be_bytes([raw[0], raw[1]])) / 10.0,
            color: (raw[7] & 2 != 0).then(|| (axis(raw[2], raw[3]), axis(raw[4], raw[5]))),
            brightness: (raw[7] & 1 != 0).then_some(raw[6]),
        }
    }
}
impl Display for XYYColorTransition {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let (x, y) = self.color.map_or_else(
            || ("none".to_string(), "none".to_string()),
            |(x, y)| (x.to_string(), y.to_string()),
        );
        let b = self
            .brightness
            .map_or_else(|| "none".into(), |v| v.to_string());
        write!(f, "{},{},{},{}", self.fade_time, x, y, b)
    }
}
impl std::str::FromStr for XYYColorTransition {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        fn p<T: std::str::FromStr>(s: &str) -> Result<Option<T>> {
            if s.trim() == "none" {
                Ok(None)
            } else {
                Ok(Some(s.trim().parse().map_err(|_| bad())?))
            }
        }
        let mut fields = s.split(',');
        let fade_time = fields
            .next()
            .ok_or_else(bad)?
            .trim()
            .parse()
            .map_err(|_| bad())?;
        let x = p(fields.next().ok_or_else(bad)?)?;
        let y = p(fields.next().ok_or_else(bad)?)?;
        let brightness = p(fields.next().ok_or_else(bad)?)?;
        if fields.next().is_some() {
            return Err(bad());
        }
        let color = match (x, y) {
            (None, None) => None,
            (Some(x), Some(y)) => Some((x, y)),
            _ => return Err(bad()),
        };
        let value = Self {
            fade_time,
            color,
            brightness,
        };
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 243.600 xyY color transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DPTColorXYYTransition([u8; 8]);
impl DPTColorXYYTransition {
    ///
    /// # Errors
    ///
    /// Returns an error if the fade time is outside 0..=6553.5 or a specified color coordinate
    /// is outside 0..=1. Non-finite values are rejected.
    pub fn try_new(value: XYYColorTransition) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> XYYColorTransition {
        XYYColorTransition::decode(self.0)
    }
}
impl TryFrom<XYYColorTransition> for DPTColorXYYTransition {
    type Error = KnxError;

    fn try_from(value: XYYColorTransition) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTColorXYYTransition {
    const DPT_NUMBER: &'static str = "243.600";
    const BYTE_LENGTH: usize = 8;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into().map_err(|_| bad())?))
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        Ok(())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTColorXYYTransition> for XYYColorTransition {
    fn resolve(self, _: DptType) -> Result<DPTColorXYYTransition> {
        DPTColorXYYTransition::try_new(self)
    }
}

/// Borrowed view of a DPT 243.600 payload.
#[derive(Debug, Clone, Copy)]
pub struct XYYColorTransitionView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> XYYColorTransitionView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> XYYColorTransition {
        XYYColorTransition::decode(self.0.try_into().expect("validated length"))
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
#[allow(
    clippy::unnecessary_wraps,
    reason = "codec functions share one signature for the dispatch table"
)]
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    Ok(DptView::XYYColorTransition(XYYColorTransitionView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::XYYColorTransition(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::XYYColorTransition)
}
