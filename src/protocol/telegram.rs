//! KNX telegram representation and handling.

use super::apci::{GroupValueKind, GroupValueServiceRef};
use super::{CemiFrame, PayloadEncoding, TpciFrame};
use crate::error::{ProtocolError, Result};
use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
#[cfg(feature = "dpt")]
use crate::protocol::dpt::{DptValue, WriteValue};
use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::time::{Duration, SystemTime};

/// Classification of a decoded group or individual telegram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TelegramType {
    /// `A_GroupValue_Read` — requesting current value (no payload)
    GroupValueRead,
    /// `A_GroupValue_Response` — response to a read request
    GroupValueResponse,
    /// `A_GroupValue_Write` — writing/commanding a new value
    GroupValueWrite,
    /// Individual-address APDU; payload includes the APCI service bytes.
    IndividualData,
    /// Individual-address TPCI control frame (connect, disconnect, ACK or NAK).
    IndividualControl,
}

impl Display for TelegramType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GroupValueRead => write!(f, "GroupValueRead"),
            Self::GroupValueResponse => write!(f, "GroupValueResponse"),
            Self::GroupValueWrite => write!(f, "GroupValueWrite"),
            Self::IndividualData => write!(f, "IndividualData"),
            Self::IndividualControl => write!(f, "IndividualControl"),
        }
    }
}

/// KNX telegram structure
#[derive(Debug, Clone)]
pub struct Telegram {
    /// Source individual address
    pub source: IndividualAddress,

    /// Destination address (group or individual)
    pub destination: Address,

    /// Telegram payload data
    pub payload: Vec<u8>,

    /// Whether a one-byte payload uses the six APCI data bits (DPT 1–3).
    /// Set to false for octet payloads, including DPT 4 and DPT 5.
    pub compact_payload: bool,

    /// Raw transport-layer control byte; normally zero for group and unconnected data.
    pub tpci: u8,

    /// Message priority
    pub priority: Priority,

    /// Telegram direction (incoming/outgoing)
    pub direction: Direction,

    /// APCI service type
    pub telegram_type: TelegramType,

    /// Timestamp when telegram was created/received
    pub timestamp: SystemTime,
}

impl Telegram {
    /// Build an outgoing `GroupValueRead` for `destination`.
    ///
    /// `source` is left as [`IndividualAddress::default`] (`0.0.0`) —
    /// sending this via
    /// [`Knx::send_telegram`](crate::client::Knx::send_telegram) fills
    /// it in with the bus's own configured individual address, so callers
    /// never need to know or pass it themselves.
    #[must_use]
    pub fn group_read(destination: RawGroupAddress) -> Self {
        Self {
            source: IndividualAddress::default(),
            destination: Address::Group(destination),
            payload: Vec::new(),
            priority: Priority::Normal,
            direction: Direction::Outgoing,
            telegram_type: TelegramType::GroupValueRead,
            compact_payload: true,
            tpci: 0,
            timestamp: SystemTime::now(),
        }
    }

    /// Build an outgoing `GroupValueWrite` for `destination` carrying
    /// `payload`. `source` is filled in the same way as [`Self::group_read`].
    ///
    /// Raw writes retain compact encoding for single-byte payloads. Set
    /// [`Self::compact_payload`] to false for an octet DPT, or use
    /// `Telegram::group_write_value` with the `dpt` feature for automatic selection.
    #[must_use]
    pub fn group_write(destination: RawGroupAddress, payload: Vec<u8>) -> Self {
        Self {
            source: IndividualAddress::default(),
            destination: Address::Group(destination),
            payload,
            priority: Priority::Normal,
            direction: Direction::Outgoing,
            telegram_type: TelegramType::GroupValueWrite,
            compact_payload: true,
            tpci: 0,
            timestamp: SystemTime::now(),
        }
    }

