import { translateUi } from '../i18n';
import type { Locale } from '../stores/settings.svelte';
import { readFlashcardClozeBlanks } from '../content/payloads';
import { isTauriRuntime } from '../adapters/tauri-native';
import { formatDomainError, invokeUnwrap, invokeIpc, type IpcResult } from './client';
import type {
  ChapterItem,
  FlashcardItem,
  FlashcardTemplateId,
  FolderItem,
  GameRoundData,
  GameTemplateId,
  LessonItem,
  QaItem,
  QaTemplateId,
  ReviewIssueItem,
  SlideItem,
  SlidePayload,
  SlidePayloadSummary,
  SlideTemplateId,
  SourceDocument,
  TaskJobItem,
  TopicItem,
  TopicKind,
  TopicReadiness,
} from '../types/domain';

// =========================================================================
// Backend Projection DTOs (Strict 1:1 mirror with Rust serde structs)
// =========================================================================

export interface FolderProjection {
  id: string;
  name: string;
  topic_count: number;
  is_system: boolean;
  metadata_rev: number;
}

export interface SourceDocProjection {
  id: string;
  filename: string;
  format: string;
  byte_length: number;
  page_count?: number | null;
  is_missing: boolean;
}

export interface EntityNodeProjection {
  system_title?: SearchHitProjection['system_title'];
  practice_eligible?: boolean | null;
  id: string;
  parent_id?: string | null;
  kind: string;
  template_id?: string | null;
  sort_order: number;
  current_revision_id?: string | null;
  status: string;
  title: string;
  payload: Record<string, unknown>;
  completed: boolean;
}

export interface ReviewIssueProjection {
  id: string;
  topic_id: string;
  target_entity_id?: string | null;
  kind: string;
  reason_code: string;
  title: string;
  detail: string;
  state: string;
  old_payload?: Record<string, unknown> | null;
  proposed_payload?: Record<string, unknown> | null;
  old_text?: string | null;
  proposed_text?: string | null;
  source_label?: string | null;
  source_context?: {
    source_version_id: string;
    format?: string | null;
    locator?:
      | { kind: 'pdf_page'; page: number; rects: [number, number, number, number][]; block_id?: string }
      | { kind: 'text_block'; block_id: string; start_byte: number; end_byte: number };
  } | null;
}

export type EditorSourceLocator =
  | { kind: 'pdf_page'; page: number; rects: [number, number, number, number][]; block_id?: string }
  | { kind: 'text_block'; block_id: string; start_byte: number; end_byte: number }
  | { kind: 'json_pointer'; pointer: string };

export interface EditorSourceSelection {
  source_version_id: string;
  locator: EditorSourceLocator;
  quote?: string | null;
}

export interface EditorSourceBlock {
  locator: EditorSourceLocator;
  preview: string;
}

export interface TopicProjection {
  id: string;
  catalogue_only?: boolean;
  folder_id: string;
  folder_name: string;
  title: string;
  description: string;
  kind: string;
  metadata_rev: number;
  completed_lessons: number;
  valid_lessons: number;
  readiness: string;
  open_issue_count: number;
  last_access_at?: number | null;
  sources: SourceDocProjection[];
  entities: EntityNodeProjection[];
  issues: ReviewIssueProjection[];
}

export interface SearchHitProjection {
  entity_id: string;
  topic_id: string;
  group_kind: string;
  title: string;
  subtitle: string;
  entity_kind?: string | null;
  template_id?: string | null;
  breadcrumb?: string[];
  snippet?: { text: string; matches: [number, number][] } | null;
  system_title?: { prefix_key: string; suffix: string } | null;
}
export interface SearchCursor { query_key: string; generation_id: string; data_revision: number; offset: number }
export interface SearchPageProjection { items: SearchHitProjection[]; next_cursor: SearchCursor | null }

export interface SourcePageRender {
  source_version_id: string;
  filename: string;
  format: string;
  page: number;
  total_pages: number;
  is_missing: boolean;
  image_data_url?: string | null;
  text_content?: string | null;
}

export interface ImpactProjection {
  token: string;
  affected_ids: string[];
  counts: Record<string, number>;
  history_policy: string;
  revision_class?: string | null;
}

export interface StagedFileHandle {
  handle_id: string;
  display_name: string;
  path: string;
  format: string;
  byte_length: number;
  error?: string | null;
}

export interface StartImportPayload {
  handle_ids: string[];
  target_mode: 'separate' | 'existing' | 'group';
  target_folder_id?: string | null;
  target_topic_id?: string | null;
  group_title?: string | null;
}

export interface StartImportResult {
  batch_id: string;
  job_ids: string[];
  rejected_rows: Array<[string, string]>;
}

export interface TaskJobView {
  id: string;
  batch_id: string;
  filename: string;
  format: string;
  stage: string;
  state: string;
  job_version: number;
  attempt: number;
  completed_units: number;
  total_units?: number | null;
  unit_kind: string;
  published_topic_ids: string[];
  issue_ids: string[];
  error_code?: string | null;
  error_message?: string | null;
  duplicate_existing_topic?: string | null;
}

export type DailyReviewAction =
  | 'resume_due'
  | 'start_due'
  | 'resume_new'
  | 'start_new'
  | 'resume_extra'
  | 'start_extra'
  | 'none';

export interface DailyReviewDecision {
  action: DailyReviewAction;
  session_id?: string | null;
  waiting_only: boolean;
  earliest_wait_ms?: number | null;
  reason?: string | null;
}

export type ResumeActionKind =
  | 'resume_session'
  | 'start_lesson'
  | 'start_summary'
  | 'start_practice'
  | 'open_total_review'
  | 'pick_topic'
  | 'open_library_or_tasks'
  | 'import_first';

export interface ResumeDecision {
  action: ResumeActionKind;
  topic_id?: string | null;
  session_id?: string | null;
  target_entity_id?: string | null;
  mode?: string | null;
}

export interface DashboardSnapshot {
  active_topic_count: number;
  valid_lessons: number;
  completed_lessons: number;
  progress_percent?: number | null;
  due_count: number;
  due_topic_count: number;
  reviewed_today_unique: number;
  daily_review: DailyReviewDecision;
  resume: ResumeDecision;
  recent_topics: TopicProjection[];
  new_topics?: TopicProjection[];
  chapter_flashcard_review?: Record<string, {
    action: 'resume' | 'scheduled' | 'extra' | 'unavailable';
    eligible_count: number;
    session_id?: string | null;
  }>;
}

export interface QuotedOutcome {
  rating: number | string;
  next_state: string;
  stability: number;
  difficulty: number;
  duration_secs: number;
  is_short_step: boolean;
  display_label: string;
}

export interface IntervalQuote {
  quote_id: string;
  generation_id: string;
  card_id: string;
  recall_revision_id: string;
  expected_schedule_version: number;
  elapsed_days: number;
  computed_at_ms: number;
  again: QuotedOutcome;
  hard: QuotedOutcome;
  good: QuotedOutcome;
  easy: QuotedOutcome;
}

export interface SessionItemView {
  id: string;
  ordinal: number;
  entity_id: string;
  revision_id: string;
  item_kind: string;
  phase: string;
  assisted: boolean;
  skip_count: number;
  first_revealed: boolean;
  waiting_until?: number | null;
  first_outcome?: string | null;
  latest_outcome?: string | null;
  public_payload: Record<string, unknown>;
  submitted_answer?: Record<string, unknown> | null;
  quote?: IntervalQuote | null;
}

export interface SessionResultSummary {
  planned_count: number;
  processed_count: number;
  independent_correct: number;
  independent_wrong: number;
  assisted_count: number;
  skipped_count: number;
  self_assessed_count: number;
  accuracy_percent?: number | null;
  completed_full: boolean;
  can_undo_last: boolean;
  flashcard_counts?: {graded_unique: number; good_easy: number; again_hard: number; practiced_unique: number} | null;
}

