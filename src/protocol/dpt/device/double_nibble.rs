//! DPT 25.1000 busy and NAK repetitions.
use crate::error::{KnxError, ProtocolError, Result};
use crate::protocol::dpt::{DptPayload, DptView};
use crate::protocol::dpt::{DptType, DptValue, WriteValue};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Busy and NAK repetition counts for DPT 25.1000, each in `0..=3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DoubleNibble {
    /// The busy.
    pub busy: u8,

    /// The nak.
    pub nak: u8,
}

impl DoubleNibble {
    pub(in crate::protocol::dpt) fn encode(self) -> Result<u8> {
        if self.busy > 3 || self.nak > 3 {
            return Err(ProtocolError::DptError {
                dpt_type: "25.1000".into(),
                details: "Repetitions must be in 0..=3".into(),
            }
            .into());
        }
        Ok(self.busy << 4 | self.nak)
    }
    pub(in crate::protocol::dpt) fn decode(raw: u8) -> Result<Self> {
        let value = Self {
            busy: raw >> 4,
            nak: raw & 15,
        };
        value.encode()?;
        Ok(value)
    }
}

impl Display for DoubleNibble {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{}", self.busy, self.nak)
    }
}

impl std::str::FromStr for DoubleNibble {
    type Err = KnxError;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || ProtocolError::DptError {
            dpt_type: "25.1000".into(),
            details: "Expected busy,nak".into(),
        };
        let (busy, nak) = s.split_once(',').ok_or_else(bad)?;
        let value = Self {
            busy: busy.trim().parse().map_err(|_| bad())?,
            nak: nak.trim().parse().map_err(|_| bad())?,
        };
        value.encode()?;
        Ok(value)
    }
}

/// Encoded DPT 25.1000 repetition counts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DPTDoubleNibble([u8; 1]);
impl DPTDoubleNibble {
    ///
    /// # Errors
    ///
    /// Returns an error if either repetition count exceeds 3.
    pub fn try_new(value: DoubleNibble) -> Result<Self> {
        Ok(Self([value.encode()?]))
    }
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> DoubleNibble {
        DoubleNibble {
            busy: self.0[0] >> 4,
            nak: self.0[0] & 15,
        }
    }
}
impl TryFrom<DoubleNibble> for DPTDoubleNibble {
    type Error = KnxError;

    fn try_from(value: DoubleNibble) -> Result<Self> {
        Self::try_new(value)
    }
}

impl DptValue for DPTDoubleNibble {
    const DPT_NUMBER: &'static str = "25.1000";
    const BYTE_LENGTH: usize = 1;
    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let [raw] = bytes else {
            return Err(ProtocolError::DptError {
                dpt_type: "25.1000".into(),
                details: "Expected one byte".into(),
            }
            .into());
        };
        Self::try_new(DoubleNibble::decode(*raw)?)
    }
    fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    fn validate(&self) -> Result<()> {
        self.value().encode().map(|_| ())
    }
    fn value_range() -> RangeInclusive<f64> {
        0.0..=0.0
    }
}
impl WriteValue<DPTDoubleNibble> for DoubleNibble {
    fn resolve(self, _: DptType) -> Result<DPTDoubleNibble> {
        DPTDoubleNibble::try_new(self)
    }
}

/// Borrowed view of encoded DPT 25.1000 repetition counts.
#[derive(Debug, Clone, Copy)]
pub struct DoubleNibbleView<'payload>(pub(in crate::protocol::dpt) &'payload [u8]);
impl<'payload> DoubleNibbleView<'payload> {
    /// Return the datapoint value.
    #[must_use]
    pub fn value(&self) -> DoubleNibble {
        DoubleNibble {
            busy: self.0[0] >> 4,
            nak: self.0[0] & 15,
        }
    }
    /// Return the original encoded payload bytes.
    #[must_use]
    pub fn raw(&self) -> &'payload [u8] {
        self.0
    }
}

/// Decode the borrowed view for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn decode_ref(_dpt: DptType, bytes: &[u8]) -> Result<DptView<'_>> {
    crate::protocol::dpt::device::double_nibble::DoubleNibble::decode(bytes[0])?;
    Ok(DptView::DoubleNibble(DoubleNibbleView(bytes)))
}

/// Encode a payload for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn encode(dpt: DptType, payload: &DptPayload) -> Result<Vec<u8>> {
    match payload {
        DptPayload::DoubleNibble(value) => Ok(vec![value.encode()?]),
        _ => Err(crate::protocol::dpt::dpt_type::cannot_encode(dpt, payload)),
    }
}

/// Parse the text form for the main numbers owned by this module.
pub(in crate::protocol::dpt) fn parse(_dpt: DptType, s: &str) -> Result<DptPayload> {
    s.parse().map(DptPayload::DoubleNibble)
}

#[cfg(test)]
mod tests {
    use super::{DPTDoubleNibble, DoubleNibble};

    #[test]
    fn conversion_validates_repetition_counts() {
        let valid = DoubleNibble { busy: 2, nak: 3 };
        assert_eq!(
            DPTDoubleNibble::try_from(valid)
                .expect("DPTDoubleNibble::try_from(valid) should succeed")
                .value(),
            valid
        );
        assert!(DPTDoubleNibble::try_from(DoubleNibble { busy: 4, ..valid }).is_err());
    }
}
