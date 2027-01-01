//! Slows down password guessing against secure tunnel users.
//!
//! Attempts are counted per source address and user ID. The first few are
//! free; after that each one doubles the wait before the next is checked, up
//! to a cap. Attempts made while waiting are refused and do not extend the
//! wait, so nobody is locked out for good.

use std::collections::HashMap;
use std::net::IpAddr;
use std::net::Ipv6Addr;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

/// Attempts allowed before waits start.
const FREE_ATTEMPTS: u32 = 3;
const FIRST_DELAY: Duration = Duration::from_secs(1);
const MAX_DELAY: Duration = Duration::from_secs(300);
/// How long after its last wait ended a source is remembered.
const MEMORY: Duration = Duration::from_secs(900);
/// Upper bound on remembered sources.
const MAX_SOURCES: usize = 4096;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Source {
    address: IpAddr,
    user_id: u8,
}

impl Source {
    fn new(address: IpAddr, user_id: u8) -> Self {
        // One IPv6 host usually owns a whole /64.
        let address = match address.to_canonical() {
            IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & !u128::from(u64::MAX))),
            v4 @ IpAddr::V4(_) => v4,
        };
        Self { address, user_id }
    }
}

struct Attempts {
    count: u32,
    blocked_until: Instant,
}

#[derive(Default)]
pub(super) struct AuthLimiter {
    sources: Mutex<HashMap<Source, Attempts>>,
}

impl AuthLimiter {
    /// Count one authentication attempt and say whether to check it.
    ///
    /// The attempt counts as failed until [`Self::succeeded`] is called, so
    /// parallel connections cannot all slip in before the first failure.
    ///
    /// # Panics
    ///
    /// Panics if the limiter lock is poisoned.
    pub(super) fn try_attempt(&self, address: IpAddr, user_id: u8, now: Instant) -> bool {
        let source = Source::new(address, user_id);
        let mut sources = self.sources.lock().expect("auth limiter lock poisoned");

        if let Some(attempts) = sources.get(&source) {
            if now < attempts.blocked_until {
                return false;
            }
            if now.duration_since(attempts.blocked_until) >= MEMORY {
                sources.remove(&source);
            }
        }
        if sources.len() >= MAX_SOURCES && !sources.contains_key(&source) {
            sources.retain(|_, attempts| {
                now.saturating_duration_since(attempts.blocked_until) < MEMORY
            });
            if sources.len() >= MAX_SOURCES {
                let oldest = sources
                    .iter()
                    .min_by_key(|(_, attempts)| attempts.blocked_until)
                    .map(|(source, _)| *source);
                if let Some(oldest) = oldest {
                    sources.remove(&oldest);
                }
            }
        }

        let attempts = sources.entry(source).or_insert(Attempts {
            count: 0,
            blocked_until: now,
        });
        attempts.count = attempts.count.saturating_add(1);
        attempts.blocked_until = match attempts.count.checked_sub(FREE_ATTEMPTS) {
            // 2^16 seconds is far past the cap.
            Some(doublings) => now + (FIRST_DELAY * (1 << doublings.min(16))).min(MAX_DELAY),
            None => now,
        };
        true
    }

    /// Forget the attempts of a source that proved it knows the password.
    ///
    /// Only this user ID is cleared: knowing one password must not reset the
    /// wait for guessing another.
    ///
    /// # Panics
    ///
    /// Panics if the limiter lock is poisoned.
    pub(super) fn succeeded(&self, address: IpAddr, user_id: u8) {
        self.sources
            .lock()
            .expect("auth limiter lock poisoned")
            .remove(&Source::new(address, user_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

    #[test]
    fn waits_double_and_are_capped() {
        let limiter = AuthLimiter::default();
        let mut now = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            assert!(limiter.try_attempt(ADDRESS, 1, now));
        }

        for seconds in [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300] {
            let wait = Duration::from_secs(seconds);
            let almost = wait.saturating_sub(Duration::from_millis(1));
            assert!(!limiter.try_attempt(ADDRESS, 1, now + almost));
            now += wait;
            assert!(limiter.try_attempt(ADDRESS, 1, now));
        }
    }

    #[test]
    fn success_clears_only_that_user() {
        let limiter = AuthLimiter::default();
        let now = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            assert!(limiter.try_attempt(ADDRESS, 1, now));
            assert!(limiter.try_attempt(ADDRESS, 2, now));
        }

        limiter.succeeded(ADDRESS, 2);

        assert!(!limiter.try_attempt(ADDRESS, 1, now));
        assert!(limiter.try_attempt(ADDRESS, 2, now));
    }

    #[test]
    fn sources_are_separate_and_forgotten_after_a_quiet_time() {
        let limiter = AuthLimiter::default();
        let now = Instant::now();
        for _ in 0..FREE_ATTEMPTS {
            assert!(limiter.try_attempt(ADDRESS, 1, now));
        }
        let other = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2));
        assert!(limiter.try_attempt(other, 1, now));

        let later = now + FIRST_DELAY + MEMORY;
        for _ in 0..FREE_ATTEMPTS {
            assert!(limiter.try_attempt(ADDRESS, 1, later));
        }
    }

    #[test]
    fn ipv6_hosts_in_one_subnet_share_a_budget() {
        let limiter = AuthLimiter::default();
        let now = Instant::now();
        let first: IpAddr = "2001:db8::1".parse().expect("address");
        let second: IpAddr = "2001:db8::2".parse().expect("address");
        for _ in 0..FREE_ATTEMPTS {
            assert!(limiter.try_attempt(first, 1, now));
        }

        assert!(!limiter.try_attempt(second, 1, now));
    }

    #[test]
    fn remembered_sources_are_bounded() {
        let limiter = AuthLimiter::default();
        let now = Instant::now();
        for index in 0..=u32::try_from(MAX_SOURCES).expect("fits") {
            assert!(limiter.try_attempt(IpAddr::V4(Ipv4Addr::from(index)), 1, now));
        }

        assert_eq!(limiter.sources.lock().expect("lock").len(), MAX_SOURCES);
    }
}
