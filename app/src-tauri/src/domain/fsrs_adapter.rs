use crate::domain::types::{DomainError, Id};
use fsrs::{MemoryState, FSRS};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const FSRS_DESIRED_RETENTION: f32 = 0.90;
pub const FSRS_ADAPTER_VERSION: &str = "fsrs-6.6.2-v1";
pub const SHORT_STEP_AGAIN_SECS: i64 = 10 * 60; // 10 minutes (Spec E §10.3)
pub const SHORT_STEP_HARD_SECS: i64 = 15 * 60; // 15 minutes
pub const MIN_REVIEW_DAYS: i64 = 1;
pub const MAX_REVIEW_DAYS: i64 = 36_500;
pub const SECS_PER_DAY: i64 = 86_400;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FsrsRating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl FsrsRating {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Again),
            2 => Some(Self::Hard),
            3 => Some(Self::Good),
            4 => Some(Self::Easy),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CardScheduleState {
    Learning,
    Review,
    Relearning,
}

impl CardScheduleState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Learning => "learning",
            Self::Review => "review",
            Self::Relearning => "relearning",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "learning" => Some(Self::Learning),
            "review" => Some(Self::Review),
            "relearning" => Some(Self::Relearning),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlashcardSchedule {
    pub card_id: Id,
    pub recall_revision_id: Id,
    pub schedule_version: i64,
    pub state: CardScheduleState,
    pub stability: f32,
    pub difficulty: f32,
    pub due_at_ms: i64,
    pub last_review_at_ms: i64,
    pub reps: i64,
    pub lapses: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QuotedOutcome {
    pub rating: FsrsRating,
    pub next_state: CardScheduleState,
    pub stability: f32,
    pub difficulty: f32,
    pub duration_secs: i64,
    pub is_short_step: bool,
    pub display_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IntervalQuote {
    pub quote_id: Id,
    pub generation_id: Id,
    pub card_id: Id,
    pub recall_revision_id: Id,
    pub expected_schedule_version: i64,
    pub elapsed_days: u32,
    pub computed_at_ms: i64,
    pub again: QuotedOutcome,
    pub hard: QuotedOutcome,
    pub good: QuotedOutcome,
    pub easy: QuotedOutcome,
}

impl IntervalQuote {
    pub fn outcome_for(&self, rating: FsrsRating) -> &QuotedOutcome {
        match rating {
            FsrsRating::Again => &self.again,
            FsrsRating::Hard => &self.hard,
            FsrsRating::Good => &self.good,
            FsrsRating::Easy => &self.easy,
        }
    }
}

fn round_half_up_days(interval_days: f32) -> i64 {
    let rounded = (interval_days as f64 + 0.5).floor() as i64;
    rounded.clamp(MIN_REVIEW_DAYS, MAX_REVIEW_DAYS)
}

pub fn format_duration_vi(duration_secs: i64) -> String {
    if duration_secs < 3600 {
        format!("{} phút", (duration_secs / 60).max(1))
    } else if duration_secs < SECS_PER_DAY {
        format!("{} giờ", duration_secs / 3600)
    } else {
        let days = duration_secs / SECS_PER_DAY;
        if days < 30 {
            format!("{} ngày", days)
        } else if days < 365 {
            format!("{} tháng", (days as f64 / 30.0).round() as i64)
        } else {
            format!("{:.1} năm", days as f64 / 365.0)
        }
    }
}

/// Compute elapsed days strictly blocking clock rollback (Spec E §10.3).
pub fn compute_elapsed_days(
    previous: Option<&FlashcardSchedule>,
    now_ms: i64,
) -> Result<u32, DomainError> {
    let Some(prev) = previous else {
        return Ok(0);
    };
    if now_ms < prev.last_review_at_ms {
        return Err(DomainError::new(
            "CLOCK_ROLLBACK_DETECTED",
            "system clock moved backward before last review timestamp",
            true,
        ));
    }
    let elapsed_secs = (now_ms - prev.last_review_at_ms) / 1000;
    Ok((elapsed_secs / SECS_PER_DAY) as u32)
}

/// Generate a versioned `IntervalQuote` using pinned `fsrs = "=6.6.2"`.
pub fn quote_intervals(
    generation_id: &str,
    card_id: &str,
    recall_revision_id: &str,
    previous: Option<&FlashcardSchedule>,
    now_ms: i64,
) -> Result<IntervalQuote, DomainError> {
    let elapsed_days = compute_elapsed_days(previous, now_ms)?;
    let fsrs = FSRS::default();

    let prev_mem = previous.map(|s| MemoryState {
        stability: s.stability,
        difficulty: s.difficulty,
    });
    let next = fsrs
        .next_states(prev_mem, FSRS_DESIRED_RETENTION, elapsed_days)
        .map_err(|e| {
            DomainError::new("SCHEDULER_ERROR", format!("FSRS next_states failed: {e}"), false)
        })?;

    let is_review_origin = matches!(previous.map(|p| p.state), Some(CardScheduleState::Review));

    let make_outcome = |rating: FsrsRating, mem: MemoryState, interval_days: f32| -> Result<QuotedOutcome, DomainError> {
        if !mem.stability.is_finite()
            || mem.stability <= 0.0
            || !mem.difficulty.is_finite()
            || !interval_days.is_finite()
        {
            return Err(DomainError::new(
                "SCHEDULER_ERROR",
                "FSRS returned non-finite memory state",
                false,
            ));
        }

        let (next_state, duration_secs, is_short_step) = match rating {
            FsrsRating::Again => {
                let st = if is_review_origin
                    || matches!(previous.map(|p| p.state), Some(CardScheduleState::Relearning))
                {
                    CardScheduleState::Relearning
                } else {
                    CardScheduleState::Learning
                };
                (st, SHORT_STEP_AGAIN_SECS, true)
            }
            FsrsRating::Hard if !is_review_origin => {
                let st = match previous.map(|p| p.state) {
                    Some(CardScheduleState::Relearning) => CardScheduleState::Relearning,
                    _ => CardScheduleState::Learning,
                };
                (st, SHORT_STEP_HARD_SECS, true)
            }
            FsrsRating::Hard | FsrsRating::Good | FsrsRating::Easy => {
                let days = round_half_up_days(interval_days);
                (CardScheduleState::Review, days * SECS_PER_DAY, false)
            }
        };

        Ok(QuotedOutcome {
            rating,
            next_state,
            stability: mem.stability,
            difficulty: mem.difficulty.clamp(1.0, 10.0),
            duration_secs,
            is_short_step,
            display_label: format_duration_vi(duration_secs),
        })
    };

    Ok(IntervalQuote {
        quote_id: Uuid::new_v4().to_string(),
        generation_id: generation_id.to_string(),
        card_id: card_id.to_string(),
        recall_revision_id: recall_revision_id.to_string(),
        expected_schedule_version: previous.map(|p| p.schedule_version).unwrap_or(0),
        elapsed_days,
        computed_at_ms: now_ms,
        again: make_outcome(FsrsRating::Again, next.again.memory, next.again.interval)?,
        hard: make_outcome(FsrsRating::Hard, next.hard.memory, next.hard.interval)?,
        good: make_outcome(FsrsRating::Good, next.good.memory, next.good.interval)?,
        easy: make_outcome(FsrsRating::Easy, next.easy.memory, next.easy.interval)?,
    })
}

/// Apply a verified quote at `commit_at_ms`, re-checking generation, card, schedule_version,
/// recall_revision, clock rollback, and elapsed_days consistency (Spec E §10.3).
pub fn apply_quoted_rating(
    quote: &IntervalQuote,
    rating: FsrsRating,
    previous: Option<&FlashcardSchedule>,
    commit_at_ms: i64,
    expected_generation_id: &str,
    expected_card_id: &str,
    current_recall_revision_id: &str,
) -> Result<FlashcardSchedule, DomainError> {
    let cur_ver = previous.map(|p| p.schedule_version).unwrap_or(0);
    if quote.generation_id != expected_generation_id
        || quote.card_id != expected_card_id
        || quote.recall_revision_id != current_recall_revision_id
        || previous.map(|p| p.card_id.as_str() != expected_card_id).unwrap_or(false)
    {
        return Err(DomainError::conflict(
            "QUOTE_STALE_REVISION",
            "card revision or generation changed since quote was issued",
            Some(cur_ver),
        ));
    }
    if cur_ver != quote.expected_schedule_version {
        return Err(DomainError::conflict(
            "SCHEDULE_VERSION_CONFLICT",
            "card schedule changed since quote was issued",
            Some(cur_ver),
        ));
    }
    if commit_at_ms < quote.computed_at_ms {
        return Err(DomainError::conflict(
            "CLOCK_ROLLBACK_DETECTED",
            "system clock moved backward since quote was computed",
            Some(cur_ver),
        ));
    }
    let elapsed_now = compute_elapsed_days(previous, commit_at_ms)?;
    if elapsed_now != quote.elapsed_days {
        return Err(DomainError::conflict(
            "QUOTE_EXPIRED",
            "elapsed days changed since quote was computed; refresh intervals",
            Some(cur_ver),
        ));
    }

    let out = quote.outcome_for(rating);
    let prev_reps = previous.map(|p| p.reps).unwrap_or(0);
    let prev_lapses = previous.map(|p| p.lapses).unwrap_or(0);
    let next_lapses = if rating == FsrsRating::Again
        && matches!(previous.map(|p| p.state), Some(CardScheduleState::Review))
    {
        prev_lapses + 1
    } else {
        prev_lapses
    };

    Ok(FlashcardSchedule {
        card_id: quote.card_id.clone(),
        recall_revision_id: quote.recall_revision_id.clone(),
        schedule_version: cur_ver + 1,
        state: out.next_state,
        stability: out.stability,
        difficulty: out.difficulty,
        due_at_ms: commit_at_ms + out.duration_secs * 1000,
        last_review_at_ms: commit_at_ms,
        reps: prev_reps + 1,
        lapses: next_lapses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fsrs_662_new_card_short_steps_and_review_intervals() {
        let t0 = 1_700_000_000_000i64;
        let q = quote_intervals("gen-1", "card-1", "rev-1", None, t0).unwrap();

        assert_eq!(q.again.next_state, CardScheduleState::Learning);
        assert_eq!(q.again.duration_secs, 600);
        assert!(q.again.is_short_step);

        assert_eq!(q.hard.next_state, CardScheduleState::Learning);
        assert_eq!(q.hard.duration_secs, 900);
        assert!(q.hard.is_short_step);

        assert_eq!(q.good.next_state, CardScheduleState::Review);
        assert!(!q.good.is_short_step);
        assert!(q.good.duration_secs >= SECS_PER_DAY);

        assert_eq!(q.easy.next_state, CardScheduleState::Review);
        assert!(q.easy.duration_secs >= q.good.duration_secs);

        let committed = apply_quoted_rating(&q, FsrsRating::Good, None, t0 + 1000, "gen-1", "card-1", "rev-1").unwrap();
        assert_eq!(committed.schedule_version, 1);
        assert_eq!(committed.reps, 1);
        assert_eq!(committed.due_at_ms, t0 + 1000 + q.good.duration_secs * 1000);
    }

    #[test]
    fn fsrs_blocks_clock_rollback_and_stale_quote() {
        let t0 = 1_700_000_000_000i64;
        let q1 = quote_intervals("gen-1", "card-1", "rev-1", None, t0).unwrap();
        let sched1 = apply_quoted_rating(&q1, FsrsRating::Good, None, t0, "gen-1", "card-1", "rev-1").unwrap();

        // Clock rollback before last_review_at_ms must fail
        let err = quote_intervals("gen-1", "card-1", "rev-1", Some(&sched1), t0 - 5000).unwrap_err();
        assert_eq!(err.code, "CLOCK_ROLLBACK_DETECTED");

        // Stale recall revision must fail
        let err_rev = apply_quoted_rating(&q1, FsrsRating::Good, None, t0 + 1000, "gen-1", "card-1", "rev-2").unwrap_err();
        assert_eq!(err_rev.code, "QUOTE_STALE_REVISION");

        // Stale schedule version conflict
        let err_ver = apply_quoted_rating(&q1, FsrsRating::Good, Some(&sched1), t0 + 1000, "gen-1", "card-1", "rev-1").unwrap_err();
        assert_eq!(err_ver.code, "SCHEDULE_VERSION_CONFLICT");

        // Hard from Review produces review interval >= 1 day (not 15m short step)
        let t2 = t0 + 3 * SECS_PER_DAY * 1000;
        let q2 = quote_intervals("gen-1", "card-1", "rev-1", Some(&sched1), t2).unwrap();
        assert_eq!(q2.hard.next_state, CardScheduleState::Review);
        assert!(!q2.hard.is_short_step);
        assert!(q2.hard.duration_secs >= SECS_PER_DAY);
    }
}
