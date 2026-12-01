//! Compile-fail fixture: no pagination label value exists outside its enum.
//!
//! The variants below must never be added without a corresponding production
//! path; `LimitSource::Clamped` in particular was removed because the users
//! adapter rejects oversized limits before any clamp.

use backend::domain::ports::{LimitSource, PageOutcome, PageTraversal, PaginatedEndpoint};

fn main() {
    let _ = PaginatedEndpoint::WalkSessions;
    let _ = PageTraversal::Backward;
    let _ = PageOutcome::Exhausted;
    let _ = LimitSource::Clamped;
}
