//! Receive-path rate limiting: bounded channel backpressure + per-address throttle.

use std::collections::HashMap;
use std::fmt::{Debug, Formatter};
use std::time::Instant;
use tokio::sync::mpsc;

use crate::log_transport;
use crate::logging::LogLevel;
use crate::protocol::address::{Address, RawGroupAddress};
use crate::protocol::telegram::Telegram;

/// Configuration for receive rate limiting.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ReceiveLimitConfig {
    /// Bounded channel capacity (backpressure threshold)
    pub queue_size: usize,
    /// Threshold for telegrams per one-second window for a group address.
    /// Individual-address telegrams are not subject to this throttle. A zero
    /// threshold still allows the first telegram after each window reset.
    pub per_address_max_per_sec: u32,
}

impl Default for ReceiveLimitConfig {
    fn default() -> Self {
        Self {
            queue_size: 1000,
            per_address_max_per_sec: 10,
        }
    }
}

/// Result of attempting to send a telegram through the limiter.
#[must_use]
#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum ReceiveResult {
    /// The telegram was sent to the receiver queue.
    Sent,
    /// The receiver queue is full or the receiver has been dropped.
    ///
    /// Only a full queue increments [`ReceiveStats::dropped_queue_full`].
    DroppedQueueFull,
    /// The telegram exceeded the rate limit for the returned group address.
    DroppedThrottled(RawGroupAddress),
}

/// Receive-path rate limiter.
pub struct ReceiveRateLimiter {
    config: ReceiveLimitConfig,
    tx: mpsc::Sender<Telegram>,
    per_address: std::sync::Mutex<HashMap<RawGroupAddress, AddressState>>,
    stats: std::sync::Mutex<ReceiveStats>,
}

impl Debug for ReceiveRateLimiter {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiveRateLimiter")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// A receive rate limiter and its bounded telegram receiver.
#[non_exhaustive]
pub struct ReceiveLimiterChannel {
    /// Rate limiter that forwards accepted telegrams.
    pub limiter: ReceiveRateLimiter,
    /// Receives telegrams accepted by the limiter.
    pub receiver: mpsc::Receiver<Telegram>,
}

impl Debug for ReceiveLimiterChannel {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiveLimiterChannel")
            .field("limiter", &self.limiter)
            .finish_non_exhaustive()
    }
}

impl ReceiveLimiterChannel {
    /// Create a receive limiter and its bounded channel.
    ///
    /// # Panics
    ///
    /// Panics if `config.queue_size` is zero or exceeds
    /// [`tokio::sync::Semaphore::MAX_PERMITS`].
    #[must_use]
    pub fn new(config: ReceiveLimitConfig) -> Self {
        let (tx, receiver) = mpsc::channel(config.queue_size);
        let limiter = ReceiveRateLimiter {
            config,
            tx,
            per_address: std::sync::Mutex::new(HashMap::new()),
            stats: std::sync::Mutex::new(ReceiveStats::default()),
        };
        Self { limiter, receiver }
    }
}

struct AddressState {
    count: u32,
    window_start: Instant,
}

/// Stats for monitoring.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ReceiveStats {
    /// Telegrams offered to the limiter.
    pub total_received: u64,
    /// Telegrams forwarded to the receiver.
    pub total_sent: u64,
    /// Telegrams dropped because the receiver queue was full.
    pub dropped_queue_full: u64,
    /// Telegrams dropped by per-address throttling.
    pub dropped_throttled: u64,
}