    pub(crate) fn from_cemi_frame(frame: CemiFrame) -> Result<Self> {
        let individual = matches!(frame.dest_addr, Address::Individual(_));
        let tpci = TpciFrame::decode(frame.tpci);
        let individual_data = individual
            && matches!(
                tpci,
                TpciFrame::DataUnconnected | TpciFrame::DataConnected { .. }
            );
        let individual_control = individual
            && matches!(
                tpci,
                TpciFrame::Connect
                    | TpciFrame::Disconnect
                    | TpciFrame::Ack { .. }
                    | TpciFrame::Nak { .. }
            );
        if (individual_data && frame.apci_data.is_empty())
            || (individual_control && !frame.apci_data.is_empty())
            || (individual && !individual_data && !individual_control)
        {
            return Err(ProtocolError::InvalidFrame {
                details: "Unsupported or malformed individual-address frame".to_owned(),
            }
            .into());
        }

        let mut payload = frame.apci_data;
        let compact_payload = payload.len() == 1;
        let telegram_type = if individual_data {
            TelegramType::IndividualData
        } else if individual_control {
            TelegramType::IndividualControl
        } else {
            match GroupValueKind::decode(frame.tpci, &payload) {
                Ok(GroupValueKind::Read) => TelegramType::GroupValueRead,
                Ok(kind) => {
                    // Strip the service bits or octet in the frame's own buffer.
                    if compact_payload {
                        payload[0] &= 0x3F;
                    } else {
                        payload.remove(0);
                    }
                    if matches!(kind, GroupValueKind::Response) {
                        TelegramType::GroupValueResponse
                    } else {
                        TelegramType::GroupValueWrite
                    }
                }
                // Preserve the raw APDU for unrecognized group services.
                Err(_) => TelegramType::GroupValueWrite,
            }
        };
        Ok(Self {
            source: frame.source_addr,
            destination: frame.dest_addr,
            payload,
            priority: frame.control_field.priority,
            direction: Direction::Incoming,
            telegram_type,
            compact_payload,
            tpci: frame.tpci,
            timestamp: SystemTime::now(),
        })
    }

    /// Encode the raw individual APDU or a group-value service with its payload format.
    pub(crate) fn encode_apdu(&self) -> Vec<u8> {
        if matches!(
            self.telegram_type,
            TelegramType::IndividualData | TelegramType::IndividualControl
        ) {
            return self.payload.clone();
        }
        let service = match self.telegram_type {
            TelegramType::GroupValueRead => GroupValueServiceRef::Read,
            TelegramType::GroupValueResponse => GroupValueServiceRef::Response(&self.payload),
            TelegramType::GroupValueWrite => GroupValueServiceRef::Write(&self.payload),
            TelegramType::IndividualData | TelegramType::IndividualControl => {
                unreachable!("handled above")
            }
        };
        let encoding = if self.compact_payload {
            PayloadEncoding::Compact
        } else {
            PayloadEncoding::Separate
        };
        service.encode(encoding)
    }

    /// Build an outgoing connectionless APDU for an individual address.
    /// The payload contains the complete APCI and service data.
    #[must_use]
    pub fn individual_data(destination: IndividualAddress, apdu: Vec<u8>) -> Self {
        Self {
            source: IndividualAddress::default(),
            destination: Address::Individual(destination),
            payload: apdu,
            priority: Priority::Normal,
            direction: Direction::Outgoing,
            telegram_type: TelegramType::IndividualData,
            compact_payload: false,
            tpci: 0,
            timestamp: SystemTime::now(),
        }
    }

