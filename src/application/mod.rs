//! Application layer providing the main Knx library interface.
//!
//! This module contains the main Knx struct that serves as the primary
//! entry point for the library, managing connections and telegram
//! processing, and providing a high-level API for KNX/IP communication.

pub mod callbacks;
mod knx;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod thread_safety_test;

pub use callbacks::{CallbackHandle, ConnectionState, EventHandler, OutgoingTelegrams};
#[cfg(feature = "dpt")]
pub use knx::group_address::{GroupAddress, GroupSubscription};
pub use knx::{
    ConnectionControlEvent, Knx, KnxBuilder, P2pAcknowledgement, P2pConnection, P2pConnectionless,
    ProgrammingMode, ProgrammingResponders, ScannedInterfaceObject, WriteVerification,
};
