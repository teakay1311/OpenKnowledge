export class ContentValidationError extends Error {}

import type { FlashcardBlankAnswer, GameRoundData, SlidePayload } from '../types/domain';

function bodyLines(markdown: string): string[] {
  return markdown
    .split('\n')
    .map((line) => line.trim().replace(/^[-*•]\s+/, '').replace(/^#{1,6}\s+/, ''))
    .filter((line) => line.length > 0);
}

function paragraph(markdown: string): string {
  return bodyLines(markdown).join(' ').trim();
}

export type SlidePayloadRecord = Record<string, unknown>;

// S-T06 uses escaped cells so headers and empty positions survive the text editor.
function tableCellText(value: unknown): string {
  return String(value ?? '').replace(/\\/g, '\\\\').replace(/\|/g, '\\|').replace(/\r/g, '\\r').replace(/\n/g, '\\n');
}
function parseTableRow(line: string): string[] {
  const rawCells: string[] = [];
  const row = line.trim();
  const opened = row.startsWith('|');
  let start = opened ? 1 : 0;
  for (let index = start; index < row.length; index++) {
    if (row[index] === '\\' && index + 1 < row.length) {
      index++;
    } else if (row[index] === '|') {
      rawCells.push(row.slice(start, index));
      start = index + 1;
    }
  }
  const framed = opened && start === row.length;
  if (start < row.length || rawCells.length === 0) rawCells.push(row.slice(start));
  return rawCells.map(raw => {
    // The table serializer inserts one space on either side of each framed cell.
    const cell = framed ? raw.replace(/^ /, '').replace(/ $/, '') : raw.trim();
    return cell.replace(/\\([|\\nr])/g, (_, escaped: string) => {
      if (escaped === 'n') return '\n';
      if (escaped === 'r') return '\r';
      return escaped;
    });
  });
}

export function buildSlidePayload(
  templateId: string,
  title: string,
  markdown: string,
  keywordsNote?: string,
  original?: SlidePayloadRecord | null,
): SlidePayloadRecord {
  if (templateId === 'S-T06' && original && slideMarkdownOf(original) === markdown) {
    const kept: SlidePayloadRecord = {...original, title: title.trim() || original.title};
    if (keywordsNote !== undefined) {
      if (keywordsNote.trim()) kept.caption = keywordsNote.trim(); else delete kept.caption;
    }
    return kept;
  }
  const lines = bodyLines(markdown);
  const safeTitle = title.trim() || 'Nội dung bài học';
  const content = lines.length > 0 ? lines : [safeTitle];
  const noteTrimmed = keywordsNote?.trim() || undefined;

  switch (templateId) {
    case 'S-T01':
      return {
        template_id: 'S-T01',
        title: safeTitle,
        intro: paragraph(markdown),
        objectives: content,
        ...(noteTrimmed ? { scope: noteTrimmed } : {}),
      };
    case 'S-T02':
      return {
        template_id: 'S-T02',
        title: safeTitle,
        definition: content[0],
        explanation: content.slice(1).join(' ') || content[0],
        example: noteTrimmed ?? content[1] ?? null,
      };
    case 'S-T03':
      return {
        template_id: 'S-T03',
        title: safeTitle,
        intro: paragraph(markdown),
        items: content.map((text, index) => ({ id: `item-${index + 1}`, heading: `Ý ${index + 1}`, text })),
        ...(noteTrimmed ? { example: noteTrimmed } : {}),
      };
    case 'S-T04': {
      const pipeRows = content
        .map((line) => line.split('|').map((cell) => cell.trim()))
        .filter((cells) => cells.length >= 2 && cells.some(Boolean));
      if (pipeRows.length >= 2 && pipeRows[0].length >= 2) {
        const labels = pipeRows[0].filter(Boolean);
        const colCount = Math.max(2, labels.length);
        const criteria = pipeRows.slice(1).map((cells, idx) => {
          const hasLabel = cells.length >= colCount + 1;
          const label = hasLabel && cells[0] ? cells[0] : `Tiêu chí ${idx + 1}`;
          const rawVals = hasLabel ? cells.slice(1) : cells;
          const values = Array.from({ length: colCount }, (_, ci) => rawVals[ci] || rawVals[0] || '');
          return { id: `c${idx + 1}`, label, values };
        });
        return {
          template_id: 'S-T04',
          title: safeTitle,
          labels: labels.length >= 2 ? labels : ['Nội dung', 'Ví dụ'],
          criteria,
          takeaway: noteTrimmed ?? criteria[criteria.length - 1]?.values[0] ?? content[content.length - 1],
        };
      }
      return {
        template_id: 'S-T04',
        title: safeTitle,
        labels: ['Nội dung', 'Ví dụ'],
        criteria: [{ id: 'c1', label: safeTitle, values: [content[0], content[1] ?? content[0]] }],
        takeaway: noteTrimmed ?? content[content.length - 1],
      };
    }
    case 'S-T05': {
      const steps = content.length >= 2 ? content : [content[0], content[0]];
      return {
        template_id: 'S-T05',
        title: safeTitle,
        intro: paragraph(markdown),
        ordered_steps: steps.map((raw, index) => ({
          id: `step-${index + 1}`,
          title: `Bước ${index + 1}`,
          text: raw.replace(/^Bước\s+\d+\s*[:.-]\s*/i, '').trim() || raw,
        })),
        ...(noteTrimmed ? { note: noteTrimmed } : {}),
      };
    }
    case 'S-T06': {
      const tableLines = markdown.split('\n').map((line) => line.trim()).filter(Boolean);
      const hasHeader = tableLines.length > 1 && /^\|?[\s:|-]+\|?$/.test(tableLines[1]) && tableLines[1].includes('-');
      const parsed = (hasHeader ? tableLines.filter((_, i) => i !== 1) : content).map(parseTableRow);
      const headers = hasHeader ? parsed.shift()! : null;
      const colCount = headers?.length ?? Math.max(2, ...parsed.map((r) => r.length));
      if (!colCount || (headers && parsed.some((row) => row.length !== colCount))) {
        throw new ContentValidationError('Bảng phải có số ô bằng số cột.');
      }
      const columns = headers ?? Array.from({ length: colCount }, (_, i) => i === 0 ? 'Nội dung' : i === 1 ? 'Ghi chú' : `Cột ${i + 1}`);
      const rows = parsed.map((row) => Array.from({ length: colCount }, (_, i) => row[i] ?? ''));
      return { template_id: 'S-T06', title: safeTitle, columns, rows, ...(noteTrimmed ? { caption: noteTrimmed } : {}) };
    }
    case 'S-T07':
      return {
        template_id: 'S-T07',
        title: safeTitle,
        situation: content[0],
        application: content[1] ?? content[0],
        result: noteTrimmed ?? content[2] ?? null,
      };
    case 'S-T08': {
      const points = Array.isArray(original?.key_points) ? original.key_points as Array<Record<string, unknown>> : [];
      const used = new Set<number>();
      const keyPoints = content.map((text, index) => {
        const existing = points.findIndex((point, i) => !used.has(i) && point.text === text);
        if (existing >= 0) { used.add(existing); return {...points[existing]}; }
        const ids = new Set(points.map((point) => point.id));
        let id = `kp-${index + 1}`; while (ids.has(id)) id += '-new';
        return {id, text};
      });
      return {
        template_id: 'S-T08',
        title: safeTitle,
        key_points: keyPoints,
        application_note: noteTrimmed ?? paragraph(markdown),
      };
    }
    default:
      return {
        template_id: 'S-T03',
        title: safeTitle,
        items: content.map((text, index) => ({ id: `item-${index + 1}`, heading: `Ý ${index + 1}`, text })),
        ...(noteTrimmed ? { example: noteTrimmed } : {}),
      };
  }
}

export function slideKeywordsOf(payload: SlidePayload | SlidePayloadRecord | null | undefined): string {
  if (!payload) return '';
  const p = payload as SlidePayloadRecord;
  for (const key of ['scope', 'note', 'caption', 'application_note', 'applicationNote', 'takeaway', 'example', 'result']) {
    const v = p[key];
    if (typeof v === 'string' && v.trim()) return v;
  }
  return '';
}

export function slideTitleOf(payload: SlidePayload | SlidePayloadRecord | null | undefined): string {
  if (!payload) return '';
  const value = (payload as SlidePayloadRecord).title;
  return typeof value === 'string' ? value : '';
}

function blankIdsOf(text: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const match of text.matchAll(/\{\{blank:([^}]+)\}\}/g)) {
    const id = match[1].trim();
    if (id.length > 0 && !seen.has(id)) {
      seen.add(id);
      out.push(id);
    }
  }
  return out;
}

