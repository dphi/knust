use super::dpt_payload::DptPayload;
use super::dpt_type::DptType;
use super::unit::Unit;
use super::view::DptView;
use crate::error::{ProtocolError, Result};
use crate::log_protocol;
use crate::logging::LogLevel;
use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
use crate::protocol::telegram::{Telegram, TelegramType};

/// A decoded group telegram whose value borrows the original payload.
#[derive(Debug)]
#[non_exhaustive]
pub struct DecodedTelegram<'data> {
    /// Individual address that sent the telegram.
    pub source: IndividualAddress,
    /// Destination group address.
    pub destination: RawGroupAddress,
    /// Service type recorded on the original telegram.
    pub telegram_type: TelegramType,
    /// Datapoint type used to decode the payload.
    pub dpt: DptType,
    /// Typed view into the original telegram payload.
    pub view: DptView<'data>,
    /// Optional group name supplied by the caller.
    pub group_name: Option<&'data str>,
}

impl<'data> DecodedTelegram<'data> {
    /// Borrow the original encoded datapoint payload.
    #[must_use]
    pub fn raw(&self) -> &'data [u8] {
        self.view.raw()
    }
    /// Convert numeric values to `f64`; returns `None` for other values.
    /// Large 64-bit integers can lose precision.
    #[must_use]
    pub fn numeric(&self) -> Option<f64> {
        self.view.as_f64()
    }
    /// Return the unit associated with the datapoint type, if one is defined.
    #[must_use]
    pub fn unit(&self) -> Option<Unit> {
        self.dpt.unit()
    }
    /// Format the value for display, including its unit where applicable.
    #[must_use]
    pub fn formatted(&self) -> String {
        let payload = DptPayload::from_view(self.view);
        payload.formatted(self.dpt.unit())
    }
    /// Copy the decoded value into an owned payload independent of the telegram.
    #[must_use]
    pub fn to_owned_payload(&self) -> DptPayload {
        DptPayload::from_view(self.view)
    }
    /// Whether this telegram carries a group-value write.
    #[must_use]
    pub fn is_write(&self) -> bool {
        self.telegram_type == TelegramType::GroupValueWrite
    }
    /// Whether this telegram carries a group-value response.
    #[must_use]
    pub fn is_response(&self) -> bool {
        self.telegram_type == TelegramType::GroupValueResponse
    }
    /// Whether this telegram carries a group-value read.
    #[must_use]
    pub fn is_read(&self) -> bool {
        self.telegram_type == TelegramType::GroupValueRead
    }
}

/// Decode a telegram given its DPT type.
///
/// # Errors
///
/// Returns [`ProtocolError::DptError`](crate::error::ProtocolError::DptError)
/// if `telegram.destination` is not a group address, or if the payload
/// doesn't match `dpt`'s expected encoding.
pub fn decode_telegram<'data>(
    telegram: &'data Telegram,
    dpt: DptType,
    group_name: Option<&'data str>,
) -> Result<DecodedTelegram<'data>> {
    let Address::Group(destination) = telegram.destination else {
        return Err(ProtocolError::DptError {
            dpt_type: dpt.number_str(),
            details: "telegram destination is not a group address".to_string(),
        }
        .into());
    };

    let view = match dpt.decode_ref(&telegram.payload) {
        Ok(v) => v,
        Err(e) => {
            log_protocol!(
                LogLevel::Warn,
                "DPT {} decode failed for telegram {} \u{2192} {}: {}",
                dpt.number_str(),
                telegram.source,
                destination,
                e,
            );
            return Err(e);
        }
    };

    log_protocol!(
        LogLevel::Debug,
        "\u{2190} {} {} \u{2192} {} '{}' [DPT {}] = {}",
        telegram.telegram_type,
        telegram.source,
        destination,
        group_name.unwrap_or("?"),
        dpt.number_str(),
        view.formatted(dpt),
    );

    Ok(DecodedTelegram {
        source: telegram.source,
        destination,
        telegram_type: telegram.telegram_type,
        dpt,
        view,
        group_name,
    })
}
