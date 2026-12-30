//! Check the production integer decision independently of floating-point delay.

use super::{BoundedAttempt, DeadReason, JobAttemptBudget, JobErrorKind, JobRetryPolicy};
use std::num::NonZeroU32;
use std::time::Duration;

/// Every positive attempt, including the maximum, obeys the tighter limit.
#[kani::proof]
fn retry_requires_room_under_both_limits() {
    let Some(attempt) = NonZeroU32::new(kani::any()) else {
        return;
    };
    let Some(max_attempts) = NonZeroU32::new(kani::any()) else {
        return;
    };
    let stored: u32 = kani::any();
    let policy = JobRetryPolicy {
        max_attempts,
        base_delay: Duration::from_secs(1),
        multiplier: 1.0,
        max_delay: Duration::from_secs(1),
        jitter_fraction: 0.0,
    };
    let delivery = BoundedAttempt::new(attempt, JobAttemptBudget::from_max_attempts(stored));
    assert!(
        matches!(
            policy.terminal_reason(delivery, JobErrorKind::Fatal),
            Some(DeadReason::Fatal)
        ),
        "fatality must take precedence even when attempts are exhausted"
    );
    let terminal = policy.terminal_reason(delivery, JobErrorKind::Retryable);
    let ceiling = max_attempts.get().min(stored);
    assert_eq!(
        terminal,
        (attempt.get() >= ceiling).then_some(DeadReason::Exhausted),
        "retryable deliveries require strict room under the smaller ceiling"
    );
    kani::cover!(attempt.get() == u32::MAX, "the last representable attempt");
    kani::cover!(terminal.is_none(), "a permitted retry");
}
