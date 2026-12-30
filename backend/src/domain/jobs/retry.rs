//! Pure retry policy and classified failure types for background jobs.
//!
//! The domain decides whether a failure is retryable, why a refused retry is
//! terminal, and how long a retry should wait. Queue adapters supply jitter
//! samples, map the terminal reason to their own stored vocabulary, and perform
//! scheduling.

use std::num::NonZeroU32;
use std::time::Duration;

use thiserror::Error;

use crate::domain::ports::DeadReason;

mod budget;
mod failure;
#[cfg(kani)]
mod proofs;

pub use budget::{BoundedAttempt, JobAttemptBudget};
pub use failure::{JobErrorKind, JobFailure, MAX_JOB_FAILURE_MESSAGE_BYTES};

/// Maximum delay for one retry, regardless of policy configuration.
pub const MAX_BACKOFF_DELAY: Duration = Duration::from_secs(60 * 60);

/// A validated jitter sample from the closed unit interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JitterSample(f64);

impl JitterSample {
    /// Return a deterministic midpoint sample for failure-safe fallbacks.
    ///
    /// # Examples
    ///
    /// ```
    /// use backend::domain::jobs::retry::JitterSample;
    ///
    /// assert_eq!(
    ///     JitterSample::midpoint(),
    ///     JitterSample::new(0.5).expect("the midpoint is valid")
    /// );
    /// ```
    pub const fn midpoint() -> Self {
        Self(0.5)
    }

    /// Construct a sample in the inclusive range `[0, 1]`.
    ///
    /// # Examples
    ///
    /// ```
    /// use backend::domain::jobs::retry::JitterSample;
    ///
    /// let midpoint = JitterSample::new(0.5).expect("the midpoint is valid");
    /// ```
    pub fn new(sample: f64) -> Result<Self, JitterSampleError> {
        if !sample.is_finite() {
            return Err(JitterSampleError::NotFinite);
        }
        if !(0.0..=1.0).contains(&sample) {
            return Err(JitterSampleError::OutOfRange);
        }

        Ok(Self(sample))
    }
}

/// Why a jitter sample could not be constructed.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum JitterSampleError {
    /// The input was NaN or infinite.
    #[error("jitter sample must be finite")]
    NotFinite,
    /// The finite input was outside the inclusive unit interval.
    #[error("jitter sample must be in the range 0..=1")]
    OutOfRange,
}

/// Configuration error returned when a retry policy cannot be bounded safely.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum JobRetryPolicyBuildError {
    /// The base delay must be positive.
    #[error("retry base delay must be greater than zero")]
    ZeroBaseDelay,
    /// The multiplier must be finite and at least one.
    #[error("retry multiplier must be finite and at least 1")]
    InvalidMultiplier,
    /// The maximum delay must be positive.
    #[error("retry maximum delay must be greater than zero")]
    ZeroMaxDelay,
    /// The configured maximum delay exceeds the hard per-delay ceiling.
    #[error("retry maximum delay exceeds MAX_BACKOFF_DELAY")]
    MaxDelayExceedsMaximum,
    /// The jitter fraction must be finite and in the inclusive range `[0, 1]`.
    #[error("retry jitter fraction must be finite and in the range 0..=1")]
    InvalidJitterFraction,
    /// The configured maximum delay plus its largest jitter exceeds the ceiling.
    #[error("retry maximum delay including jitter exceeds MAX_BACKOFF_DELAY")]
    JitteredDelayExceedsMaximum,
}

/// Deterministic decision produced from a retry policy and failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryDecision {
    /// Retry after the given delay.
    Retry {
        /// Delay the queue must wait before redelivering the job.
        delay: Duration,
    },
    /// Stop retrying and dead-letter the job for the given reason.
    DeadLetter {
        /// Terminal classification the dead-letter record must carry.
        reason: DeadReason,
    },
}

/// Exponential retry policy with a validated maximum delay and jitter range.
#[derive(Clone, Debug, PartialEq)]
pub struct JobRetryPolicy {
    max_attempts: NonZeroU32,
    base_delay: Duration,
    multiplier: f64,
    max_delay: Duration,
    jitter_fraction: f64,
}

/// Configuration values validated when building a [`JobRetryPolicy`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JobRetryPolicyConfig {
    /// Maximum number of attempts, including the initial attempt.
    pub max_attempts: NonZeroU32,
    /// Uncapped starting delay; the first retry is clamped to `max_delay`.
    pub base_delay: Duration,
    /// Exponential growth factor, at least `1.0`.
    pub multiplier: f64,
    /// Nominal delay ceiling before jitter is applied.
    pub max_delay: Duration,
    /// Symmetric jitter range as a fraction in `0.0..=1.0`.
    pub jitter_fraction: f64,
}

