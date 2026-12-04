/** Canonical UI projection types matching Master Spec V2.0 & Functional Spec V3.0 */

export type FolderId = string;
export type TopicId = string;
export type ChapterId = string;
export type LessonId = string;
export type SlideId = string;

export type SlideTemplateId =
  | 'S-T01'
  | 'S-T02'
  | 'S-T03'
  | 'S-T04'
  | 'S-T05'
  | 'S-T06'
  | 'S-T07'
  | 'S-T08';

export type FlashcardTemplateId = 'F-T01' | 'F-T02' | 'F-T03';
export type QaTemplateId = 'Q-T01' | 'Q-T02' | 'Q-T03' | 'Q-T04';
export type GameTemplateId = 'G-T01' | 'G-T02' | 'G-T03' | 'G-T04';
export type AnyTemplateId = SlideTemplateId | FlashcardTemplateId | QaTemplateId | GameTemplateId;

export type TopicReadiness = 'ready' | 'processing' | 'needs_review' | 'no_lessons';
export type TopicKind = 'structured' | 'standalone_practice';

export interface FolderItem {
  id: FolderId;
  metadataRev?: number;
  name: string;
  topicCount: number;
  isSystem: boolean;
}

export interface SourceDocument {
  id: string;
  filename: string;
  format: 'pdf' | 'docx' | 'markdown' | 'text' | 'json';
  sizeLabel: string;
  pageCount?: number;
  status: 'ready' | 'processing' | 'needs_review' | 'missing';
  excerpt?: string;
}

export interface SourceRef {
  sourceId: string;
  filename: string;
  locationLabel: string; // e.g. "Trang 7" or "Mục 2.1"
  excerpt: string;
  page?: number;
  totalPages?: number;
  missing?: boolean;
}

export interface SlidePayloadOverview {
  templateId: 'S-T01';
  eyebrow: string;
  title: string;
  intro?: string;
  objectives: string[];
  scope?: string;
  source?: SourceRef;
}

export interface SlidePayloadConcept {
  templateId: 'S-T02';
  eyebrow: string;
  title: string;
  definition: string;
  explanation: string;
  example?: string;
  source?: SourceRef;
}

export interface SlidePayloadList {
  templateId: 'S-T03';
  eyebrow: string;
  title: string;
  intro?: string;
  items: { id: string; heading?: string; text: string }[];
  example?: string;
  source?: SourceRef;
}

export interface SlidePayloadComparison {
  templateId: 'S-T04';
  eyebrow: string;
  title: string;
  labels: string[];
  blocks: { title: string; body: string; highlight?: boolean }[];
  criteria?: { id: string; label: string; values: string[] }[];
  takeaway?: string;
  source?: SourceRef;
}

export interface SlidePayloadProcess {
  templateId: 'S-T05';
  eyebrow: string;
  title: string;
  intro?: string;
  steps: { id: string; title: string; text: string }[];
  note?: string;
  source?: SourceRef;
}

export interface SlidePayloadTable {
  templateId: 'S-T06';
  eyebrow: string;
  title: string;
  columns: string[];
  rows: string[][];
  caption?: string;
  source?: SourceRef;
}

export interface SlidePayloadExample {
  templateId: 'S-T07';
  eyebrow: string;
  title: string;
  situation: string;
  application: string;
  result?: string;
  source?: SourceRef;
}

export interface SlidePayloadSummary {
  templateId: 'S-T08';
  eyebrow: string;
  title: string;
  keyPoints: { id: string; text: string; lessonRef?: string }[];
  applicationNote?: string;
  source?: SourceRef;
}

export type SlidePayload =
  | SlidePayloadOverview
  | SlidePayloadConcept
  | SlidePayloadList
  | SlidePayloadComparison
  | SlidePayloadProcess
  | SlidePayloadTable
  | SlidePayloadExample
  | SlidePayloadSummary;

export interface SlideItem {
  id: SlideId;
  revisionId?: string;
  required?: boolean;
  order: number;
  title: string;
  templateId: SlideTemplateId;
  seen: boolean;
  payload: SlidePayload;
}

export interface LessonItem {
  id: LessonId;
  revisionId?: string;
  chapterId: ChapterId;
  order: number;
  title: string;
  slideCount: number;
  completed: boolean;
  inProgress?: boolean;
  currentSlideIndex?: number;
  markdownSource?: string;
  keywords?: string;
  slides: SlideItem[];
}

export interface ChapterItem {
  id: ChapterId;
  topicId: TopicId;
  order: number;
  title: string;
  lessons: LessonItem[];
  summaryEntityId?: string;
  summaryRevisionId?: string;
  summaryCompleted: boolean;
  summarySlide: SlidePayloadSummary;
  practiceUnlocked: boolean;
  flashcardCount: number;
  flashcardStatus: 'locked' | 'not_started' | 'in_progress' | 'completed';
  qaCount: number;
  qaStatus: 'locked' | 'not_started' | 'in_progress' | 'completed';
  gameCount: number;
  gameStatus: 'locked' | 'not_started' | 'in_progress' | 'completed' | 'unavailable';
}

