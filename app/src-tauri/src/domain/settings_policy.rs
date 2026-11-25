use crate::domain::types::DomainError;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const VALID_UI_SCALES: &[i64] = &[90, 100, 110, 125, 150];
pub const VALID_READING_SCALES: &[i64] = &[100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200];
pub const VALID_BACKUP_RETENTIONS: &[i64] = &[3, 5, 10];
pub const MIN_AUTO_BACKUP_GUARD_SECS: i64 = 12 * 3600;

/// macOS / text / accessibility system shortcuts that CANNOT be overridden (Spec A §3, F §6).
pub fn reserved_system_shortcuts() -> HashSet<&'static str> {
    HashSet::from([
        "⌘ Q", "⌘ W", "⌘ H", "⌘ M", "⌘ C", "⌘ V", "⌘ X", "⌘ A", "⌘ Z", "⌘ ⇧ Z", "⌘ ,",
        "⌘ Tab", "⌘ Space",
    ])
}

pub fn validate_setting_entry(key: &str, value: &Value) -> Result<(), DomainError> {
    match key {
        "appearance.theme" => match value.as_str() {
            Some("light" | "dark" | "system") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid theme")),
        },
        "appearance.locale" => match value.as_str() {
            Some("vi" | "en") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid locale")),
        },
        "appearance.ui_scale" => match value.as_i64() {
            Some(v) if VALID_UI_SCALES.contains(&v) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid ui_scale")),
        },
        "appearance.reading_scale" => match value.as_i64() {
            Some(v) if VALID_READING_SCALES.contains(&v) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid reading_scale")),
        },
        "audio.volume" => match value.as_i64() {
            Some(v) if (0..=100).contains(&v) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "volume must be 0..=100")),
        },
        "notification.reminder_local_time" => {
            let Some(s) = value.as_str() else {
                return Err(DomainError::invalid_input(key, "expected HH:MM"));
            };
            let parts: Vec<&str> = s.split(':').collect();
            if parts.len() == 2 {
                if let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                    if h < 24 && m < 60 {
                        return Ok(());
                    }
                }
            }
            Err(DomainError::invalid_input(key, "invalid HH:MM local time"))
        }
        "advanced.performance" => match value.as_str() {
            Some("auto" | "low" | "normal") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid performance mode")),
        },
        "advanced.motion" => match value.as_str() {
            Some("system" | "reduce") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid motion mode")),
        },
        "advanced.sidebar" => match value.as_str() {
            Some("auto" | "expanded" | "collapsed") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid sidebar preference")),
        },
        "ai.selected_model_id" => match value {
            Value::Null => Ok(()),
            Value::String(s) if s == "qwen3-0.6b" || s == "qwen3-1.7b" => Ok(()),
            _ => Err(DomainError::invalid_input(key, "only qwen3-0.6b or qwen3-1.7b allowed")),
        },
        "backup.frequency" => match value.as_str() {
            Some("daily" | "weekly") => Ok(()),
            _ => Err(DomainError::invalid_input(key, "invalid backup frequency")),
        },
        "backup.retention" => match value.as_i64() {
            Some(v) if VALID_BACKUP_RETENTIONS.contains(&v) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "retention must be 3, 5, or 10")),
        },
        "backup.folder" => match value {
            Value::Null | Value::String(_) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "folder must be string or null")),
        },
        "shortcuts.overrides" => match value {
            Value::Object(_) => Ok(()),
            _ => Err(DomainError::invalid_input(key, "shortcuts.overrides must be object")),
        },
        "audio.enabled"
        | "audio.events.correct"
        | "audio.events.wrong"
        | "audio.events.complete"
        | "audio.events.flip"
        | "audio.events.game"
        | "audio.events.task"
        | "notification.enabled"
        | "notification.daily_review"
        | "notification.task_completion"
        | "notification.quiet_while_learning"
        | "advanced.remember_window"
        | "advanced.prefer_resume"
        | "advanced.focus_on_entry"
        | "advanced.show_fsrs_intervals"
        | "ai.enabled"
        | "backup.enabled" => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(DomainError::invalid_input(key, "expected boolean"))
            }
        }
        _ => Err(DomainError::invalid_input(key, "unknown setting key")),
    }
}

pub fn validate_shortcut_binding(
    action_id: &str,
    keys: &str,
    existing_bindings: &HashMap<String, String>,
) -> Result<(), DomainError> {
    let trimmed = keys.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid_input("keys", "shortcut cannot be empty"));
    }
    if reserved_system_shortcuts().contains(trimmed) {
        return Err(DomainError::new(
            "SHORTCUT_RESERVED",
            "system shortcut cannot be reassigned",
            false,
        ));
    }
    for (other_id, other_keys) in existing_bindings {
        if other_id != action_id && other_keys == trimmed {
            return Err(DomainError::new(
                "SHORTCUT_CONFLICT",
                format!("shortcut already assigned to {other_id}"),
                false,
            ));
        }
    }
    Ok(())
}

