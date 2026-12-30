//! Model the number of deliveries remaining after a failed one-based attempt.
//! Assumes stable budgets and increasing attempts, even across a restart.
//! Queue persistence, fatality and delay sampling are outside this model.
use vstd::prelude::*;

verus! {
spec fn remaining(attempt: nat, policy: nat, stored: nat) -> nat {
    let ceiling = if policy < stored { policy } else { stored };
    if attempt < ceiling { (ceiling - attempt) as nat } else { 0 }
}

proof fn strict_room(attempt: nat, policy: nat, stored: nat)
    ensures
        remaining(attempt, policy, stored) > 0 <==> (attempt < policy && attempt < stored),
        remaining(attempt, policy, stored) > 0 ==>
            remaining(attempt + 1, policy, stored) + 1 == remaining(attempt, policy, stored),
{
}

proof fn restart_cannot_restore_budget(first: nat, resumed: nat, policy: nat, stored: nat)
    requires first <= resumed
    ensures remaining(resumed, policy, stored) <= remaining(first, policy, stored)
{
}
}

fn main() {}