export function flashcardClozeIds(front: string): string[] {
  const ids = [...front.matchAll(/\{\{blank:([^}]*)\}\}/g)].map((match) => match[1].trim());
  return ids.length ? ids : ['b1'];
}

export function readFlashcardClozeBlanks(value: unknown): FlashcardBlankAnswer[] {
  return Array.isArray(value) ? value.flatMap((blank) =>
    typeof blank?.id === 'string' && typeof blank.answer === 'string'
      ? [{ id: blank.id, answer: blank.answer }]
      : [],
  ) : [];
}

export function flashcardClozeError(front: string, blanks: readonly FlashcardBlankAnswer[], draft = false): string | undefined {
  const ids = flashcardClozeIds(front);
  if (ids.some((id) => !id) || new Set(ids).size !== ids.length) return 'Mỗi ô trống cần một mã riêng.';
  if (blanks.length !== ids.length || blanks.some(({ id, answer }, index) =>
    id !== ids[index] || (!draft && !answer.trim()),
  )) {
    return `Cần nhập đúng ${ids.length} đáp án theo thứ tự các ô trống.`;
  }
}

export function qaChoicesError(options: readonly string[], correctIndex?: number | null): string | undefined {
  const provided = options.map((text) => text.trim()).filter(Boolean);
  if (provided.length < 2 || new Set(provided.map((text) => text.toLowerCase())).size !== provided.length) {
    return 'Cần ít nhất hai phương án có nội dung khác nhau.';
  }
  if (correctIndex == null || !options[correctIndex]?.trim()) return 'Hãy chọn một phương án đúng có nội dung.';
}