    /// Build a telegram as if it arrived from `source` on the bus — for
    /// simulating incoming traffic (tests, mocks) or representing an
    /// already-decoded frame. `telegram_type` says which APCI service it is
    /// (`GroupValueRead`/`GroupValueWrite`/`GroupValueResponse`); unlike
    /// [`Self::group_read`]/[`Self::group_write`], it isn't inferred,
    /// because a real incoming telegram's type isn't ours to choose.
    #[must_use]
    pub fn received(
        source: IndividualAddress,
        destination: RawGroupAddress,
        telegram_type: TelegramType,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            source,
            destination: Address::Group(destination),
            payload,
            priority: Priority::Normal,
            direction: Direction::Incoming,
            telegram_type,
            compact_payload: true,
            tpci: 0,
            timestamp: SystemTime::now(),
        }
    }

    /// Check if this is a group telegram
    #[must_use]
    pub fn is_group_telegram(&self) -> bool {
        matches!(self.destination, Address::Group(_))
    }

    /// Check if this is an individual telegram
    #[must_use]
    pub fn is_individual_telegram(&self) -> bool {
        matches!(self.destination, Address::Individual(_))
    }

    /// Get the payload length
    #[must_use]
    pub fn payload_len(&self) -> usize {
        self.payload.len()
    }

    /// Check if the telegram is empty (no payload)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.payload.is_empty()
    }

    /// Whether `timestamp` is older than `max_age`.
    ///
    /// A clock error (`timestamp` somehow in the future) counts as stale
    /// too — if the age can't be determined, "too old to trust" is the
    /// safer assumption. Useful for e.g. a read-responder that must not
    /// answer a `GroupValueRead` it picked up long after it actually
    /// arrived (queue backlog, a slow callback ahead of it, ...) — the
    /// requester may well have already given up waiting.
    #[must_use]
    pub fn is_older_than(&self, max_age: Duration) -> bool {
        match self.timestamp.elapsed() {
            Ok(elapsed) => elapsed > max_age,
            Err(_) => true,
        }
    }
}

#[cfg(feature = "dpt")]
impl Telegram {
    /// Build an outgoing `GroupValueWrite` for `destination` from a
    /// [`DptValue`] instead of an
    /// already-encoded byte payload — accepts `T` itself, its plain inner
    /// value (`true` for a
    /// [`dpt_alias`](crate::dpt_alias)-generated switch DPT, etc.), or a
    /// human string (`"on"`); see
    /// [`WriteValue`]. This is the same
    /// resolve/validate/encode [`Knx::group_address`](crate::client::Knx::group_address)'s
    /// typed `write` uses — reach for this directly when you want that
    /// ergonomics without registering the address first.
    ///
    /// # Errors
    ///
    /// Returns an error if `T::DPT_NUMBER` has no registered runtime
    /// [`DptType`](crate::protocol::dpt::DptType), the input cannot be resolved,
    /// or the resolved value fails validation or encoding.
    pub fn group_write_value<T: DptValue>(
        destination: RawGroupAddress,
        value: impl WriteValue<T>,
    ) -> Result<Self> {
        let dpt = T::dpt_type()?;
        let value: T = value.resolve(dpt)?;
        value.validate()?;
        let mut telegram = Self::group_write(destination, value.encode()?);
        telegram.compact_payload = matches!(dpt.main(), 1..=3);
        Ok(telegram)
    }

    /// Build an outgoing `GroupValueResponse` for `destination` from a
    /// [`DptValue`] — same value-shape
    /// ergonomics as [`Self::group_write_value`], for answering a
    /// `GroupValueRead` with the address's current value.
    ///
    /// Only ever call this with a value you actually have — a response
    /// carrying a stale default (e.g. `0.0` because no real reading was
    /// taken yet) tells the bus something false. Silently not answering is
    /// always safer than answering wrong.
    ///
    /// # Errors
    ///
    /// Same as [`Self::group_write_value`].
    pub fn group_response_value<T: DptValue>(
        destination: RawGroupAddress,
        value: impl WriteValue<T>,
    ) -> Result<Self> {
        let mut telegram = Self::group_write_value(destination, value)?;
        telegram.telegram_type = TelegramType::GroupValueResponse;
        Ok(telegram)
    }
}

/// Telegram priority levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Priority {
    /// System priority (highest)
    System = 0,

    /// Normal priority
    #[default]
    Normal = 1,

    /// Urgent priority
    Urgent = 2,

    /// Low priority (lowest)
    Low = 3,
}

