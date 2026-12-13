//! Who may connect to a tunneling server and which tunnel address each
//! client gets, decided by the application.

use crate::protocol::address::IndividualAddress;

/// The application's side of a [`TunnelServer`](super::TunnelServer).
///
/// The server handles KNXnet/IP and KNX IP Secure. It asks the application
/// for what is policy: the password of the user a secure client names, the
/// tunnel address a connecting client gets, and the tunnel slots to report
/// to clients. The server asks again for every client, so the application
/// may change its answers at any time.
pub trait TunnelAccess: Send + Sync {
    /// The plain password of `user_id`, or `None` when there is no such user.
    /// Only asked by servers that require KNX IP Secure.
    fn user_password(&self, user_id: u8) -> Option<String>;

    /// The tunnel address for a connecting client, or `None` to refuse it
    /// with "no more connections". `user_id` is the secure user the client
    /// authenticated as (`None` without security); `requested` is the address
    /// the client asked for, if any. The address counts as taken until
    /// [`Self::release_tunnel`] is called for it.
    fn assign_tunnel(
        &self,
        user_id: Option<u8>,
        requested: Option<IndividualAddress>,
    ) -> Option<IndividualAddress>;

    /// The client holding `address` disconnected or timed out.
    fn release_tunnel(&self, address: IndividualAddress);

    /// Every tunnel address with whether it is free, for search and
    /// description responses.
    fn tunnel_slots(&self) -> Vec<(IndividualAddress, bool)>;
}