export function buildFlashcardPayload(
  templateId: string,
  values: { front: string; back: string; clozeBlanks?: readonly FlashcardBlankAnswer[]; explanation?: string; draft?: boolean },
): SlidePayloadRecord {
  const front = values.front.trim() || 'Câu hỏi mới';
  const back = values.back.trim() || 'Đáp án';
  if (templateId === 'F-T02') {
    return { template_id: 'F-T02', term: front, definition: back, distinction: values.explanation || null };
  }
  if (templateId === 'F-T03') {
    const blanks = values.clozeBlanks ?? [];
    const error = flashcardClozeError(front, blanks, values.draft);
    if (error) throw new ContentValidationError(error);
    return {
      template_id: 'F-T03',
      text: /\{\{blank:[^}]*\}\}/.test(front) ? front : `${front} {{blank:b1}}`,
      blanks,
      mapping: Object.fromEntries(blanks.map((blank) => [blank.id, blank.answer])),
      explanation: values.explanation || null,
    };
  }
  return { template_id: 'F-T01', question: front, answer: back, explanation: values.explanation || null };
}

export function buildQaPayload(
  templateId: string,
  values: {
    question: string;
    explanation?: string;
    correctBoolean?: boolean;
    refAnswer?: string;
    clozeAnswer?: string;
    clozeAnswers?: string[];
    options?: string[];
    correctIndex?: number | null;
    optionIds?: (string | null)[];
    existingBlanks?: Array<{ id: string; accepted_answers?: string[]; accepted?: string[] }>;
    draft?: boolean;
  },
): SlidePayloadRecord {
  const question = values.question.trim() || 'Câu hỏi mới';
  const explanation = (values.explanation ?? '').trim() || undefined;
  if (templateId === 'Q-T02') {
    return { template_id: 'Q-T02', statement: question, correct: Boolean(values.correctBoolean), explanation };
  }
  if (templateId === 'Q-T03') {
    const refAns = values.refAnswer?.trim() || explanation?.trim() || question;
    return {
      template_id: 'Q-T03',
      question,
      reference_answer: refAns.trim(),
      criteria: ['Đúng ý chính', 'Diễn đạt rõ ràng'],
      explanation,
    };
  }
  if (templateId === 'Q-T04') {
    const existingIds = blankIdsOf(question);
    const ids = existingIds.length > 0 ? existingIds : ['b1'];
    const text = existingIds.length > 0 ? question : `${question} {{blank:b1}}`;
    const firstRaw = (values.clozeAnswer ?? '').trim();
    const prevAnswers = (values.clozeAnswers ?? []).map((a) => a.trim());
    const resolvedAnswers = ids.map((_, index) => {
      if (index === 0) return firstRaw || prevAnswers[0] || '';
      return prevAnswers[index] ?? '';
    });
    if (!values.draft) {
      const emptyIndex = resolvedAnswers.findIndex((ans) => !ans);
      if (emptyIndex >= 0) {
        throw new ContentValidationError(`Vui lòng nhập đáp án cho ô trống ${emptyIndex + 1}.`);
      }
    }
    const existingById = new Map<string, string[]>();
    for (const blank of values.existingBlanks ?? []) {
      const list = (blank.accepted_answers ?? blank.accepted ?? [])
        .map((ans) => String(ans).trim())
        .filter(Boolean);
      if (list.length > 0) existingById.set(blank.id, list);
    }
    return {
      template_id: 'Q-T04',
      text,
      blanks: ids.map((id, index) => {
        const primary = resolvedAnswers[index];
        const prior = existingById.get(id) ?? [];
        const merged: string[] = [];
        const seen = new Set<string>();
        const pushUnique = (ans: string) => {
          const clean = ans.trim();
          if (!clean) return;
          const key = clean.toLowerCase();
          if (seen.has(key)) return;
          seen.add(key);
          merged.push(clean);
        };
        if (primary) pushUnique(primary);
        for (const alt of prior.slice(1)) pushUnique(alt);
        return { id, accepted_answers: merged };
      }),
      explanation,
    };
  }
  const rawOptions = (values.options ?? []).map((text) => text.trim());
  const error = qaChoicesError(rawOptions, values.correctIndex);
  if (error && !values.draft) throw new ContentValidationError(error);
  const rows = rawOptions.map((text, index) => ({ text, index, id: values.optionIds?.[index] ?? null }))
    .filter((entry) => values.draft || entry.text.length > 0);
  const used = new Set(rows.flatMap((row) => row.id ? [row.id] : []));
  let nextId = 0;
  const options = rows.map(({ text, id }) => {
    if (!id) {
      do {
        const n = nextId++;
        id = n < 26 ? String.fromCharCode(97 + n) : `option-${n + 1}`;
      } while (used.has(id));
      used.add(id);
    }
    return { id, text };
  });
  const correct = rows.findIndex((entry) => entry.index === values.correctIndex && entry.text.length > 0);
  return { template_id: 'Q-T01', question, options, correct_id: options[correct]?.id ?? '', explanation };
}