export interface SessionSnapshot {
  id: string;
  session_key: string;
  scope_kind: string;
  topic_id?: string | null;
  chapter_id?: string | null;
  mode: string;
  submode: string;
  game_type?: string | null;
  status: string;
  session_version: number;
  lease_id?: string | null;
  cursor_index: number;
  planned_count: number;
  active_duration_ms: number;
  items: SessionItemView[];
  result_summary?: SessionResultSummary | null;
}

export interface StorageSnapshot {
  total_bytes: number;
  sources_bytes: number;
  models_bytes: number;
  database_bytes: number;
  cache_bytes: number;
  temp_downloads_bytes: number;
  safety_backups_bytes: number;
  free_bytes?: number;
  data_dir: string;
  partial_error?: string | null;
}

export interface CacheClearResult {
  removed_bytes_logical: number;
  skipped_bytes: number;
  failed_count: number;
}

export interface ModelRowSnapshot {
  id: string;
  name: string;
  repo: string;
  filename: string;
  revision: string;
  expected_bytes: number;
  sha256: string;
  quantization: string;
  tier_label: string;
  size_label: string;
  license: string;
  manifest_approved: boolean;
  transfer_state: string;
  integrity_state: string;
  installation_state: string;
  compatibility_state: string;
  runtime_state: string;
  durable_bytes: number;
  is_selected: boolean;
  last_error?: string | null;
}

export interface ModelTestResult {
  passed: boolean;
  latency_ms: number;
  sample_output: string;
  backend_label: string;
}

export interface BackupCounts {
  topics: number;
  chapters: number;
  lessons: number;
  flashcards: number;
}

export interface BackupEntryMeta {
  relative_path: string;
  size_bytes: number;
  sha256: string;
}

export interface BackupManifest {
  format: string;
  format_version: number;
  schema_version: number;
  backup_id: string;
  created_at: string;
  app_build: string;
  snapshot_revision: number;
  kind: string;
  includes_models: boolean;
  counts: BackupCounts;
  entries?: BackupEntryMeta[];
}

export interface BackupCreatedReceipt {
  backup_id: string;
  archive_path: string;
  archive_sha256: string;
  size_bytes: number;
  counts: BackupCounts;
  includes_models: boolean;
  created_at: string;
}

export interface RestorePreflightReport {
  valid: boolean;
  manifest: BackupManifest;
  archive_sha256: string;
  size_bytes: number;
}

export interface DeleteAllImpact {
  generation_id: string;
  topics: number;
  chapters: number;
  lessons: number;
  flashcards: number;
  questions: number;
  required_confirmation: string;
}

// =========================================================================
// Projection -> Frontend UI Domain Mappers (Strict 19-template schema)
// =========================================================================

export function formatSystemTitle(title: string, label: SearchHitProjection['system_title'], locale: string): string {
  if (locale !== 'en' || !label || typeof label.suffix !== 'string') return title;
  const prefixes: Record<string,[string,string]> = {
    cloze:['Điền khuyết: ','Cloze: '],fill:['Điền từ: ','Fill in: '],matching:['Ghép cặp: ','Matching: '],
    mcq:['Trắc nghiệm: ','Multiple choice: '],find:['Tìm đáp án: ','Find the answer: '],complete:['Hoàn thiện: ','Complete: '],
    ordering:['Sắp xếp: ','Ordering: '],boolean:['Đúng / Sai: ','True / False: '],
  };
  const prefix=prefixes[label.prefix_key];
  return prefix && title===prefix[0]+label.suffix ? prefix[1]+label.suffix : title;
}

