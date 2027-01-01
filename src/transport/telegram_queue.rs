//! Telegram queue implementation for ordered processing with priority support.

use crate::error::{KnxError, Result, TransportError};
use crate::protocol::telegram::{Priority, Telegram};
use crate::transport::rate_limiter::{RateLimitConfig, RateLimiter};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use std::fmt::{Debug, Formatter};
#[cfg(test)]
use std::future::Future;
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use tokio::time::{Duration, Instant};

use crate::log_queue;
use crate::logging::LogLevel;

/// Maximum queue size before backpressure kicks in
const DEFAULT_MAX_QUEUE_SIZE: usize = 1000;

/// Default maximum age of an outgoing telegram before transmission.
const DEFAULT_MAX_OUTGOING_AGE: Duration = Duration::from_secs(30);

/// Telegram queue with async processing and priority support
pub struct TelegramQueue {
    /// Internal queue state
    state: Arc<Mutex<QueueState>>,

    /// Notification for queue changes
    notify: Arc<Notify>,

    /// Configuration
    config: QueueConfig,

    /// Rate limiter for outgoing telegrams
    rate_limiter: Arc<Mutex<RateLimiter>>,
}

impl Debug for TelegramQueue {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelegramQueue")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// Internal queue state
struct QueueState {
    /// Priority queue for outgoing telegrams
    outgoing: BinaryHeap<PriorityTelegram>,

    /// FIFO queue for incoming telegrams (maintain strict ordering)
    incoming: VecDeque<Telegram>,

    /// Queue statistics
    stats: QueueStats,

    /// Whether the queue is closed
    closed: bool,
}

/// Wrapper for telegrams with priority ordering
#[derive(Debug)]
struct PriorityTelegram {
    job: OutgoingTelegram,
    priority: Priority,
    sequence: u64,
    enqueued_at: Instant,
}

#[derive(Debug)]
pub(crate) struct OutgoingTelegram {
    pub(crate) telegram: Telegram,
    pub(crate) receipt: Option<SendReceipt>,
    #[cfg(feature = "dpt")]
    _write_permit: Option<crate::protocol::dpt::GroupWritePermit>,
}

impl OutgoingTelegram {
    pub(crate) fn new(telegram: Telegram) -> Self {
        Self {
            telegram,
            receipt: None,
            #[cfg(feature = "dpt")]
            _write_permit: None,
        }
    }

    #[cfg(feature = "dpt")]
    pub(crate) fn typed(
        telegram: Telegram,
        permit: crate::protocol::dpt::GroupWritePermit,
    ) -> Self {
        Self {
            _write_permit: Some(permit),
            ..Self::new(telegram)
        }
    }
}

#[derive(Debug)]
pub(crate) struct SendReceipt {
    pub(crate) transmitted: Option<tokio::sync::oneshot::Sender<()>>,
    pub(crate) completed: tokio::sync::oneshot::Sender<Result<()>>,
}
impl SendReceipt {
    pub(crate) fn is_closed(&self) -> bool {
        self.completed.is_closed()
            || self
                .transmitted
                .as_ref()
                .is_some_and(tokio::sync::oneshot::Sender::is_closed)
    }
}

impl PartialEq for PriorityTelegram {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.sequence == other.sequence
    }
}

impl Eq for PriorityTelegram {}

impl PartialOrd for PriorityTelegram {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PriorityTelegram {
    fn cmp(&self, other: &Self) -> Ordering {
        // Higher priority values should be processed first (reverse order for BinaryHeap)
        // If priorities are equal, use sequence number for FIFO within priority
        match other.priority.cmp(&self.priority) {
            Ordering::Equal => other.sequence.cmp(&self.sequence),
            other_order => other_order,
        }
    }
}

/// Queue configuration
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct QueueConfig {
    /// Maximum number of telegrams in each direction's queue.
    ///
    /// Incoming and outgoing telegrams have separate limits, so the combined
    /// queue length may reach twice this value.
    pub max_size: usize,

    /// Maximum time an outgoing telegram can wait for its first send attempt.
    pub max_outgoing_age: Duration,

    /// Enable priority processing for outgoing telegrams
    pub priority_processing: bool,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            max_size: DEFAULT_MAX_QUEUE_SIZE,
            max_outgoing_age: DEFAULT_MAX_OUTGOING_AGE,
            priority_processing: true,
        }
    }
}

/// Queue statistics
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct QueueStats {
    /// Total telegrams enqueued
    pub total_enqueued: u64,

    /// Total telegrams dequeued
    pub total_dequeued: u64,

    /// Current queue size
    pub current_size: usize,

    /// Peak queue size
    pub peak_size: usize,

    /// Number of telegrams rejected or discarded while queued.
    pub dropped_count: u64,

    /// Average processing time
    pub avg_processing_time: Duration,

    /// Sequence counter for ordering
    pub sequence_counter: u64,
}

