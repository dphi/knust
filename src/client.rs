//! The KNX/IP client: the [`Knx`] handle, its builder, callbacks, group
//! addresses and point-to-point device management.

mod builder;
pub mod callbacks;
#[cfg(feature = "dpt")]
mod group_address;
mod knx;
mod p2p;
#[cfg(feature = "dpt")]
mod switch;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod thread_safety_test;

pub use builder::{AutoReconnect, KnxBuilder};
pub use callbacks::{CallbackHandle, ConnectionState, EventHandler, OutgoingTelegrams};
#[cfg(feature = "dpt")]
pub use group_address::{
    ControlChanges, ControlSubscription, ControlUpdateSource, GroupAddress, GroupControl,
    GroupSubscription,
};
use knx::ReadCallbackGuard;
pub use knx::{ConnectionControlEvent, Knx};
pub use p2p::management::ScannedInterfaceObject;
pub use p2p::{
    P2pAcknowledgement, P2pConnection, P2pConnectionless, ProgrammingMode, ProgrammingResponders,
    WriteVerification,
};
#[cfg(feature = "dpt")]
pub use switch::{Switch, SwitchAutoOff, SwitchChanges, SwitchReadResponder};
