import { invokeUnwrap, invokeIpc, type IpcResult } from './client';
import type {
  ChapterItem,
  FlashcardItem,
  FlashcardTemplateId,
  FolderItem,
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
// Backend Projection DTOs (1:1 with Rust serde types)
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
  source_label?: string | null;
}

export interface TopicProjection {
  id: string;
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
}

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

export interface DashboardSnapshot {
  active_topic_count: number;
  valid_lessons: number;
  completed_lessons: number;
  progress_percent?: number | null;
  due_count: number;
  due_topic_count: number;
  reviewed_today_unique: number;
  daily_review: Record<string, unknown>;
  resume: Record<string, unknown>;
  recent_topics: TopicProjection[];
}

export interface IntervalQuote {
  quote_id: string;
  card_id: string;
  quoted_at_ms: number;
  again_label: string;
  hard_label: string;
  good_label: string;
  easy_label: string;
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
  compatible: boolean;
  runtime: string;
  reason?: string | null;
  latency_ms: number;
}

export interface BackupCreatedReceipt {
  archive_path: string;
  byte_length: number;
  includes_models: boolean;
  topic_count: number;
  created_at_ms: number;
}

export interface RestorePreflightReport {
  valid: boolean;
  schema_version: number;
  topic_count: number;
  chapter_count: number;
  lesson_count: number;
  includes_models: boolean;
  archive_bytes: number;
  warnings: string[];
}

export interface DeleteAllImpact {
  topics: number;
  chapters: number;
  lessons: number;
  flashcards: number;
  questions: number;
  required_confirmation: string;
}

// =========================================================================
// Projection -> Frontend UI Domain Mappers
// =========================================================================