/// Verify typed delete-all confirmation string matching Settings locale (Spec F §15):
/// `"XÓA"` (vi) or `"DELETE"` (en) after NFC normalization + trim.
pub fn verify_delete_all_confirmation(typed: &str, locale: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    let norm: String = typed.nfc().collect::<String>().trim().to_string();
    let expected = if locale == "en" { "DELETE" } else { "XÓA" };
    norm == expected
}

/// Compute the next local calendar auto-backup timestamp (UTC ms) advancing from `anchor_ms`
/// by +1 day (daily) or +7 days (weekly) until strictly after `now_ms`, honoring 12h guard (Spec F §12.1).
pub fn compute_next_auto_backup_due_ms(
    anchor_utc_ms: i64,
    last_auto_success_utc_ms: Option<i64>,
    frequency: &str,
    now_utc_ms: i64,
) -> i64 {
    let step_days: i64 = if frequency == "daily" { 1 } else { 7 };
    let anchor_dt = DateTime::<Utc>::from_timestamp_millis(anchor_utc_ms)
        .unwrap_or_else(Utc::now)
        .with_timezone(&Local);
    let mut candidate_date = anchor_dt.date_naive();
    let time = anchor_dt.time();

    let min_allowed_ms = match last_auto_success_utc_ms {
        Some(last) => (last + MIN_AUTO_BACKUP_GUARD_SECS * 1000).max(now_utc_ms),
        None => now_utc_ms,
    };

    for _ in 0..4000 {
        candidate_date = candidate_date
            .checked_add_signed(Duration::days(step_days))
            .unwrap_or(candidate_date);
        let naive = NaiveDateTime::new(candidate_date, time);
        let resolved = Local
            .from_local_datetime(&naive)
            .earliest()
            .or_else(|| {
                // DST spring-forward gap: advance 1 hour to next valid local time
                Local.from_local_datetime(&(naive + Duration::hours(1))).earliest()
            })
            .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
            .unwrap_or(now_utc_ms + step_days * 86_400_000);

        if resolved > min_allowed_ms {
            return resolved;
        }
    }
    now_utc_ms + step_days * 86_400_000
}

/// Local calendar midnight boundaries [start_utc_ms, end_utc_ms) for `now_utc_ms` (Spec C §3, DSH-T16).
pub fn local_day_utc_bounds(now_utc_ms: i64) -> (i64, i64, String) {
    let local_now = DateTime::<Utc>::from_timestamp_millis(now_utc_ms)
        .unwrap_or_else(Utc::now)
        .with_timezone(&Local);
    let today = local_now.date_naive();
    let tomorrow = today + Duration::days(1);
    let start_naive = today.and_hms_opt(0, 0, 0).unwrap();
    let end_naive = tomorrow.and_hms_opt(0, 0, 0).unwrap();

    let start_ms = Local
        .from_local_datetime(&start_naive)
        .earliest()
        .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
        .unwrap_or(now_utc_ms);
    let end_ms = Local
        .from_local_datetime(&end_naive)
        .earliest()
        .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
        .unwrap_or(start_ms + 86_400_000);
    let day_label = format!("{:04}-{:02}-{:02}", today.year(), today.month(), today.day());
    (start_ms, end_ms, day_label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_settings_shortcuts_and_delete_confirmation() {
        assert!(validate_setting_entry("appearance.ui_scale", &json!(150)).is_ok());
        assert!(validate_setting_entry("appearance.ui_scale", &json!(175)).is_err());
        assert!(validate_setting_entry("unknown.key", &json!(true)).is_err());
        assert!(validate_setting_entry("ai.selected_model_id", &json!("qwen3-1.7b")).is_ok());
        assert!(validate_setting_entry("ai.selected_model_id", &json!("llama-70b")).is_err());

        let existing = HashMap::from([("nav.import".into(), "⌘ O".into())]);
        assert_eq!(
            validate_shortcut_binding("nav.search", "⌘ O", &existing).unwrap_err().code,
            "SHORTCUT_CONFLICT"
        );
        assert_eq!(
            validate_shortcut_binding("nav.search", "⌘ Q", &existing).unwrap_err().code,
            "SHORTCUT_RESERVED"
        );
        assert!(validate_shortcut_binding("nav.search", "⌘ ⇧ K", &existing).is_ok());

        // NFD decomposed "XO\u{0301}A" must match NFC "XÓA"
        assert!(verify_delete_all_confirmation("  XO\u{0301}A  ", "vi"));
        assert!(!verify_delete_all_confirmation("xoa", "vi"));
        assert!(verify_delete_all_confirmation("DELETE", "en"));
    }
}
