use crate::domain::types::DomainError;
use serde::{Deserialize, Serialize};

/// Non-reading idle cutoff: 300 seconds = 5 minutes (Spec E §14.2, F3-17..19).
pub const NON_READING_IDLE_CUTOFF_MS: i64 = 300_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionScopeKind {
    Chapter,
    Topic,
    TopicReview,
    Global,
    Standalone,
    Retry,
}

/// Weighted reading progress percentage (RULE-PROGRESS, Spec E §14.1, F3-16).
/// - `valid == 0` -> `Ok(None)` (UI renders `—`)
/// - `completed > valid` -> `Err(DATA_CONSISTENCY_ERROR)` (never silently clamp!)
/// - `completed == valid` -> `Ok(Some(100))`
/// - `completed < valid` -> `Ok(Some(min(99, round_half_up(100 * C / V))))`
pub fn compute_read_progress_percent(
    completed: usize,
    valid: usize,
) -> Result<Option<u8>, DomainError> {
    if valid == 0 {
        return Ok(None);
    }
    if completed > valid {
        return Err(DomainError::new(
            "DATA_CONSISTENCY_ERROR",
            format!("completed lessons ({completed}) exceeds valid lessons ({valid})"),
            false,
        ));
    }
    if completed == valid {
        return Ok(Some(100));
    }
    let raw = (completed as f64 * 100.0) / (valid as f64);
    let rounded = (raw + 0.5).floor() as u8;
    Ok(Some(rounded.min(99)))
}

/// Accuracy percentage for objective Q&A / Mini Game first-independent attempts (Spec E §14.2).
/// Never applies cap-99 rule; denominator 0 -> `None` (`—`).
pub fn compute_accuracy_percent(correct: usize, independently_attempted: usize) -> Option<u8> {
    if independently_attempted == 0 {
        return None;
    }
    let raw = (correct.min(independently_attempted) as f64 * 100.0) / (independently_attempted as f64);
    Some((raw + 0.5).floor() as u8)
}

/// RULE-PRACTICE (Spec E §14.1, F3-11..F3-15):
/// Determines whether a completed session grants official chapter-mode practice credit.
/// - Only `scope_kind == Chapter` qualifies (never Global, TopicReview, Retry).
/// - Must be `completed_full` with `planned_count > 0` and compatible `mode_coverage_revision`.
/// - Includes full chapter-scoped Extra Flashcard sessions (even with valid assist, 0 FSRS).
pub fn qualifies_for_chapter_practice_credit(
    scope_kind: SessionScopeKind,
    completed_full: bool,
    planned_count: usize,
    coverage_compatible: bool,
) -> bool {
    scope_kind == SessionScopeKind::Chapter
        && completed_full
        && planned_count > 0
        && coverage_compatible
}

/// RULE-TIME (Spec E §14.2, F3-17..F3-19):
/// Compute billable active duration delta (monotonic ms) for a foreground window segment.
/// - `is_foreground_active`: false when paused, minimized, asleep, Settings focused, modal blocking, or waiting-only.
/// - `is_reading_mode`: true for slide/intro/summary (NO idle cutoff); false for FC/QA/Game (max 300s idle).
pub fn compute_active_duration_delta_ms(
    segment_ms: i64,
    is_foreground_active: bool,
    is_reading_mode: bool,
) -> i64 {
    if !is_foreground_active || segment_ms <= 0 {
        return 0;
    }
    if is_reading_mode {
        segment_ms
    } else {
        segment_ms.min(NON_READING_IDLE_CUTOFF_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f3_16_progress_cap99_and_zero_denominator() {
        assert_eq!(compute_read_progress_percent(199, 200).unwrap(), Some(99));
        assert_eq!(compute_read_progress_percent(200, 200).unwrap(), Some(100));
        assert_eq!(compute_read_progress_percent(0, 0).unwrap(), None);
        assert_eq!(compute_read_progress_percent(26, 45).unwrap(), Some(58)); // DSH-T01
        assert_eq!(compute_read_progress_percent(26, 50).unwrap(), Some(52)); // DSH-T02
        assert!(compute_read_progress_percent(5, 4).is_err());
    }

    #[test]
    fn f3_11_to_f3_15_chapter_practice_credit_rules() {
        // F3-11: chapter full extra qualifies
        assert!(qualifies_for_chapter_practice_credit(
            SessionScopeKind::Chapter, true, 3, true
        ));
        // F3-12: global extra does NOT grant chapter credit
        assert!(!qualifies_for_chapter_practice_credit(
            SessionScopeKind::Global, true, 3, true
        ));
        // F3-13: partial scheduled does NOT grant credit
        assert!(!qualifies_for_chapter_practice_credit(
            SessionScopeKind::Chapter, false, 3, true
        ));
        // F3-15: topic_review / retry do NOT auto-credit chapters
        assert!(!qualifies_for_chapter_practice_credit(
            SessionScopeKind::TopicReview, true, 5, true
        ));
        assert!(!qualifies_for_chapter_practice_credit(
            SessionScopeKind::Retry, true, 2, true
        ));
    }

    #[test]
    fn f3_17_to_f3_19_active_time_rules() {
        // F3-17: non-reading 420s idle -> capped at 300s
        assert_eq!(compute_active_duration_delta_ms(420_000, true, false), 300_000);
        // F3-18: reading 420s foreground -> full 420s
        assert_eq!(compute_active_duration_delta_ms(420_000, true, true), 420_000);
        // F3-19: paused / minimized / sleep / settings focused -> 0
        assert_eq!(compute_active_duration_delta_ms(100_000, false, true), 0);
        assert_eq!(compute_active_duration_delta_ms(100_000, false, false), 0);
    }
}
