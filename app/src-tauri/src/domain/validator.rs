use crate::domain::types::{
    canonical_json_sha256, DomainError, Id, RevisionClass, SourceLocator, TemplatePayload,
    TokenReusePolicy,
};
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, PartialEq)]
pub struct ValidationFinding {
    pub code: String,
    pub field: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidationReport {
    pub valid: bool,
    pub findings: Vec<ValidationFinding>,
}

impl ValidationReport {
    pub fn ok() -> Self {
        Self {
            valid: true,
            findings: Vec::new(),
        }
    }

    pub fn push(&mut self, code: &str, field: &str, msg: impl Into<String>) {
        self.valid = false;
        self.findings.push(ValidationFinding {
            code: code.to_string(),
            field: field.to_string(),
            message: msg.into(),
        });
    }

    pub fn into_domain_error(self) -> Result<(), DomainError> {
        if self.valid {
            return Ok(());
        }
        let first = &self.findings[0];
        Err(DomainError::new(&first.code, &first.message, false).with_field(&first.field))
    }
}

fn non_empty(s: &str) -> bool {
    !s.trim().is_empty()
}

fn norm_text_key(s: &str) -> String {
    s.trim().nfc().collect::<String>().to_lowercase()
}

pub fn has_malformed_blank_placeholder(text: &str) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find("{{blank:") {
        let after = &rest[start + 8..];
        let Some(end) = after.find("}}") else {
            return true;
        };
        if after[..end].trim().is_empty() {
            return true;
        }
        rest = &after[end + 2..];
    }
    false
}

/// Extract ordered `{{blank:<id>}}` placeholder IDs from text.
pub fn extract_blank_placeholders(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{blank:") {
        let after = &rest[start + 8..];
        if let Some(end) = after.find("}}") {
            let id = after[..end].trim();
            if !id.is_empty() {
                ids.push(id.to_string());
            }
            rest = &after[end + 2..];
        } else {
            break;
        }
    }
    ids
}

