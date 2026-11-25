use crate::domain::types::{ClozeNormalization, Id, MatchingPair, OrderedStep};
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
        s = s.split_whitespace().collect::<Vec<_>>().join(" ");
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
    // Group by (chapter_id, primary_ku_id)
    let mut groups: BTreeMap<(String, String), Vec<&QaCandidate>> = BTreeMap::new();
    for c in candidates {
        groups
            .entry((c.chapter_id.clone(), c.primary_ku_id.clone()))
            .or_default()
            .push(c);
    }
    for list in groups.values_mut() {
        list.sort_by(|a, b| {
            b.never_attempted
                .cmp(&a.never_attempted)
                .then_with(|| b.last_independent_wrong.cmp(&a.last_independent_wrong))
                .then_with(|| a.order.cmp(&b.order))
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    let mut selected = Vec::new();
    let mut queues: Vec<Vec<&QaCandidate>> = groups.into_values().collect();
    let mut idx = 0usize;
    while selected.len() < max_count {
        let mut progressed = false;
        for q in &mut queues {
            if idx < q.len() {
                selected.push(q[idx].id.clone());
                progressed = true;
                if selected.len() >= max_count {
                    break;
                }
            }
        }
        if !progressed {
            break;
        }
        idx += 1;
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
    submitted: &HashMap<String, String>,
    expected_mapping: &BTreeMap<String, String>,
) -> bool {
    if submitted.len() != expected_mapping.len() {
        return false;
    }
    expected_mapping
        .iter()
        .all(|(blank_id, expected_token)| submitted.get(blank_id) == Some(expected_token))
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
