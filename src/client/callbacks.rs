//! Event callback system for Knx library.
//!
//! This module provides a comprehensive callback system that allows users to register
//! event handlers for telegram reception and connection state changes.
//! The system is designed to be thread-safe, async-compatible, and memory-efficient.

use crate::protocol::Telegram;
use crate::protocol::address::{Address, RawGroupAddress};
#[cfg(test)]
use crate::protocol::address::{MainGroup, MiddleGroup};
use crate::protocol::telegram::Direction;
use async_trait::async_trait;
use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::RwLock;

/// Unique handle for registered callbacks
///
/// This handle is returned when registering a callback and can be used
/// to unregister the callback later. Each handle is guaranteed to be unique
/// within the lifetime of the `EventHandler`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CallbackHandle(u64);

impl CallbackHandle {
    /// Create a new callback handle with the given ID
    fn new(id: u64) -> Self {
        Self(id)
    }

    /// Get the internal ID of this handle
    #[must_use]
    pub fn id(&self) -> u64 {
        self.0
    }
}

impl Display for CallbackHandle {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "CallbackHandle({})", self.0)
    }
}

/// Controls whether a callback also receives locally sent telegrams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutgoingTelegrams {
    /// Notify the callback only for incoming telegrams.
    Exclude,
    /// Notify the callback for incoming and outgoing telegrams.
    Include,
}
/// Filtering system for telegram callbacks
///
/// `TelegramFilter` allows selective callback invocation based on various criteria.
/// This enables efficient callback processing by only invoking callbacks that
/// are interested in specific telegrams.
#[derive(Clone, Default)]
#[non_exhaustive]
pub enum TelegramFilter {
    /// Match specific group addresses
    GroupAddresses(Vec<RawGroupAddress>),

    /// Match a range of group addresses (inclusive)
    AddressRange(RawGroupAddress, RawGroupAddress),

    /// Custom filter function
    Custom(Arc<dyn Fn(&Telegram) -> bool + Send + Sync>),

    /// Match all telegrams (no filtering)
    #[default]
    All,
}

impl Debug for TelegramFilter {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            TelegramFilter::GroupAddresses(addresses) => {
                f.debug_tuple("GroupAddresses").field(addresses).finish()
            }
            TelegramFilter::AddressRange(start, end) => f
                .debug_tuple("AddressRange")
                .field(start)
                .field(end)
                .finish(),
            TelegramFilter::Custom(_) => f.debug_tuple("Custom").field(&"<function>").finish(),
            TelegramFilter::All => f.debug_tuple("All").finish(),
        }
    }
}

impl TelegramFilter {
    /// Check if this filter matches the given telegram
    #[must_use]
    pub fn matches(&self, telegram: &Telegram) -> bool {
        match self {
            TelegramFilter::GroupAddresses(addresses) => {
                if let Address::Group(group_addr) = telegram.destination {
                    addresses.contains(&group_addr)
                } else {
                    false
                }
            }
            TelegramFilter::AddressRange(start, end) => {
                if let Address::Group(group_addr) = telegram.destination {
                    group_addr.raw() >= start.raw() && group_addr.raw() <= end.raw()
                } else {
                    false
                }
            }
            TelegramFilter::Custom(filter_fn) => filter_fn(telegram),
            TelegramFilter::All => true,
        }
    }
}

/// Lifecycle state of a KNX connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectionState {
    /// Connection is disconnected
    Disconnected,
    /// Connection is in the process of connecting
    Connecting,
    /// Connection is established and operational
    Connected,
    /// Connection is in the process of disconnecting
    Disconnecting,
    /// Connection is in an error state
    Error,
}

impl Display for ConnectionState {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectionState::Disconnected => write!(f, "disconnected"),
            ConnectionState::Connecting => write!(f, "connecting"),
            ConnectionState::Connected => write!(f, "connected"),
            ConnectionState::Disconnecting => write!(f, "disconnecting"),
            ConnectionState::Error => write!(f, "error"),
        }
    }
}

/// An asynchronous handler for telegram events.
///
/// Implement this trait for asynchronous handlers. To register a synchronous
/// closure, use [`EventHandler::register_telegram_callback_sync`].
#[async_trait]
pub trait TelegramCallbackFn {
    /// Called when a telegram is received
    async fn call(&self, telegram: &Telegram);
}