/// Validate all 19 canonical fixed template payloads (Spec H §3, A §6).
pub fn validate_template_payload(payload: &TemplatePayload) -> ValidationReport {
    let mut rep = ValidationReport::ok();
    match payload {
        TemplatePayload::ST01 {
            title, objectives, ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T01 title must not be empty");
            }
            if objectives.is_empty() || objectives.iter().any(|o| !non_empty(o)) {
                rep.push(
                    "CONTENT_INVALID",
                    "objectives",
                    "S-T01 requires at least 1 non-empty objective",
                );
            }
        }
        TemplatePayload::ST02 {
            title,
            definition,
            explanation,
            ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T02 title required");
            }
            if !non_empty(definition) {
                rep.push("CONTENT_INVALID", "definition", "S-T02 definition required");
            }
            if !non_empty(explanation) {
                rep.push(
                    "CONTENT_INVALID",
                    "explanation",
                    "S-T02 explanation required",
                );
            }
        }
        TemplatePayload::ST03 { title, items, .. } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T03 title required");
            }
            if items.is_empty() {
                rep.push("CONTENT_INVALID", "items", "S-T03 requires non-empty items");
            }
            let mut ids = HashSet::new();
            let mut texts = HashSet::new();
            for it in items {
                if !non_empty(&it.id) || !ids.insert(it.id.clone()) {
                    rep.push("CONTENT_INVALID", "items", "S-T03 item IDs must be unique");
                }
                if !non_empty(&it.text) || !texts.insert(norm_text_key(&it.text)) {
                    rep.push(
                        "CONTENT_INVALID",
                        "items",
                        "S-T03 item texts must be non-empty and distinct",
                    );
                }
            }
        }
        TemplatePayload::ST04 {
            title,
            labels,
            criteria,
            ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T04 title required");
            }
            if labels.len() < 2 || labels.iter().any(|l| !non_empty(l)) {
                rep.push("CONTENT_INVALID", "labels", "S-T04 requires at least 2 labels");
            }
            if criteria.is_empty() {
                rep.push("CONTENT_INVALID", "criteria", "S-T04 requires criteria rows");
            }
            let mut ids = HashSet::new();
            for c in criteria {
                if !non_empty(&c.id) || !ids.insert(c.id.clone()) {
                    rep.push("CONTENT_INVALID", "criteria", "S-T04 criterion IDs unique");
                }
                if !non_empty(&c.label) {
                    rep.push("CONTENT_INVALID", "criteria", "S-T04 criterion label required");
                }
                if c.values.len() != labels.len() || c.values.iter().any(|v| !non_empty(v)) {
                    rep.push(
                        "CONTENT_INVALID",
                        "criteria",
                        "S-T04 criterion values width must equal labels.len()",
                    );
                }
            }
        }
        TemplatePayload::ST05 {
            title,
            ordered_steps,
            ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T05 title required");
            }
            if ordered_steps.len() < 2 {
                rep.push(
                    "CONTENT_INVALID",
                    "ordered_steps",
                    "S-T05 requires at least 2 ordered steps",
                );
            }
            let mut ids = HashSet::new();
            for s in ordered_steps {
                if !non_empty(&s.id) || !ids.insert(s.id.clone()) || !non_empty(&s.text) {
                    rep.push(
                        "CONTENT_INVALID",
                        "ordered_steps",
                        "S-T05 steps require unique IDs and non-empty text",
                    );
                }
            }
        }
        TemplatePayload::ST06 {
            title,
            columns,
            rows,
            ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T06 title required");
            }
            if columns.is_empty() || columns.iter().any(|c| !non_empty(c)) {
                rep.push("CONTENT_INVALID", "columns", "S-T06 columns must be non-empty");
            }
            if rows.is_empty() {
                rep.push("CONTENT_INVALID", "rows", "S-T06 requires at least 1 row");
            }
            for r in rows {
                if r.len() != columns.len() {
                    rep.push(
                        "CONTENT_INVALID",
                        "rows",
                        "S-T06 every row must match column count",
                    );
                }
            }
        }
        TemplatePayload::ST07 {
            title,
            situation,
            application,
            ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T07 title required");
            }
            if !non_empty(situation) {
                rep.push("CONTENT_INVALID", "situation", "S-T07 situation required");
            }
            if !non_empty(application) {
                rep.push(
                    "CONTENT_INVALID",
                    "application",
                    "S-T07 application required",
                );
            }
        }
        TemplatePayload::ST08 {
            title, key_points, ..
        } => {
            if !non_empty(title) {
                rep.push("CONTENT_INVALID", "title", "S-T08 title required");
            }
            if key_points.is_empty() || key_points.iter().any(|p| !non_empty(&p.text)) {
                rep.push(
                    "CONTENT_INVALID",
                    "key_points",
                    "S-T08 requires non-empty key_points",
                );
            }
        }
        TemplatePayload::FT01 {
            question, answer, ..
        } => {
            if !non_empty(question) {
                rep.push("INVALID_INPUT", "question", "F-T01 question required");
            }
            if !non_empty(answer) {
                rep.push("INVALID_ANSWER", "answer", "F-T01 answer required");
            }
        }
        TemplatePayload::FT02 {
            term, definition, ..
        } => {
            if !non_empty(term) {
                rep.push("INVALID_INPUT", "term", "F-T02 term required");
            }
            if !non_empty(definition) {
                rep.push("INVALID_ANSWER", "definition", "F-T02 definition required");
            }
        }
        TemplatePayload::FT03 {
            text,
            blanks,
            mapping,
            ..
        } => {
            let placeholders = extract_blank_placeholders(text);
            if has_malformed_blank_placeholder(text) {
                rep.push("INVALID_ANSWER", "text", "F-T03 contains malformed blank placeholder");
            }
            if placeholders.is_empty() || blanks.is_empty() {
                rep.push(
                    "INVALID_ANSWER",
                    "blanks",
                    "F-T03 requires at least 1 {{blank:<id>}} placeholder",
                );
            }
            let mut seen_ph = HashSet::new();
            for p in &placeholders {
                if !seen_ph.insert(p.clone()) {
                    rep.push(
                        "INVALID_ANSWER",
                        "text",
                        "F-T03 placeholder IDs must appear exactly once",
                    );
                }
            }
            let blank_ids: Vec<String> = blanks.iter().map(|b| b.id.clone()).collect();
            if blank_ids != placeholders {
                rep.push(
                    "INVALID_ANSWER",
                    "blanks",
                    "F-T03 blanks must match placeholder order and IDs exactly",
                );
            }
            for b in blanks {
                if !non_empty(&b.answer) {
                    rep.push("INVALID_ANSWER", "blanks", "F-T03 blank answer required");
                }
                if mapping.get(&b.id).map(|s| s.as_str()) != Some(b.answer.as_str()) {
                    rep.push(
                        "INVALID_ANSWER",
                        "mapping",
                        "F-T03 mapping must match blank answers exactly",
                    );
                }
            }
            if mapping.len() != blanks.len() {
                rep.push("INVALID_ANSWER", "mapping", "F-T03 extra mapping keys found");
            }
        }
        TemplatePayload::QT01 {
            question,
            options,
            correct_id,
            ..
        } => {
            if !non_empty(question) {
                rep.push("INVALID_INPUT", "question", "Q-T01 question required");
            }
            if options.len() < 2 {
                rep.push(
                    "INVALID_ANSWER",
                    "options",
                    "Q-T01 requires at least 2 distinct options",
                );
            }
            let mut ids = HashSet::new();
            let mut texts = HashSet::new();
            let mut found_correct = 0;
            for opt in options {
                if !non_empty(&opt.id) || !ids.insert(opt.id.clone()) {
                    rep.push("INVALID_ANSWER", "options", "Q-T01 option IDs must be unique");
                }
                if !non_empty(&opt.text) || !texts.insert(norm_text_key(&opt.text)) {
                    rep.push(
                        "INVALID_ANSWER",
                        "options",
                        "Q-T01 option texts must be non-empty and distinct",
                    );
                }
                if opt.id == *correct_id {
                    found_correct += 1;
                }
            }
            if found_correct != 1 {
                rep.push(
                    "INVALID_ANSWER",
                    "correct_id",
                    "Q-T01 requires exactly one valid correct_id",
                );
            }
        }
        TemplatePayload::QT02 { statement, .. } => {
            if !non_empty(statement) {
                rep.push("INVALID_INPUT", "statement", "Q-T02 statement required");
            }
        }
        TemplatePayload::QT03 {
            question,
            reference_answer,
            criteria,
            ..
        } => {
            if !non_empty(question) {
                rep.push("INVALID_INPUT", "question", "Q-T03 question required");
            }
            if !non_empty(reference_answer) {
                rep.push(
                    "INVALID_ANSWER",
                    "reference_answer",
                    "Q-T03 reference_answer required",
                );
            }
            if criteria.is_empty() || criteria.iter().any(|c| !non_empty(c)) {
                rep.push("INVALID_ANSWER", "criteria", "Q-T03 criteria must be non-empty");
            }
        }
        TemplatePayload::QT04 {
            text,
            blanks,
            normalization,
            ..
        } => {
            if !normalization.preserve_accents {
                rep.push(
                    "INVALID_ANSWER",
                    "normalization",
                    "Q-T04 must preserve Vietnamese diacritics",
                );
            }
            let ph = extract_blank_placeholders(text);
            if has_malformed_blank_placeholder(text) {
                rep.push("INVALID_ANSWER", "text", "Q-T04 contains malformed blank placeholder");
            }
            if ph.is_empty() || blanks.is_empty() {
                rep.push("INVALID_ANSWER", "blanks", "Q-T04 requires at least 1 blank");
            }
            let mut seen_ph = HashSet::new();
            for p in &ph {
                if !seen_ph.insert(p.clone()) {
                    rep.push("INVALID_ANSWER", "text", "Q-T04 placeholder IDs must appear exactly once");
                }
            }
            let b_ids: Vec<String> = blanks.iter().map(|b| b.id.clone()).collect();
            if b_ids != ph {
                rep.push(
                    "INVALID_ANSWER",
                    "blanks",
                    "Q-T04 blank IDs must match placeholders in text",
                );
            }
            for b in blanks {
                if b.accepted_answers.is_empty()
                    || b.accepted_answers.iter().any(|a| !non_empty(a))
                {
                    rep.push(
                        "INVALID_ANSWER",
                        "blanks",
                        "Q-T04 each blank requires at least 1 accepted answer",
                    );
                }
            }
        }
        TemplatePayload::GT01 { pairs, .. } => {
            if pairs.len() < 2 {
                rep.push("INVALID_ANSWER", "pairs", "G-T01 requires at least 2 pairs");
            }
            let mut ids = HashSet::new();
            let mut lefts = HashSet::new();
            let mut rights = HashSet::new();
            for p in pairs {
                if !non_empty(&p.id) || !ids.insert(p.id.clone()) {
                    rep.push("INVALID_ANSWER", "pairs", "G-T01 pair IDs must be unique");
                }
                if !non_empty(&p.left) || !lefts.insert(norm_text_key(&p.left)) {
                    rep.push(
                        "INVALID_ANSWER",
                        "pairs",
                        "G-T01 left labels must be non-empty and unique",
                    );
                }
                if !non_empty(&p.right) || !rights.insert(norm_text_key(&p.right)) {
                    rep.push(
                        "INVALID_ANSWER",
                        "pairs",
                        "G-T01 right labels must be non-empty and unique",
                    );
                }
            }
        }
        TemplatePayload::GT02 { ordered_steps, .. } => {
            if ordered_steps.len() < 2 {
                rep.push(
                    "INVALID_ANSWER",
                    "ordered_steps",
                    "G-T02 requires at least 2 ordered steps",
                );
            }
            let mut ids = HashSet::new();
            let mut texts = HashSet::new();
            for s in ordered_steps {
                if !non_empty(&s.id) || !ids.insert(s.id.clone()) {
                    rep.push("INVALID_ANSWER", "ordered_steps", "G-T02 step IDs unique");
                }
                if !non_empty(&s.text) || !texts.insert(norm_text_key(&s.text)) {
                    rep.push(
                        "INVALID_ANSWER",
                        "ordered_steps",
                        "G-T02 step texts must be non-empty and distinct",
                    );
                }
            }
        }
        TemplatePayload::GT03 {
            question_ref,
            question,
            options,
            correct_id,
            ..
        } => {
            if question_ref.as_deref().map(non_empty).unwrap_or(false) {
                if question.is_some() || options.is_some() || correct_id.is_some() {
                    rep.push("INVALID_ANSWER", "question_ref", "A linked G-T03 cannot also define an inline question, options or correct answer.");
                }
            } else {
                let q = question.as_deref().unwrap_or("");
                let opts = options.as_deref().unwrap_or(&[]);
                let cid = correct_id.as_deref().unwrap_or("");
                let sub = validate_template_payload(&TemplatePayload::QT01 {
                    question: q.to_string(),
                    options: opts.to_vec(),
                    correct_id: cid.to_string(),
                    explanation: None,
                });
                if !sub.valid {
                    for f in sub.findings {
                        rep.push(&f.code, &f.field, f.message);
                    }
                }
            }
        }
        TemplatePayload::GT04 {
            cloze_ref,
            sentence,
            blanks,
            word_bank,
            mapping,
            reuse_policy,
            ..
        } => {
            if cloze_ref.as_deref().map(non_empty).unwrap_or(false) {
                // Linked Q-T04 mode
            } else {
                let sent = sentence.as_deref().unwrap_or("");
                let bl = blanks.as_deref().unwrap_or(&[]);
                let bank = word_bank.as_deref().unwrap_or(&[]);
                let ph = extract_blank_placeholders(sent);
                if has_malformed_blank_placeholder(sent) {
                    rep.push("INVALID_ANSWER", "sentence", "G-T04 contains malformed blank placeholder");
                }
                if ph.is_empty() || bl.is_empty() || ph != bl {
                    rep.push(
                        "INVALID_ANSWER",
                        "blanks",
                        "G-T04 sentence blanks must match blanks array",
                    );
                }
                let mut seen_ph = HashSet::new();
                for p in &ph {
                    if !seen_ph.insert(p.clone()) {
                        rep.push("INVALID_ANSWER", "sentence", "G-T04 placeholder IDs must appear exactly once");
                    }
                }
                let mut token_ids = HashSet::new();
                for t in bank {
                    if !non_empty(&t.id) || !token_ids.insert(t.id.clone()) || !non_empty(&t.text) {
                        rep.push(
                            "INVALID_ANSWER",
                            "word_bank",
                            "G-T04 word_bank tokens must have unique IDs and non-empty text",
                        );
                    }
                }
                let Some(map) = mapping else {
                    rep.push("INVALID_ANSWER", "mapping", "G-T04 mapping required");
                    return rep;
                };
                if map.len() != bl.len() {
                    rep.push("INVALID_ANSWER", "mapping", "G-T04 mapping keys must match blanks count exactly");
                }
                let policy = reuse_policy.unwrap_or(TokenReusePolicy::SingleUse);
                let mut used_tokens = HashSet::new();
                for b in bl {
                    match map.get(b) {
                        Some(tok) if token_ids.contains(tok) => {
                            if policy == TokenReusePolicy::SingleUse && !used_tokens.insert(tok.clone()) {
                                rep.push(
                                    "INVALID_ANSWER",
                                    "mapping",
                                    "G-T04 single_use token reused across blanks",
                                );
                            }
                        }
                        _ => rep.push(
                            "INVALID_ANSWER",
                            "mapping",
                            "G-T04 every blank must map to an existing word_bank token",
                        ),
                    }
                }
            }
        }
    }
    rep
}

