//! DPT 206 mode and time delay.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Requested mode and delay for a DPT 206 mode-next value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModeNext {
    /// Mode value; the allowed values and meaning of `None` depend on the subtype.
    pub mode: Option<u8>,
    /// Delay; `None` encodes as zero, while `Some(0)` is invalid.
    pub delay_time: Option<u16>,
}
fn bad() -> KnxError {
    ProtocolError::DptError {
        dpt_type: "206".into(),
        details: "Invalid mode or delay".into(),
    }
    .into()
}
impl ModeNext {
    pub(in crate::protocol::dpt) fn encode(self, sub: u16) -> Result<[u8; 3]> {
        if self.delay_time == Some(0) {
            return Err(bad());
        }
        let mode = match (sub, self.mode) {
            (100 | 102, None) => 0,
            (100 | 102, Some(value @ 1..=4)) | (104 | 105, Some(value @ 0..=2)) => value,
            _ => return Err(bad()),
        };
        let time = self.delay_time.unwrap_or(0).to_be_bytes();
        Ok([time[0], time[1], mode])
    }
    pub(in crate::protocol::dpt) fn decode(raw: [u8; 3], sub: u16) -> Result<Self> {
        let time = u16::from_be_bytes([raw[0], raw[1]]);
        let mode = if matches!(sub, 100 | 102) && raw[2] == 0 {
            None
        } else {
            Some(raw[2])
        };
        let value = Self {
            mode,
            delay_time: (time != 0).then_some(time),
        };
        value.encode(sub)?;
        Ok(value)
    }
}
impl Display for ModeNext {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        fn p<T: std::fmt::Display>(v: Option<T>) -> String {
            v.map_or_else(|| "none".into(), |x| x.to_string())
        }
        write!(f, "{},{}", p(self.mode), p(self.delay_time))
    }
}
impl std::str::FromStr for ModeNext {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        fn p<T: std::str::FromStr>(s: &str) -> Result<Option<T>> {
            if s.trim() == "none" {
                Ok(None)
            } else {
                Ok(Some(s.trim().parse().map_err(|_| bad())?))
            }
        }
        let (mode, delay) = s.split_once(',').ok_or_else(bad)?;
        Ok(Self {
            mode: p(mode)?,
            delay_time: p(delay)?,
        })
    }
}
macro_rules! mode {
    ($name:ident,$sub:literal,$number:literal) => {
        #[doc = concat!("Encoded KNX datapoint ", $number, ".")]
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name([u8; 3]);
        impl $name {
            ///
            /// # Errors
            ///
            /// Returns an error if the delay is zero or the mode is invalid for this datapoint subtype.
            pub fn try_new(value: ModeNext) -> Result<Self> {
                Ok(Self(value.encode($sub)?))
            }
            /// Return the datapoint value.
            #[must_use]
            pub fn value(&self) -> ModeNext {
                ModeNext::decode(self.0, $sub).expect("validated mode")
            }
        }
        impl TryFrom<ModeNext> for $name {
            type Error = crate::error::KnxError;

            fn try_from(value: ModeNext) -> Result<Self> {
                Self::try_new(value)
            }
        }
        impl DptValue for $name {
            const DPT_NUMBER: &'static str = $number;
            const BYTE_LENGTH: usize = 3;
            fn from_bytes(bytes: &[u8]) -> Result<Self> {
                let raw = bytes.try_into().map_err(|_| bad())?;
                ModeNext::decode(raw, $sub)?;
                Ok(Self(raw))
            }
            fn as_bytes(&self) -> &[u8] {
                &self.0
            }
            fn validate(&self) -> Result<()> {
                ModeNext::decode(self.0, $sub).map(|_| ())
            }
            fn value_range() -> RangeInclusive<f64> {
                0.0..=0.0
            }
        }
        impl WriteValue<$name> for ModeNext {
            fn resolve(self, _: DptType) -> Result<$name> {
                $name::try_new(self)
            }
        }
    };
}
mode!(DPTHVACModeNext, 100, "206.100");
mode!(DPTDHWModeNext, 102, "206.102");
mode!(DPTOccModeNext, 104, "206.104");
mode!(DPTBuildingModeNext, 105, "206.105");

/// Borrowed view of a DPT 206 payload interpreted using its subtype.
#[derive(Debug, Clone, Copy)]
pub struct ModeNextView<'payload> {
    pub(in crate::protocol::dpt) data: &'payload [u8],
    pub(in crate::protocol::dpt) subtype: u16,
}
impl<'payload> ModeNextView<'payload> {
    #[must_use]
    ///
    /// # Panics
    ///
    /// Panics if the stored bytes violate the validation invariant established at construction.
    pub fn value(&self) -> ModeNext {
        ModeNext::decode([self.data[0], self.data[1], self.data[2]], self.subtype)
            .expect("validated mode")
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.data
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::hvac::mode_next::ModeNext::decode(
        [bytes[0], bytes[1], bytes[2]],
        dpt.sub_or_zero(),
    )?;
    Ok(DptView::ModeNext(ModeNextView {
        data: bytes,
        subtype: dpt.sub_or_zero(),
    }))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::ModeNext(value) => Ok(value.encode(dpt.sub_or_zero())?.to_vec()),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::ModeNext)
}