/// An asynchronous handler for connection state changes.
///
/// Implement this trait for asynchronous handlers. To register a synchronous
/// closure, use [`EventHandler::register_connection_callback_sync`].
#[async_trait]
pub trait ConnectionCallbackFn {
    /// Called when the connection state changes
    async fn call(&self, state: ConnectionState);
}

struct SyncTelegramCb<F>(F);
struct SyncConnectionCb<F>(F);

#[async_trait]
impl<F: Fn(&Telegram) + Send + Sync> TelegramCallbackFn for SyncTelegramCb<F> {
    async fn call(&self, telegram: &Telegram) {
        (self.0)(telegram);
    }
}
#[async_trait]
impl<F: Fn(ConnectionState) + Send + Sync> ConnectionCallbackFn for SyncConnectionCb<F> {
    async fn call(&self, state: ConnectionState) {
        (self.0)(state);
    }
}

/// Internal storage entry for telegram callbacks
#[derive(Clone)]
struct TelegramCallbackEntry {
    id: CallbackHandle,
    callback: Arc<dyn TelegramCallbackFn + Send + Sync>,
    filter: TelegramFilter,
    include_outgoing: OutgoingTelegrams,
}

/// Internal storage entry for connection callbacks
#[derive(Clone)]
struct ConnectionCallbackEntry {
    id: CallbackHandle,
    callback: Arc<dyn ConnectionCallbackFn + Send + Sync>,
}

/// Central event handler managing all callback operations
///
/// The `EventHandler` is the core component of the callback system. It manages
/// registration, storage, and execution of all callback types. It is designed
/// to be thread-safe and can be shared across multiple async tasks.
///
/// # Example
///
/// ```rust,no_run
/// use knust::client::callbacks::{EventHandler, ConnectionState};
/// use std::sync::Arc;
///
/// #[tokio::main]
/// async fn main() {
///     let handler = Arc::new(EventHandler::new());
///     
///     // Register a connection state callback
///     let handle = handler.register_connection_callback_sync(|state| {
///         println!("Connection state changed to: {}", state);
///     }).await;
///     
///     // Notify of state change
///     handler.notify_connection_state_changed(ConnectionState::Connected).await;
///     
///     // Unregister the callback
///     handler.unregister_connection_callback(handle).await;
/// }
/// ```
pub struct EventHandler {
    /// Storage for telegram callbacks
    telegram_callbacks: Arc<RwLock<Arc<Vec<TelegramCallbackEntry>>>>,

    /// Storage for connection callbacks
    connection_callbacks: Arc<RwLock<Arc<Vec<ConnectionCallbackEntry>>>>,

    /// Atomic counter for generating unique callback handles
    next_id: Arc<AtomicU64>,
}

impl Debug for EventHandler {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventHandler").finish_non_exhaustive()
    }
}

