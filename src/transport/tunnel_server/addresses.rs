//! The individual addresses a tunneling server uses.

use crate::protocol::address::IndividualAddress;

/// The two KNX individual addresses of a tunneling server.
///
/// A KNX IP interface has its own device address and gives each client a
/// tunnel address. Clients find the server's credentials in a keyring by
/// the device address it reports, so the two must match what the keyring
/// says. A single [`IndividualAddress`] converts into a pair with both set
/// to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TunnelAddresses {
    /// The server's own address, reported in search and description responses.
    pub device: IndividualAddress,
    /// The address every connecting client is assigned.
    pub tunnel: IndividualAddress,
}

impl TunnelAddresses {
    /// A server at `device` that gives clients `tunnel`.
    #[must_use]
    pub fn new(device: IndividualAddress, tunnel: IndividualAddress) -> Self {
        Self { device, tunnel }
    }
}

impl From<IndividualAddress> for TunnelAddresses {
    fn from(address: IndividualAddress) -> Self {
        Self::new(address, address)
    }
}
