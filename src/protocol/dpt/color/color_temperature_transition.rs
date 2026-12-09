//! DPT 249.600 colour temperature transition.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Optional settings for a colour temperature transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorTemperatureTransition {
    /// Fade time, encoded in tenths over the range 0 through 6553.5.
    pub fade_time: Option<f64>,

    /// The color temperature.
    pub color_temperature: Option<u16>,

    /// The brightness.
    pub brightness: Option<u8>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "249.600".into(),
        details: "Invalid colour temperature transition".into(),
    }
    .into()
}
impl ColorTemperatureTransition {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<[u8; 6]> {
        let fade = match self.fade_time {
            None => 0,
            Some(v) if (0.0..=6553.5).contains(&v) => (v * 10.0).round_ties_even() as u16,
            _ => return Err(bad()),
        }
        .to_be_bytes();
        let color = self.color_temperature.unwrap_or(0).to_be_bytes();
        Ok([
            fade[0],
            fade[1],
            color[0],
            color[1],
            self.brightness.unwrap_or(0),
            u8::from(self.fade_time.is_some()) << 2
                | u8::from(self.color_temperature.is_some()) << 1
                | u8::from(self.brightness.is_some()),
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 6]) -> Self {
        let flags = raw[5];
        Self {
            fade_time: (flags & 4 != 0)
                .then(|| f64::from(u16::from_be_bytes([raw[0], raw[1]])) / 10.0),
            color_temperature: (flags & 2 != 0).then(|| u16::from_be_bytes([raw[2], raw[3]])),
            brightness: (flags & 1 != 0).then_some(raw[4]),
        }
    }
}
impl Display for ColorTemperatureTransition {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        fn p<T: std::fmt::Display>(v: Option<T>) -> String {
            v.map_or_else(|| "none".into(), |v| v.to_string())
        }
        write!(
            f,
            "{},{},{}",
            p(self.fade_time),
            p(self.color_temperature),
            p(self.brightness)
        )
    }
}
impl std::str::FromStr for ColorTemperatureTransition {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        fn p<T: std::str::FromStr>(v: &str) -> Result<Option<T>> {
            if v.trim() == "none" {
                Ok(None)
            } else {
                Ok(Some(v.trim().parse().map_err(|_| bad())?))
            }
        }
        let mut values = s.split(',');
        let value = Self {
            fade_time: p(values.next().ok_or_else(bad)?)?,
            color_temperature: p(values.next().ok_or_else(bad)?)?,
            brightness: p(values.next().ok_or_else(bad)?)?,
        };
        if values.next().is_some() {
            return Err(bad());
        }
        value.encode()?;
        Ok(value)
    }
}
/// Encoded DPT 249.600 colour temperature transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DPTColorTemperatureTransition([u8; 6]);
impl DPTColorTemperatureTransition {
    ///
    /// # Errors
    ///
    /// Returns an error if the specified fade time is outside 0..=6553.5 or is non-finite.
    pub fn try_new(value: ColorTemperatureTransition) -> Result<Self> {
        Ok(Self(value.encode()?))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> ColorTemperatureTransition {
        ColorTemperatureTransition::decode(self.0)
    }
}
impl TryFrom<ColorTemperatureTransition> for DPTColorTemperatureTransition {
    type Error = KnxError;

    fn try_from(value: ColorTemperatureTransition) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTColorTemperatureTransition {
    const DPT_NUMBER: &'static str = "249.600";
    const BYTE_LENGTH: usize = 6;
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
impl WriteValue<DPTColorTemperatureTransition> for ColorTemperatureTransition {
    fn resolve(self, _: DptType) -> Result<DPTColorTemperatureTransition> {
        DPTColorTemperatureTransition::try_new(self)
    }
}

/// Borrowed view of an encoded DPT 249.600 payload.
#[derive(Debug, Clone, Copy)]
pub struct ColorTemperatureTransitionView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> ColorTemperatureTransitionView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ColorTemperatureTransition {
        ColorTemperatureTransition::decode(self.0.try_into().expect("validated length"))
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
    Ok(DptView::ColorTemperatureTransition(
        ColorTemperatureTransitionView(bytes),
    ))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ColorTemperatureTransition(value) => Ok(value.encode()?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ColorTemperatureTransition)
}
