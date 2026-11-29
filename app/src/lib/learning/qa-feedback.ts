type ClozeRule = { trim?: boolean; collapse_whitespace?: boolean; case_insensitive?: boolean };

// Rust char::is_whitespace uses Unicode White_Space (no BOM).
const whitespace = /\p{White_Space}+/gu;
const edges = /^\p{White_Space}+|\p{White_Space}+$/gu;

export function normalizeClozeAnswer(value: string, rule: ClozeRule = {}): string {
  let normalized = value.normalize('NFC');
  if (rule.trim !== false) normalized = normalized.replace(edges, '');
  if (rule.collapse_whitespace !== false) normalized = normalized.replace(whitespace, ' ');
  return rule.case_insensitive === false ? normalized : normalized.toLowerCase();
}

export function assistedQaAnswerMatches(
  payload: Record<string, unknown>,
  templateId: string,
  answer: { option_id: string | null; value: boolean | null; blanks: Record<string, string> },
): boolean {
  if (templateId === 'Q-T01') return typeof payload.correct_id === 'string' && answer.option_id === payload.correct_id;
  if (templateId === 'Q-T02') return typeof payload.correct === 'boolean' && answer.value === payload.correct;
  if (templateId !== 'Q-T04' || !Array.isArray(payload.blanks) || payload.blanks.length === 0) return false;
  const rule = payload.normalization && typeof payload.normalization === 'object' ? payload.normalization as ClozeRule : {};
  return payload.blanks.every((blank) => {
    const submitted = normalizeClozeAnswer(answer.blanks[String(blank.id)] ?? '', rule);
    return Boolean(submitted) && Array.isArray(blank.accepted_answers) && blank.accepted_answers.some(
      (accepted: unknown) => typeof accepted === 'string' && normalizeClozeAnswer(accepted, rule) === submitted,
    );
  });
}
