//! Compile-fail fixture: pagination observations accept only the label enums.
//!
//! Each field below receives a free-form string, so a caller cannot introduce
//! an unbounded Prometheus label value by bypassing the enum vocabulary.

use std::num::NonZeroUsize;

use backend::domain::ports::PaginationPageObservation;

fn main() {
    let _ = PaginationPageObservation {
        endpoint: "users",
        traversal: "first",
        outcome: "terminal",
        limit_source: "default",
        page_limit: NonZeroUsize::new(1).expect("the fixture limit is non-zero"),
        returned_rows: 1,
    };
}
