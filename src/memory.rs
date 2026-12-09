//! Memory management and performance optimization utilities.

use crate::log_application;
use crate::logging::{Component, LogLevel, Timer};
use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

/// Memory usage statistics and monitoring
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct MemoryStats {
    /// Current memory usage in bytes (estimated)
    pub current_usage: u64,

    /// Peak memory usage in bytes
    pub peak_usage: u64,

    /// Number of active connections
    pub active_connections: usize,

    /// Number of cached telegrams
    pub cached_telegrams: usize,

    /// Number of registered devices
    pub registered_devices: usize,

    /// Memory usage by component
    pub component_usage: ComponentMemoryUsage,
}

/// Memory usage breakdown by component
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ComponentMemoryUsage {
    /// Transport layer memory usage
    pub transport: u64,

    /// Protocol layer memory usage
    pub protocol: u64,

    /// Device layer memory usage
    pub device: u64,

    /// Application layer memory usage
    pub application: u64,

    /// Security layer memory usage
    pub security: u64,
}

/// Memory monitor for tracking and limiting memory usage
#[derive(Debug)]
pub struct MemoryMonitor {
    /// Current estimated memory usage
    current_usage: AtomicU64,

    /// Peak memory usage
    peak_usage: AtomicU64,

    /// Memory usage limit in bytes
    memory_limit: u64,

    /// Component-specific usage tracking
    component_usage: Arc<RwLock<ComponentMemoryUsage>>,

    /// Last cleanup time
    last_cleanup: Arc<RwLock<Instant>>,
}

// Roll back the total when allocation fails or is cancelled before accounting completes.
struct PendingAllocation<'monitor> {
    current_usage: &'monitor AtomicU64,
    size: u64,
    committed: bool,
}

impl Drop for PendingAllocation<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.current_usage.fetch_sub(self.size, Ordering::SeqCst);
        }
    }
}

impl MemoryMonitor {
    /// Create a memory monitor with the specified limit in mebibytes.
    ///
    /// A zero limit permits no allocated bytes.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::InvalidLimit`] if the limit cannot be represented in bytes.
    pub fn try_new(memory_limit_mb: u64) -> Result<Self, MemoryError> {
        let memory_limit = memory_limit_mb
            .checked_mul(1024 * 1024)
            .ok_or(MemoryError::InvalidLimit { memory_limit_mb })?;

        log_application!(
            LogLevel::Info,
            "Initializing memory monitor with limit: {} MB",
            memory_limit_mb
        );

        Ok(Self {
            current_usage: AtomicU64::new(0),
            peak_usage: AtomicU64::new(0),
            memory_limit,
            component_usage: Arc::new(RwLock::new(ComponentMemoryUsage::default())),
            last_cleanup: Arc::new(RwLock::new(Instant::now())),
        })
    }