export function formatBytesLabel(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1).replace('.', ',')} MB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2).replace('.', ',')} GB`;
}

function formatRelativeTimeVi(tsMs?: number | null): string {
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
    name: f.name,
    topicCount: f.topic_count,
    isSystem: f.is_system,
  };
}

function mapSlidePayload(node: EntityNodeProjection): SlidePayload {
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
    case 'S-T04':
      return {
        templateId: 'S-T04',
        eyebrow,
        title,
        labels: Array.isArray(p.labels) ? (p.labels as string[]) : [],
        blocks: Array.isArray(p.blocks)
          ? (p.blocks as Array<Record<string, unknown>>).map((b) => ({
              title: String(b.title ?? ''),
              body: String(b.body ?? ''),
              highlight: Boolean(b.highlight),
            }))
          : [],
        takeaway: (p.takeaway as string) || undefined,
      };
    case 'S-T05':
      return {
        templateId: 'S-T05',
        eyebrow,
        title,
        intro: (p.intro as string) || undefined,
        steps: Array.isArray(p.steps)
          ? (p.steps as Array<Record<string, unknown>>).map((s, i) => ({
              id: String(s.id ?? `step-${i}`),
              title: String(s.title ?? `Bước ${i + 1}`),
              text: String(s.text ?? ''),
            }))
          : [],
        note: (p.note as string) || undefined,
      };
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

export function mapTopicProjectionToTopicItem(proj: TopicProjection): TopicItem {
  const entities = proj.entities ?? [];
  const chapterNodes = entities
    .filter((e) => e.kind === 'chapter')
    .sort((a, b) => a.sort_order - b.sort_order);

  const lessonsByChapter = new Map<string, EntityNodeProjection[]>();
  const slidesByLesson = new Map<string, EntityNodeProjection[]>();
  const summaryByChapter = new Map<string, EntityNodeProjection>();

  const flashcards: FlashcardItem[] = [];
  const questions: QaItem[] = [];
  const fcCountByChapter = new Map<string, number>();
  const qaCountByChapter = new Map<string, number>();
  const gameCountByChapter = new Map<string, number>();

  for (const e of entities) {
    if (e.kind === 'lesson' && e.parent_id) {
      const list = lessonsByChapter.get(e.parent_id) ?? [];
      list.push(e);
      lessonsByChapter.set(e.parent_id, list);
    } else if (e.kind === 'slide' && e.parent_id) {
      const list = slidesByLesson.get(e.parent_id) ?? [];
      list.push(e);
      slidesByLesson.set(e.parent_id, list);
    } else if (e.kind === 'chapter_summary' && e.parent_id) {
      summaryByChapter.set(e.parent_id, e);
    } else if (e.kind === 'flashcard') {
      const chId = e.parent_id ?? chapterNodes[0]?.id ?? '';
      fcCountByChapter.set(chId, (fcCountByChapter.get(chId) ?? 0) + 1);
      const p = e.payload ?? {};
      const tpl = ((e.template_id ?? (p.template_id as string)) || 'F-T01') as FlashcardTemplateId;
      flashcards.push({
        id: e.id,
        chapterId: chId,
        lessonTitle: e.title || 'Flashcard',
        templateId: tpl,
        frontPrompt: String(p.front_prompt ?? p.term ?? p.cloze_text ?? e.title),
        term: (p.term as string) || undefined,
        clozeText: (p.cloze_text as string) || undefined,
        backAnswer: String(p.back_answer ?? p.definition ?? p.full_sentence ?? ''),
        explanation: (p.explanation as string) || undefined,
        distinction: (p.distinction as string) || undefined,
        fullSentence: (p.full_sentence as string) || undefined,
      });
    } else if (e.kind === 'qa') {
      const chId = e.parent_id ?? chapterNodes[0]?.id ?? '';
      qaCountByChapter.set(chId, (qaCountByChapter.get(chId) ?? 0) + 1);
      const p = e.payload ?? {};
      const tpl = ((e.template_id ?? (p.template_id as string)) || 'Q-T01') as QaTemplateId;
      questions.push({
        id: e.id,
        chapterId: chId,
        lessonTitle: e.title || 'Q&A',
        templateId: tpl,
        question: String(p.question ?? p.statement ?? p.sentence ?? e.title),
        options: Array.isArray(p.options)
          ? (p.options as Array<Record<string, unknown>>).map((opt, idx) => ({
              id: String(opt.id ?? `opt-${idx}`),
              letter: String(opt.letter ?? String.fromCharCode(65 + idx)),
              text: String(opt.text ?? ''),
            }))
          : undefined,
        correctOptionId: (p.correct_option_id as string) || undefined,
        correctBoolean: typeof p.correct_boolean === 'boolean' ? p.correct_boolean : undefined,
        referenceAnswer: (p.reference_answer as string) || undefined,
        rubricCriteria: Array.isArray(p.rubric_criteria) ? (p.rubric_criteria as string[]) : undefined,
        clozeSentence: (p.sentence as string) || undefined,
        explanation: (p.explanation as string) || undefined,
      });
    } else if (e.kind === 'game') {
      const chId = e.parent_id ?? chapterNodes[0]?.id ?? '';
      gameCountByChapter.set(chId, (gameCountByChapter.get(chId) ?? 0) + 1);
    }
  }

  const chapters: ChapterItem[] = chapterNodes.map((ch, idx) => {
    const rawLessons = (lessonsByChapter.get(ch.id) ?? []).sort((a, b) => a.sort_order - b.sort_order);
    const lessons: LessonItem[] = rawLessons.map((les, lIdx) => {
      const rawSlides = (slidesByLesson.get(les.id) ?? []).sort((a, b) => a.sort_order - b.sort_order);
      const slides: SlideItem[] = rawSlides.map((sl, sIdx) => ({
        id: sl.id,
        order: sIdx + 1,
        title: sl.title,
        templateId: ((sl.template_id as SlideTemplateId) || 'S-T02'),
        seen: sl.completed,
        payload: mapSlidePayload(sl),
      }));
      return {
        id: les.id,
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
          eyebrow: `Tổng kết Chương ${idx + 1}`,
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
    sizeLabel: formatBytesLabel(s.byte_length),
    pageCount: s.page_count ?? undefined,
    status: s.is_missing ? 'missing' : 'ready',
  }));

  const issues: ReviewIssueItem[] = (proj.issues ?? []).map((iss) => ({
    id: iss.id,
    kind: (['lesson', 'qa', 'flashcard', 'proposal'].includes(iss.kind)
      ? iss.kind
      : 'proposal') as ReviewIssueItem['kind'],
    title: iss.title,
    reason: iss.detail || iss.reason_code,
    sourceLabel: iss.source_label ?? undefined,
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
    folderId: proj.folder_id,
    folderName: proj.folder_name,
    title: proj.title,
    description: proj.description,
    kind: (proj.kind === 'standalone_practice' ? 'standalone_practice' : 'structured') as TopicKind,
    completedLessons: proj.completed_lessons,
    validLessons: proj.valid_lessons,
    readiness,
    quickActionLabel,
    lastAccessLabel: formatRelativeTimeVi(proj.last_access_at),
    currentChapterLabel: currentCh ? `Chương ${currentCh.order} · ${currentCh.title}` : 'Chưa có chương',
    sources,
    chapters,
    flashcards,
    questions,
    issues,
  };
}

export function mapTaskJobViewToTaskJobItem(job: TaskJobView): TaskJobItem {
  const statusMap: Record<string, TaskJobItem['status']> = {
    queued: 'queued',
    running: 'running',
    completed: 'success',
    partial: 'partial',
    failed: 'error',
    cancelled: 'error',
    waiting_duplicate: 'waiting_duplicate',
    waiting_password: 'waiting_password',
  };
  const stageLabels: Record<string, string> = {
    cp0_queued: 'Đang chờ trong hàng đợi',
    cp1_validate: 'Đang kiểm tra tệp nguồn',
    cp2_dedup: 'Đang kiểm tra trùng lặp',
    cp3_extract: 'Đang trích xuất nội dung',
    cp4_ocr: 'Đang nhận dạng văn bản (OCR)',
    cp5_synthesize: 'Đang tách cấu trúc chương/bài',
    cp6_practice: 'Đang tạo Flashcard, Q&A & Game',
    cp7_validate: 'Đang kiểm duyệt 19 mẫu chuẩn',
    cp8_publish: 'Hoàn tất xuất bản kiến thức',
  };
  const pct =
    job.total_units && job.total_units > 0
      ? Math.min(100, Math.round((job.completed_units / job.total_units) * 100))
      : job.state === 'completed'
        ? 100
        : null;
  return {
    id: job.id,
    filename: job.filename,
    stageLabel: job.error_message || stageLabels[job.stage] || job.stage,
    status: statusMap[job.state] ?? 'queued',
    progressPercent: pct,
    detailLabel: job.duplicate_existing_topic
      ? `Trùng với: ${job.duplicate_existing_topic}`
      : undefined,
    topicId: job.published_topic_ids[0],
  };
}

// =========================================================================
// Typed Command Wrappers (All 61 Tauri Commands, camelCase arg keys!)
// =========================================================================

export const ipcCommands = {
  // Dashboard & Search
  getDashboardSnapshot: () => invokeUnwrap<DashboardSnapshot>('get_dashboard_snapshot'),
  getSearchResults: (query: string, limit = 20) =>
    invokeUnwrap<SearchHitProjection[]>('get_search_results', { query, limit }),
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
  resolveDuplicate: (jobId: string, decision: 'skip' | 'update' | 'independent_copy', applyRemaining = false) =>
    invokeUnwrap<TaskJobView>('resolve_duplicate', { jobId, decision, applyRemaining }),
  submitPdfPassword: (jobId: string, password: string | null, skip = false) =>
    invokeUnwrap<TaskJobView>('submit_pdf_password', { jobId, password, skip }, { includeGeneration: false }),
  cancelJob: (jobId: string) =>
    invokeUnwrap<TaskJobView>('cancel_job', { jobId }, { includeGeneration: false }),
  hideTaskReceipt: (jobId: string) =>
    invokeUnwrap<boolean>('hide_task_receipt', { jobId }, { includeGeneration: false }),
  reprocessDocument: (topicId: string, sourceVersionId?: string | null) =>
    invokeUnwrap<string[]>('reprocess_document', { topicId, sourceVersionId: sourceVersionId ?? null }),

  // Library, Editor, Review & Source Viewer
  listFolders: () => invokeUnwrap<FolderProjection[]>('list_folders'),
  createFolder: (name: string) => invokeUnwrap<FolderProjection>('create_folder', { name }),
  renameFolder: (folderId: string, name: string) =>
    invokeUnwrap<FolderProjection>('rename_folder', { folderId, name }),
  deleteFolder: (folderId: string) => invokeUnwrap<string[]>('delete_folder', { folderId }),
  getLibrarySnapshot: (folderId?: string | null, query?: string | null) =>
    invokeUnwrap<TopicProjection[]>('get_library_snapshot', {
      folderId: folderId ?? null,
      query: query ?? null,
    }),
  getTopicDetail: (topicId: string) => invokeUnwrap<TopicProjection>('get_topic_detail', { topicId }),
  createTopic: (title: string, description: string, folderId?: string | null) =>
    invokeUnwrap<TopicProjection>('create_topic', {
      title,
      description,
      folderId: folderId ?? null,
    }),
  updateTopicMetadata: (topicId: string, title: string, description: string) =>
    invokeUnwrap<TopicProjection>('update_topic_metadata', { topicId, title, description }),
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
  saveContentDraft: (entityId: string, payload: Record<string, unknown>) =>
    invokeUnwrap<string>('save_content_draft', { entityId, payload }),
  publishContentRevision: (entityId: string, title: string, payload: Record<string, unknown>) =>
    invokeUnwrap<EntityNodeProjection>('publish_content_revision', { entityId, title, payload }),
  detachSource: (topicId: string, sourceVersionId: string) =>
    invokeUnwrap<boolean>('detach_source', { topicId, sourceVersionId }),
  resolveReviewIssue: (issueId: string, action: 'apply' | 'dismiss') =>
    invokeUnwrap<boolean>('resolve_review_issue', { issueId, action }),
  renderSourcePage: (sourceVersionId: string, page: number, scalePercent = 100) =>
    invokeUnwrap<SourcePageRender>('render_source_page', { sourceVersionId, page, scalePercent }),
  exportKnowledge: (topicIds: string[], destPath: string) =>
    invokeUnwrap<number>('export_knowledge', { topicIds, destPath }),

  // Learning & Sessions
  completeLesson: (lessonId: string, seenSlideIds: string[]) =>
    invokeUnwrap<boolean>('complete_lesson', { lessonId, seenSlideIds }),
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
  }) =>
    invokeUnwrap<SessionSnapshot>('start_or_resume_session', {
      scopeKind: params.scopeKind,
      topicId: params.topicId ?? null,
      chapterId: params.chapterId ?? null,
      mode: params.mode,
      submode: params.submode,
      gameType: params.gameType ?? null,
      maxCount: params.maxCount ?? null,
    }),
  revealFlashcard: (sessionId: string, itemId: string) =>
    invokeUnwrap<SessionSnapshot>('reveal_flashcard', { sessionId, itemId }),
  markItemAssisted: (sessionId: string, itemId: string) =>
    invokeUnwrap<boolean>('mark_item_assisted', { sessionId, itemId }),
  gradeFlashcard: (sessionId: string, itemId: string, rating: 1 | 2 | 3 | 4) =>
    invokeUnwrap<SessionSnapshot>('grade_flashcard', { sessionId, itemId, rating }),
  undoFlashcardGrade: (sessionId: string) =>
    invokeUnwrap<SessionSnapshot>('undo_flashcard_grade', { sessionId }),
  submitQaAnswer: (sessionId: string, itemId: string, answer: Record<string, unknown>) =>
    invokeUnwrap<SessionSnapshot>('submit_qa_answer', { sessionId, itemId, answer }),
  submitSelfAssessment: (sessionId: string, itemId: string, level: string) =>
    invokeUnwrap<SessionSnapshot>('submit_self_assessment', { sessionId, itemId, level }),
  submitGameAction: (sessionId: string, itemId: string, action: Record<string, unknown>) =>
    invokeUnwrap<SessionSnapshot>('submit_game_action', { sessionId, itemId, action }),
  finishOrPauseSession: (sessionId: string, finish: boolean, activeSegmentMs: number) =>
    invokeUnwrap<SessionSnapshot>('finish_or_pause_session', { sessionId, finish, activeSegmentMs }),
  reportContentIssue: (params: {
    entityId: string;
    reasonCode: string;
    note: string;
    sessionId?: string | null;
    itemId?: string | null;
    skipCurrent?: boolean;
  }) =>
    invokeUnwrap<string>('report_content_issue', {
      entityId: params.entityId,
      reasonCode: params.reasonCode,
      note: params.note,
      sessionId: params.sessionId ?? null,
      itemId: params.itemId ?? null,
      skipCurrent: params.skipCurrent ?? false,
    }),

  // Settings, AI Offline, Storage & Backup/Restore/Delete-All
  getSettingsSnapshot: () => invokeUnwrap<Record<string, unknown>>('get_settings_snapshot'),
  updateSettings: (patch: Record<string, unknown>) =>
    invokeUnwrap<Record<string, unknown>>('update_settings', { patch }),
  saveShortcut: (actionId: string, keys: string) =>
    invokeUnwrap<Record<string, unknown>>('save_shortcut', { actionId, keys }),
  resetSettings: () => invokeUnwrap<Record<string, unknown>>('reset_settings'),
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
  deleteAllKnowledge: (typedConfirmation: string) =>
    invokeUnwrap<string>('delete_all_knowledge', { typedConfirmation }, { includeGeneration: false }),
  getModelCatalog: () => invokeUnwrap<ModelRowSnapshot[]>('get_model_catalog'),
  startModelDownload: (modelId: string) =>
    invokeUnwrap<boolean>('start_model_download', { modelId }, { includeGeneration: false }),
  pauseModelDownload: () =>
    invokeUnwrap<boolean>('pause_model_download', {}, { includeGeneration: false }),
  cancelModelDownload: () =>
    invokeUnwrap<boolean>('cancel_model_download', {}, { includeGeneration: false }),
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