impl JobRetryPolicyConfig {
    /// Reject a delay curve whose base, growth, or ceiling cannot be bounded.
    ///
    /// Checks run in a fixed order so the reported error names the first
    /// offending value rather than whichever numeric overflow happens first.
    fn validate_delays(&self) -> Result<(), JobRetryPolicyBuildError> {
        if self.base_delay.is_zero() {
            return Err(JobRetryPolicyBuildError::ZeroBaseDelay);
        }
        if !self.multiplier.is_finite() || self.multiplier < 1.0 {
            return Err(JobRetryPolicyBuildError::InvalidMultiplier);
        }
        if self.max_delay.is_zero() {
            return Err(JobRetryPolicyBuildError::ZeroMaxDelay);
        }
        if self.max_delay > MAX_BACKOFF_DELAY {
            return Err(JobRetryPolicyBuildError::MaxDelayExceedsMaximum);
        }
        Ok(())
    }

    /// Reject a jitter fraction that is non-finite, out of range, or pushes the
    /// largest jittered delay past the hard ceiling.
    fn validate_jitter(&self) -> Result<(), JobRetryPolicyBuildError> {
        if !self.jitter_fraction.is_finite() || !(0.0..=1.0).contains(&self.jitter_fraction) {
            return Err(JobRetryPolicyBuildError::InvalidJitterFraction);
        }
        let largest_jittered_delay = self.max_delay.as_secs_f64() * (1.0 + self.jitter_fraction);
        if largest_jittered_delay > MAX_BACKOFF_DELAY.as_secs_f64() {
            return Err(JobRetryPolicyBuildError::JitteredDelayExceedsMaximum);
        }
        Ok(())
    }
}

impl JobRetryPolicy {
    /// Build a retry policy whose largest jittered delay does not exceed the
    /// one-hour hard ceiling.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::NonZeroU32;
    /// use std::time::Duration;
    ///
    /// use backend::domain::jobs::retry::{JobRetryPolicy, JobRetryPolicyConfig};
    ///
    /// let policy = JobRetryPolicy::new(JobRetryPolicyConfig {
    ///     max_attempts: NonZeroU32::new(5).expect("positive attempt limit"),
    ///     base_delay: Duration::from_secs(1),
    ///     multiplier: 2.0,
    ///     max_delay: Duration::from_secs(60),
    ///     jitter_fraction: 0.2,
    /// })
    /// .expect("bounded retry policy");
    /// assert_eq!(policy.max_attempts().get(), 5);
    /// ```
    pub fn new(config: JobRetryPolicyConfig) -> Result<Self, JobRetryPolicyBuildError> {
        config.validate_delays()?;
        config.validate_jitter()?;
        let JobRetryPolicyConfig {
            max_attempts,
            base_delay,
            multiplier,
            max_delay,
            jitter_fraction,
        } = config;

        Ok(Self {
            max_attempts,
            base_delay,
            multiplier,
            max_delay,
            jitter_fraction,
        })
    }

    /// Decide whether to retry a classified failure at the supplied attempt.
    ///
    /// The answer honours both attempt limits a job is subject to: the policy's
    /// own ceiling and the budget the job was enqueued with. Whichever is
    /// lower wins, so an entry whose stored limit has already been reached is
    /// terminal even when the policy would allow more attempts. A terminal
    /// answer names the reason: the failure itself was permanent, or a
    /// retryable failure ran out of attempts.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::NonZeroU32;
    /// use std::time::Duration;
    ///
    /// use backend::domain::jobs::retry::{
    ///     BoundedAttempt, JobAttemptBudget, JobErrorKind, JobRetryPolicy,
    ///     JobRetryPolicyConfig, JitterSample, RetryDecision,
    /// };
    /// use backend::domain::ports::DeadReason;
    ///
    /// let policy = JobRetryPolicy::new(JobRetryPolicyConfig {
    ///     max_attempts: NonZeroU32::new(3).expect("positive attempt limit"),
    ///     base_delay: Duration::from_secs(1),
    ///     multiplier: 2.0,
    ///     max_delay: Duration::from_secs(10),
    ///     jitter_fraction: 0.0,
    /// })
    /// .expect("valid policy configuration");
    /// let jitter = JitterSample::new(0.5).expect("midpoint is valid");
    /// let attempt = NonZeroU32::new(1).expect("positive attempt");
    ///
    /// let permitted = policy.decide(
    ///     BoundedAttempt::new(attempt, JobAttemptBudget::unlimited()),
    ///     JobErrorKind::Retryable,
    ///     jitter,
    /// );
    /// assert_eq!(permitted, RetryDecision::Retry { delay: Duration::from_secs(1) });
    ///
    /// let job_budget = JobAttemptBudget::from_max_attempts(1);
    /// let exhausted = policy.decide(
    ///     BoundedAttempt::new(attempt, job_budget),
    ///     JobErrorKind::Retryable,
    ///     jitter,
    /// );
    /// assert_eq!(
    ///     exhausted,
    ///     RetryDecision::DeadLetter {
    ///         reason: DeadReason::Exhausted,
    ///     }
    /// );
    /// ```
    pub fn decide(
        &self,
        delivery: BoundedAttempt,
        kind: JobErrorKind,
        jitter: JitterSample,
    ) -> RetryDecision {
        match self.terminal_reason(delivery, kind) {
            Some(reason) => RetryDecision::DeadLetter { reason },
            None => RetryDecision::Retry {
                delay: self.backoff_delay(delivery.attempt(), jitter),
            },
        }
    }

