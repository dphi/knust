//! Settings and outcome reports of the group-address refresh.

use std::fmt::{Debug, Formatter};
use std::sync::Arc;
use std::time::Duration;

use crate::protocol::address::RawGroupAddress;

/// How long a refresh read waits for a value by default.
pub const DEFAULT_ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether a refresh read was answered. Each refresh read gets exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefreshOutcome {
    /// A value (`GroupValueResponse` or `GroupValueWrite`) arrived within
    /// the answer timeout.
    Answered,
    /// No value arrived within the answer timeout.
    Unanswered {
        /// Unanswered reads in a row, counting this one.
        in_a_row: u64,
    },
}

/// The result of one refresh read of a group address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RefreshEvent {
    /// The group address that was read.
    pub address: RawGroupAddress,
    /// What happened.
    pub outcome: RefreshOutcome,
}

impl RefreshEvent {
    /// A report for `address`, for example to test a listener.
    #[must_use]
    pub fn new(address: RawGroupAddress, outcome: RefreshOutcome) -> Self {
        Self { address, outcome }
    }
}

/// Receives the refresh reports of one group address.
#[derive(Clone)]
pub struct RefreshListener(Arc<dyn Fn(RefreshEvent) + Send + Sync>);

impl RefreshListener {
    /// Wrap a function that receives refresh reports.
    pub fn new(listener: impl Fn(RefreshEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(listener))
    }

    pub(crate) fn report(&self, event: RefreshEvent) {
        (self.0)(event);
    }
}

impl Debug for RefreshListener {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("RefreshListener")
    }
}

/// How a group address is refreshed.
///
/// A plain [`Duration`] converts into a config with that TTL, the default
/// answer timeout and no listener.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RefreshConfig {
    /// A value older than this is refreshed with a `GroupValueRead`.
    pub ttl: Duration,
    /// How long a refresh read waits for a value before it counts as
    /// unanswered.
    pub answer_timeout: Duration,
    /// Called for every [`RefreshEvent`] of the address, outside any lock.
    pub listener: Option<RefreshListener>,
}

impl RefreshConfig {
    /// Refresh after `ttl` without a value, with the default answer timeout.
    #[must_use]
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            answer_timeout: DEFAULT_ANSWER_TIMEOUT,
            listener: None,
        }
    }

    /// Wait `timeout` for an answer before a read counts as unanswered.
    #[must_use]
    pub fn with_answer_timeout(mut self, timeout: Duration) -> Self {
        self.answer_timeout = timeout;
        self
    }

    /// Report every refresh outcome of the address to `listener`.
    #[must_use]
    pub fn on_event(mut self, listener: impl Fn(RefreshEvent) + Send + Sync + 'static) -> Self {
        self.listener = Some(RefreshListener::new(listener));
        self
    }
}

impl From<Duration> for RefreshConfig {
    fn from(ttl: Duration) -> Self {
        Self::new(ttl)
    }
}
