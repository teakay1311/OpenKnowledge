use crate::domain::types::{ClozeNormalization, Id, MatchingPair, OrderedStep, WordBankToken, TokenReusePolicy, TemplatePayload, DomainError, QaClozeBlank};
use std::collections::{BTreeMap, HashMap};
use unicode_normalization::UnicodeNormalization;

/// Deterministic xorshift64* PRNG for stable session/round shuffling (never reshuffles on resize/resume)
#[derive(Debug, Clone)]
pub struct DeterministicRng(u64);

impl DeterministicRng {
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        if slice.len() < 2 {
            return;
        }
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

/// Normalize a Q-T04 cloze answer strictly preserving Vietnamese diacritics (Spec E §11.1).
pub fn normalize_cloze_answer(raw: &str, rule: &ClozeNormalization) -> String {
    let mut s: String = raw.nfc().collect();
    if rule.trim {
        s = s.trim().to_string();
    }
    if rule.collapse_whitespace {
        let had_leading = !rule.trim && s.chars().next().is_some_and(char::is_whitespace);
        let had_trailing = !rule.trim && s.chars().last().is_some_and(char::is_whitespace);
        let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
        s = if collapsed.is_empty() {
            if had_leading || had_trailing { " ".to_string() } else { String::new() }
        } else {
            format!(
                "{}{}{}",
                if had_leading { " " } else { "" },
                collapsed,
                if had_trailing { " " } else { "" }
            )
        };
    }
    if rule.case_insensitive {
        s = s.to_lowercase();
    }
    s
}

/// Grade a single Q-T04 blank against exact accepted variants (no fuzzy match, no accent folding).
pub fn grade_cloze_blank(
    submitted: &str,
    accepted: &[String],
    rule: &ClozeNormalization,
) -> bool {
    let norm_sub = normalize_cloze_answer(submitted, rule);
    if norm_sub.is_empty() {
        return false;
    }
    accepted
        .iter()
        .any(|ans| normalize_cloze_answer(ans, rule) == norm_sub)
}

#[derive(Debug, Clone)]
pub struct QaCandidate {
    pub id: Id,
    pub chapter_id: Id,
    pub primary_ku_id: Id,
    pub order: i64,
    pub never_attempted: bool,
    pub last_independent_wrong: bool,
}

/// Deterministic Q&A session compiler (Spec E §11.1):
/// Round-robin across chapters -> primary KU groups, prioritizing never-attempted or last-wrong,
/// capping at `max_count` (default 10).
pub fn compile_qa_selection(
    candidates: &[QaCandidate],
    max_count: usize,
    shuffle: bool,
    seed: u64,
) -> Vec<Id> {
    if candidates.is_empty() || max_count == 0 {
        return Vec::new();
    }
    // Nested round-robin: outer across chapters, inner across primary KU queues so later chapters never starve (L-03)
    let mut chapter_groups: BTreeMap<String, BTreeMap<String, Vec<&QaCandidate>>> = BTreeMap::new();
    for c in candidates {
        chapter_groups
            .entry(c.chapter_id.clone())
            .or_default()
            .entry(c.primary_ku_id.clone())
            .or_default()
            .push(c);
    }
    let mut chapter_queues: Vec<(usize, Vec<Vec<&QaCandidate>>)> = chapter_groups
        .into_values()
        .map(|ku_map| {
            let mut ku_queues: Vec<Vec<&QaCandidate>> = ku_map
                .into_values()
                .map(|mut list| {
                    list.sort_by(|a, b| {
                        b.never_attempted
                            .cmp(&a.never_attempted)
                            .then_with(|| b.last_independent_wrong.cmp(&a.last_independent_wrong))
                            .then_with(|| a.order.cmp(&b.order))
                            .then_with(|| a.id.cmp(&b.id))
                    });
                    list.reverse(); // pop from end in O(1)
                    list
                })
                .collect();
            ku_queues.retain(|q| !q.is_empty());
            (0usize, ku_queues)
        })
        .filter(|(_, qs)| !qs.is_empty())
        .collect();

    let mut selected = Vec::new();
    while selected.len() < max_count {
        let mut progressed = false;
        for (ku_cursor, ku_queues) in &mut chapter_queues {
            if ku_queues.is_empty() {
                continue;
            }
            let len = ku_queues.len();
            for offset in 0..len {
                let q_idx = (*ku_cursor + offset) % len;
                if let Some(cand) = ku_queues[q_idx].pop() {
                    selected.push(cand.id.clone());
                    *ku_cursor = (q_idx + 1) % len;
                    progressed = true;
                    break;
                }
            }
            if selected.len() >= max_count {
                break;
            }
        }
        if !progressed {
            break;
        }
    }

    if shuffle {
        let mut rng = DeterministicRng::new(seed);
        rng.shuffle(&mut selected);
    }
    selected
}

/// Partition `N` matching pairs into rounds of size 2..=6 (Spec E §12, A §7):
/// Greedy 6; if remainder == 1, split last 6+1 into 5+2 (e.g., 7 -> [5, 2], 13 -> [6, 5, 2]).
/// If N < 2, returns empty (not playable).
pub fn partition_matching_pairs(pairs: &[MatchingPair]) -> Vec<Vec<MatchingPair>> {
    let n = pairs.len();
    if n < 2 {
        return Vec::new();
    }
    let mut sizes = Vec::new();
    let mut rem = n;
    while rem > 0 {
        if rem == 7 {
            sizes.push(5);
            sizes.push(2);
            rem = 0;
        } else if rem <= 6 {
            sizes.push(rem);
            rem = 0;
        } else {
            sizes.push(6);
            rem -= 6;
        }
    }

    let mut out = Vec::with_capacity(sizes.len());
    let mut offset = 0;
    for sz in sizes {
        out.push(pairs[offset..offset + sz].to_vec());
        offset += sz;
    }
    out
}

/// Shuffle G-T02 ordered steps with a guarantee that the initial arrangement differs from the
/// canonical solution whenever `steps.len() >= 2` (Spec E §12).
pub fn shuffle_order_steps_non_identity(steps: &[OrderedStep], seed: u64) -> Vec<OrderedStep> {
    let mut shuffled = steps.to_vec();
    if shuffled.len() < 2 {
        return shuffled;
    }
    let mut rng = DeterministicRng::new(seed);
    rng.shuffle(&mut shuffled);
    let is_identity = shuffled
        .iter()
        .zip(steps.iter())
        .all(|(a, b)| a.id == b.id);
    if is_identity {
        shuffled.swap(0, 1);
    }
    shuffled
}

/// Validate a G-T04 blank->token assignment against expected mapping & reuse policy.
pub fn grade_game_complete(
    submitted: &HashMap<String,String>, expected: &BTreeMap<String,String>,
    bank: &[WordBankToken], policy: TokenReusePolicy,
) -> bool {
    if submitted.len() != expected.len() || expected.is_empty() { return false; }
    let tokens: HashMap<&str,&str> = bank.iter().map(|token|(token.id.as_str(),token.text.as_str())).collect();
    if tokens.len() != bank.len() { return false; }
    let normalize = |s: &str| s.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let mut used = std::collections::HashSet::new();
    expected.iter().all(|(blank, expected_id)| {
        let Some(actual_id) = submitted.get(blank) else { return false; };
        if policy == TokenReusePolicy::SingleUse && !used.insert(actual_id) { return false; }
        match (tokens.get(actual_id.as_str()),tokens.get(expected_id.as_str())) {
            (Some(actual),Some(expected)) => normalize(actual) == normalize(expected),
            _ => false,
        }
    })
}


#[derive(Debug, Clone)]
pub(crate) struct ResolvedGt04 {
    pub payload: TemplatePayload,
    pub qt04_rules: Option<(Vec<QaClozeBlank>, ClozeNormalization)>,
}
fn invalid_completion(message: impl Into<String>) -> DomainError {
    DomainError::new("CONTENT_INVALID", message.into(), false)
}

pub(crate) fn resolve_gt04(owner: &TemplatePayload, source: Option<&TemplatePayload>) -> Result<ResolvedGt04, DomainError> {
    let TemplatePayload::GT04 { sentence, blanks, word_bank, mapping, reuse_policy, explanation, .. } = owner else {
        return Err(invalid_completion("Expected G-T04 payload."));
    };
    let (mut sentence, mut blanks, mut bank, mut mapping, mut policy, mut explanation) =
        (sentence.clone(), blanks.clone(), word_bank.clone(), mapping.clone(), *reuse_policy, explanation.clone());
    let mut rules = None;
    match source {
        Some(TemplatePayload::QT04 { text, blanks: source_blanks, normalization, explanation: source_explanation }) => {
            sentence.get_or_insert_with(|| text.clone());
            blanks.get_or_insert_with(|| source_blanks.iter().map(|b| b.id.clone()).collect());
            bank.get_or_insert_with(|| source_blanks.iter().map(|b| WordBankToken {
                id: format!("tok-{}", b.id), text: b.accepted_answers.first().cloned().unwrap_or_default(),
            }).collect());
            if explanation.is_none() { explanation = source_explanation.clone(); }
            rules = Some((source_blanks.clone(), normalization.clone()));
        }
        Some(TemplatePayload::GT04 { sentence: ss, blanks: sb, word_bank: sw, mapping: sm, reuse_policy: sp, explanation: se, .. }) => {
            if sentence.is_none() { sentence = ss.clone(); }
            if blanks.is_none() { blanks = sb.clone(); }
            if bank.is_none() { bank = sw.clone(); }
            if mapping.is_none() { mapping = sm.clone(); }
            policy = policy.or(*sp);
            if explanation.is_none() { explanation = se.clone(); }
        }
        Some(_) => return Err(invalid_completion("G-T04 reference must target Q-T04 or G-T04.")),
        None => {}
    }
    let policy = policy.unwrap_or(TokenReusePolicy::SingleUse);
    if mapping.is_none() {
        if let Some((source_blanks, normalization)) = &rules {
            let bank = bank.as_deref().unwrap_or(&[]);
            let blank_ids = blanks.as_deref().unwrap_or(&[]);
            let candidates: Vec<Vec<usize>> = blank_ids.iter().map(|id| {
                source_blanks.iter().find(|b| &b.id == id).map(|b| bank.iter().enumerate()
                    .filter_map(|(i,t)| grade_cloze_blank(&t.text,&b.accepted_answers,normalization).then_some(i)).collect()).unwrap_or_default()
            }).collect();
            let assigned = if policy == TokenReusePolicy::Reusable {
                candidates.iter().map(|row| row.first().copied()).collect()
            } else { assign_single_use_tokens(&candidates,bank.len()) };
            let assigned: Vec<usize> = assigned.ok_or_else(|| invalid_completion("Word bank has no complete assignment."))?;
            mapping = Some(blank_ids.iter().cloned().zip(assigned.into_iter().map(|i| bank[i].id.clone())).collect());
        }
    }
    let result = ResolvedGt04 { payload: TemplatePayload::GT04 {
        cloze_ref: None, sentence, blanks, word_bank: bank, mapping, reuse_policy: Some(policy), explanation,
    }, qt04_rules: rules };
    validate_resolved_completion(&result)?;
    Ok(result)
}
fn validate_resolved_completion(resolved: &ResolvedGt04) -> Result<(), DomainError> {
    crate::domain::validator::validate_template_payload(&resolved.payload).into_domain_error()
        .map_err(|e| invalid_completion(e.message_key))?;
    if let (TemplatePayload::GT04 { blanks: Some(ids), word_bank: Some(bank), mapping: Some(mapping), .. }, Some((rules, normalization))) = (&resolved.payload,&resolved.qt04_rules) {
        if ids.len()!=rules.len() || !ids.iter().all(|id| rules.iter().any(|r| &r.id==id)) {
            return Err(invalid_completion("Linked blanks must match Q-T04 blank IDs."));
        }
        for id in ids {
            let rule=rules.iter().find(|r| &r.id==id).ok_or_else(||invalid_completion("Unknown blank."))?;
            let token=mapping.get(id).and_then(|tid|bank.iter().find(|t| &t.id==tid)).ok_or_else(||invalid_completion("Unknown mapped token."))?;
            if !grade_cloze_blank(&token.text,&rule.accepted_answers,normalization) { return Err(invalid_completion("Mapped token is not an accepted Q-T04 answer.")); }
        }
    }
    Ok(())
}

/// Pure graph adapter shared by DB and package readers; lookup supplies a consistent snapshot.
pub(crate) fn resolve_gt04_reference(
    owner: &TemplatePayload, mut lookup: impl FnMut(&str) -> Result<TemplatePayload,DomainError>,
) -> Result<ResolvedGt04,DomainError> {
    let mut chain=Vec::new();let mut current=owner.clone();let mut seen=std::collections::HashSet::new();
    loop {
        let reference=match &current { TemplatePayload::GT04 {cloze_ref,..} => cloze_ref.as_deref().filter(|s|!s.trim().is_empty()), _=>None };
        let Some(reference)=reference else {break};
        if !seen.insert(reference.to_owned()) {return Err(invalid_completion("Cyclic completion reference."));}
        let source=lookup(reference)?;chain.push(current);current=source;
    }
    let mut result=match current {
        TemplatePayload::GT04 {..}=>resolve_gt04(&current,None)?,
        TemplatePayload::QT04 {..}=>{
            let Some(last)=chain.pop() else {return Err(invalid_completion("Expected G-T04 owner."));};resolve_gt04(&last,Some(&current))?
        }
        _=>return Err(invalid_completion("Invalid completion reference type.")),
    };
    while let Some(parent)=chain.pop() {
        let mut next=resolve_gt04(&parent,Some(&result.payload))?;
        if next.qt04_rules.is_none(){next.qt04_rules=result.qt04_rules;}
        validate_resolved_completion(&next)?;result=next;
    }
    Ok(result)
}

pub(crate) fn grade_resolved_gt04(submitted:&HashMap<String,String>, resolved:&ResolvedGt04)->bool {
    let TemplatePayload::GT04 {mapping:Some(mapping),word_bank:Some(bank),reuse_policy,..}=&resolved.payload else{return false};
    if submitted.len()!=mapping.len(){return false;}
    if let Some((rules,normalization))=&resolved.qt04_rules {
        let mut used=std::collections::HashSet::new();
        rules.iter().all(|rule| {
            let Some(id)=submitted.get(&rule.id) else{return false};
            if *reuse_policy!=Some(TokenReusePolicy::Reusable)&&!used.insert(id){return false;}
            bank.iter().find(|t|&t.id==id).is_some_and(|t|grade_cloze_blank(&t.text,&rule.accepted_answers,normalization))
        })
    } else {grade_game_complete(submitted,mapping,bank,reuse_policy.unwrap_or(TokenReusePolicy::SingleUse))}
}
fn assign_single_use_tokens(candidates: &[Vec<usize>], token_count: usize) -> Option<Vec<usize>> {
    let mut assigned: Vec<Option<usize>> = vec![None; candidates.len()];
    let mut owners: Vec<Option<usize>> = vec![None; token_count];
    for start in 0..candidates.len() {
        let mut queue = std::collections::VecDeque::from([start]);
        let mut seen_blanks = vec![false; candidates.len()]; seen_blanks[start] = true;
        let mut previous = vec![None; token_count];
        let mut free = None;
        'search: while let Some(blank) = queue.pop_front() {
            for &token in &candidates[blank] {
                if previous[token].is_some() { continue; }
                previous[token] = Some(blank);
                match owners[token] {
                    None => { free = Some(token); break 'search; }
                    Some(owner) => if !seen_blanks[owner] { seen_blanks[owner] = true; queue.push_back(owner); },
                }
            }
        }
        let mut token = free?;
        loop {
            let blank = previous[token]?;
            let old = assigned[blank]; assigned[blank] = Some(token); owners[token] = Some(blank);
            match old { Some(old) => token = old, None => break }
        }
    }
    assigned.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_pairs(n: usize) -> Vec<MatchingPair> {
        (0..n)
            .map(|i| MatchingPair {
                id: format!("p{i}"),
                left: format!("Term {i}"),
                right: format!("Def {i}"),
                dependency_refs: vec![],
            })
            .collect()
    }

    #[test]
    fn matching_partition_obeys_spec_sizes() {
        assert!(partition_matching_pairs(&mk_pairs(1)).is_empty());
        let p2: Vec<usize> = partition_matching_pairs(&mk_pairs(2)).iter().map(|g| g.len()).collect();
        assert_eq!(p2, vec![2]);
        let p6: Vec<usize> = partition_matching_pairs(&mk_pairs(6)).iter().map(|g| g.len()).collect();
        assert_eq!(p6, vec![6]);
        let p7: Vec<usize> = partition_matching_pairs(&mk_pairs(7)).iter().map(|g| g.len()).collect();
        assert_eq!(p7, vec![5, 2]);
        let p13: Vec<usize> = partition_matching_pairs(&mk_pairs(13)).iter().map(|g| g.len()).collect();
        assert_eq!(p13, vec![6, 5, 2]);
    }

    #[test]
    fn cloze_grader_preserves_vietnamese_diacritics() {
        let rule = ClozeNormalization::default();
        let accepted = vec!["Chỉ dẫn".to_string()];
        assert!(grade_cloze_blank("  chỉ   dẫn ", &accepted, &rule));
        assert!(!grade_cloze_blank("chi dan", &accepted, &rule)); // no accent folding!
    }

    #[test]
    fn order_shuffle_never_starts_already_solved() {
        let steps = vec![
            OrderedStep { id: "s1".into(), title: None, text: "A".into(), dependency_refs: vec![] },
            OrderedStep { id: "s2".into(), title: None, text: "B".into(), dependency_refs: vec![] },
        ];
        for seed in 0..25 {
            let out = shuffle_order_steps_non_identity(&steps, seed);
            assert_ne!(out[0].id, "s1");
        }
    }
}