    /// Return why a delivery is terminal, or `None` when it may be retried.
    ///
    /// A fatal failure is terminal on its own. A retryable failure is terminal
    /// only once the policy ceiling or the job's stored budget leaves no
    /// further attempt.
    fn terminal_reason(&self, delivery: BoundedAttempt, kind: JobErrorKind) -> Option<DeadReason> {
        match kind {
            JobErrorKind::Fatal => Some(DeadReason::Fatal),
            JobErrorKind::Retryable if !self.permits_another_attempt(delivery) => {
                Some(DeadReason::Exhausted)
            }
            JobErrorKind::Retryable => None,
        }
    }

    /// Report whether both attempt limits leave room for another delivery.
    ///
    /// The policy ceiling and the job's own budget are independent, so the
    /// lower one decides. Keeping the comparison here means [`decide`] weighs
    /// only the failure class against a single answer, rather than repeating
    /// the pair of limit checks whenever it is called.
    ///
    /// [`decide`]: Self::decide
    fn permits_another_attempt(&self, delivery: BoundedAttempt) -> bool {
        delivery.is_permitted() && delivery.attempt() < self.max_attempts
    }

    /// Calculate the exponential delay after applying the validated jitter.
    ///
    /// The exponent starts at zero for attempt one. Large finite or overflowing
    /// curves saturate at the configured maximum before jitter is applied.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::NonZeroU32;
    /// use std::time::Duration;
    ///
    /// use backend::domain::jobs::retry::{
    ///     JobRetryPolicy, JobRetryPolicyConfig, JitterSample,
    /// };
    ///
    /// let policy = JobRetryPolicy::new(JobRetryPolicyConfig {
    ///     max_attempts: NonZeroU32::new(4).expect("positive attempt limit"),
    ///     base_delay: Duration::from_secs(1),
    ///     multiplier: 2.0,
    ///     max_delay: Duration::from_secs(8),
    ///     jitter_fraction: 0.0,
    /// })
    /// .expect("valid policy configuration");
    /// assert_eq!(
    ///     policy.backoff_delay(
    ///         NonZeroU32::new(4).expect("positive attempt"),
    ///         JitterSample::new(0.5).expect("midpoint is valid"),
    ///     ),
    ///     Duration::from_secs(8),
    /// );
    /// ```
    pub fn backoff_delay(&self, attempt: NonZeroU32, jitter: JitterSample) -> Duration {
        let exponent = f64::from(attempt.get() - 1);
        let uncapped_delay = self.base_delay.as_secs_f64() * self.multiplier.powf(exponent);
        let nominal_delay = if uncapped_delay.is_finite() {
            Duration::from_secs_f64(uncapped_delay.min(self.max_delay.as_secs_f64()))
        } else {
            self.max_delay
        };

        let jitter_offset = 2.0 * jitter.0 - 1.0;
        let jitter_factor = 1.0 + self.jitter_fraction * jitter_offset;
        let jittered_seconds = nominal_delay.as_secs_f64() * jitter_factor;

        Duration::from_secs_f64(jittered_seconds.min(MAX_BACKOFF_DELAY.as_secs_f64()))
    }

    /// Return the maximum number of attempts, including the initial attempt.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::NonZeroU32;
    /// use std::time::Duration;
    ///
    /// use backend::domain::jobs::retry::{JobRetryPolicy, JobRetryPolicyConfig};
    ///
    /// let policy = JobRetryPolicy::new(JobRetryPolicyConfig {
    ///     max_attempts: NonZeroU32::new(3).expect("positive attempt limit"),
    ///     base_delay: Duration::from_millis(100),
    ///     multiplier: 2.0,
    ///     max_delay: Duration::from_secs(10),
    ///     jitter_fraction: 0.0,
    /// })
    /// .expect("valid policy configuration");
    /// assert_eq!(policy.max_attempts().get(), 3);
    /// ```
    pub fn max_attempts(&self) -> NonZeroU32 {
        self.max_attempts
    }
}