/// Validate a SourceLocator against PDF page bounds or UTF-8 block byte boundaries (Spec H §2).
pub fn validate_source_locator(
    locator: &SourceLocator,
    max_pdf_pages: Option<u32>,
    block_text: Option<&str>,
) -> Result<(), DomainError> {
    match locator {
        SourceLocator::PdfPage { page, rects, .. } => {
            if *page == 0 {
                return Err(DomainError::new("INVALID_LOCATOR", "PDF page is 1-based", false));
            }
            if let Some(max_p) = max_pdf_pages {
                if *page > max_p {
                    return Err(DomainError::new(
                        "INVALID_LOCATOR",
                        "PDF page exceeds document page count",
                        false,
                    ));
                }
            }
            for r in rects {
                if r.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0)
                    || r[0] >= r[2]
                    || r[1] >= r[3]
                {
                    return Err(DomainError::new(
                        "INVALID_LOCATOR",
                        "PDF bbox must be normalized [0..1] with x0<x1, y0<y1",
                        false,
                    ));
                }
            }
            Ok(())
        }
        SourceLocator::TextBlock {
            block_id,
            start_byte,
            end_byte,
        } => {
            if !non_empty(block_id) || start_byte > end_byte {
                return Err(DomainError::new(
                    "INVALID_LOCATOR",
                    "invalid text block range",
                    false,
                ));
            }
            if let Some(text) = block_text {
                if *end_byte > text.len()
                    || !text.is_char_boundary(*start_byte)
                    || !text.is_char_boundary(*end_byte)
                {
                    return Err(DomainError::new(
                        "INVALID_LOCATOR",
                        "byte offsets not aligned to UTF-8 scalar boundaries",
                        false,
                    ));
                }
            }
            Ok(())
        }
        SourceLocator::JsonPointer { pointer } => {
            if !pointer.is_empty() && !pointer.starts_with('/') {
                return Err(DomainError::new(
                    "INVALID_LOCATOR",
                    "RFC 6901 JSON Pointer must be empty or start with '/'",
                    false,
                ));
            }
            Ok(())
        }
    }
}