export function gameRawFromRound(game: GameRoundData): string {
  if (game.templateId === 'G-T01') return game.pairs.map((pair) => `${pair.left} | ${pair.right}`).join('\n');
  if (game.templateId === 'G-T02') return game.steps.map((step, index) => `Bước ${index + 1} | ${step.text}`).join('\n');
  if (game.templateId === 'G-T03') {
    const correctOpt = game.options.find((opt) => opt.id === game.correctId) ?? game.options[0];
    const correct = correctOpt?.text ?? '';
    const rest = game.options.filter((opt) => opt.id !== correctOpt?.id).map((opt) => opt.text);
    return [`${game.question} | ${correct}`, ...rest.map((text, index) => `Phương án ${index + 2} | ${text}`)].join('\n');
  }
  const sentence = game.sentenceParts
    .map((part, index) => (index < game.blanks.length ? `${part}{{blank:${game.blanks[index].id}}}` : part))
    .join('');
  // Serialize expected answer tokens first in exact blank order so buildGamePayload('G-T04') round-trips accurately
  const usedTokenIds = new Set<string>();
  const orderedTokens: string[] = [];
  for (const blank of game.blanks) {
    const expected = game.wordBank.find((t) => t.id === blank.expectedTokenId);
    if (expected) {
      usedTokenIds.add(expected.id);
      orderedTokens.push(expected.text);
    }
  }
  for (const token of game.wordBank) {
    if (!usedTokenIds.has(token.id)) {
      orderedTokens.push(token.text);
    }
  }
  return `${sentence} | ${orderedTokens.join(', ')}`;
}

