use crate::domain::types::DomainError;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const VALID_UI_SCALES: &[i64] = &[90, 100, 110, 125, 150];
pub const VALID_READING_SCALES: &[i64] = &[100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200];
pub const VALID_BACKUP_RETENTIONS: &[i64] = &[3, 5, 10];
pub const MIN_AUTO_BACKUP_GUARD_SECS: i64 = 12 * 3600;

/// Canonicalize a shortcut string (normalize whitespace, case, and macOS modifier order `⌃ ⌥ ⇧ ⌘`)
/// so reserved/conflict comparisons cannot be bypassed by modifier reordering or spacing.
pub fn canonicalize_shortcut(keys: &str) -> String {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut cmd = false;
    let mut rest: Vec<String> = Vec::new();
    for raw in keys.split_whitespace() {
        match raw.to_ascii_lowercase().as_str() {
            "⌃" | "ctrl" | "control" => ctrl = true,
            "⌥" | "alt" => alt = true,
            "⇧" | "shift" => shift = true,
            "⌘" | "cmd" | "meta" => cmd = true,
            "-" | "−" => rest.push("−".into()),
            _ => {
                let tok = raw;
                if tok.chars().count() == 1 {
                    rest.push(tok.to_uppercase());
                } else if let Some(arrow) = match tok.to_ascii_lowercase().as_str() {
                    "arrowleft" => Some("←"), "arrowright" => Some("→"),
                    "arrowup" => Some("↑"), "arrowdown" => Some("↓"), _ => None,
                } { rest.push(arrow.into());
                } else if tok.eq_ignore_ascii_case("tab") {
                    rest.push("Tab".into());
                } else if tok.eq_ignore_ascii_case("space") {
                    rest.push("Space".into());
                } else if tok.eq_ignore_ascii_case("esc") || tok.eq_ignore_ascii_case("escape") {
                    rest.push("Esc".into());
                } else {
                    rest.push(tok.to_string());
                }
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    if ctrl { out.push("⌃".into()); }
    if alt { out.push("⌥".into()); }
    if shift { out.push("⇧".into()); }
    if cmd { out.push("⌘".into()); }
    out.extend(rest);
    out.join(" ")
}

const DEFAULT_SHORTCUTS: &[(&str, &str, bool)] = &[
    ("nav.dashboard", "⌘ 1", true),
    ("nav.library", "⌘ 2", true),
    ("nav.learning", "⌘ 3", true),
    ("nav.search", "⌘ K", true),
    ("nav.settings", "⌘ ,", false),
    ("file.import", "⌘ O", true),
    ("file.new_topic", "⌘ N", true),
    ("edit.find", "⌘ F", false),
    ("file.save", "⌘ S", false),
    ("edit.undo", "⌘ Z", false),
    ("learn.slide_prev", "←", true),
    ("learn.slide_next", "→", true),
    ("learn.fc_flip", "Space", true),
    ("learn.fc_again", "1", true),
    ("learn.fc_hard", "2", true),
    ("learn.fc_good", "3", true),
    ("learn.fc_easy", "4", true),
    ("learn.qa_choice", "A–D", false),
    ("view.sidebar", "⌘ B", true),
    ("view.zoom_in", "⌘ +", false),
    ("view.zoom_out", "⌘ −", false),
    ("view.zoom_reset", "⌘ 0", false),
    ("view.fullscreen", "⌃ ⌘ F", false),
    ("sys.esc", "Esc", false),
    ("sys.close", "⌘ W", false),
    ("sys.quit", "⌘ Q", false),
];

/// macOS / text / accessibility system shortcuts that CANNOT be overridden (Spec A §3, F §6).
pub fn reserved_system_shortcuts() -> HashSet<&'static str> {
    HashSet::from([
        "⌘ Q", "⌘ W", "⌘ H", "⌘ M", "⌘ C", "⌘ V", "⌘ X", "⌘ A", "⌘ Z", "⇧ ⌘ Z", "⌘ ,",
        "⌘ F", "⌘ S", "⌘ +", "⌘ =", "⌘ −", "⌘ 0", "⌃ ⌘ F", "Esc", "Tab", "⌘ Tab", "⌘ Space",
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
            if parts.len() == 2
                && parts[0].len() == 2
                && parts[1].len() == 2
                && parts[0].bytes().all(|b| b.is_ascii_digit())
                && parts[1].bytes().all(|b| b.is_ascii_digit())
            {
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
            Value::Object(map) => {
                let mut parsed: HashMap<String, String> = HashMap::new();
                for (action_id, v) in map {
                    let Some(binding) = v.as_str() else {
                        return Err(DomainError::invalid_input(key, "shortcut override value must be string"));
                    };
                    parsed.insert(action_id.clone(), binding.trim().to_string());
                }
                for (action_id, binding) in &parsed {
                    validate_shortcut_binding(action_id, binding, &parsed)?;
                }
                Ok(())
            }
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
    let (_, _, editable) = DEFAULT_SHORTCUTS.iter().find(|(id, _, _)| *id == action_id)
        .ok_or_else(|| DomainError::invalid_input("action_id", "unknown shortcut action"))?;
    if !editable {
        return Err(DomainError::new(
            "SHORTCUT_RESERVED",
            "system or non-editable shortcut cannot be reassigned",
            false,
        ));
    }
    let canonical = canonicalize_shortcut(keys);
    let main_keys:Vec<_> = canonical.split_whitespace().filter(|key|!matches!(*key,"⌃"|"⌥"|"⇧"|"⌘")).collect();
    let valid_key = main_keys.first().is_some_and(|key| {
        let single = key.chars().count() == 1 && !key.chars().any(|c| c.is_control() || matches!(c, '⌃' | '⌥' | '⇧' | '⌘'));
        let function = key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
        single || function || matches!(*key, "Tab" | "Space" | "Esc" | "Enter" | "Return" | "Backspace" | "Delete" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown")
    });
    if main_keys.len() != 1 || !valid_key {
        return Err(DomainError::invalid_input("keys","shortcut requires one main key separated by spaces"));
    }
    if reserved_system_shortcuts().contains(canonical.as_str()) {
        return Err(DomainError::new(
            "SHORTCUT_RESERVED",
            "system shortcut cannot be reassigned",
            false,
        ));
    }
    for (other_id, other_keys) in existing_bindings {
        if other_id != action_id && canonicalize_shortcut(other_keys) == canonical {
            return Err(DomainError::new(
                "SHORTCUT_CONFLICT",
                format!("shortcut already assigned to {other_id}"),
                false,
            ));
        }
    }
    for (other_id, default_keys, _) in DEFAULT_SHORTCUTS {
        if *other_id != action_id
            && !existing_bindings.contains_key(*other_id)
            && canonicalize_shortcut(default_keys) == canonical
        {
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
        .or_else(|| Local.from_local_datetime(&(start_naive + Duration::hours(1))).earliest())
        .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
        .unwrap_or(now_utc_ms);
    let end_ms = Local
        .from_local_datetime(&end_naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(end_naive + Duration::hours(1))).earliest())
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