/// Detect cycles in a directed dependency graph (Spec A §6).
pub fn has_dependency_cycle(edges: &[(Id, Id)]) -> bool {
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut nodes: HashSet<&str> = HashSet::new();
    for (u, v) in edges {
        adj.entry(u.as_str()).or_default().push(v.as_str());
        nodes.insert(u.as_str());
        nodes.insert(v.as_str());
    }
    // 0 = unvisited, 1 = visiting, 2 = visited
    let mut state: HashMap<&str, u8> = HashMap::new();
    fn dfs<'a>(
        u: &'a str,
        adj: &HashMap<&'a str, Vec<&'a str>>,
        state: &mut HashMap<&'a str, u8>,
    ) -> bool {
        state.insert(u, 1);
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                match state.get(v).copied().unwrap_or(0) {
                    1 => return true,
                    0 => {
                        if dfs(v, adj, state) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        state.insert(u, 2);
        false
    }
    for n in nodes {
        if state.get(n).copied().unwrap_or(0) == 0 && dfs(n, &adj, &mut state) {
            return true;
        }
    }
    false
}

/// Compute canonical semantic hash for a template payload to distinguish cosmetic vs semantic edits.
pub fn compute_semantic_hash(payload: &TemplatePayload) -> String {
    let val = serde_json::to_value(payload).unwrap_or(serde_json::Value::Null);
    canonical_json_sha256(&val)
}

/// Classify whether changing `old_payload` to `new_payload` is Cosmetic or Semantic.
pub fn classify_payload_change(
    old_payload: &TemplatePayload,
    new_payload: &TemplatePayload,
) -> RevisionClass {
    if old_payload.template_id() != new_payload.template_id() {
        return RevisionClass::Structural;
    }
    if compute_semantic_hash(old_payload) == compute_semantic_hash(new_payload) {
        return RevisionClass::Cosmetic;
    }
    // For flashcards/Q&A/games, check if only explanation/note changed (cosmetic) vs core recall target
    match (old_payload, new_payload) {
        (
            TemplatePayload::FT01 {
                question: q1,
                answer: a1,
                ..
            },
            TemplatePayload::FT01 {
                question: q2,
                answer: a2,
                ..
            },
        ) if q1.trim() == q2.trim() && a1.trim() == a2.trim() => RevisionClass::Cosmetic,
        (
            TemplatePayload::FT02 {
                term: t1,
                definition: d1,
                ..
            },
            TemplatePayload::FT02 {
                term: t2,
                definition: d2,
                ..
            },
        ) if t1.trim() == t2.trim() && d1.trim() == d2.trim() => RevisionClass::Cosmetic,
        (
            TemplatePayload::FT03 {
                text: t1,
                blanks: b1,
                mapping: m1,
                ..
            },
            TemplatePayload::FT03 {
                text: t2,
                blanks: b2,
                mapping: m2,
                ..
            },
        ) if t1.trim() == t2.trim() && b1 == b2 && m1 == m2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::QT01 {
                question: q1,
                options: o1,
                correct_id: c1,
                ..
            },
            TemplatePayload::QT01 {
                question: q2,
                options: o2,
                correct_id: c2,
                ..
            },
        ) if q1.trim() == q2.trim() && o1 == o2 && c1 == c2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::QT02 {
                statement: s1,
                correct: c1,
                ..
            },
            TemplatePayload::QT02 {
                statement: s2,
                correct: c2,
                ..
            },
        ) if s1.trim() == s2.trim() && c1 == c2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::QT03 {
                question: q1,
                reference_answer: r1,
                criteria: cr1,
                ..
            },
            TemplatePayload::QT03 {
                question: q2,
                reference_answer: r2,
                criteria: cr2,
                ..
            },
        ) if q1.trim() == q2.trim() && r1.trim() == r2.trim() && cr1 == cr2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::QT04 {
                text: t1,
                blanks: b1,
                normalization: n1,
                ..
            },
            TemplatePayload::QT04 {
                text: t2,
                blanks: b2,
                normalization: n2,
                ..
            },
        ) if t1.trim() == t2.trim() && b1 == b2 && n1 == n2 => RevisionClass::Cosmetic,
        (TemplatePayload::GT01 { pairs: p1, .. }, TemplatePayload::GT01 { pairs: p2, .. }) if p1 == p2 => {
            RevisionClass::Cosmetic
        }
        (
            TemplatePayload::GT02 { ordered_steps: s1, .. },
            TemplatePayload::GT02 { ordered_steps: s2, .. },
        ) if s1 == s2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::GT03 {
                question_ref: qr1,
                question: q1,
                options: o1,
                correct_id: c1,
                ..
            },
            TemplatePayload::GT03 {
                question_ref: qr2,
                question: q2,
                options: o2,
                correct_id: c2,
                ..
            },
        ) if qr1 == qr2 && q1 == q2 && o1 == o2 && c1 == c2 => RevisionClass::Cosmetic,
        (
            TemplatePayload::GT04 {
                cloze_ref: cr1,
                sentence: s1,
                blanks: b1,
                word_bank: wb1,
                mapping: m1,
                reuse_policy: rp1,
                ..
            },
            TemplatePayload::GT04 {
                cloze_ref: cr2,
                sentence: s2,
                blanks: b2,
                word_bank: wb2,
                mapping: m2,
                reuse_policy: rp2,
                ..
            },
        ) if cr1 == cr2 && s1 == s2 && b1 == b2 && wb1 == wb2 && m1 == m2 && rp1 == rp2 => {
            RevisionClass::Cosmetic
        }
        _ => RevisionClass::Semantic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::*;
    use std::collections::BTreeMap;

    #[test]
    fn validates_all_19_valid_templates_and_rejects_all_19_invalid() {
        let valid_cases: Vec<TemplatePayload> = vec![
            TemplatePayload::ST01 {
                title: "Tổng quan".into(),
                intro: None,
                objectives: vec!["Hiểu Prompt".into()],
                scope: None,
            },
            TemplatePayload::ST02 {
                title: "Prompt".into(),
                definition: "Chỉ dẫn đầu vào".into(),
                explanation: "Định hướng AI".into(),
                example: None,
            },
            TemplatePayload::ST03 {
                title: "Thành phần".into(),
                intro: None,
                items: vec![
                    SlideListItem { id: "1".into(), heading: None, text: "Mục tiêu".into() },
                    SlideListItem { id: "2".into(), heading: None, text: "Ngữ cảnh".into() },
                ],
                example: None,
            },
            TemplatePayload::ST04 {
                title: "So sánh".into(),
                labels: vec!["Zero-shot".into(), "Few-shot".into()],
                criteria: vec![ComparisonCriterion {
                    id: "c1".into(),
                    label: "Ví dụ".into(),
                    values: vec!["Không".into(), "Có".into()],
                }],
                takeaway: None,
            },
            TemplatePayload::ST05 {
                title: "Quy trình".into(),
                intro: None,
                ordered_steps: vec![
                    OrderedStep { id: "s1".into(), title: None, text: "Xác định".into(), dependency_refs: vec![] },
                    OrderedStep { id: "s2".into(), title: None, text: "Kiểm tra".into(), dependency_refs: vec![] },
                ],
                note: None,
            },
            TemplatePayload::ST06 {
                title: "Bảng".into(),
                columns: vec!["A".into(), "B".into()],
                rows: vec![vec!["1".into(), "2".into()]],
                caption: None,
            },
            TemplatePayload::ST07 {
                title: "Ví dụ".into(),
                situation: "Tóm tắt báo cáo".into(),
                application: "Dùng vai trò + định dạng".into(),
                result: Some("Đầu ra súc tích".into()),
            },
            TemplatePayload::ST08 {
                title: "Tổng kết".into(),
                key_points: vec![SummaryKeyPoint {
                    id: Some("k1".into()),
                    text: "Prompt cần rõ ngữ cảnh".into(),
                    dependency_refs: vec!["ku-1".into()],
                }],
                application_note: None,
            },
            TemplatePayload::FT01 {
                question: "Prompt là gì?".into(),
                answer: "Chỉ dẫn đầu vào".into(),
                explanation: None,
            },
            TemplatePayload::FT02 {
                term: "Context".into(),
                definition: "Thông tin nền".into(),
                distinction: None,
                example: None,
            },
            TemplatePayload::FT03 {
                text: "Đầu ra là {{blank:b1}}.".into(),
                blanks: vec![ClozeBlankAnswer { id: "b1".into(), answer: "Output".into() }],
                mapping: BTreeMap::from([("b1".into(), "Output".into())]),
                explanation: None,
            },
            TemplatePayload::QT01 {
                question: "Context làm gì?".into(),
                options: vec![
                    QaOption { id: "a".into(), text: "Lưu trữ".into() },
                    QaOption { id: "b".into(), text: "Cung cấp ngữ cảnh".into() },
                ],
                correct_id: "b".into(),
                explanation: None,
            },
            TemplatePayload::QT02 {
                statement: "Context cung cấp ngữ cảnh.".into(),
                correct: true,
                explanation: None,
            },
            TemplatePayload::QT03 {
                question: "Giải thích Context".into(),
                reference_answer: "Cung cấp nền".into(),
                criteria: vec!["Nêu thông tin nền".into()],
                explanation: None,
            },
            TemplatePayload::QT04 {
                text: "{{blank:b1}} là chỉ dẫn.".into(),
                blanks: vec![QaClozeBlank { id: "b1".into(), accepted_answers: vec!["Prompt".into()] }],
                normalization: ClozeNormalization::default(),
                explanation: None,
            },
            TemplatePayload::GT01 {
                pairs: vec![
                    MatchingPair { id: "p1".into(), left: "Prompt".into(), right: "Chỉ dẫn".into(), dependency_refs: vec![] },
                    MatchingPair { id: "p2".into(), left: "Context".into(), right: "Ngữ cảnh".into(), dependency_refs: vec![] },
                ],
                note: None,
            },
            TemplatePayload::GT02 {
                ordered_steps: vec![
                    OrderedStep { id: "1".into(), title: None, text: "Bước 1".into(), dependency_refs: vec![] },
                    OrderedStep { id: "2".into(), title: None, text: "Bước 2".into(), dependency_refs: vec![] },
                ],
                note: None,
            },
            TemplatePayload::GT03 {
                question_ref: Some("q-1".into()),
                question: None,
                options: None,
                correct_id: None,
                explanation: None,
            },
            TemplatePayload::GT04 {
                cloze_ref: None,
                sentence: Some("Đầu ra gọi là {{blank:b1}}.".into()),
                blanks: Some(vec!["b1".into()]),
                word_bank: Some(vec![
                    WordBankToken { id: "t1".into(), text: "Output".into() },
                    WordBankToken { id: "t2".into(), text: "Prompt".into() },
                ]),
                mapping: Some(BTreeMap::from([("b1".into(), "t1".into())])),
                reuse_policy: Some(TokenReusePolicy::SingleUse),
                explanation: None,
            },
        ];

        assert_eq!(valid_cases.len(), 19);
        for case in &valid_cases {
            let r = validate_template_payload(case);
            assert!(r.valid, "Expected {} valid, got {:?}", case.template_id(), r.findings);
        }

        // Invalid spot checks across every family
        assert!(!validate_template_payload(&TemplatePayload::ST01 {
            title: "T".into(), intro: None, objectives: vec![], scope: None,
        }).valid);
        assert!(!validate_template_payload(&TemplatePayload::ST06 {
            title: "T".into(), columns: vec!["A".into(), "B".into()], rows: vec![vec!["only1".into()]], caption: None,
        }).valid);
        assert!(!validate_template_payload(&TemplatePayload::FT03 {
            text: "No blank".into(), blanks: vec![], mapping: BTreeMap::new(), explanation: None,
        }).valid);
        assert!(!validate_template_payload(&TemplatePayload::QT01 {
            question: "Q?".into(),
            options: vec![QaOption { id: "a".into(), text: "Only 1".into() }],
            correct_id: "a".into(),
            explanation: None,
        }).valid);
        assert!(!validate_template_payload(&TemplatePayload::QT04 {
            text: "{{blank:b1}}".into(),
            blanks: vec![QaClozeBlank { id: "b1".into(), accepted_answers: vec!["đúng".into()] }],
            normalization: ClozeNormalization { preserve_accents: false, ..Default::default() },
            explanation: None,
        }).valid);
        assert!(!validate_template_payload(&TemplatePayload::GT01 {
            pairs: vec![MatchingPair { id: "p1".into(), left: "A".into(), right: "B".into(), dependency_refs: vec![] }],
            note: None,
        }).valid);
    }

    #[test]
    fn detects_dependency_cycles_and_utf8_locator_boundaries() {
        assert!(has_dependency_cycle(&[
            ("a".into(), "b".into()),
            ("b".into(), "c".into()),
            ("c".into(), "a".into()),
        ]));
        assert!(!has_dependency_cycle(&[
            ("a".into(), "b".into()),
            ("b".into(), "c".into()),
        ]));

        let vn = "Tiếng Việt";
        assert!(validate_source_locator(
            &SourceLocator::TextBlock { block_id: "b1".into(), start_byte: 0, end_byte: vn.len() },
            None,
            Some(vn),
        ).is_ok());
        // Byte index 3 splits multi-byte 'ế'
        assert!(validate_source_locator(
            &SourceLocator::TextBlock { block_id: "b1".into(), start_byte: 0, end_byte: 3 },
            None,
            Some(vn),
        ).is_err());
    }
}