export function formatBytesLabel(bytes: number, locale = 'vi'): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${new Intl.NumberFormat(locale === 'en' ? 'en-US' : 'vi-VN', {minimumFractionDigits:1,maximumFractionDigits:1,useGrouping:false}).format(bytes / (1024 * 1024))} MB`;
  }
  return `${new Intl.NumberFormat(locale === 'en' ? 'en-US' : 'vi-VN', {minimumFractionDigits:2,maximumFractionDigits:2,useGrouping:false}).format(bytes / (1024 * 1024 * 1024))} GB`;
}

function formatRelativeTime(tsMs: number | null | undefined, locale: Locale): string {
  if (locale === 'en') {
    if (!tsMs) return 'Not opened recently';
    const seconds = Math.max(0,Math.floor((Date.now()-tsMs)/1000));
    if (seconds < 60) return 'Just now';
    const [count,unit] = seconds < 3600 ? [Math.floor(seconds/60),'minute'] : seconds < 86400 ? [Math.floor(seconds/3600),'hour'] : [Math.floor(seconds/86400),'day'];
    return `${count} ${unit}${count === 1 ? '' : 's'} ago`;
  }
  if (!tsMs) return 'Chưa mở gần đây';
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return 'Vừa xong';
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins} phút trước`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs} giờ trước`;
  const days = Math.floor(hrs / 24);
  return `${days} ngày trước`;
}

export function mapFolderProjectionToFolderItem(f: FolderProjection): FolderItem {
  return {
    id: f.id,
    metadataRev: f.metadata_rev,
    name: f.name,
    topicCount: f.topic_count,
    isSystem: f.is_system,
  };
}

export function mapSlidePayload(node: EntityNodeProjection): SlidePayload {
  const p = node.payload ?? {};
  const tpl = ((node.template_id ?? (p.template_id as string)) || 'S-T02') as SlideTemplateId;
  const eyebrow = (p.eyebrow as string) || 'Kiến thức';
  const title = (p.title as string) || node.title || 'Slide';

  switch (tpl) {
    case 'S-T01':
      return {
        templateId: 'S-T01',
        eyebrow,
        title,
        intro: (p.intro as string) || undefined,
        objectives: Array.isArray(p.objectives) ? (p.objectives as string[]) : [],
        scope: (p.scope as string) || undefined,
      };
    case 'S-T03':
      return {
        templateId: 'S-T03',
        eyebrow,
        title,
        intro: (p.intro as string) || undefined,
        items: Array.isArray(p.items)
          ? (p.items as Array<Record<string, unknown>>).map((it, i) => ({
              id: String(it.id ?? `it-${i}`),
              heading: (it.heading as string) || undefined,
              text: String(it.text ?? ''),
            }))
          : [],
        example: (p.example as string) || undefined,
      };
    case 'S-T04': {
      const criteria = Array.isArray(p.criteria)
        ? (p.criteria as Array<Record<string, unknown>>).map((c, i) => ({
            id: String(c.id ?? `crit-${i}`),
            label: String(c.label ?? ''),
            values: Array.isArray(c.values) ? (c.values as string[]) : [],
          }))
        : undefined;
      const labels = Array.isArray(p.labels) ? (p.labels as string[]) : [];
      // Synthesize blocks from labels+criteria when backend uses canonical S-T04 `criteria` schema
      const blocks = Array.isArray(p.blocks)
        ? (p.blocks as Array<Record<string, unknown>>).map((b) => ({
            title: String(b.title ?? ''),
            body: String(b.body ?? ''),
            highlight: Boolean(b.highlight),
          }))
        : labels.map((lbl, idx) => ({
            title: lbl,
            body: (criteria ?? []).map((c) => `${c.label}: ${c.values[idx] ?? ''}`).join(' · '),
            highlight: idx === 0,
          }));
      return {
        templateId: 'S-T04',
        eyebrow,
        title,
        labels,
        blocks,
        criteria,
        takeaway: (p.takeaway as string) || undefined,
      };
    }
    case 'S-T05': {
      const rawSteps = Array.isArray(p.ordered_steps)
        ? (p.ordered_steps as Array<Record<string, unknown>>)
        : Array.isArray(p.steps)
          ? (p.steps as Array<Record<string, unknown>>)
          : [];
      return {
        templateId: 'S-T05',
        eyebrow,
        title,
        intro: (p.intro as string) || undefined,
        steps: rawSteps.map((s, i) => ({
          id: String(s.id ?? `step-${i}`),
          title: String(s.title ?? `Bước ${i + 1}`),
          text: String(s.text ?? ''),
        })),
        note: (p.note as string) || undefined,
      };
    }
    case 'S-T06':
      return {
        templateId: 'S-T06',
        eyebrow,
        title,
        columns: Array.isArray(p.columns) ? (p.columns as string[]) : [],
        rows: Array.isArray(p.rows) ? (p.rows as string[][]) : [],
        caption: (p.caption as string) || undefined,
      };
    case 'S-T07':
      return {
        templateId: 'S-T07',
        eyebrow,
        title,
        situation: String(p.situation ?? ''),
        application: String(p.application ?? ''),
        result: (p.result as string) || undefined,
      };
    case 'S-T08':
      return {
        templateId: 'S-T08',
        eyebrow,
        title,
        keyPoints: Array.isArray(p.key_points)
          ? (p.key_points as Array<Record<string, unknown>>).map((kp, i) => ({
              id: String(kp.id ?? `kp-${i}`),
              text: String(kp.text ?? ''),
              lessonRef: (kp.lesson_ref as string) || undefined,
            }))
          : [],
        applicationNote: (p.application_note as string) || undefined,
      };
    case 'S-T02':
    default:
      return {
        templateId: 'S-T02',
        eyebrow,
        title,
        definition: String(p.definition ?? node.title ?? ''),
        explanation: String(p.explanation ?? ''),
        example: (p.example as string) || undefined,
      };
  }
}

export function mapSessionFlashcardItem(item: SessionItemView, chapterLabel = 'Chương 1'): FlashcardItem {
  const p = item.public_payload ?? {};
  const tpl = ((item.item_kind || (p.template_id as string)) || 'F-T01') as FlashcardTemplateId;
  const frontPrompt =
    tpl === 'F-T02'
      ? String(p.term ?? p.front_prompt ?? '')
      : tpl === 'F-T03'
        ? String(p.text ?? p.cloze_text ?? p.front_prompt ?? '').replace(/\{\{blank:[^}]+\}\}/g, '[_____]')
        : String(p.question ?? p.front_prompt ?? '');

  let backAnswer = '';
  let fullSentence: string | undefined;
  if (tpl === 'F-T01') {
    backAnswer = String(p.answer ?? p.back_answer ?? '');
  } else if (tpl === 'F-T02') {
    backAnswer = String(p.definition ?? p.back_answer ?? '');
  } else {
    const blanks = readFlashcardClozeBlanks(p.blanks);
    backAnswer = blanks.map(({ answer }) => answer).filter(Boolean).join(', ');
    if (backAnswer && typeof p.text === 'string') {
      const answers = new Map(blanks.map(({ id, answer }) => [id, answer]));
      fullSentence = p.text.replace(/\{\{blank:([^}]+)\}\}/g, (marker, id: string) => answers.get(id.trim()) || marker);
    }
  }

  return {
    id: item.entity_id,
    chapterId: chapterLabel,
    lessonTitle: chapterLabel,
    templateId: tpl,
    frontPrompt,
    term: (p.term as string) || undefined,
    clozeText: (p.text as string) || (p.cloze_text as string) || undefined,
    backAnswer,
    explanation: (p.explanation as string) || (p.example as string) || undefined,
    distinction: (p.distinction as string) || undefined,
    fullSentence,
    locked: !item.first_revealed && item.phase === 'front',
    sampleIntervals: item.quote
      ? {
          again: item.quote.again?.display_label ?? '',
          hard: item.quote.hard?.display_label ?? '',
          good: item.quote.good?.display_label ?? '',
          easy: item.quote.easy?.display_label ?? '',
        }
      : undefined,
  };
}

export function mapSessionQaItem(item: SessionItemView, chapterLabel = 'Chương 1'): QaItem {
  const p = item.public_payload ?? {};
  const tpl = ((item.item_kind || (p.template_id as string)) || 'Q-T01') as QaTemplateId;
  const options = Array.isArray(p.options)
    ? (p.options as Array<Record<string, unknown>>).map((opt, idx) => ({
        id: String(opt.id ?? `opt-${idx}`),
        letter: String(opt.letter ?? String.fromCharCode(65 + idx)),
        text: String(opt.text ?? ''),
      }))
    : undefined;
  const clozeBlanks = Array.isArray(p.blanks)
    ? (p.blanks as Array<Record<string, unknown>>).map((b) => ({
        id: String(b.id ?? 'b1'),
        accepted: Array.isArray(b.accepted_answers) ? (b.accepted_answers as string[]) : [],
      }))
    : undefined;

  return {
    id: item.entity_id,
    chapterId: chapterLabel,
    lessonTitle: chapterLabel,
    templateId: tpl,
    question: String(p.question ?? p.statement ?? p.text ?? ''),
    options,
    correctOptionId: (p.correct_id as string) || (p.correct_option_id as string) || undefined,
    correctBoolean: typeof p.correct === 'boolean' ? p.correct : undefined,
    referenceAnswer: (p.reference_answer as string) || undefined,
    rubricCriteria: Array.isArray(p.criteria) ? (p.criteria as string[]) : undefined,
    clozeSentence: (p.text as string) || (p.sentence as string) || undefined,
    clozeBlanks,
    explanation: (p.explanation as string) || undefined,
  };
}

export function mapSessionGameRound(item: SessionItemView, preserveOrder = false): GameRoundData {
  const p = item.public_payload ?? {};
  const tpl = ((item.item_kind || (p.template_id as string)) || 'G-T01') as GameTemplateId;
  const roundLabel = `Vòng ${item.ordinal + 1}`;
  if (tpl === 'G-T02') {
    const rawSteps = Array.isArray(p.ordered_steps) ? (p.ordered_steps as Array<Record<string, unknown>>) : [];
    const steps = rawSteps.map((s, idx) => ({
      id: String(s.id ?? `s-${idx}`),
      text: String(s.text ?? s.title ?? ''),
      correctIndex: idx,
    }));
    // Backend already shuffles non-identity during active play in Tauri runtime;
    // only rotate in non-Tauri preview/harness mode when not preserving canonical order.
    const displayed = !preserveOrder && !isTauriRuntime() && steps.length > 1 ? [...steps.slice(1), steps[0]] : steps;
    return {
      templateId: 'G-T02',
      roundLabel,
      instruction: String(p.note ?? 'Sắp xếp các bước theo đúng trình tự.'),
      steps: displayed,
    };
  }
  if (tpl === 'G-T03') {
    return {
      templateId: 'G-T03',
      roundLabel,
      question: String(p.question ?? 'Chọn đáp án đúng nhất.'),
      options: Array.isArray(p.options)
        ? (p.options as Array<Record<string, unknown>>).map((o, i) => ({
            id: String(o.id ?? `o-${i}`),
            text: String(o.text ?? ''),
          }))
        : [],
      correctId: String(p.correct_id ?? ''),
      explanation: String(p.explanation ?? ''),
    };
  }
  if (tpl === 'G-T04') {
    const sent = String(p.sentence ?? '');
    const blankIds = Array.isArray(p.blanks) ? (p.blanks as string[]) : [];
    const parts = blankIds.length > 0 ? sent.split(/\{\{blank:[^}]+\}\}/g) : [sent, ''];
    const mapping = (p.mapping as Record<string, string>) ?? {};
    return {
      templateId: 'G-T04',
      reusePolicy: p.reuse_policy === 'reusable' ? 'reusable' : 'single_use',
      roundLabel,
      sentenceParts: parts.length >= blankIds.length + 1 ? parts : [sent, ''],
      blanks: blankIds.map((bid) => ({
        id: bid,
        expectedTokenId: String(mapping[bid] ?? ''),
      })),
      wordBank: Array.isArray(p.word_bank)
        ? (p.word_bank as Array<Record<string, unknown>>).map((w, i) => ({
            id: String(w.id ?? `w-${i}`),
            text: String(w.text ?? ''),
          }))
        : [],
      explanation: String(p.explanation ?? ''),
    };
  }
  if (Array.isArray(p.left_items) && Array.isArray(p.right_items)) {
    return { templateId: 'G-T01', roundLabel,
      pairs: (p.left_items as Array<{id:string;text:string}>).map(row => ({id:row.id,left:row.text,right:''})),
      matching: { rightItems:(p.right_items as Array<{id:string;text:string}>).map(row => ({id:row.id,right:row.text})),
        matched:(p.matched_pairs ?? {}) as Record<string,string>, missCount:Number(p.miss_count ?? 0), lastCorrect:typeof p.last_correct === 'boolean' ? p.last_correct : null },
    };
  }
  // Default G-T01 Matching
  const pairs = Array.isArray(p.pairs)
    ? (p.pairs as Array<Record<string, unknown>>).map((pair, i) => ({
        id: String(pair.id ?? `p-${i}`),
        left: String(pair.left ?? ''),
        right: String(pair.right ?? ''),
      }))
    : [];
  return {
    templateId: 'G-T01',
    roundLabel,
    pairs,
  };
}

function mergeLibraryCompletion(owner: Record<string, unknown>, rp: Record<string, unknown>): Record<string, unknown> {
  const rawPayload = {...owner};
  if (rawPayload.sentence == null && (rp.sentence || rp.text)) rawPayload.sentence = rp.sentence ?? rp.text;
  if (rawPayload.reuse_policy === undefined || rawPayload.reuse_policy === null) rawPayload.reuse_policy = rp.reuse_policy;
  if (Array.isArray(rp.blanks)) {
    if (typeof rp.blanks[0] === 'string') {
      if (rawPayload.blanks === undefined || rawPayload.blanks === null) rawPayload.blanks = rp.blanks;
      if (rawPayload.word_bank == null && rp.word_bank) rawPayload.word_bank = rp.word_bank;
      if (rawPayload.mapping == null && rp.mapping) rawPayload.mapping = rp.mapping;
    } else {
      const refBlanks = rp.blanks as Array<Record<string, unknown>>;
      if (rawPayload.blanks === undefined || rawPayload.blanks === null) rawPayload.blanks = refBlanks.map((b, idx) => String(b.id ?? `b${idx + 1}`));
      const tokens = refBlanks.map((b, idx) => {
        const ans = Array.isArray(b.accepted_answers) ? String(b.accepted_answers[0] ?? '') : String(b.answer ?? '');
        return { id: `tok-${String(b.id ?? `b${idx + 1}`)}`, text: ans };
      });
      const bank = Array.isArray(rawPayload.word_bank) ? rawPayload.word_bank as Array<{id:string;text:string}> : tokens;
      const normalization = (rp.normalization ?? {}) as Record<string,boolean>;
      const normalize = (value: string) => {
        let result = value.normalize('NFC');
        if (normalization.trim !== false) result = result.trim();
        if (normalization.collapse_whitespace !== false) result = result.replace(/\s+/g,' ');
        return normalization.case_insensitive !== false ? result.toLowerCase() : result;
      };
      const candidates = refBlanks.map(blank => {
        const accepted = Array.isArray(blank.accepted_answers) ? blank.accepted_answers.map(String) : [];
        return bank.flatMap((token,index) => accepted.some(answer => normalize(answer) === normalize(token.text)) ? [index] : []);
      });
      const assigned: Array<number | undefined> = candidates.map(() => undefined);
      const owners: Array<number | undefined> = bank.map(() => undefined);
      for (let start=0;start<candidates.length;start++) {
        if (rawPayload.reuse_policy === 'reusable') { assigned[start]=candidates[start][0]; continue; }
        const queue=[start], seen=new Set([start]), previous=new Map<number,number>();
        let free: number | undefined;
        search: for (let head=0;head<queue.length;head++) {
          const blank=queue[head];
          for (const token of candidates[blank]) {
            if (previous.has(token)) continue;
            previous.set(token,blank);
            const owner=owners[token];
            if (owner === undefined) { free=token;break search; }
            if (!seen.has(owner)) {seen.add(owner);queue.push(owner);}
          }
        }
        while (free !== undefined) {
          const blank=previous.get(free)!; const old=assigned[blank];
          assigned[blank]=free;owners[free]=blank;free=old;
        }
      }
      rawPayload.word_bank = bank;
      if (rawPayload.mapping == null) rawPayload.mapping = Object.fromEntries(refBlanks.map((blank,index) => [String(blank.id),assigned[index] === undefined ? '' : bank[assigned[index]!].id]));
    }
  }
  if (rawPayload.explanation == null && rp.explanation) rawPayload.explanation = rp.explanation;
  return rawPayload;
}

function resolveLibraryCompletion(entity: EntityNodeProjection, entities: EntityNodeProjection[]): Record<string, unknown> {
  const chain: Record<string, unknown>[] = [];
  const seen = new Set<string>();
  let current: EntityNodeProjection | undefined = entity;
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    const payload: Record<string, unknown> = {...(current.payload ?? {})};
    chain.push(payload);
    if (current.template_id !== 'G-T04' || typeof payload.cloze_ref !== 'string') break;
    current = entities.find(candidate => candidate.id === payload.cloze_ref);
  }
  let resolved = chain.pop() ?? {};
  while (chain.length) resolved = mergeLibraryCompletion(chain.pop()!, resolved);
  return resolved;
}

export function mapTopicProjectionToTopicItem(proj: TopicProjection, locale: Locale = 'vi'): TopicItem {
  const entities = (proj.entities ?? []).map(node => ({ ...node, title: formatSystemTitle(node.title,node.system_title,locale) }));
  const chapterNodes = entities
    .filter((e) => e.kind === 'chapter')
    .sort((a, b) => a.sort_order - b.sort_order);

  const lessonsByChapter = new Map<string, EntityNodeProjection[]>();
  const slidesByLesson = new Map<string, EntityNodeProjection[]>();
  const summaryByChapter = new Map<string, EntityNodeProjection>();
  const lessonToChapter = new Map<string, string>();
  const lessonTitleById = new Map<string, string>();

  const flashcards: FlashcardItem[] = [];
  const questions: QaItem[] = [];
  const fcCountByChapter = new Map<string, number>();
  const qaCountByChapter = new Map<string, number>();
  const gameCountByChapter = new Map<string, number>();
  const games: Array<GameRoundData & { entityId?: string; chapterId?: string; lessonId?: string; practiceEligible?: boolean }> = [];

  for (const e of entities) {
    if (e.kind === 'lesson' && e.parent_id) {
      const list = lessonsByChapter.get(e.parent_id) ?? [];
      list.push(e);
      lessonsByChapter.set(e.parent_id, list);
      lessonToChapter.set(e.id, e.parent_id);
      lessonTitleById.set(e.id, e.title);
    } else if (e.kind === 'slide' && e.parent_id) {
      const list = slidesByLesson.get(e.parent_id) ?? [];
      list.push(e);
      slidesByLesson.set(e.parent_id, list);
    } else if ((e.kind === 'summary' || e.kind === 'chapter_summary') && e.parent_id) {
      summaryByChapter.set(e.parent_id, e);
    }
  }

  for (const e of entities) {
    if (e.kind === 'flashcard') {
      const chId = (e.parent_id && lessonToChapter.get(e.parent_id)) || e.parent_id || chapterNodes[0]?.id || '';
      fcCountByChapter.set(chId, (fcCountByChapter.get(chId) ?? 0) + 1);
      const p = e.payload ?? {};
      const tpl = ((e.template_id ?? (p.template_id as string)) || 'F-T01') as FlashcardTemplateId;
      const frontPrompt =
        tpl === 'F-T02'
          ? String(p.term ?? p.front_prompt ?? e.title)
          : tpl === 'F-T03'
            ? String(p.text ?? p.cloze_text ?? p.front_prompt ?? e.title).replace(/\{\{blank:[^}]+\}\}/g, '[_____]')
            : String(p.question ?? p.front_prompt ?? e.title);
      const clozeBlanks = tpl === 'F-T03' ? readFlashcardClozeBlanks(p.blanks) : undefined;
      let backAnswer = '';
      if (tpl === 'F-T01') backAnswer = String(p.answer ?? p.back_answer ?? '');
      else if (tpl === 'F-T02') backAnswer = String(p.definition ?? p.back_answer ?? '');
      else if (clozeBlanks) backAnswer = clozeBlanks.map(({ answer }) => answer).filter(Boolean).join(', ');
      flashcards.push({
        id: e.id,
        chapterId: chId,
        lessonId: e.parent_id && lessonTitleById.has(e.parent_id) ? e.parent_id : undefined,
        lessonTitle: (e.parent_id && lessonTitleById.get(e.parent_id)) || e.title || 'Flashcard',
        templateId: tpl,
        frontPrompt,
        practiceEligible: e.practice_eligible === true,
        locked: e.practice_eligible === false,
        term: (p.term as string) || undefined,
        clozeText: (p.text as string) || (p.cloze_text as string) || undefined,
        clozeBlanks,
        backAnswer,
        explanation: (p.explanation as string) || (p.example as string) || undefined,
        distinction: (p.distinction as string) || undefined,
      });
    } else if (e.kind === 'question' || e.kind === 'qa') {
      const chId = (e.parent_id && lessonToChapter.get(e.parent_id)) || e.parent_id || chapterNodes[0]?.id || '';
      qaCountByChapter.set(chId, (qaCountByChapter.get(chId) ?? 0) + 1);
      const p = e.payload ?? {};
      const tpl = ((e.template_id ?? (p.template_id as string)) || 'Q-T01') as QaTemplateId;
      questions.push({
        id: e.id,
        chapterId: chId,
        lessonId: e.parent_id && lessonTitleById.has(e.parent_id) ? e.parent_id : undefined,
        lessonTitle: (e.parent_id && lessonTitleById.get(e.parent_id)) || e.title || 'Q&A',
        templateId: tpl,
        practiceEligible: e.practice_eligible === true,
        locked: e.practice_eligible === false,
        question: String(p.question ?? p.statement ?? p.text ?? p.sentence ?? e.title),
        options: Array.isArray(p.options)
          ? (p.options as Array<Record<string, unknown>>).map((opt, idx) => ({
              id: String(opt.id ?? `opt-${idx}`),
              letter: String(opt.letter ?? String.fromCharCode(65 + idx)),
              text: String(opt.text ?? ''),
            }))
          : undefined,
        correctOptionId: (p.correct_id as string) || (p.correct_option_id as string) || undefined,
        correctBoolean:
          typeof p.correct === 'boolean'
            ? p.correct
            : typeof p.correct_boolean === 'boolean'
              ? p.correct_boolean
              : undefined,
        referenceAnswer: (p.reference_answer as string) || undefined,
        rubricCriteria: Array.isArray(p.criteria)
          ? (p.criteria as string[])
          : Array.isArray(p.rubric_criteria)
            ? (p.rubric_criteria as string[])
            : undefined,
        clozeSentence: (p.text as string) || (p.sentence as string) || undefined,
        clozeBlanks: Array.isArray(p.blanks)
          ? (p.blanks as Array<Record<string, unknown>>).map((b) => ({
              id: String(b.id ?? 'b1'),
              accepted: Array.isArray(b.accepted_answers) ? (b.accepted_answers as string[]) : [],
            }))
          : undefined,
        explanation: (p.explanation as string) || undefined,
      });
    } else if (e.kind === 'game_content' || e.kind === 'game') {
      const chId = (e.parent_id && lessonToChapter.get(e.parent_id)) || e.parent_id || chapterNodes[0]?.id || '';
      gameCountByChapter.set(chId, (gameCountByChapter.get(chId) ?? 0) + 1);
      const rawPayload = { ...(e.payload ?? {}) };
      if (e.template_id === 'G-T03' && typeof rawPayload.question_ref === 'string') {
        const refEntity = proj.entities.find((x) => x.id === rawPayload.question_ref);
        if (refEntity?.payload) {
          const rp = refEntity.payload;
          if (!rawPayload.question && rp.question) rawPayload.question = rp.question;
          if ((!Array.isArray(rawPayload.options) || rawPayload.options.length === 0) && Array.isArray(rp.options)) {
            rawPayload.options = rp.options;
          }
          if (!rawPayload.correct_id && rp.correct_id) rawPayload.correct_id = rp.correct_id;
          if (!rawPayload.explanation && rp.explanation) rawPayload.explanation = rp.explanation;
        }
      } else if (e.template_id === 'G-T04') {
        Object.assign(rawPayload,resolveLibraryCompletion(e,proj.entities));
      }
      games.push({
        ...mapSessionGameRound(
          {
            id: e.id,
            ordinal: games.length,
            entity_id: e.id,
            revision_id: e.current_revision_id ?? '',
            item_kind: e.template_id ?? 'G-T01',
            phase: 'ready',
            assisted: false,
            skip_count: 0,
            first_revealed: false,
            public_payload: rawPayload,
            quote: null,
          },
          true,
        ),
        entityId: e.id,
        chapterId: chId,
        lessonId: e.parent_id && lessonTitleById.has(e.parent_id) ? e.parent_id : undefined,
        practiceEligible: e.practice_eligible === true,
      });
    }
  }

  const chapters: ChapterItem[] = chapterNodes.map((ch, idx) => {
    const rawLessons = (lessonsByChapter.get(ch.id) ?? []).sort((a, b) => a.sort_order - b.sort_order);
    const lessons: LessonItem[] = rawLessons.map((les, lIdx) => {
      const rawSlides = (slidesByLesson.get(les.id) ?? []).sort((a, b) => a.sort_order - b.sort_order);
      const slides: SlideItem[] = rawSlides.map((sl, sIdx) => ({
        id: sl.id,
        revisionId: sl.current_revision_id ?? undefined,
        required: sl.status === 'valid',
        order: sIdx + 1,
        title: sl.title,
        templateId: ((sl.template_id as SlideTemplateId) || 'S-T02'),
        seen: sl.completed || les.completed,
        payload: mapSlidePayload(sl),
      }));
      return {
        id: les.id,
        revisionId: les.current_revision_id ?? undefined,
        chapterId: ch.id,
        order: lIdx + 1,
        title: les.title,
        slideCount: slides.length,
        completed: les.completed,
        slides,
      };
    });

    const summaryNode = summaryByChapter.get(ch.id);
    const summarySlide: SlidePayloadSummary = summaryNode
      ? (mapSlidePayload(summaryNode) as SlidePayloadSummary)
      : {
          templateId: 'S-T08',
          eyebrow: locale === 'en' ? `Chapter ${idx + 1} summary` : `Tổng kết Chương ${idx + 1}`,
          title: ch.title,
          keyPoints: lessons.slice(0, 4).map((l, i) => ({
            id: `kp-${i}`,
            text: l.title,
          })),
        };
    const allLessonsDone = lessons.length > 0 && lessons.every((l) => l.completed);
    const summaryCompleted = Boolean(summaryNode?.completed);
    const practiceUnlocked = allLessonsDone && summaryCompleted;
    const fcCount = fcCountByChapter.get(ch.id) ?? 0;
    const qaCount = qaCountByChapter.get(ch.id) ?? 0;
    const gameCount = gameCountByChapter.get(ch.id) ?? 0;

    return {
      id: ch.id,
      topicId: proj.id,
      order: idx + 1,
      title: ch.title,
      lessons,
      summaryEntityId: summaryNode?.id,
      summaryRevisionId: summaryNode?.current_revision_id ?? undefined,
      summaryCompleted,
      summarySlide,
      practiceUnlocked,
      flashcardCount: fcCount,
      flashcardStatus: practiceUnlocked ? 'not_started' : 'locked',
      qaCount,
      qaStatus: practiceUnlocked ? 'not_started' : 'locked',
      gameCount,
      gameStatus: gameCount === 0 ? 'unavailable' : practiceUnlocked ? 'not_started' : 'locked',
    };
  });

  const sources: SourceDocument[] = (proj.sources ?? []).map((s) => ({
    id: s.id,
    filename: s.filename,
    format: (['pdf', 'docx', 'markdown', 'text', 'json'].includes(s.format)
      ? s.format
      : 'text') as SourceDocument['format'],
    sizeLabel: formatBytesLabel(s.byte_length, locale),
    pageCount: s.page_count ?? undefined,
    status: s.is_missing ? 'missing' : 'ready',
  }));

  const issues: ReviewIssueItem[] = (proj.issues ?? []).map((iss) => ({
    id: iss.id,
    kind: (['lesson', 'qa', 'flashcard', 'game', 'proposal', 'source'].includes(iss.kind)
      ? iss.kind
      : 'proposal') as ReviewIssueItem['kind'],
    title: iss.title,
    reason: iss.detail || iss.reason_code,
    reasonCode: iss.reason_code,
    oldText: iss.old_text ?? undefined,
    newText: iss.proposed_text ?? undefined,
    sourceLabel: iss.source_label ?? undefined,
    ...(iss.source_context ? {
      sourceContext: {
        sourceVersionId: iss.source_context.source_version_id,
        format: iss.source_context.locator?.kind === 'pdf_page'
          ? 'pdf'
          : (iss.source_context.format === 'docx' || iss.source_context.format === 'text'
            ? iss.source_context.format
            : 'markdown'),
        page: iss.source_context.locator?.kind === 'pdf_page' ? iss.source_context.locator.page : 1,
        ...(iss.source_context.format === 'docx' && iss.source_context.locator?.kind === 'text_block'
          ? { locator: iss.source_context.locator } : {}),
      },
    } : {}),
    // Keep linked entity id accessible via ReviewIssueItem extended prop or lookup
    ...(iss.target_entity_id ? { targetEntityId: iss.target_entity_id } : {}),
  }));

  const readiness = (['ready', 'processing', 'needs_review', 'no_lessons'].includes(proj.readiness)
    ? proj.readiness
    : 'ready') as TopicReadiness;

  const quickActionLabel =
    readiness === 'needs_review'
      ? 'Xem mục cần rà soát'
      : proj.completed_lessons > 0
        ? 'Học tiếp'
        : 'Bắt đầu học';

  const currentCh = chapters.find((c) => !c.practiceUnlocked) ?? chapters[0];

  return {
    id: proj.id,
    metadataRev: proj.metadata_rev,
    catalogueOnly: proj.catalogue_only === true,
    folderId: proj.folder_id,
    folderName: proj.folder_name,
    title: proj.title,
    description: proj.description,
    kind: (proj.kind === 'standalone_practice' ? 'standalone_practice' : 'structured') as TopicKind,
    completedLessons: proj.completed_lessons,
    validLessons: proj.valid_lessons,
    readiness,
    quickActionLabel: translateUi(quickActionLabel,locale),
    lastAccessLabel: formatRelativeTime(proj.last_access_at,locale),
    currentChapterLabel: currentCh ? `${locale === 'en' ? 'Chapter' : 'Chương'} ${currentCh.order} · ${currentCh.title}` : translateUi('Chưa có chương',locale),
    sources,
    chapters,
    flashcards,
    questions,
    games,
    issues,
  };
}

export function mapTaskJobViewToTaskJobItem(job: TaskJobView, locale: Locale = 'vi'): TaskJobItem {
  const statusMap: Record<string, TaskJobItem['status']> = {
    queued: 'queued',
    waiting_resource: 'queued',
    preparing: 'running',
    extracting: 'running',
    ocr: 'running',
    analyzing: 'running',
    validating: 'running',
    committing: 'running',
    cancelling: 'running',
    running: 'running',
    completed: 'success',
    partial: 'partial',
    skipped: 'success',
    failed: 'error',
    cancelled: 'error',
    interrupted: 'error',
    waiting_duplicate: 'waiting_duplicate',
    waiting_password: 'waiting_password',
  };
  const stageLabels: Record<string, string> = {
    queued: 'Đang chờ trong hàng đợi',
    waiting_resource: 'Đang chờ tài nguyên hệ thống',
    preparing: 'Đang chuẩn bị tệp',
    extracting: 'Đang trích xuất nội dung',
    ocr: 'Đang nhận dạng văn bản (OCR)',
    analyzing: 'Đang tách cấu trúc chương/bài',
    validating: 'Đang kiểm tra tính hợp lệ',
    committing: 'Đang lưu kiến thức',
    cancelling: 'Đang hủy tác vụ',
    waiting_duplicate: 'Chờ xử lý tệp trùng lặp',
    waiting_password: 'Chờ nhập mật khẩu PDF',
    completed: 'Hoàn thành',
    partial: 'Hoàn tất (có mục cần rà soát)',
    skipped: 'Đã bỏ qua',
    cancelled: 'Đã hủy',
    interrupted: 'Đã gián đoạn',
  };
  const pct =
    job.total_units && job.total_units > 0
      ? Math.min(100, Math.round((job.completed_units / job.total_units) * 100))
      : job.state === 'completed'
        ? 100
        : null;
  const resolvedStageLabel = locale === 'en' && (job.error_code || job.error_message)
    ? formatDomainError({code:job.error_code ?? 'UNKNOWN_ERROR',message_key:'',retryable:false},undefined,locale)
    : job.error_message || translateUi((job.state === 'interrupted' ? stageLabels.interrupted : undefined) || stageLabels[job.stage] || job.stage,locale);
  return {
    id: job.id,
    filename: job.filename,
    stageLabel: resolvedStageLabel,
    status: statusMap[job.state] ?? 'queued',
    state: job.state,
    jobVersion: job.job_version,
    progressPercent: pct,
    detailLabel: job.duplicate_existing_topic
      ? `${locale === 'en' ? 'Duplicate of:' : 'Trùng với:'} ${job.duplicate_existing_topic}`
      : undefined,
    topicId: job.published_topic_ids[0],
    errorCode: job.error_code ?? null,
  };
}

// =========================================================================
// Typed Command Wrappers (All Tauri Commands, camelCase arg keys!)
// =========================================================================

export interface SettingsSnapshot {
  values: Record<string, unknown>;
  data_revision: number;
}

export const ipcCommands = {
  // Dashboard & Search
  getDashboardSnapshot: () => invokeUnwrap<DashboardSnapshot>('get_dashboard_snapshot'),
  getSearchResults: (query: string, limit = 20) =>
    invokeUnwrap<SearchHitProjection[]>('get_search_results', { query, limit }),
  getSearchPage: (query: string, limit = 20, cursor: SearchCursor | null = null) =>
    invokeUnwrap<SearchPageProjection>('get_search_page', { query, limit, cursor }),
  recordTopicAccess: (topicId: string, context: string) =>
    invokeUnwrap<boolean>('record_topic_access', { topicId, context }),

  // Smart Import & Tasks
  registerImportPaths: (paths: string[]) =>
    invokeUnwrap<StagedFileHandle[]>('register_import_paths', { paths }, { includeGeneration: false }),
  releaseImportHandles: (handleIds: string[]) =>
    invokeUnwrap<boolean>('release_import_handles', { handleIds }, { includeGeneration: false }),
  startImport: (payload: StartImportPayload) =>
    invokeUnwrap<StartImportResult>('start_import', { payload }),
  getTaskSnapshot: () => invokeUnwrap<TaskJobView[]>('get_task_snapshot'),
  resolveDuplicate: (jobId: string, decision: 'skip' | 'independent', applyRemaining = false) =>
    invokeUnwrap<TaskJobView>('resolve_duplicate', { jobId, decision, applyRemaining }),
  submitPdfPassword: (jobId: string, password: string | null, skip = false) =>
    invokeUnwrap<TaskJobView>('submit_pdf_password', { jobId, password, skip }, { includeGeneration: false }),
  retryImportJob: (jobId: string, expectedJobVersion: number) =>
    invokeUnwrap<TaskJobView>('retry_import_job', { jobId, expectedJobVersion }),
  cancelJob: (jobId: string) =>
    invokeUnwrap<TaskJobView>('cancel_job', { jobId }, { includeGeneration: false }),
  hideTaskReceipt: (jobId: string) =>
    invokeUnwrap<boolean>('hide_task_receipt', { jobId }, { includeGeneration: false }),
  reprocessDocument: (
    topicId: string,
    sourceVersionId?: string | null,
    password: string | null = null,
    includeSlides = true,
    includePractice = true,
  ) =>
    invokeUnwrap<string[]>('reprocess_document', {
      topicId,
      sourceVersionId: sourceVersionId ?? null,
      password,
      includeSlides,
      includePractice,
    }),

  // Library, Editor, Review & Source Viewer
  listFolders: () => invokeUnwrap<FolderProjection[]>('list_folders'),
  createFolder: (name: string) => invokeUnwrap<FolderProjection>('create_folder', { name }),
  renameFolder: (folderId: string, name: string, expectedMetadataRev?: number | null) =>
    invokeUnwrap<FolderProjection>('rename_folder', {
      folderId,
      name,
      expectedMetadataRev: expectedMetadataRev ?? null,
    }),
  deleteFolder: (folderId: string) => invokeUnwrap<string[]>('delete_folder', { folderId }),
  getLibrarySnapshot: (folderId?: string | null, query?: string | null, detailIds?: string[]) =>
    invokeUnwrap<TopicProjection[]>('get_library_snapshot', {
      folderId: folderId ?? null,
      query: query ?? null,
      ...(detailIds ? { detailIds } : {}),
    }),
  getTopicDetail: (topicId: string, options?: { forEditor?: boolean }) =>
    invokeUnwrap<TopicProjection>('get_topic_detail', { topicId, ...(options?.forEditor ? { forEditor: true } : {}) }),
  createTopic: (title: string, description: string, folderId?: string | null) =>
    invokeUnwrap<TopicProjection>('create_topic', {
      title,
      description,
      folderId: folderId ?? null,
    }),
  updateTopicMetadata: (
    topicId: string,
    title: string,
    description: string,
    expectedMetadataRev?: number | null,
  ) =>
    invokeUnwrap<TopicProjection>('update_topic_metadata', {
      topicId,
      title,
      description,
      expectedMetadataRev: expectedMetadataRev ?? null,
    }),
  moveTopics: (topicIds: string[], destinationFolderId: string) =>
    invokeUnwrap<string[]>('move_topics', { topicIds, destinationFolderId }),
  duplicateTopic: (topicId: string, newTitle?: string | null, targetFolderId?: string | null) =>
    invokeUnwrap<TopicProjection>('duplicate_topic', {
      topicId,
      newTitle: newTitle ?? null,
      targetFolderId: targetFolderId ?? null,
    }),
  getDeleteTopicsImpact: (topicIds: string[]) =>
    invokeUnwrap<ImpactProjection>('get_delete_topics_impact', { topicIds }),
  deleteTopics: (topicIds: string[], impactToken?: string | null) =>
    invokeUnwrap<string[]>('delete_topics', { topicIds, impactToken: impactToken ?? null }),
  loadContentDraft: (entityId: string, expectedRevisionId?: string) =>
    invokeUnwrap<Record<string, unknown> | null>('load_content_draft', {
      entityId, ...(expectedRevisionId ? { expectedRevisionId } : {}),
    }),
  loadContentEditorDraft: (entityId: string, expectedRevisionId: string) =>
    invokeUnwrap<{ payload: Record<string, unknown>; source_refs: EditorSourceSelection[] } | null>(
      'load_content_editor_draft', { entityId, expectedRevisionId },
    ),
  editorSourceBlocks: (topicId: string, sourceVersionId: string) =>
    invokeUnwrap<EditorSourceBlock[]>('editor_source_blocks', { topicId, sourceVersionId }),
  validateEditorSourceSelection: (topicId: string, selection: EditorSourceSelection) =>
    invokeUnwrap<null>('validate_editor_source_selection', { topicId, selection }),
  saveContentDraft: (
    entityId: string, payload: Record<string, unknown>, expectedRevisionId?: string | null,
    sourceSelections?: EditorSourceSelection[],
  ) => invokeUnwrap<string>('save_content_draft', {
    entityId, payload, ...(expectedRevisionId ? { expectedRevisionId } : {}),
    ...(sourceSelections?.length ? { sourceSelections } : {}),
  }),
  publishContentRevision: (
    entityId: string, title: string, payload: Record<string, unknown>, expectedRevisionId?: string | null,
    sourceSelections?: EditorSourceSelection[],
  ) => invokeUnwrap<EntityNodeProjection>('publish_content_revision', {
    entityId, title, payload, ...(expectedRevisionId ? { expectedRevisionId } : {}),
    ...(sourceSelections?.length ? { sourceSelections } : {}),
  }),
  createPracticeEntity: (
    topicId: string,
    parentId: string | null,
    title: string,
    payload: Record<string, unknown>,
  ) =>
    invokeUnwrap<EntityNodeProjection>('create_practice_entity', {
      topicId,
      parentId,
      title,
      payload,
    }),
  detachSource: (topicId: string, sourceVersionId: string) =>
    invokeUnwrap<boolean>('detach_source', { topicId, sourceVersionId }),
  resolveReviewIssue: (issueId: string, action: 'apply' | 'resolve' | 'dismiss') =>
    invokeUnwrap<boolean>('resolve_review_issue', { issueId, action }),
  renderSourcePage: (sourceVersionId: string, page: number, scalePercent = 100, password: string | null = null) =>
    invokeUnwrap<SourcePageRender>('render_source_page', { sourceVersionId, page, scalePercent, password }),
  openSourceExternal: (sourceVersionId: string) =>
    invokeUnwrap<boolean>('open_source_external', { sourceVersionId }),
  exportSourceOriginal: (sourceVersionId: string, destPath: string) =>
    invokeUnwrap<boolean>('export_source_original', { sourceVersionId, destPath }),
  exportKnowledge: (topicIds: string[], destPath: string) =>
    invokeUnwrap<number>('export_knowledge', { topicIds, destPath }),

  // Learning & Sessions
  completeLesson: (
    lessonId: string,
    expectedLessonRevisionId: string,
    seenSlideRevisions: { slideId: string; revisionId: string }[],
  ) => invokeUnwrap<boolean>('complete_lesson', { lessonId, expectedLessonRevisionId, seenSlideRevisions }),
  completeChapterSummary: (chapterId: string) =>
    invokeUnwrap<boolean>('complete_chapter_summary', { chapterId }),
  startOrResumeSession: (params: {
    scopeKind: string;
    topicId?: string | null;
    chapterId?: string | null;
    mode: string;
    submode: string;
    gameType?: string | null;
    maxCount?: number | null;
    resumeSessionId?: string | null;
    resumeOnly?: boolean;
    forceNew?: boolean;
    retrySourceSessionId?: string | null;
  }, context?: {requestId:string;generation:string}) =>
    invokeUnwrap<SessionSnapshot>('start_or_resume_session', {
      scopeKind: params.scopeKind,
      topicId: params.topicId ?? null,
      chapterId: params.chapterId ?? null,
      mode: params.mode,
      submode: params.submode,
      gameType: params.gameType ?? null,
      maxCount: params.maxCount ?? null,
      resumeSessionId: params.resumeSessionId ?? null,
      ...(params.resumeOnly ? {resumeOnly:true} : {}),
      ...(params.forceNew ? {forceNew:true} : {}),
      ...(params.retrySourceSessionId ? {retrySourceSessionId:params.retrySourceSessionId} : {}),
      ...context,
    }),
  revealFlashcard: (
    sessionId: string,
    itemId: string,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('reveal_flashcard', {
      sessionId,
      itemId,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  markItemAssisted: (
    sessionId: string,
    itemId: string,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<boolean>('mark_item_assisted', {
      sessionId,
      itemId,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  gradeFlashcard: (
    sessionId: string,
    itemId: string,
    rating: 1 | 2 | 3 | 4,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('grade_flashcard', {
      sessionId,
      itemId,
      rating,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  undoFlashcardGrade: (
    sessionId: string,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('undo_flashcard_grade', {
      sessionId,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  submitQaAnswer: (
    sessionId: string,
    itemId: string,
    answer: Record<string, unknown>,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('submit_qa_answer', {
      sessionId,
      itemId,
      answer,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  submitSelfAssessment: (
    sessionId: string,
    itemId: string,
    level: 'self_correct' | 'self_partial' | 'self_wrong',
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('submit_self_assessment', {
      sessionId,
      itemId,
      level,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  submitGameAction: (
    sessionId: string,
    itemId: string,
    action: Record<string, unknown>,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('submit_game_action', {
      sessionId,
      itemId,
      action,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  skipSessionItem: (
    sessionId: string,
    itemId: string,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
  ) =>
    invokeUnwrap<SessionSnapshot>('skip_session_item', {
      sessionId,
      itemId,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
    }),
  finishOrPauseSession: (
    sessionId: string,
    finish: boolean,
    activeSegmentMs: number,
    leaseId?: string | null,
    expectedSessionVersion?: number | null,
    context?: { requestId: string; generation: string },
  ) =>
    invokeUnwrap<SessionSnapshot>('finish_or_pause_session', {
      sessionId,
      finish,
      activeSegmentMs,
      leaseId: leaseId ?? null,
      expectedSessionVersion: expectedSessionVersion ?? null,
      ...context,
    }),
  reportContentIssue: (params: {
    entityId: string;
    reasonCode: string;
    note: string;
    sessionId?: string | null;
    itemId?: string | null;
    skipCurrent?: boolean;
    timeContext?: {activeSegmentMs:number;durationBaseMs:number;leaseId:string;expectedSessionVersion:number};
  }, context?: {requestId:string;generation:string}) =>
    invokeUnwrap<string>('report_content_issue', {
      entityId: params.entityId,
      reasonCode: params.reasonCode,
      note: params.note,
      sessionId: params.sessionId ?? null,
      itemId: params.itemId ?? null,
      skipCurrent: params.skipCurrent ?? false,
      ...(params.timeContext ? {timeContext:params.timeContext} : {}),
      ...context,
    }),

  // Settings, AI Offline, Storage & Backup/Restore/Delete-All
  getSettingsSnapshot: () => invokeUnwrap<SettingsSnapshot>('get_settings_snapshot'),
  updateSettings: (patch: Record<string, unknown>) =>
    invokeUnwrap<SettingsSnapshot>('update_settings', { patch }),
  saveShortcut: (actionId: string, keys: string) =>
    invokeUnwrap<SettingsSnapshot>('save_shortcut', { actionId, keys }),
  resetSettings: () => invokeUnwrap<SettingsSnapshot>('reset_settings'),
  getStorageSnapshot: () =>
    invokeUnwrap<StorageSnapshot>('get_storage_snapshot', {}, { includeGeneration: false }),
  clearCache: () => invokeUnwrap<CacheClearResult>('clear_cache', {}, { includeGeneration: false }),
  openDataFolder: () =>
    invokeUnwrap<boolean>('open_data_folder', {}, { includeGeneration: false }),
  openModelFolder: () =>
    invokeUnwrap<boolean>('open_model_folder', {}, { includeGeneration: false }),
  validateBackupFolder: (folderPath: string) =>
    invokeUnwrap<boolean>('validate_backup_folder', { folderPath }, { includeGeneration: false }),
  startBackup: (destPath: string, kind: 'manual' | 'auto', includesModels = false) =>
    invokeUnwrap<BackupCreatedReceipt>(
      'start_backup',
      { destPath, kind, includesModels },
      { includeGeneration: false },
    ),
  validateRestorePackage: (archivePath: string) =>
    invokeUnwrap<RestorePreflightReport>(
      'validate_restore_package',
      { archivePath },
      { includeGeneration: false },
    ),
  restoreBackup: (archivePath: string) =>
    invokeUnwrap<{ database_generation_id: string; safety_backup_path: string }>(
      'restore_backup',
      { archivePath },
      { includeGeneration: false },
    ),
  getDeleteKnowledgeImpact: () => invokeUnwrap<DeleteAllImpact>('get_delete_knowledge_impact'),
  deleteAllKnowledge: (typedConfirmation: string, expectedGeneration: string) =>
    invokeUnwrap<string>('delete_all_knowledge', { typedConfirmation, generation: expectedGeneration }),
  getModelCatalog: () => invokeUnwrap<ModelRowSnapshot[]>('get_model_catalog'),
  startModelDownload: (modelId: string) =>
    invokeUnwrap<boolean>('start_model_download', { modelId }, { includeGeneration: false }),
  pauseModelDownload: () =>
    invokeUnwrap<boolean>('pause_model_download', {}, { includeGeneration: false }),
  cancelModelDownload: (modelId: string) =>
    invokeUnwrap<boolean>('cancel_model_download', { modelId }, { includeGeneration: false }),
  requestAiShutdown: (mode: 'finish_then_off' | 'safe_cancel') =>
    invokeUnwrap<boolean>('request_ai_shutdown', { mode }, { includeGeneration: false }),
  testInstalledModel: (modelId: string) =>
    invokeUnwrap<ModelTestResult>('test_installed_model', { modelId }, { includeGeneration: false }),
  deleteInstalledModel: (modelId: string) =>
    invokeUnwrap<boolean>('delete_installed_model', { modelId }),

  // Native macOS notification permissions
  getNotificationPermissionStatus: (): Promise<IpcResult<string>> =>
    invokeIpc<string>('get_notification_permission_status', {}, { includeGeneration: false, includeRequestId: false }),
  requestNotificationPermission: (): Promise<IpcResult<string>> =>
    invokeIpc<string>('request_notification_permission', {}, { includeGeneration: false, includeRequestId: false }),
};
