//! DPT 273 forecast values.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Optional delay, probability, and bounds for a DPT 273 forecast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Forecast {
    /// Delay in minutes; `Some(0)` is invalid.
    pub delay_time: Option<u16>,
    /// Probability percentage from 0 through 100, if specified.
    pub probability: Option<u8>,
    /// Upper bound in the units of the forecast subtype, if specified.
    pub maximum_value: Option<f64>,
    /// Lower bound in the units of the forecast subtype, if specified.
    pub minimum_value: Option<f64>,
}
fn bad(details: &str) -> KnxError {
    ProtocolError::DptError {
        dpt_type: "273".into(),
        details: details.into(),
    }
    .into()
}
pub(in crate::protocol::dpt) fn value_subtype(sub: u16) -> u16 {
    match sub {
        1 => 1,
        2 => 5,
        3 | 4 => 7,
        5 => 8,
        6 => 30,
        _ => 22,
    }
}
impl Forecast {
    pub(in crate::protocol::dpt) fn encode(self, sub: u16) -> Result<[u8; 8]> {
        if self.delay_time == Some(0)
            || self.probability.is_some_and(|p| p > 100)
            || matches!((self.minimum_value,self.maximum_value), (Some(min),Some(max)) if min > max)
        {
            return Err(bad("Invalid forecast range, delay or probability"));
        }
        let delay = self.delay_time.unwrap_or(0).to_be_bytes();
        let probability = self.probability.map_or(0, |p| {
            (f64::from(p) / 100.0 * 255.0).round_ties_even() as u8
        });
        let max =
            crate::protocol::dpt::hvac::setpoints::pack(self.maximum_value, value_subtype(sub))?;
        let min =
            crate::protocol::dpt::hvac::setpoints::pack(self.minimum_value, value_subtype(sub))?;
        let flags = u8::from(self.delay_time.is_some()) << 3
            | u8::from(self.probability.is_some()) << 2
            | u8::from(self.maximum_value.is_some()) << 1
            | u8::from(self.minimum_value.is_some());
        Ok([
            flags,
            delay[0],
            delay[1],
            probability,
            max[0],
            max[1],
            min[0],
            min[1],
        ])
    }
    pub(in crate::protocol::dpt) fn decode(raw: &[u8], sub: u16) -> Result<Self> {
        let flags = raw[0];
        let delay = u16::from_be_bytes([raw[1], raw[2]]);
        if flags & 8 != 0 && delay == 0 {
            return Err(bad("Delay must be at least one minute"));
        }
        let value = Self {
            delay_time: (flags & 8 != 0).then_some(delay),
            probability: (flags & 4 != 0)
                .then(|| (f64::from(raw[3]) / 255.0 * 100.0).round_ties_even() as u8),
            maximum_value: if flags & 2 != 0 {
                crate::protocol::dpt::hvac::setpoints::unpack(&raw[4..6], value_subtype(sub))?
            } else {
                None
            },
            minimum_value: if flags & 1 != 0 {
                crate::protocol::dpt::hvac::setpoints::unpack(&raw[6..8], value_subtype(sub))?
            } else {
                None
            },
        };
        if matches!((value.minimum_value,value.maximum_value), (Some(min),Some(max)) if min > max) {
            return Err(bad("Maximum is below minimum"));
        }
        Ok(value)
    }
}
impl Display for Forecast {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        fn p<T: std::fmt::Display>(v: Option<T>) -> String {
            v.map_or_else(|| "none".into(), |x| x.to_string())
        }
        write!(
            f,
            "{},{},{},{}",
            p(self.delay_time),
            p(self.probability),
            p(self.maximum_value),
            p(self.minimum_value)
        )
    }
}
impl std::str::FromStr for Forecast {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        fn p<T: std::str::FromStr>(v: &str) -> Result<Option<T>> {
            if v.trim() == "none" {
                Ok(None)
            } else {
                Ok(Some(
                    v.trim()
                        .parse()
                        .map_err(|_| bad("Invalid forecast field"))?,
                ))
            }
        }
        let mut fields = s.split(',');
        let mut next = || {
            fields
                .next()
                .ok_or_else(|| bad("Expected four forecast fields"))
        };
        let value = Self {
            delay_time: p(next()?)?,
            probability: p(next()?)?,
            maximum_value: p(next()?)?,
            minimum_value: p(next()?)?,
        };
        if fields.next().is_some() {
            return Err(bad("Expected four forecast fields"));
        }
        Ok(value)
    }
}
macro_rules! forecast {
    ($name:ident, $sub:literal, $number:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, ".")]
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name([u8; 8]);
        impl $name {
            ///
            /// # Errors
            ///
            /// Returns an error if the delay is zero, the probability exceeds 100, the minimum exceeds the
            /// maximum, or a bound cannot be represented by the underlying datapoint.
            pub fn try_new(value: Forecast) -> Result<Self> {
                Ok(Self(value.encode($sub)?))
            }
            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> Forecast {
                Forecast::decode(&self.0, $sub).expect("validated forecast")
            }
        }
        impl TryFrom<Forecast> for $name {
            type Error = crate::error::KnxError;

            fn try_from(value: Forecast) -> Result<Self> {
                Self::try_new(value)
            }
        }
        impl DptValue for $name {
            const DPT_NUMBER: &'static str = $number;
            const BYTE_LENGTH: usize = 8;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let raw: [u8; 8] = bytes.try_into().map_err(|_| bad("Expected eight bytes"))?;
                Forecast::decode(&raw, $sub)?;
                Ok(Self(raw))
            }
            fn as_bytes(&self) -> &[u8] {
                &self.0
            }
            fn validate(&self) -> Result<()> {
                Forecast::decode(&self.0, $sub).map(|_| ())
            }
            fn value_range() -> RangeInclusive<f64> {
                0.0..=0.0
            }
        }
        impl WriteValue<$name> for Forecast {
            fn resolve(self, _: DptType) -> Result<$name> {
                $name::try_new(self)
            }
        }
    };
}
forecast!(DPTForecastTemperature, 1, "273.001");
forecast!(DPTForecastWindSpeed, 2, "273.002");
forecast!(DPTForecastRelativeHumidity, 3, "273.003");
forecast!(DPTForecastAbsoluteHumidity, 4, "273.004");
forecast!(DPTForecastCO2, 5, "273.005");
forecast!(DPTForecastAirPollutants, 6, "273.006");
forecast!(DPTForecastSunIntensity, 7, "273.007");

/// Borrowed view of a DPT 273 payload interpreted using its subtype.
#[derive(Debug, Clone, Copy)]
pub struct ForecastView<'payload> {
    pub(in crate::protocol::dpt) data: &'payload [u8],
    pub(in crate::protocol::dpt) subtype: u16,
}
impl<'payload> ForecastView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> Forecast {
        Forecast::decode(self.data, self.subtype).expect("validated forecast")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.data
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::device::forecast::Forecast::decode(bytes, dpt.sub_or_zero())?;
    Ok(DptView::Forecast(ForecastView {
        data: bytes,
        subtype: dpt.sub_or_zero(),
    }))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::Forecast(value) => Ok(value.encode(dpt.sub_or_zero())?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::Forecast)
}