impl ReceiveRateLimiter {
    /// Try to forward a telegram. Returns the result.
    ///
    /// A group-address telegram consumes its window allowance before the
    /// bounded channel is checked, even if the channel is full or closed.
    ///
    /// # Panics
    ///
    /// Panics if an internal lock is poisoned.
    pub fn try_send(&self, telegram: Telegram) -> ReceiveResult {
        {
            let mut stats = self.stats.lock().expect("receive statistics lock poisoned");
            stats.total_received += 1;
        }

        // Per-address throttle check
        if let Address::Group(ga) = telegram.destination
            && self.is_throttled(ga)
        {
            let mut stats = self.stats.lock().expect("receive statistics lock poisoned");
            stats.dropped_throttled += 1;
            log_transport!(
                LogLevel::Trace,
                "Receive throttled: {} exceeds {}/s",
                ga,
                self.config.per_address_max_per_sec
            );
            return ReceiveResult::DroppedThrottled(ga);
        }

        // Bounded channel send
        match self.tx.try_send(telegram) {
            Ok(()) => {
                let mut stats = self.stats.lock().expect("receive statistics lock poisoned");
                stats.total_sent += 1;
                ReceiveResult::Sent
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                let mut stats = self.stats.lock().expect("receive statistics lock poisoned");
                stats.dropped_queue_full += 1;
                log_transport!(
                    LogLevel::Warn,
                    "Receive queue full ({} capacity), dropping telegram",
                    self.config.queue_size
                );
                ReceiveResult::DroppedQueueFull
            }
            Err(mpsc::error::TrySendError::Closed(_)) => ReceiveResult::DroppedQueueFull,
        }
    }

    /// Get current stats.
    ///
    /// # Panics
    ///
    /// Panics if the internal lock is poisoned.
    #[must_use]
    pub fn stats(&self) -> ReceiveStats {
        self.stats
            .lock()
            .expect("receive statistics lock poisoned")
            .clone()
    }

    fn is_throttled(&self, ga: RawGroupAddress) -> bool {
        let mut map = self
            .per_address
            .lock()
            .expect("receive throttle lock poisoned");
        let now = Instant::now();

        let state = map.entry(ga).or_insert(AddressState {
            count: 0,
            window_start: now,
        });

        // Reset window if >1 second has passed
        if now.duration_since(state.window_start).as_secs() >= 1 {
            state.count = 1;
            state.window_start = now;
            return false;
        }

        state.count += 1;
        state.count > self.config.per_address_max_per_sec
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::address::IndividualAddress;
    use crate::protocol::telegram::TelegramType;

    #[test]
    fn debug_omits_queued_telegram_and_receiver() {
        let channel = ReceiveLimiterChannel::new(ReceiveLimitConfig::default());
        let address = RawGroupAddress::from_parts(1, 2, 3)
            .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed");
        let telegram = Telegram::received(
            IndividualAddress::new(1, 1, 5),
            address,
            TelegramType::GroupValueWrite,
            vec![222, 173, 190, 239],
        );
        assert_eq!(channel.limiter.try_send(telegram), ReceiveResult::Sent);

        let debug = format!("{channel:?}");
        assert!(debug.contains("ReceiveLimitConfig"));
        assert!(!debug.contains("receiver"));
        assert!(!debug.contains("222, 173, 190, 239"));
    }

    #[test]
    fn test_bounded_channel_backpressure() {
        let config = ReceiveLimitConfig {
            queue_size: 2,
            per_address_max_per_sec: 100,
        };
        let channel = ReceiveLimiterChannel::new(config);
        let limiter = channel.limiter;
        let _rx = channel.receiver;
        let ga = RawGroupAddress::from_parts(1, 2, 3)
            .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed");
        let t = || {
            Telegram::received(
                IndividualAddress::new(1, 1, 5),
                ga,
                TelegramType::GroupValueWrite,
                vec![1],
            )
        };

        assert_eq!(limiter.try_send(t()), ReceiveResult::Sent);
        assert_eq!(limiter.try_send(t()), ReceiveResult::Sent);
        assert_eq!(limiter.try_send(t()), ReceiveResult::DroppedQueueFull);
    }

    #[test]
    fn test_per_address_throttle() {
        let config = ReceiveLimitConfig {
            queue_size: 1000,
            per_address_max_per_sec: 2,
        };
        let channel = ReceiveLimiterChannel::new(config);
        let limiter = channel.limiter;
        let _rx = channel.receiver;
        let ga = RawGroupAddress::from_parts(1, 2, 3)
            .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed");
        let t = || {
            Telegram::received(
                IndividualAddress::new(1, 1, 5),
                ga,
                TelegramType::GroupValueWrite,
                vec![1],
            )
        };

        assert_eq!(limiter.try_send(t()), ReceiveResult::Sent);
        assert_eq!(limiter.try_send(t()), ReceiveResult::Sent);
        assert_eq!(limiter.try_send(t()), ReceiveResult::DroppedThrottled(ga));
    }
}