export interface FlashcardBlankAnswer {
  id: string;
  answer: string;
}

export interface FlashcardItem {
  practiceEligible?: boolean;
  id: string;
  chapterId: ChapterId;
  lessonId?: string;
  lessonTitle: string;
  templateId: FlashcardTemplateId;
  frontPrompt: string;
  term?: string;
  clozeText?: string;
  clozeBlanks?: FlashcardBlankAnswer[];
  backAnswer: string;
  explanation?: string;
  distinction?: string;
  fullSentence?: string;
  source?: SourceRef;
  dueLabel?: string;
  locked?: boolean;
  sampleIntervals?: { again: string; hard: string; good: string; easy: string };
}

export interface QaItem {
  practiceEligible?: boolean;
  id: string;
  chapterId: ChapterId;
  lessonId?: string;
  lessonTitle: string;
  templateId: QaTemplateId;
  question: string;
  options?: { id: string; letter: string; text: string }[];
  correctOptionId?: string;
  correctBoolean?: boolean;
  referenceAnswer?: string;
  rubricCriteria?: string[];
  clozeSentence?: string;
  clozeBlanks?: { id: string; accepted: string[] }[];
  explanation?: string;
  source?: SourceRef;
  locked?: boolean;
}

export interface GameMatchingData {
  templateId: 'G-T01';
  roundLabel: string;
  pairs: { id: string; left: string; right: string }[];
  matching?: { rightItems: { id: string; right: string }[]; matched: Record<string,string>; missCount: number; lastCorrect: boolean | null };
}

export interface GameOrderData {
  templateId: 'G-T02';
  roundLabel: string;
  instruction: string;
  steps: { id: string; text: string; correctIndex: number }[];
}

export interface GameFindData {
  templateId: 'G-T03';
  roundLabel: string;
  question: string;
  options: { id: string; text: string }[];
  correctId: string;
  explanation: string;
}

export interface GameCompleteData {
  templateId: 'G-T04';
  reusePolicy?: 'single_use' | 'reusable';
  roundLabel: string;
  sentenceParts: string[]; // length = blanks.length + 1
  blanks: { id: string; expectedTokenId: string }[];
  wordBank: { id: string; text: string }[];
  explanation: string;
}

export type GameRoundData =
  | GameMatchingData
  | GameOrderData
  | GameFindData
  | GameCompleteData;

export interface ReviewIssueItem {
  id: string;
  targetEntityId?: string;
  sourceContext?: { sourceVersionId: string; format: 'pdf' | 'docx' | 'markdown' | 'text'; page: number;
    locator?: { kind: 'text_block'; block_id: string; start_byte: number; end_byte: number } };
  kind: 'lesson' | 'qa' | 'flashcard' | 'game' | 'proposal' | 'source';
  title: string;
  reason: string;
  reasonCode?: string;
  selected?: boolean;
  oldText?: string;
  newText?: string;
  sourceLabel?: string;
}

export interface TopicItem {
  id: TopicId;
  catalogueOnly?: boolean;
  metadataRev?: number;
  folderId: FolderId;
  folderName: string;
  title: string;
  description: string;
  kind: TopicKind;
  completedLessons: number;
  validLessons: number;
  readiness: TopicReadiness;
  quickActionLabel: string;
  lastAccessLabel: string;
  currentChapterLabel: string;
  sources: SourceDocument[];
  chapters: ChapterItem[];
  flashcards: FlashcardItem[];
  questions: QaItem[];
  games?: Array<GameRoundData & { entityId?: string; chapterId?: string; lessonId?: string; practiceEligible?: boolean }>;
  issues: ReviewIssueItem[];
}

export interface TaskJobItem {
  id: string;
  filename: string;
  stageLabel: string;
  status: 'queued' | 'running' | 'success' | 'partial' | 'error' | 'waiting_duplicate' | 'waiting_password';
  state?: string;
  jobVersion?: number;
  progressPercent: number | null;
  detailLabel?: string;
  topicId?: TopicId;
  errorCode?: string | null;
}

export interface AiModelEntry {
  id: 'qwen3-0.6b' | 'qwen3-1.7b';
  name: string;
  sizeLabel: string;
  tierLabel: string;
  quantization: string;
  repo: string;
  filename: string;
  revision: string;
  sha256: string;
  license: string;
  state:
    | 'not_installed'
    | 'confirm'
    | 'queued'
    | 'downloading'
    | 'paused'
    | 'verifying'
    | 'installed'
    | 'selected'
    | 'working'
    | 'error'
    | 'incompatible';
  progressPercent?: number;
  downloadedLabel?: string;
  errorMessage?: string;
}