impl PartialOrd for Priority {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Priority {
    fn cmp(&self, other: &Self) -> Ordering {
        // Lower numeric values have higher priority
        // System (0) > Urgent (2) > Normal (1) > Low (3)
        let self_priority = match self {
            Priority::System => 0,
            Priority::Urgent => 1,
            Priority::Normal => 2,
            Priority::Low => 3,
        };

        let other_priority = match other {
            Priority::System => 0,
            Priority::Urgent => 1,
            Priority::Normal => 2,
            Priority::Low => 3,
        };

        self_priority.cmp(&other_priority)
    }
}

impl Priority {
    /// Decode the two low priority bits, ignoring the other bits of `value`.
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        match value & 0x03 {
            0 => Priority::System,
            2 => Priority::Urgent,
            3 => Priority::Low,
            _ => Priority::Normal,
        }
    }

    /// Convert to u8 value
    #[must_use]
    pub fn to_u8(self) -> u8 {
        self as u8
    }
}

impl From<Priority> for u8 {
    fn from(value: Priority) -> Self {
        value.to_u8()
    }
}

/// Telegram direction
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Incoming telegram (received from network)
    Incoming,

    /// Outgoing telegram (sent to network)
    Outgoing,
}

impl Display for Direction {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Direction::Incoming => write!(f, "incoming"),
            Direction::Outgoing => write!(f, "outgoing"),
        }
    }
}

#[cfg(test)]
mod staleness_tests {
    use super::*;
    use crate::protocol::address::{MainGroup, MiddleGroup, RawGroupAddress};
    use crate::protocol::{GroupValueService, MessageCode};

    #[test]
    fn priority_byte_conversion_preserves_wire_values() {
        for priority in [
            Priority::System,
            Priority::Normal,
            Priority::Urgent,
            Priority::Low,
        ] {
            let byte = u8::from(priority);
            assert_eq!(Priority::from_u8(byte), priority);
            assert_eq!(Priority::from_u8(byte | 0xfc), priority);
        }
    }

    fn ga() -> RawGroupAddress {
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3)
    }

    #[test]
    fn incoming_telegrams_reuse_frame_storage_and_preserve_wire_format() {
        let source = IndividualAddress::new(1, 2, 3);
        let group = Address::Group(ga());
        for (destination, data, kind, expected) in [
            (group, vec![0], TelegramType::GroupValueRead, vec![0]),
            (group, vec![0x81], TelegramType::GroupValueWrite, vec![1]),
            (group, vec![0x42], TelegramType::GroupValueResponse, vec![2]),
            (group, vec![0x80, 1], TelegramType::GroupValueWrite, vec![1]),
            (
                group,
                vec![0x40, 1, 2],
                TelegramType::GroupValueResponse,
                vec![1, 2],
            ),
            (
                group,
                vec![0x81, 2],
                TelegramType::GroupValueWrite,
                vec![0x81, 2],
            ),
            (
                Address::Individual(source),
                vec![0x80, 1],
                TelegramType::IndividualData,
                vec![0x80, 1],
            ),
        ] {
            let compact = data.len() == 1;
            let storage = data.as_ptr();
            let frame = CemiFrame::new(MessageCode::LDataInd, source, destination, data);
            let telegram = Telegram::from_cemi_frame(frame).expect("valid frame");
            assert_eq!(telegram.telegram_type, kind);
            assert_eq!(telegram.compact_payload, compact);
            assert_eq!(telegram.payload, expected);
            assert_eq!(telegram.payload.as_ptr(), storage);
        }
    }

    #[test]
    fn group_apdu_encoding_matches_owned_service() {
        for payload in [vec![], vec![0x21], vec![0x12, 0x34]] {
            for encoding in [PayloadEncoding::Compact, PayloadEncoding::Separate] {
                for telegram_type in [
                    TelegramType::GroupValueRead,
                    TelegramType::GroupValueResponse,
                    TelegramType::GroupValueWrite,
                ] {
                    let mut telegram = Telegram::group_write(ga(), payload.clone());
                    telegram.telegram_type = telegram_type;
                    telegram.compact_payload = encoding == PayloadEncoding::Compact;
                    let service = match telegram_type {
                        TelegramType::GroupValueRead => GroupValueService::Read,
                        TelegramType::GroupValueResponse => {
                            GroupValueService::Response(payload.clone())
                        }
                        TelegramType::GroupValueWrite => GroupValueService::Write(payload.clone()),
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        telegram.encode_apdu(),
                        service.encode_with_payload_encoding(encoding)
                    );
                }
            }
        }
    }

    #[test]
    fn is_older_than_false_for_a_fresh_telegram() {
        let telegram = Telegram::group_read(ga());
        assert!(!telegram.is_older_than(Duration::from_secs(60)));
    }

    #[test]
    fn is_older_than_true_once_max_age_elapses() {
        let mut telegram = Telegram::group_read(ga());
        telegram.timestamp -= Duration::from_millis(50);
        assert!(telegram.is_older_than(Duration::from_millis(10)));
        assert!(!telegram.is_older_than(Duration::from_secs(60)));
    }

    #[test]
    fn is_older_than_true_on_clock_error() {
        let mut telegram = Telegram::group_read(ga());
        // A timestamp in the future (clock skew, VM pause, ...) can't have
        // its age computed — must be treated as stale, not fresh.
        telegram.timestamp += Duration::from_secs(60);
        assert!(telegram.is_older_than(Duration::from_secs(1)));
    }
}