impl EventHandler {
    /// Create a new `EventHandler` instance
    #[must_use]
    pub fn new() -> Self {
        Self {
            telegram_callbacks: Arc::new(RwLock::new(Arc::new(Vec::new()))),
            connection_callbacks: Arc::new(RwLock::new(Arc::new(Vec::new()))),
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Generate a unique callback handle
    fn generate_handle(&self) -> CallbackHandle {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        CallbackHandle::new(id)
    }

    /// Register a callback for all incoming telegrams.
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback<F>(&self, callback: F) -> CallbackHandle
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        self.register_telegram_callback_filtered(
            callback,
            TelegramFilter::All,
            OutgoingTelegrams::Exclude,
        )
        .await
    }

    /// Register a telegram callback with filtering
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    /// * `filter` - Filter to limit callback scope
    /// * `include_outgoing` - Whether outgoing telegrams reach the callback
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback_filtered<F>(
        &self,
        callback: F,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    ) -> CallbackHandle
    where
        F: TelegramCallbackFn + Send + Sync + 'static,
    {
        let handle = self.generate_handle();
        let entry = TelegramCallbackEntry {
            id: handle,
            callback: Arc::new(callback),
            filter,
            include_outgoing,
        };

        let mut callbacks = self.telegram_callbacks.write().await;
        Arc::make_mut(&mut callbacks).push(entry);

        handle
    }

    /// Register a sync telegram callback
    ///
    /// # Arguments
    /// * `callback` - The sync callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback_sync<F>(&self, callback: F) -> CallbackHandle
    where
        F: Fn(&Telegram) + Send + Sync + 'static,
    {
        self.register_telegram_callback_filtered(
            SyncTelegramCb(callback),
            TelegramFilter::All,
            OutgoingTelegrams::Exclude,
        )
        .await
    }

    /// Register a sync telegram callback with filtering
    ///
    /// # Arguments
    /// * `callback` - The sync callback function to register
    /// * `filter` - Filter to limit callback scope
    /// * `include_outgoing` - Whether outgoing telegrams reach the callback
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback_sync_filtered<F>(
        &self,
        callback: F,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    ) -> CallbackHandle
    where
        F: Fn(&Telegram) + Send + Sync + 'static,
    {
        self.register_telegram_callback_filtered(SyncTelegramCb(callback), filter, include_outgoing)
            .await
    }

    /// Register a connection state callback from a sync closure
    ///
    /// # Arguments
    /// * `callback` - The sync callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_connection_callback_sync<F>(&self, callback: F) -> CallbackHandle
    where
        F: Fn(ConnectionState) + Send + Sync + 'static,
    {
        self.register_connection_callback(SyncConnectionCb(callback))
            .await
    }

    /// Register a connection callback (convenience method that accepts both sync and async)
    ///
    /// # Arguments
    /// * `callback` - The callback function to register
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_connection_callback<F>(&self, callback: F) -> CallbackHandle
    where
        F: ConnectionCallbackFn + Send + Sync + 'static,
    {
        let handle = self.generate_handle();
        let entry = ConnectionCallbackEntry {
            id: handle,
            callback: Arc::new(callback),
        };

        let mut callbacks = self.connection_callbacks.write().await;
        Arc::make_mut(&mut callbacks).push(entry);

        handle
    }

    /// Unregister a telegram callback
    ///
    /// # Arguments
    /// * `handle` - The handle returned when the callback was registered
    ///
    /// # Returns
    /// `true` if the callback was found and removed, `false` otherwise
    pub async fn unregister_telegram_callback(&self, handle: CallbackHandle) -> bool {
        let mut callbacks = self.telegram_callbacks.write().await;
        if let Some(pos) = callbacks.iter().position(|entry| entry.id == handle) {
            Arc::make_mut(&mut callbacks).remove(pos);
            true
        } else {
            false
        }
    }

    /// Unregister a connection callback
    ///
    /// # Arguments
    /// * `handle` - The handle returned when the callback was registered
    ///
    /// # Returns
    /// `true` if the callback was found and removed, `false` otherwise
    pub async fn unregister_connection_callback(&self, handle: CallbackHandle) -> bool {
        let mut callbacks = self.connection_callbacks.write().await;
        if let Some(pos) = callbacks.iter().position(|entry| entry.id == handle) {
            Arc::make_mut(&mut callbacks).remove(pos);
            true
        } else {
            false
        }
    }

    /// Unregister any callback by its handle
    ///
    /// This is a convenience method that attempts to unregister the callback
    /// from all callback types.
    ///
    /// # Arguments
    /// * `handle` - The handle returned when the callback was registered
    ///
    /// # Returns
    /// `true` if the callback was found and removed, `false` otherwise
    pub async fn unregister_callback(&self, handle: CallbackHandle) -> bool {
        // Try to unregister from each callback type
        let telegram_removed = self.unregister_telegram_callback(handle).await;
        let connection_removed = self.unregister_connection_callback(handle).await;

        telegram_removed || connection_removed
    }

    /// Register a telegram callback from a boxed trait object
    ///
    /// This method is used internally by the builder to register stored callbacks.
    ///
    /// # Arguments
    /// * `callback` - The boxed callback trait object
    /// * `filter` - Filter to limit callback scope
    /// * `include_outgoing` - Whether outgoing telegrams reach the callback
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_telegram_callback_boxed(
        &self,
        callback: Box<dyn TelegramCallbackFn + Send + Sync>,
        filter: TelegramFilter,
        include_outgoing: OutgoingTelegrams,
    ) -> CallbackHandle {
        let handle = self.generate_handle();
        let entry = TelegramCallbackEntry {
            id: handle,
            callback: Arc::from(callback),
            filter,
            include_outgoing,
        };

        let mut callbacks = self.telegram_callbacks.write().await;
        Arc::make_mut(&mut callbacks).push(entry);

        handle
    }

    /// Register a connection callback from a boxed trait object
    ///
    /// This method is used internally by the builder to register stored callbacks.
    ///
    /// # Arguments
    /// * `callback` - The boxed callback trait object
    ///
    /// # Returns
    /// A unique handle that can be used to unregister the callback
    pub async fn register_connection_callback_boxed(
        &self,
        callback: Box<dyn ConnectionCallbackFn + Send + Sync>,
    ) -> CallbackHandle {
        let handle = self.generate_handle();
        let entry = ConnectionCallbackEntry {
            id: handle,
            callback: Arc::from(callback),
        };

        let mut callbacks = self.connection_callbacks.write().await;
        Arc::make_mut(&mut callbacks).push(entry);

        handle
    }

    /// Notify all registered telegram callbacks
    ///
    /// This method is called internally when a telegram is received.
    /// It invokes all registered telegram callbacks that match the telegram's
    /// filter criteria, in registration order. Registry changes take effect
    /// on the next notification. Failed callbacks are logged
    /// but don't prevent other callbacks from executing.
    ///
    /// # Arguments
    /// * `telegram` - The received telegram
    pub async fn notify_telegram_received(&self, telegram: &Telegram) {
        let callbacks = self.telegram_callbacks.read().await.clone();

        for entry in callbacks.iter() {
            // Check if we should skip outgoing telegrams
            if entry.include_outgoing == OutgoingTelegrams::Exclude
                && telegram.direction == Direction::Outgoing
            {
                continue;
            }

            // Check if the filter matches
            if !entry.filter.matches(telegram) {
                continue;
            }

            // Execute callback and handle any errors
            match tokio::time::timeout(
                Duration::from_millis(50), // Reduced timeout for faster tests
                entry.callback.call(telegram),
            )
            .await
            {
                Ok(()) => {
                    // Callback executed successfully
                    log::debug!("Telegram callback {} executed successfully", entry.id);
                }
                Err(_) => {
                    // Log timeout but continue with other callbacks
                    log::warn!(
                        "Telegram callback {} timed out after 50ms for telegram from {} to {}",
                        entry.id,
                        telegram.source,
                        telegram.destination
                    );
                }
            }
        }
    }

    /// Notify all registered connection callbacks
    ///
    /// This method is called internally when the connection state changes.
    /// It invokes a snapshot of the registered callbacks in registration order.
    ///
    /// # Arguments
    /// * `state` - The new connection state
    pub async fn notify_connection_state_changed(&self, state: ConnectionState) {
        let callbacks = self.connection_callbacks.read().await.clone();

        for entry in callbacks.iter() {
            // Execute callback and handle any errors
            if (tokio::time::timeout(Duration::from_secs(5), entry.callback.call(state)).await)
                .is_err()
            {
                // Log timeout but continue with other callbacks
                log::warn!("Connection callback {} timed out", entry.id);
            }
        }
    }

    /// Get the number of registered telegram callbacks
    #[must_use]
    pub async fn telegram_callback_count(&self) -> usize {
        self.telegram_callbacks.read().await.len()
    }

    /// Get the number of registered connection callbacks
    #[must_use]
    pub async fn connection_callback_count(&self) -> usize {
        self.connection_callbacks.read().await.len()
    }

    /// Get the total number of registered callbacks
    #[must_use]
    pub async fn total_callback_count(&self) -> usize {
        let telegram_count = self.telegram_callback_count().await;
        let connection_count = self.connection_callback_count().await;

        telegram_count + connection_count
    }

    /// Clear all registered callbacks
    ///
    /// This method removes all registered callbacks of all types.
    /// It's primarily useful for testing and cleanup scenarios.
    pub async fn clear_all_callbacks(&self) {
        let mut telegram_callbacks = self.telegram_callbacks.write().await;
        let mut connection_callbacks = self.connection_callbacks.write().await;

        *telegram_callbacks = Arc::new(Vec::new());
        *connection_callbacks = Arc::new(Vec::new());
    }
}

impl Default for EventHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
