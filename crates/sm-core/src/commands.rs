//! Pure planning helpers for command → skill carry (ADR-0036).
//!
//! Behaviour reference: Python `core/copier.py`
//! (`copy_commands_with_skill_carry`, `find_missing_skills_for_commands`)
//! — when commands are copied to a project, the skills they reference
//! that are not already present are carried along, de-duplicated.
//! The filesystem/deploy half of that flow lives in
//! [`crate::copier`]; this module is only the order-preserving set
//! arithmetic over skill ids, with no I/O.

use sm_domain::SkillId;
use std::collections::HashSet;

/// Merge two ordered id lists: `existing` first (verbatim, in order),
/// then every `incoming` id not already present in the result, in
/// incoming order, de-duplicated within `incoming` itself.
///
/// This is the ordered-merge primitive [`plan_carry`] is built on;
/// both names exist because callers think in different terms ("plan
/// what to carry" vs "merge these two orderings") — there is exactly
/// one implementation.
pub fn merge_order(existing: &[SkillId], incoming: &[SkillId]) -> Vec<SkillId> {
    let mut seen: HashSet<SkillId> = existing.iter().copied().collect();
    let mut merged: Vec<SkillId> = existing.to_vec();
    for id in incoming {
        if seen.insert(*id) {
            merged.push(*id);
        }
    }
    merged
}

/// Plan a command→skills carry (ADR-0036): the skills to end up
/// deployed for a command batch are `existing` (already carried)
/// followed by the `incoming` skills not already present, preserving
/// order and de-duplicating within `incoming`.
///
/// `existing` is preserved verbatim (including any duplicates the
/// caller already holds — repairing pre-existing state is not this
/// function's job); only `incoming` is filtered, against the union of
/// `existing` and the incoming ids already planned. Empty inputs are
/// fine: empty/empty yields empty, empty existing yields the
/// de-duplicated incoming list, empty incoming yields `existing`.
pub fn plan_carry(existing: &[SkillId], incoming: &[SkillId]) -> Vec<SkillId> {
    merge_order(existing, incoming)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic ids so assertions read as plain sequences.
    fn ids(n: u8) -> SkillId {
        // Distinct uuids from a fixed namespace byte; construction
        // start-to-finish within the test only.
        SkillId(uuid::Uuid::from_bytes([n; 16]))
    }

    #[test]
    fn empty_existing_and_empty_incoming_is_empty() {
        assert!(plan_carry(&[], &[]).is_empty());
        assert!(merge_order(&[], &[]).is_empty());
    }

    #[test]
    fn empty_existing_yields_deduped_incoming_in_order() {
        let (a, b) = (ids(1), ids(2));
        assert_eq!(plan_carry(&[], &[a, b]), vec![a, b]);
    }

    #[test]
    fn empty_incoming_returns_existing_verbatim() {
        let (a, b) = (ids(1), ids(2));
        assert_eq!(plan_carry(&[a, b], &[]), vec![a, b]);
    }

    #[test]
    fn appends_only_incoming_not_already_present() {
        let (a, b, c) = (ids(1), ids(2), ids(3));
        assert_eq!(plan_carry(&[a, b], &[b, c]), vec![a, b, c]);
        assert_eq!(plan_carry(&[a, b], &[a, b]), vec![a, b]);
    }

    #[test]
    fn dedupes_within_incoming_preserving_first_occurrence_order() {
        let (a, b, c) = (ids(1), ids(2), ids(3));
        assert_eq!(plan_carry(&[a], &[c, b, c, b, a]), vec![a, c, b]);
        assert_eq!(plan_carry(&[], &[b, a, b, a]), vec![b, a]);
    }

    #[test]
    fn preserves_relative_order_of_both_lists() {
        let (a, b, c, d) = (ids(1), ids(2), ids(3), ids(4));
        assert_eq!(merge_order(&[c, a], &[d, b]), vec![c, a, d, b]);
    }

    #[test]
    fn existing_duplicates_are_preserved_verbatim() {
        // Documented contract: only `incoming` is filtered.
        let (a, b) = (ids(1), ids(2));
        assert_eq!(plan_carry(&[a, a], &[a, b]), vec![a, a, b]);
    }

    #[test]
    fn single_element_cases() {
        let a = ids(1);
        assert_eq!(plan_carry(&[a], &[a]), vec![a]);
        assert_eq!(plan_carry(&[], &[a, a, a]), vec![a]);
    }
}