#[cfg(all(test, feature = "dpt"))]
mod value_tests {
    use super::*;
    use crate::protocol::address::{MainGroup, MiddleGroup, RawGroupAddress};
    use crate::protocol::dpt::DPTSwitch;

    fn ga() -> RawGroupAddress {
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3)
    }

    #[test]
    fn individual_data_keeps_the_complete_apdu() {
        let destination = IndividualAddress::new(1, 2, 3);
        let apdu = vec![0x02, 0xC8, 1, 2, 0x42];
        let telegram = Telegram::individual_data(destination, apdu.clone());
        assert_eq!(telegram.destination, Address::Individual(destination));
        assert_eq!(telegram.telegram_type, TelegramType::IndividualData);
        assert_eq!(telegram.encode_apdu(), apdu);
        assert!(telegram.is_individual_telegram());
        assert!(!telegram.is_group_telegram());
    }

    #[test]
    fn group_write_value_accepts_bool_and_string_and_matches_typed_encode() {
        let from_bool = Telegram::group_write_value::<DPTSwitch>(ga(), true)
            .expect("Telegram::group_write_value::<DPTSwitch>(ga(), ... should succeed");
        assert_eq!(from_bool.telegram_type, TelegramType::GroupValueWrite);
        assert_eq!(from_bool.direction, Direction::Outgoing);
        assert_eq!(from_bool.payload, vec![0x01]);

        let from_str = Telegram::group_write_value::<DPTSwitch>(ga(), "on")
            .expect("Telegram::group_write_value::<DPTSwitch>(ga(), ... should succeed");
        assert_eq!(from_str.payload, vec![0x01]);

        let off = Telegram::group_write_value::<DPTSwitch>(ga(), false)
            .expect("Telegram::group_write_value::<DPTSwitch>(ga(), ... should succeed");
        assert_eq!(off.payload, vec![0x00]);
    }

    #[test]
    fn group_write_value_rejects_unparseable_string() {
        assert!(Telegram::group_write_value::<DPTSwitch>(ga(), "banana").is_err());
    }

    #[test]
    fn group_response_value_is_a_response_not_a_write() {
        let response = Telegram::group_response_value::<DPTSwitch>(ga(), true)
            .expect("Telegram::group_response_value::<DPTSwitch>(ga(... should succeed");
        assert_eq!(response.telegram_type, TelegramType::GroupValueResponse);
        assert_eq!(response.direction, Direction::Outgoing);
        assert_eq!(response.payload, vec![0x01]);
        assert_eq!(response.destination, Address::Group(ga()));
    }
}