    /// Allocate memory for a specific component
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::LimitExceeded`] if usage still exceeds the
    /// configured memory limit after an attempted cleanup, or if the total
    /// cannot fit in `u64` (reported as `u64::MAX`).
    pub async fn allocate(&self, component: Component, size: u64) -> Result<(), MemoryError> {
        let mut current = self.current_usage.load(Ordering::SeqCst);
        let new_usage = loop {
            let next = current
                .checked_add(size)
                .ok_or(MemoryError::LimitExceeded {
                    current: u64::MAX,
                    limit: self.memory_limit,
                })?;
            match self.current_usage.compare_exchange_weak(
                current,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break next,
                Err(actual) => current = actual,
            }
        };
        let mut allocation = PendingAllocation {
            current_usage: &self.current_usage,
            size,
            committed: false,
        };

        // Update peak usage
        let mut peak = self.peak_usage.load(Ordering::SeqCst);
        while new_usage > peak {
            match self.peak_usage.compare_exchange_weak(
                peak,
                new_usage,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(current) => peak = current,
            }
        }

        // Check memory limit
        if new_usage > self.memory_limit {
            log_application!(
                LogLevel::Warn,
                "Memory limit exceeded: {} bytes (limit: {} bytes)",
                new_usage,
                self.memory_limit
            );

            // Try to free memory
            self.cleanup().await;

            let current = self.current_usage.load(Ordering::SeqCst);
            if current > self.memory_limit {
                return Err(MemoryError::LimitExceeded {
                    current,
                    limit: self.memory_limit,
                });
            }
        }

        // Update component usage
        {
            let mut usage = self.component_usage.write().await;
            match component {
                Component::Transport => usage.transport += size,
                Component::Protocol => usage.protocol += size,
                Component::Device => usage.device += size,
                Component::Application => usage.application += size,
                Component::Security => usage.security += size,
                Component::Configuration | Component::Discovery | Component::Queue => {}
            }
        }

        allocation.committed = true;
        log_application!(
            LogLevel::Trace,
            "Allocated {} bytes for {:?} (total: {} bytes)",
            size,
            component,
            new_usage
        );

        Ok(())
    }

    /// Deallocate memory for a specific component
    pub async fn deallocate(&self, component: Component, size: u64) {
        let new_usage = self
            .current_usage
            .fetch_sub(size, Ordering::SeqCst)
            .saturating_sub(size);

        // Update component usage
        {
            let mut usage = self.component_usage.write().await;
            match component {
                Component::Transport => usage.transport = usage.transport.saturating_sub(size),
                Component::Protocol => usage.protocol = usage.protocol.saturating_sub(size),
                Component::Device => usage.device = usage.device.saturating_sub(size),
                Component::Application => {
                    usage.application = usage.application.saturating_sub(size);
                }
                Component::Security => usage.security = usage.security.saturating_sub(size),
                Component::Configuration | Component::Discovery | Component::Queue => {}
            }
        }

        log_application!(
            LogLevel::Trace,
            "Deallocated {} bytes for {:?} (total: {} bytes)",
            size,
            component,
            new_usage
        );
    }

    /// Get current memory statistics
    #[must_use]
    pub async fn stats(&self) -> MemoryStats {
        let current_usage = self.current_usage.load(Ordering::SeqCst);
        let peak_usage = self.peak_usage.load(Ordering::SeqCst);
        let component_usage = self.component_usage.read().await.clone();

        MemoryStats {
            current_usage,
            peak_usage,
            active_connections: 0, // Will be updated by connection pool
            cached_telegrams: 0,   // Will be updated by telegram cache
            registered_devices: 0, // Will be updated by device registry
            component_usage,
        }
    }

    /// Check if memory usage is within acceptable bounds
    #[must_use]
    pub fn is_within_bounds(&self) -> bool {
        self.current_usage.load(Ordering::SeqCst) <= self.memory_limit
    }

    /// Return memory usage as a percentage of the limit.
    ///
    /// For a zero limit, returns `0.0` when usage is zero and infinity otherwise.
    #[must_use]
    pub fn usage_percentage(&self) -> f64 {
        let current = self.current_usage.load(Ordering::SeqCst) as f64;
        let limit = self.memory_limit as f64;
        if self.memory_limit == 0 {
            return if current == 0.0 { 0.0 } else { f64::INFINITY };
        }
        (current / limit) * 100.0
    }

    /// Perform memory cleanup
    pub async fn cleanup(&self) -> u64 {
        let timer = Timer::start(Component::Application, "memory_cleanup");
        let start_usage = self.current_usage.load(Ordering::SeqCst);

        log_application!(
            LogLevel::Info,
            "Starting memory cleanup (current usage: {} bytes)",
            start_usage
        );

        // Update last cleanup time
        {
            let mut last_cleanup = self.last_cleanup.write().await;
            *last_cleanup = Instant::now();
        }

        // Force garbage collection hint (Rust doesn't have explicit GC, but we can drop unused data)
        // This is a placeholder for actual cleanup logic that would be implemented by components

        let end_usage = self.current_usage.load(Ordering::SeqCst);
        let freed = start_usage.saturating_sub(end_usage);

        log_application!(
            LogLevel::Info,
            "Memory cleanup completed: freed {} bytes",
            freed
        );
        timer.finish_with_message(&format!("Memory cleanup freed {freed} bytes"));

        freed
    }

    /// Check if cleanup is needed based on time and usage
    #[must_use]
    pub async fn should_cleanup(&self) -> bool {
        let usage_percentage = self.usage_percentage();
        let last_cleanup = *self.last_cleanup.read().await;
        let time_since_cleanup = last_cleanup.elapsed();

        // Cleanup if usage is high or it's been a while
        usage_percentage > 80.0 || time_since_cleanup > Duration::from_secs(5 * 60)
    }
}

/// Connection pool for managing and reusing connections
pub struct ConnectionPool<T: ?Sized> {
    /// Pool of available connections
    available: Arc<RwLock<Vec<Arc<T>>>>,

    /// Pool of active connections
    active: Arc<RwLock<Vec<Arc<T>>>>,

    /// Maximum pool size
    max_size: usize,

    /// Capacity reserved for connections still being created.
    in_flight: AtomicUsize,

    /// Connection creation function
    create_fn: Arc<dyn Fn() -> crate::Result<Arc<T>> + Send + Sync>,

    /// Memory monitor for tracking pool usage
    memory_monitor: Arc<MemoryMonitor>,
}

impl<T: ?Sized> Debug for ConnectionPool<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionPool")
            .field("max_size", &self.max_size)
            .field("in_flight", &self.in_flight)
            .finish_non_exhaustive()
    }
}

// A cancelled or failed checkout must release its reserved capacity.
struct PoolReservation<'pool>(&'pool AtomicUsize);

impl Drop for PoolReservation<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl<T: ?Sized + Send + Sync + 'static> ConnectionPool<T> {
    /// Create a new connection pool
    pub fn new<F>(max_size: usize, create_fn: F, memory_monitor: Arc<MemoryMonitor>) -> Self
    where
        F: Fn() -> crate::Result<Arc<T>> + Send + Sync + 'static,
    {
        log_application!(
            LogLevel::Info,
            "Creating connection pool with max size: {}",
            max_size
        );

        Self {
            available: Arc::new(RwLock::new(Vec::new())),
            active: Arc::new(RwLock::new(Vec::new())),
            max_size,
            in_flight: AtomicUsize::new(0),
            create_fn: Arc::new(create_fn),
            memory_monitor,
        }
    }

    /// Get a connection from the pool
    ///
    /// # Errors
    ///
    /// Returns [`MemoryError::PoolExhausted`] if the pool is at capacity and
    /// no connection is available, [`MemoryError::ConnectionCreationFailed`]
    /// if creating a new connection fails, or the same errors as
    /// [`MemoryMonitor::allocate`] if accounting for the new connection's
    /// memory exceeds the limit.
    pub async fn get_connection(&self) -> Result<PooledConnection<T>, MemoryError> {
        let mut available = self.available.write().await;
        let mut active = self.active.write().await;
        if let Some(conn) = available.pop() {
            active.push(conn.clone());
            return Ok(PooledConnection::new(
                conn,
                self.available.clone(),
                self.active.clone(),
            ));
        }

        let current_size = active.len() + self.in_flight.load(Ordering::SeqCst);
        if current_size >= self.max_size {
            return Err(MemoryError::PoolExhausted {
                max_size: self.max_size,
                current_size,
            });
        }
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        let reservation = PoolReservation(&self.in_flight);
        drop(active);
        drop(available);

        // The user-supplied factory must run without the pool locks held.
        let conn = (self.create_fn)().map_err(|e| MemoryError::ConnectionCreationFailed {
            reason: e.to_string(),
        })?;

        // Keep the active lock until the accounted connection replaces the reservation.
        let mut active = self.active.write().await;
        self.memory_monitor
            .allocate(Component::Transport, 1024)
            .await?;
        active.push(conn.clone());
        drop(reservation);

        Ok(PooledConnection::new(
            conn,
            self.available.clone(),
            self.active.clone(),
        ))
    }

    /// Get pool statistics
    #[must_use]
    pub async fn stats(&self) -> PoolStats {
        let available = self.available.read().await;
        let active = self.active.read().await;

        PoolStats {
            max_size: self.max_size,
            active_connections: active.len(),
            available_connections: available.len(),
            total_connections: active.len() + available.len(),
        }
    }

    /// Cleanup unused connections
    pub async fn cleanup(&self) -> usize {
        let mut available = self.available.write().await;
        let initial_count = available.len();

        // Keep only half of the available connections to free memory
        let keep_count = available.len().div_ceil(2);
        available.truncate(keep_count);

        let removed = initial_count - available.len();

        if removed > 0 {
            log_application!(
                LogLevel::Debug,
                "Cleaned up {} unused connections from pool",
                removed
            );
        }

        removed
    }
}

/// A connection borrowed from the pool.
///
/// Dropping the handle schedules its return to the pool asynchronously; it may
/// not be immediately available for another checkout. The drop must occur in
/// a Tokio runtime, or it panics when scheduling that return.
#[must_use = "dropping the handle schedules the connection's return to the pool"]
pub struct PooledConnection<T: ?Sized + Send + Sync + 'static> {
    /// The actual connection
    connection: Option<Arc<T>>,

    /// Reference to available connections pool
    available: Arc<RwLock<Vec<Arc<T>>>>,

    /// Reference to active connections pool
    active: Arc<RwLock<Vec<Arc<T>>>>,
}

impl<T: ?Sized + Send + Sync + 'static> Debug for PooledConnection<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PooledConnection")
            .field("checked_out", &self.connection.is_some())
            .finish_non_exhaustive()
    }
}

impl<T: ?Sized + Send + Sync + 'static> PooledConnection<T> {
    fn new(
        connection: Arc<T>,
        available: Arc<RwLock<Vec<Arc<T>>>>,
        active: Arc<RwLock<Vec<Arc<T>>>>,
    ) -> Self {
        Self {
            connection: Some(connection),
            available,
            active,
        }
    }

    /// Get a reference to the connection
    ///
    /// # Panics
    ///
    /// Never panics in practice: `connection` is only `None` after `Drop`
    /// has run, and `Drop` consumes `self`.
    #[must_use]
    pub fn get(&self) -> &T {
        self.connection
            .as_ref()
            .expect("connection is only None after Drop, which consumes self")
    }
}

impl<T: ?Sized + Send + Sync + 'static> Drop for PooledConnection<T> {
    fn drop(&mut self) {
        if let Some(conn) = self.connection.take() {
            // Return connection to the pool
            let available = self.available.clone();
            let active = self.active.clone();

            tokio::spawn(async move {
                // Transfer atomically using the same lock order as checkout.
                let mut available_guard = available.write().await;
                let mut active_guard = active.write().await;
                if let Some(index) = active_guard.iter().position(|c| Arc::ptr_eq(c, &conn)) {
                    active_guard.swap_remove(index);
                }
                available_guard.push(conn);
            });
        }
    }
}

/// Pool statistics
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PoolStats {
    /// Maximum pool size
    pub max_size: usize,

    /// Number of active connections
    pub active_connections: usize,

    /// Number of available connections
    pub available_connections: usize,

    /// Total connections in pool
    pub total_connections: usize,
}

/// Memory-related errors
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
#[must_use]
pub enum MemoryError {
    /// The requested mebibyte limit cannot be represented as a byte count.
    #[error("Memory limit {memory_limit_mb} MiB exceeds the maximum representable byte count")]
    InvalidLimit { memory_limit_mb: u64 },

    /// A requested allocation exceeds the limit or the representable byte count.
    #[error("Memory limit exceeded: current {current} bytes, limit {limit} bytes")]
    LimitExceeded { current: u64, limit: u64 },

    /// No connection is available and the pool has reached its maximum size.
    #[error("Connection pool exhausted: {current_size}/{max_size} connections")]
    PoolExhausted {
        max_size: usize,
        current_size: usize,
    },

    /// Creating a pooled connection failed.
    #[error("Failed to create connection: {reason}")]
    ConnectionCreationFailed { reason: String },
}

/// Performance optimization utilities
#[derive(Debug)]
pub struct PerformanceOptimizer {
    /// Memory monitor
    memory_monitor: Arc<MemoryMonitor>,

    /// Hot path statistics
    hot_path_stats: Arc<RwLock<HotPathStats>>,
}

impl PerformanceOptimizer {
    /// Create a new performance optimizer
    #[must_use]
    pub fn new(memory_monitor: Arc<MemoryMonitor>) -> Self {
        Self {
            memory_monitor,
            hot_path_stats: Arc::new(RwLock::new(HotPathStats::default())),
        }
    }

    /// Record hot path execution
    pub async fn record_hot_path(&self, path: &str, duration: Duration) {
        let mut stats = self.hot_path_stats.write().await;
        let entry = stats
            .paths
            .entry(path.to_string())
            .or_insert_with(HotPathEntry::default);

        entry.call_count += 1;
        entry.total_duration += duration;
        entry.min_duration = entry.min_duration.min(duration);
        entry.max_duration = entry.max_duration.max(duration);
        entry.avg_duration = entry.total_duration / entry.call_count as u32;
    }

    /// Get hot path statistics
    #[must_use]
    pub async fn hot_path_stats(&self) -> HotPathStats {
        self.hot_path_stats.read().await.clone()
    }

    /// Optimize based on current statistics
    pub async fn optimize(&self) {
        let stats = self.hot_path_stats.read().await;

        // Identify slow paths
        for (path, entry) in &stats.paths {
            if entry.avg_duration > Duration::from_millis(10) {
                log_application!(
                    LogLevel::Warn,
                    "Slow hot path detected: {} (avg: {:?})",
                    path,
                    entry.avg_duration
                );
            }
        }

        // Trigger memory cleanup if needed
        if self.memory_monitor.should_cleanup().await {
            self.memory_monitor.cleanup().await;
        }
    }
}

/// Hot path execution statistics
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct HotPathStats {
    /// Statistics per path
    pub paths: HashMap<String, HotPathEntry>,
}

/// Statistics for a single hot path
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HotPathEntry {
    /// Number of calls
    pub call_count: u64,

    /// Total execution time
    pub total_duration: Duration,

    /// Average execution time
    pub avg_duration: Duration,

    /// Minimum execution time
    pub min_duration: Duration,

    /// Maximum execution time
    pub max_duration: Duration,
}

impl Default for HotPathEntry {
    fn default() -> Self {
        Self {
            call_count: 0,
            total_duration: Duration::ZERO,
            avg_duration: Duration::ZERO,
            min_duration: Duration::MAX,
            max_duration: Duration::ZERO,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::sync::Arc;

    use crate::logging::Component;

    #[test]
    fn monitor_rejects_limits_that_overflow_bytes() {
        let maximum = u64::MAX / (1024 * 1024);
        assert!(MemoryMonitor::try_new(maximum).is_ok());
        assert!(matches!(
            MemoryMonitor::try_new(maximum + 1),
            Err(MemoryError::InvalidLimit { memory_limit_mb }) if memory_limit_mb == maximum + 1
        ));
    }

    #[test]
    fn zero_limit_has_defined_usage_percentage() {
        let monitor = MemoryMonitor::try_new(0).unwrap();
        assert_eq!(monitor.usage_percentage(), 0.0);
        monitor.current_usage.store(1, Ordering::SeqCst);
        assert_eq!(monitor.usage_percentage(), f64::INFINITY);
    }

    /// This test validates that memory usage remains stable under various
    /// allocation and deallocation patterns, ensuring no memory leaks occur.
    #[test]
    fn property_memory_usage_stability() {
        proptest!(|(
            operations in prop::collection::vec(
                (
                    prop::sample::select(vec![
                        Component::Transport,
                        Component::Protocol,
                        Component::Device,
                        Component::Application,
                        Component::Security,
                    ]),
                    1u64..1024u64, // allocation size
                    any::<bool>(),  // allocate (true) or deallocate (false)
                ),
                1..100
            )
        )| {
            // Use a simple runtime for the property test
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async {
                let monitor = MemoryMonitor::try_new(10).unwrap(); // 10MB limit
                let initial_usage = monitor.stats().await.current_usage;

                let mut allocated_sizes: HashMap<Component, Vec<u64>> =
                    HashMap::new();

                // Perform operations
                for (component, size, should_allocate) in operations {
                    if should_allocate {
                        // Allocate memory
                        if monitor.allocate(component, size).await.is_ok() {
                            allocated_sizes.entry(component)
                                .or_default()
                                .push(size);
                        }
                    } else {
                        // Deallocate memory if we have allocated some
                        if let Some(sizes) = allocated_sizes.get_mut(&component)
                            && let Some(allocated_size) = sizes.pop() {
                                monitor.deallocate(component, allocated_size).await;
                            }
                    }
                }

                // Deallocate all remaining memory
                for (component, sizes) in allocated_sizes {
                    for size in sizes {
                        monitor.deallocate(component, size).await;
                    }
                }

                // Check that memory usage returns to initial state (or close to it)
                let final_usage = monitor.stats().await.current_usage;
                let usage_diff = final_usage.abs_diff(initial_usage);

                // Allow small differences due to internal bookkeeping
                prop_assert!(usage_diff <= 1024,
                    "Memory usage not stable: initial={}, final={}, diff={}",
                    initial_usage, final_usage, usage_diff);

                // Ensure memory usage is within bounds
                prop_assert!(monitor.is_within_bounds(),
                    "Memory usage exceeded bounds: {}%",
                    monitor.usage_percentage());

                Ok(())
            })?;
        });
    }

    #[tokio::test]
    async fn test_memory_monitor_basic_operations() {
        let monitor = MemoryMonitor::try_new(1).unwrap(); // 1MB limit

        // Test allocation
        assert!(
            monitor
                .allocate(Component::Transport, 512 * 1024)
                .await
                .is_ok()
        );

        let stats = monitor.stats().await;
        assert_eq!(stats.current_usage, 512 * 1024);
        assert!(stats.peak_usage >= 512 * 1024);

        // Test deallocation
        monitor.deallocate(Component::Transport, 512 * 1024).await;

        let stats = monitor.stats().await;
        assert_eq!(stats.current_usage, 0);
    }

    #[tokio::test]
    async fn test_memory_monitor_limit_exceeded() {
        let monitor = MemoryMonitor::try_new(1).unwrap(); // 1MB limit

        // Try to allocate more than the limit
        let result = monitor
            .allocate(Component::Transport, 2 * 1024 * 1024)
            .await;
        assert!(result.is_err());

        if let Err(MemoryError::LimitExceeded { current, limit }) = result {
            assert!(current > limit);
        } else {
            panic!("Expected LimitExceeded error");
        }
    }

    #[tokio::test]
    async fn test_connection_pool_basic_operations() {
        // Create a simple connection type for testing
        #[derive(Debug)]
        struct TestConnection;

        let memory_monitor = Arc::new(MemoryMonitor::try_new(10).unwrap()); // 10MB limit

        let pool = ConnectionPool::new(
            3, // max 3 connections
            || Ok(Arc::new(TestConnection)),
            memory_monitor,
        );

        // Get connections from pool
        let conn1 = pool.get_connection().await.unwrap();
        let _conn2 = pool.get_connection().await.unwrap();
        let _conn3 = pool.get_connection().await.unwrap();

        // Pool should be exhausted
        let result = pool.get_connection().await;
        assert!(matches!(result, Err(MemoryError::PoolExhausted { .. })));

        // Drop a connection and try again
        drop(conn1);
        tokio::time::sleep(Duration::from_millis(10)).await; // Allow drop to complete

        let stats = pool.stats().await;
        assert_eq!(stats.max_size, 3);
    }

    #[tokio::test]
    async fn allocation_overflow_preserves_existing_accounting() {
        let monitor = MemoryMonitor::try_new(1).unwrap();
        monitor.allocate(Component::Transport, 1).await.unwrap();
        assert!(matches!(
            monitor.allocate(Component::Transport, u64::MAX).await,
            Err(MemoryError::LimitExceeded {
                current: u64::MAX,
                ..
            })
        ));
        assert_eq!(monitor.stats().await.current_usage, 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_checkouts_respect_pool_capacity() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::sync::Notify;

        let monitor = Arc::new(MemoryMonitor::try_new(10).unwrap());
        // Delay the first checkout while it accounts for its new connection.
        let usage_guard = monitor.component_usage.write().await;
        let creations = Arc::new(AtomicUsize::new(0));
        let created = Arc::new(Notify::new());
        let pool = Arc::new(ConnectionPool::new(
            1,
            {
                let creations = creations.clone();
                let created = created.clone();
                move || {
                    creations.fetch_add(1, Ordering::SeqCst);
                    created.notify_one();
                    Ok(Arc::new(()))
                }
            },
            monitor.clone(),
        ));
        let first = tokio::spawn({
            let pool = pool.clone();
            async move { pool.get_connection().await }
        });
        created.notified().await;
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let second = tokio::spawn({
            let pool = pool.clone();
            async move {
                let _ = started_tx.send(());
                pool.get_connection().await
            }
        });
        started_rx.await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(creations.load(Ordering::SeqCst), 1);
        drop(usage_guard);

        let _first_connection = first.await.unwrap().unwrap();
        assert!(matches!(
            second.await.unwrap(),
            Err(MemoryError::PoolExhausted { max_size: 1, .. })
        ));
        assert_eq!(pool.stats().await.total_connections, 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn factory_can_query_pool_stats() {
        use std::sync::OnceLock;
        use std::sync::Weak;

        let pool_slot: Arc<OnceLock<Weak<ConnectionPool<()>>>> = Arc::new(OnceLock::new());
        let pool = Arc::new(ConnectionPool::new(
            1,
            {
                let pool_slot = pool_slot.clone();
                move || {
                    let pool = pool_slot.get().unwrap().upgrade().unwrap();
                    let handle = tokio::runtime::Handle::current();
                    let stats = tokio::task::block_in_place(|| {
                        handle.block_on(tokio::time::timeout(Duration::from_secs(1), pool.stats()))
                    })
                    .expect("factory can inspect pool without waiting for its own locks");
                    assert_eq!(stats.total_connections, 0);
                    Ok(Arc::new(()))
                }
            },
            Arc::new(MemoryMonitor::try_new(10).unwrap()),
        ));
        assert!(pool_slot.set(Arc::downgrade(&pool)).is_ok());
        let _connection = pool.get_connection().await.unwrap();
    }

    #[tokio::test]
    async fn failed_factory_releases_reservation() {
        use std::sync::atomic::AtomicBool;

        let first = Arc::new(AtomicBool::new(true));
        let pool = ConnectionPool::new(
            1,
            {
                let first = first.clone();
                move || {
                    if first.swap(false, Ordering::SeqCst) {
                        return Err(crate::error::ProtocolError::InvalidFrame {
                            details: "factory failed".to_owned(),
                        }
                        .into());
                    }
                    Ok(Arc::new(()))
                }
            },
            Arc::new(MemoryMonitor::try_new(10).unwrap()),
        );
        assert!(matches!(
            pool.get_connection().await,
            Err(MemoryError::ConnectionCreationFailed { .. })
        ));
        let _connection = pool.get_connection().await.unwrap();
    }

    #[tokio::test]
    async fn failed_accounting_releases_reservation_and_usage() {
        let monitor = Arc::new(MemoryMonitor::try_new(0).unwrap());
        let pool = ConnectionPool::new(1, || Ok(Arc::new(())), monitor.clone());
        for _ in 0..2 {
            assert!(matches!(
                pool.get_connection().await,
                Err(MemoryError::LimitExceeded { .. })
            ));
            assert_eq!(monitor.stats().await.current_usage, 0);
        }
    }

    #[tokio::test]
    async fn cancelled_checkout_releases_reservation_and_accounting() {
        use tokio::sync::Notify;

        let monitor = Arc::new(MemoryMonitor::try_new(10).unwrap());
        let usage_guard = monitor.component_usage.write().await;
        let created = Arc::new(Notify::new());
        let pool = Arc::new(ConnectionPool::new(
            1,
            {
                let created = created.clone();
                move || {
                    created.notify_one();
                    Ok(Arc::new(()))
                }
            },
            monitor.clone(),
        ));
        let checkout = tokio::spawn({
            let pool = pool.clone();
            async move { pool.get_connection().await }
        });
        created.notified().await;
        while monitor.current_usage.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        checkout.abort();
        assert!(matches!(checkout.await, Err(error) if error.is_cancelled()));
        drop(usage_guard);
        assert_eq!(monitor.stats().await.current_usage, 0);
        let _connection = pool.get_connection().await.unwrap();
    }

    #[tokio::test]
    async fn returning_one_shared_connection_keeps_other_checkout_active() {
        let connection = Arc::new(());
        let pool = ConnectionPool::new(
            2,
            move || Ok(connection.clone()),
            Arc::new(MemoryMonitor::try_new(10).unwrap()),
        );
        let first = pool.get_connection().await.unwrap();
        let second = pool.get_connection().await.unwrap();
        drop(first);
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                if pool.stats().await.available_connections == 1 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("returned connection becomes available");
        let stats = pool.stats().await;
        assert_eq!(stats.active_connections, 1);
        assert_eq!(stats.total_connections, 2);
        let third = pool.get_connection().await.unwrap();
        assert!(matches!(
            pool.get_connection().await,
            Err(MemoryError::PoolExhausted { max_size: 2, .. })
        ));
        drop((second, third));
    }

    #[tokio::test]
    async fn test_performance_optimizer() {
        let memory_monitor = Arc::new(MemoryMonitor::try_new(10).unwrap());
        let optimizer = PerformanceOptimizer::new(memory_monitor);

        // Record some hot path executions
        optimizer
            .record_hot_path("test_path", Duration::from_millis(5))
            .await;
        optimizer
            .record_hot_path("test_path", Duration::from_millis(10))
            .await;
        optimizer
            .record_hot_path("test_path", Duration::from_millis(15))
            .await;

        let stats = optimizer.hot_path_stats().await;
        assert!(stats.paths.contains_key("test_path"));

        let entry = &stats.paths["test_path"];
        assert_eq!(entry.call_count, 3);
        assert_eq!(entry.avg_duration, Duration::from_millis(10));
        assert_eq!(entry.min_duration, Duration::from_millis(5));
        assert_eq!(entry.max_duration, Duration::from_millis(15));
    }

    #[tokio::test]
    async fn test_memory_cleanup() {
        let monitor = MemoryMonitor::try_new(10).unwrap(); // 10MB limit

        // Allocate some memory
        monitor.allocate(Component::Transport, 1024).await.unwrap();
        monitor.allocate(Component::Protocol, 2048).await.unwrap();

        let stats_before = monitor.stats().await;
        assert_eq!(stats_before.current_usage, 3072);

        // Cleanup should not change usage (no actual cleanup implemented yet)
        let _freed = monitor.cleanup().await;

        let stats_after = monitor.stats().await;
        // Since we don't have actual cleanup logic, usage should remain the same
        assert_eq!(stats_after.current_usage, stats_before.current_usage);
    }

    #[test]
    fn test_memory_error_display() {
        let error = MemoryError::LimitExceeded {
            current: 1000,
            limit: 500,
        };
        assert!(error.to_string().contains("Memory limit exceeded"));

        let error = MemoryError::PoolExhausted {
            max_size: 10,
            current_size: 10,
        };
        assert!(error.to_string().contains("Connection pool exhausted"));

        let error = MemoryError::ConnectionCreationFailed {
            reason: "test".to_string(),
        };
        assert!(error.to_string().contains("Failed to create connection"));
    }
}