impl TelegramQueue {
    /// Create a new telegram queue with default configuration
    #[must_use]
    pub fn new() -> Self {
        Self::new_with_config(QueueConfig::default())
    }

    /// Create a new telegram queue with custom configuration
    #[must_use]
    pub fn new_with_config(config: QueueConfig) -> Self {
        let state = QueueState {
            outgoing: BinaryHeap::new(),
            incoming: VecDeque::new(),
            stats: QueueStats::default(),
            closed: false,
        };

        Self {
            state: Arc::new(Mutex::new(state)),
            notify: Arc::new(Notify::new()),
            config,
            rate_limiter: Arc::new(Mutex::new(RateLimiter::new(RateLimitConfig::default()))),
        }
    }

    /// Enqueue an outgoing telegram (with priority handling)
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::QueueClosed`] if the queue has been closed,
    /// or [`TransportError::QueueFull`] if it is at capacity.
    pub async fn enqueue_outgoing(&self, telegram: Telegram) -> Result<()> {
        self.enqueue_job(OutgoingTelegram::new(telegram)).await
    }

    pub(crate) async fn enqueue_outgoing_tracked(
        &self,
        telegram: Telegram,
    ) -> Result<(
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Receiver<Result<()>>,
    )> {
        self.enqueue_tracked_job(OutgoingTelegram::new(telegram))
            .await
    }

    pub(crate) async fn enqueue_tracked_job(
        &self,
        mut job: OutgoingTelegram,
    ) -> Result<(
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Receiver<Result<()>>,
    )> {
        let (transmitted, sent) = tokio::sync::oneshot::channel();
        let (completed, result) = tokio::sync::oneshot::channel();
        job.receipt = Some(SendReceipt {
            transmitted: Some(transmitted),
            completed,
        });
        self.enqueue_job(job).await?;
        Ok((sent, result))
    }

    pub(crate) async fn enqueue_job(&self, job: OutgoingTelegram) -> Result<()> {
        let mut state = self.state.lock().await;

        if state.closed {
            return Err(TransportError::QueueClosed.into());
        }

        // Check for backpressure
        if state.outgoing.len() >= self.config.max_size {
            log_queue!(
                LogLevel::Warn,
                "Outgoing dropped: queue full ({}/{})",
                state.outgoing.len(),
                self.config.max_size
            );
            state.stats.dropped_count += 1;
            return Err(TransportError::QueueFull.into());
        }

        let log_dest = format!("{}", job.telegram.destination);
        let log_prio = job.telegram.priority;

        // Create priority telegram with sequence number
        let priority_telegram = PriorityTelegram {
            priority: if self.config.priority_processing {
                log_prio
            } else {
                Priority::Normal
            },
            job,
            sequence: state.stats.sequence_counter,
            enqueued_at: Instant::now(),
        };

        state.stats.sequence_counter += 1;
        state.stats.total_enqueued += 1;

        state.outgoing.push(priority_telegram);

        state.stats.current_size = state.outgoing.len() + state.incoming.len();
        if state.stats.current_size > state.stats.peak_size {
            state.stats.peak_size = state.stats.current_size;
        }

        log_queue!(
            LogLevel::Debug,
            "Outgoing enqueued: priority={:?} dest={} queue_size={}",
            log_prio,
            log_dest,
            state.outgoing.len()
        );

        drop(state);
        self.notify.notify_waiters();

        Ok(())
    }

    /// Enqueue an incoming telegram (strict FIFO ordering)
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::QueueClosed`] if the queue has been closed,
    /// or [`TransportError::QueueFull`] if it is at capacity.
    pub async fn enqueue_incoming(&self, telegram: Telegram) -> Result<()> {
        let mut state = self.state.lock().await;

        if state.closed {
            return Err(TransportError::QueueClosed.into());
        }

        // Check for backpressure
        if state.incoming.len() >= self.config.max_size {
            log_queue!(
                LogLevel::Warn,
                "Incoming dropped: queue full ({}/{})",
                state.incoming.len(),
                self.config.max_size
            );
            state.stats.dropped_count += 1;
            return Err(TransportError::QueueFull.into());
        }

        let log_src = format!("{}", telegram.source);
        let log_dest = format!("{}", telegram.destination);

        state.incoming.push_back(telegram);
        state.stats.total_enqueued += 1;
        state.stats.current_size = state.outgoing.len() + state.incoming.len();

        if state.stats.current_size > state.stats.peak_size {
            state.stats.peak_size = state.stats.current_size;
        }

        log_queue!(
            LogLevel::Debug,
            "Incoming enqueued: src={} dest={} queue_size={}",
            log_src,
            log_dest,
            state.incoming.len()
        );

        drop(state);
        self.notify.notify_waiters();

        Ok(())
    }

    /// Dequeue the next outgoing telegram (priority-based).
    ///
    /// Discards expired telegrams. Returns `None` once the queue is closed and drained.
    pub async fn dequeue_outgoing(&self) -> Option<Telegram> {
        self.dequeue_outgoing_job()
            .await
            .map(|(job, _)| job.telegram)
    }

    pub(crate) async fn dequeue_outgoing_job(&self) -> Option<(OutgoingTelegram, Instant)> {
        loop {
            let changed = self.notify.notified();
            let mut state = self.state.lock().await;
            if let Some(priority_telegram) = state.outgoing.pop() {
                state.stats.total_dequeued += 1;
                state.stats.current_size = state.outgoing.len() + state.incoming.len();

                let processing_time = priority_telegram.enqueued_at.elapsed();
                Self::update_avg_processing_time(&mut state.stats, processing_time);

                log_queue!(
                    LogLevel::Debug,
                    "Outgoing dequeued: dest={} wait={:?} remaining={}",
                    priority_telegram.job.telegram.destination,
                    processing_time,
                    state.outgoing.len()
                );
                if processing_time >= self.config.max_outgoing_age {
                    state.stats.dropped_count += 1;
                    let mut job = priority_telegram.job;
                    let receipt = job.receipt.take();
                    drop(job);
                    if let Some(receipt) = receipt {
                        let _ = receipt.completed.send(Err(self.outgoing_timeout_error()));
                    }
                    continue;
                }
                return Some((priority_telegram.job, priority_telegram.enqueued_at));
            }

            if state.closed {
                return None;
            }

            drop(state);
            changed.await;
        }
    }

    pub(crate) fn max_outgoing_age(&self) -> Duration {
        self.config.max_outgoing_age
    }

    pub(crate) fn outgoing_timeout_error(&self) -> KnxError {
        TransportError::QueueTimeout {
            timeout_ms: u64::try_from(self.config.max_outgoing_age.as_millis()).unwrap_or(u64::MAX),
        }
        .into()
    }

    /// Dequeue the next incoming telegram (FIFO order).
    ///
    /// Returns `None` once the queue is closed and drained.
    pub async fn dequeue_incoming(&self) -> Option<Telegram> {
        loop {
            let changed = self.notify.notified();
            let mut state = self.state.lock().await;
            if let Some(telegram) = state.incoming.pop_front() {
                state.stats.total_dequeued += 1;
                state.stats.current_size = state.outgoing.len() + state.incoming.len();
                log_queue!(
                    LogLevel::Debug,
                    "Incoming dequeued: src={} dest={} remaining={}",
                    telegram.source,
                    telegram.destination,
                    state.incoming.len()
                );
                return Some(telegram);
            }

            if state.closed {
                return None;
            }

            drop(state);
            changed.await;
        }
    }

    /// Get current queue statistics
    #[must_use]
    pub async fn stats(&self) -> QueueStats {
        let state = self.state.lock().await;
        state.stats.clone()
    }

    /// Check if the queue is empty
    #[must_use]
    pub async fn is_empty(&self) -> bool {
        let state = self.state.lock().await;
        state.outgoing.is_empty() && state.incoming.is_empty()
    }

    #[cfg(test)]
    pub(crate) async fn while_locked<F: Future<Output = ()>>(&self, action: F) {
        let _state = self.state.lock().await;
        action.await;
    }

    /// Get current queue size
    #[must_use]
    pub async fn len(&self) -> usize {
        let state = self.state.lock().await;
        state.outgoing.len() + state.incoming.len()
    }

    /// Close the queue (no more telegrams can be enqueued)
    pub async fn close(&self) {
        let mut state = self.state.lock().await;
        state.closed = true;
        drop(state);
        self.notify.notify_waiters();
    }

    /// Check if the queue is closed
    #[must_use]
    pub async fn is_closed(&self) -> bool {
        let state = self.state.lock().await;
        state.closed
    }

    /// Clear all telegrams from the queue
    pub async fn clear(&self) {
        let mut state = self.state.lock().await;
        state.outgoing.clear();
        state.incoming.clear();
        state.stats.current_size = 0;
    }

    /// Acquire a send token from the rate limiter, waiting if necessary.
    pub async fn acquire_send_token(&self) {
        self.rate_limiter.lock().await.acquire().await;
    }

    /// Update average processing time
    fn update_avg_processing_time(stats: &mut QueueStats, new_time: Duration) {
        if stats.total_dequeued == 1 {
            stats.avg_processing_time = new_time;
        } else {
            // Simple moving average
            let alpha = 0.1; // Weight for new sample
            let new_millis = new_time.as_millis() as f64;
            let current_millis = stats.avg_processing_time.as_millis() as f64;
            let updated_millis = (alpha * new_millis) + ((1.0 - alpha) * current_millis);
            stats.avg_processing_time = Duration::from_millis(updated_millis as u64);
        }
    }
}

impl Default for TelegramQueue {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