export function gamePayloadFromRound(game: GameRoundData): SlidePayloadRecord {
  if (game.templateId === 'G-T01') {
    return { template_id: 'G-T01', pairs: game.pairs.map((pair) => ({ ...pair })) };
  }
  if (game.templateId === 'G-T02') {
    return {
      template_id: 'G-T02',
      ordered_steps: game.steps.map((step, index) => ({ id: step.id, title: `Bước ${index + 1}`, text: step.text })),
      ...(game.instruction?.trim() ? { note: game.instruction.trim() } : {}),
    };
  }
  if (game.templateId === 'G-T03') {
    return {
      template_id: 'G-T03',
      question: game.question,
      options: game.options.map((opt) => ({
        id: opt.id,
        text: opt.text,
      })),
      correct_id: game.correctId,
      ...(game.explanation?.trim() ? { explanation: game.explanation.trim() } : {}),
    };
  }
  const mapping: Record<string, string> = {};
  for (const blank of game.blanks) mapping[blank.id] = blank.expectedTokenId;
  return {
    template_id: 'G-T04',
    sentence: game.sentenceParts
      .map((part, index) => (index < game.blanks.length ? `${part}{{blank:${game.blanks[index].id}}}` : part))
      .join(''),
    blanks: game.blanks.map((blank) => blank.id),
    word_bank: game.wordBank.map((token) => ({ ...token })),
    mapping,
    reuse_policy: game.reusePolicy ?? 'single_use',
    ...(game.explanation?.trim() ? { explanation: game.explanation.trim() } : {}),
  };
}

export const GAME_COMPLETION_INPUT_ERROR = 'G-T04 cần một dòng dạng “Câu | Từ cần điền”.';

export function parseGameCompletionInput(raw: string): { sentence: string; words: string[] } | null {
  for (const line of raw.split(/\r?\n/)) {
    const [sentence, answers = ''] = line.split('|').map((part) => part.trim());
    const words = answers.split(',').map((word) => word.trim()).filter(Boolean);
    if (sentence && words.length > 0) return { sentence, words };
  }
  return null;
}

export const GAME_PAIR_INPUT_ERROR = 'Mỗi dòng cần đúng hai phần không rỗng, ngăn cách bằng |; cần ít nhất hai dòng.';

export function parseGamePairRows(raw: string): { left: string; right: string }[] | null {
  const rows = raw.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  if (rows.length < 2) return null;
  const pairs: { left: string; right: string }[] = [];
  for (const row of rows) {
    const parts = row.split('|').map(part => part.trim());
    if (parts.length !== 2 || !parts[0] || !parts[1]) return null;
    pairs.push({ left: parts[0], right: parts[1] });
  }
  return pairs;
}

export function buildGamePayload(templateId: string, rawInput: string): SlidePayloadRecord {
  const pairs = templateId === 'G-T01' || templateId === 'G-T02'
    ? parseGamePairRows(rawInput)
    : rawInput
        .split('\n')
        .map((line) => line.split('|').map((part) => part.trim()).filter(Boolean))
        .filter((parts) => parts.length >= 2)
        .map((parts) => ({ left: parts[0], right: parts[1] }));
  if (!pairs) throw new ContentValidationError(GAME_PAIR_INPUT_ERROR);
  const fallback = [
    { left: 'Prompt', right: 'Chỉ dẫn cho AI' },
    { left: 'Context', right: 'Thông tin ngữ cảnh' },
  ];
  const safePairs = pairs.length >= 2 ? pairs : fallback;
  if (templateId === 'G-T02') {
    return {
      template_id: 'G-T02',
      ordered_steps: safePairs.map((pair, index) => ({
        id: `step-${index + 1}`,
        title: pair.left,
        text: pair.right || pair.left,
      })),
    };
  }
  if (templateId === 'G-T03') {
    const options = safePairs.map((pair, index) => ({
      id: String.fromCharCode(97 + index),
      text: pair.right,
    }));
    return { template_id: 'G-T03', question: safePairs[0].left, options, correct_id: options[0].id };
  }
  if (templateId === 'G-T04') {
    const source = parseGameCompletionInput(rawInput) ?? {
      sentence: fallback[0].left,
      words: [fallback[0].right],
    };
    const existingIds = blankIdsOf(source.sentence);
    const blankIds = existingIds.length > 0 ? existingIds : ['b1'];
    const sentence = existingIds.length > 0 ? source.sentence : `${source.sentence} {{blank:b1}}`;
    const parsedTokens = source.words.map((text, index) => ({ id: `tok-1-${index + 1}`, text }));
    const tokens = [...parsedTokens];
    for (let index = tokens.length; index < blankIds.length; index += 1) {
      tokens.push({
        id: `tok-1-${index + 1}`,
        text: source.words[0],
      });
    }
    return {
      template_id: 'G-T04',
      sentence,
      blanks: blankIds,
      word_bank: tokens,
      mapping: Object.fromEntries(blankIds.map((id, index) => [id, tokens[index].id])),
      reuse_policy: 'single_use',
    };
  }
  return {
    template_id: 'G-T01',
    pairs: safePairs.map((pair, index) => ({ id: `pair-${index + 1}`, left: pair.left, right: pair.right })),
  };
}

