//! Main KNX application interface.

mod client;
#[cfg(feature = "dpt")]
pub(super) mod group_address;
mod knx_builder;
mod p2p;
#[path = "knx/p2p/management.rs"]
mod p2p_management;

use client::ReadCallbackGuard;
pub use client::{ConnectionControlEvent, Knx};
pub use knx_builder::KnxBuilder;
pub use p2p::{
    P2pAcknowledgement, P2pConnection, P2pConnectionless, ProgrammingMode, ProgrammingResponders,
    WriteVerification,
};
pub use p2p_management::ScannedInterfaceObject;