export function slideMarkdownOf(payload: SlidePayload | SlidePayloadRecord | null | undefined): string {
  if (!payload) return '';
  const p = payload as SlidePayloadRecord;
  if (Array.isArray(p.columns) && Array.isArray(p.rows)) {
    const columns = Array.isArray(p.columns) ? p.columns : [];
    const rows = Array.isArray(p.rows) ? p.rows : [];
    return [columns, columns.map(() => '---'), ...rows]
      .map((row) => `| ${(Array.isArray(row) ? row : []).map(tableCellText).join(' | ')} |`).join('\n');
  }
  const collect = (value: unknown): string | null => {
    if (typeof value === 'string' && value.trim()) return value;
    if (Array.isArray(value)) {
      const parts = value
        .map((item) => {
          if (typeof item === 'string') return item;
          if (Array.isArray(item)) {
            const cells = item.map((c) => String(c ?? '').trim()).filter(Boolean);
            return cells.join(' | ');
          }
          if (item && typeof item === 'object') {
            const obj = item as SlidePayloadRecord;
            const heading = typeof obj.heading === 'string' ? obj.heading.trim() : '';
            const text = typeof obj.text === 'string' ? obj.text.trim() : '';
            const title = typeof obj.title === 'string' ? obj.title.trim() : '';
            const body = typeof obj.body === 'string' ? obj.body.trim() : '';
            // Avoid compounding synthetic "Ý N:" / "Bước N:" prefixes on S-T03 / S-T05 round-trips
            if (heading && text && /^Ý\s+\d+$/i.test(heading)) {
              return text;
            }
            if (title && text && /^Bước\s+\d+$/i.test(title)) {
              return text;
            }
            return [heading, title, text, body].filter((part) => part.length > 0).join(': ');
          }
          return '';
        })
        .filter(Boolean);
      return parts.length > 0 ? parts.map((part) => `- ${part}`).join('\n') : null;
    }
    return null;
  };
  // Preserve S-T04 labels and criteria rows using `|` delimiter for lossless round-trip
  if (Array.isArray(p.criteria) && p.criteria.length > 0) {
    const labels = Array.isArray(p.labels)
      ? (p.labels as unknown[]).map((v) => String(v ?? '').trim()).filter(Boolean)
      : [];
    const criteriaRows = (p.criteria as Array<Record<string, unknown>>)
      .map((c) => {
        const label = typeof c.label === 'string' ? c.label.trim() : '';
        const vals = Array.isArray(c.values) ? (c.values as unknown[]).map((v) => String(v ?? '').trim()) : [];
        if (vals.filter(Boolean).length === 0) return '';
        return label ? `${label} | ${vals.join(' | ')}` : vals.join(' | ');
      })
      .filter(Boolean);
    if (criteriaRows.length > 0) {
      const header = labels.length >= 2 ? labels.join(' | ') : 'Nội dung | Ví dụ';
      return [header, ...criteriaRows].map((row) => `- ${row}`).join('\n');
    }
  }
  const fields = [p.items, p.objectives, p.ordered_steps, p.steps, p.key_points, p.keyPoints, p.rows, p.blocks];
  for (const field of fields) {
    const value = collect(field);
    if (value) return value;
  }
  if (typeof p.situation === 'string' || typeof p.application === 'string') {
    const lines = [
      typeof p.situation === 'string' ? p.situation.trim() : '',
      typeof p.application === 'string' ? p.application.trim() : '',
    ].filter(Boolean);
    if (lines.length > 0) return lines.join('\n');
  }
  if (typeof p.definition === 'string' && p.definition.trim()) {
    const expl = typeof p.explanation === 'string' ? p.explanation.trim() : '';
    return expl && expl !== p.definition.trim() ? `${p.definition.trim()}\n${expl}` : p.definition.trim();
  }
  return '';
}