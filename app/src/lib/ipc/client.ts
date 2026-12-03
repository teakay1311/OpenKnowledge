import { isTauriRuntime } from '../adapters/tauri-native';

export interface DomainError {
  code: string;
  message_key: string;
  retryable: boolean;
  details?: Record<string, unknown> | null;
}

export interface IpcResult<T> {
  status: 'ok' | 'cancelled' | 'error';
  request_id: string;
  database_generation_id: string;
  data_revision?: number | null;
  previous_generation?: string | null;
  sequence?: number | null;
  data?: T | null;
  error?: DomainError | null;
}

export interface BootstrapInfo {
  database_generation_id: string;
  schema_version: number;
  data_revision: number;
  sequence: number;
  lifecycle: string;
  data_dir: string;
}

let currentGenerationId: string | null = null;
let currentDataRevision = 0;
let currentDataDir = '';
let generationEpoch = 0;
let reconciliation: Promise<BootstrapInfo | null> | null = null;
const retiredGenerations = new Set<string>();
const pendingTransitions = new Set<string>();
const generationListeners = new Set<(generation: string) => void>();

export function getDatabaseGenerationId(): string | null {
  return currentGenerationId;
}

export function setDatabaseGenerationId(gen: string | null): void {
  currentGenerationId = gen;
  currentDataRevision = 0;
  generationEpoch++;
  retiredGenerations.clear();
  pendingTransitions.clear();
}

export function getCurrentDataRevision(): number {
  return currentDataRevision;
}

export function getCurrentDataDir(): string {
  return currentDataDir;
}

export function generateRequestId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `req-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

const ERROR_MESSAGES_VI: Record<string, string> = {
  SESSION_LEASE_CONFLICT: "Phiên học đang được mở ở nơi khác.",
  SESSION_VERSION_CONFLICT: "Phiên học đã thay đổi. Vui lòng tải lại.",
  SESSION_NOT_FOUND: "Không tìm thấy phiên học.",
  JOB_NOT_FOUND: "Không tìm thấy tác vụ.",
  SETTINGS_SAVE_FAILED: "Không thể lưu cài đặt.",
  SEARCH_CURSOR_STALE: "Kết quả đã thay đổi. Vui lòng tìm lại.",
  INVALID_DRAFT: "Bản nháp không đúng định dạng.",
  INVALID_LOCATOR: "Vị trí trong nguồn không hợp lệ.",
  IDEMPOTENCY_CONFLICT: "Yêu cầu này đã được dùng với nội dung khác.",
  CONFLICT: "Dữ liệu đã thay đổi. Vui lòng tải lại.",
  DATA_CONSISTENCY_ERROR: "Dữ liệu liên kết chưa nhất quán. Vui lòng tải lại.",
  SCHEDULER_ERROR: "Không thể tính lịch ôn.",
  SOURCE_CHANGED_DURING_COPY: "Tệp nguồn thay đổi trong lúc sao chép. Vui lòng thử lại.",
  DUPLICATE_SOURCE: "Tệp này đã có trong thư viện vì nội dung trùng với một tài liệu đã nhập.",
  CANCELLED: "Tác vụ đã được hủy.",
  PAUSED: "Tác vụ đã được tạm dừng.",
  RESTORE_RECOVERY_REQUIRED: "Cần khôi phục dữ liệu trước khi tiếp tục.",
  EXPORT_PATH_FORBIDDEN: "Hãy chọn nơi xuất bên ngoài thư mục dữ liệu ứng dụng.",
  INTERNAL_ERROR: 'Không thể liên lạc với ứng dụng. Vui lòng thử lại.',
  STALE_GENERATION: 'Dữ liệu vừa được khôi phục hoặc đặt lại. Đang đồng bộ lại giao diện.',
  DATABASE_GENERATION_CHANGED: 'Dữ liệu vừa được khôi phục hoặc đặt lại. Đang đồng bộ lại giao diện.',
  REVISION_CONFLICT: 'Dữ liệu đã được cập nhật ở nơi khác. Hãy tải lại trước khi sửa.',
  RESTORE_INVALID: 'Gói sao lưu không hợp lệ hoặc không thể khôi phục.',
  BACKUP_FAILED: 'Không thể tạo bản sao lưu dữ liệu.',
  RESOURCE_UNAVAILABLE: 'Tài nguyên hoặc tệp nguồn hiện không khả dụng.',
  INSTANCE_LOCKED: 'Thư mục dữ liệu đang được một phiên bản khác của ứng dụng sử dụng.',
  STALE_STATE: 'Trạng thái đã thay đổi. Vui lòng thử lại.',
  READ_ONLY_MODE: 'Ứng dụng đang ở chế độ chỉ đọc hoặc đang bảo trì dữ liệu.',
  NOT_FOUND: 'Không tìm thấy mục dữ liệu yêu cầu.',
  DUPLICATE_NAME: 'Tên đã tồn tại. Vui lòng chọn tên khác.',
  DUPLICATE_TOPIC: 'Chủ đề trùng tên trong cùng thư mục.',
  SYSTEM_FOLDER_PROTECTED: 'Không thể đổi tên hoặc xóa thư mục hệ thống “Chưa phân loại”.',
  GATE_LOCKED: 'Cần hoàn thành bài học và tổng kết chương trước khi luyện tập.',
  LEARNING_GATE_LOCKED: 'Cần hoàn thành bài học và tổng kết chương trước khi luyện tập.',
  SLIDES_NOT_ALL_SEEN: 'Cần xem đủ các slide trong bài trước khi hoàn thành.',
  NO_DUE_CARDS: 'Hiện không có thẻ đến hạn ôn tập.',
  NO_ELIGIBLE_CONTENT: 'Không có nội dung phù hợp đã mở khóa.',
  UNDO_NOT_AVAILABLE: 'Không thể hoàn tác lượt đánh giá này.',
  INVALID_CONFIRMATION: 'Cần nhập chính xác “XÓA” để xác nhận.',
  SHORTCUT_CONFLICT: 'Tổ hợp phím đã bị trùng với thao tác khác hoặc phím hệ thống.',
  ACTIVE_JOB_CONFLICT: 'Đang có một tác vụ nền tương tự đang chạy.',
  DISK_FULL: 'Không đủ dung lượng trống trên ổ đĩa.',
  CHECKSUM_MISMATCH: 'Tệp không khớp mã kiểm tra SHA-256.',
  CORRUPT_ARCHIVE: 'Gói sao lưu không hợp lệ hoặc bị hỏng.',
  ARCHIVE_CORRUPT: 'Gói sao lưu không hợp lệ hoặc bị hỏng.',
  BACKUP_BUSY: 'Đang có tác vụ sao lưu đang chạy. Vui lòng chờ hoàn tất.',
  UNSUPPORTED_FORMAT: 'Định dạng tệp không được hỗ trợ.',
  PDF_PASSWORD_INVALID: 'Mật khẩu PDF không chính xác. Vui lòng thử lại.',
  JOB_CANCELLED: 'Tác vụ đã bị hủy.',
  PASSWORD_REQUIRED: 'Tài liệu PDF được bảo vệ bằng mật khẩu.',
  PDF_PASSWORD_REQUIRED: 'Tài liệu PDF được bảo vệ bằng mật khẩu.',
  PERMISSION_DENIED: 'Không có quyền truy cập tệp hoặc thư mục này.',
  CLOCK_ROLLBACK: 'Phát hiện đồng hồ hệ thống bị lùi; cần mở lại thẻ để tính lịch ôn.',
  CLOCK_ROLLBACK_DETECTED: 'Phát hiện đồng hồ hệ thống bị lùi; cần mở lại thẻ để tính lịch ôn.',
  QUOTE_EXPIRED: 'Khoảng ôn đã thay đổi theo thời gian; hệ thống đang cập nhật lại lịch ôn.',
  SCHEDULE_VERSION_CONFLICT: 'Lịch ôn thẻ đã được cập nhật ở thao tác khác. Vui lòng thử lại.',
  QUOTE_STALE_REVISION: 'Nội dung thẻ vừa thay đổi; vui lòng mở lại thẻ để cập nhật lịch ôn.',
  SOURCE_NOT_FOUND: 'Không tìm thấy tài liệu nguồn hoặc tệp gốc không còn tồn tại.',
  INVALID_PACKAGE: 'Gói kiến thức JSON không hợp lệ hoặc cấu trúc bị lỗi.',
  SCHEMA_UNSUPPORTED: 'Phiên bản dữ liệu hoặc gói sao lưu không được ứng dụng hỗ trợ.',
  INVALID_STATE: 'Trạng thái phiên hoặc thẻ không hợp lệ cho thao tác này.',
  STORAGE_INSUFFICIENT: 'Không đủ dung lượng trống trên ổ đĩa để hoàn tất thao tác.',
  MODEL_DOWNLOAD_FAILED: 'Tải mô hình AI ngoại tuyến thất bại. Vui lòng kiểm tra kết nối và thử lại.',
  MODEL_HASH_MISMATCH: 'Tệp mô hình tải về không khớp mã kiểm tra toàn vẹn (SHA-256).',
  MODEL_INCOMPATIBLE: 'Mô hình AI này không tương thích với thiết bị hoặc phiên bản hiện tại.',
  IMPORT_PATH_FORBIDDEN: 'Không thể nhập tệp nằm bên trong thư mục dữ liệu nội bộ của ứng dụng.',
  INVALID_BACKUP_DESTINATION: 'Không thể chọn đường dẫn nằm bên trong thư mục dữ liệu ứng dụng.',
  INVALID_ANSWER: 'Đáp án không hợp lệ. Vui lòng kiểm tra lại các phương án và đáp án chuẩn.',
  SHORTCUT_RESERVED: 'Tổ hợp phím này thuộc phím tắt cố định của hệ thống.',
  CONTENT_INVALID: 'Nội dung không đúng định dạng yêu cầu.',
  INVALID_INPUT: 'Dữ liệu đầu vào không hợp lệ.',
  INVALID_NAME: 'Tên không hợp lệ. Vui lòng kiểm tra lại.',
  INVALID_SHORTCUT: 'Tổ hợp phím tắt không hợp lệ.',
  INVALID_TEMPLATE: 'Mẫu nội dung không hợp lệ.',
  STALE_IMPACT: 'Dữ liệu chủ đề vừa thay đổi; vui lòng xác nhận lại thao tác.',
  STALE_PROPOSAL: 'Đề xuất cập nhật đã cũ do nội dung đã thay đổi.',
  READ_FAILED: 'Không thể đọc dữ liệu lúc này. Vui lòng thử lại.',
  COMMIT_FAILED: 'Không thể lưu thay đổi vào cơ sở dữ liệu. Vui lòng thử lại.',
  SEARCH_FAILED: 'Tìm kiếm gặp sự cố. Vui lòng thử lại với từ khóa khác.',
  EXPORT_FAILED: 'Không thể xuất tệp kiến thức. Vui lòng kiểm tra thư mục đích.',
  STORAGE_UNAVAILABLE: 'Không thể truy cập vùng lưu trữ dữ liệu.',
  INTERNAL_LOCK_ERROR: 'Hệ thống đang bận đồng bộ dữ liệu. Vui lòng thử lại.',
  SOURCE_RENDER_FAILED: 'Không thể hiển thị trang tài liệu nguồn này.',
  FOLDER_NOT_FOUND: 'Thư mục không còn tồn tại.',
  TOPIC_NOT_FOUND: 'Chủ đề không còn tồn tại.',
  CONTENT_NOT_FOUND: 'Không tìm thấy nội dung yêu cầu.',
};

const ERROR_MESSAGES_EN: Record<string, string> = {
  SESSION_LEASE_CONFLICT: "This session is open elsewhere.",
  SESSION_VERSION_CONFLICT: "The session changed. Reload and try again.",
  SESSION_NOT_FOUND: "The study session was not found.",
  JOB_NOT_FOUND: "The task was not found.",
  SETTINGS_SAVE_FAILED: "Could not save settings.",
  SEARCH_CURSOR_STALE: "Results changed. Search again.",
  INVALID_DRAFT: "The draft is invalid.",
  INVALID_LOCATOR: "The location in the source is invalid.",
  IDEMPOTENCY_CONFLICT: "This request was already used with different data.",
  CONFLICT: "The data changed. Reload and try again.",
  DATA_CONSISTENCY_ERROR: "Linked data is inconsistent. Reload and try again.",
  SCHEDULER_ERROR: "Could not calculate the review schedule.",
  SOURCE_CHANGED_DURING_COPY: "The source file changed while copying. Try again.",
  DUPLICATE_SOURCE: "This file is already in your library because its content matches an imported document.",
  CANCELLED: "The task was cancelled.",
  PAUSED: "The task was paused.",
  RESTORE_RECOVERY_REQUIRED: "Restore your data before continuing.",
  EXPORT_PATH_FORBIDDEN: "Choose an export location outside the application data folder.",
  INTERNAL_ERROR: 'Could not communicate with the application. Please try again.',
  INVALID_BACKUP_DESTINATION: "Choose a backup folder outside the application data folder.",
  "STALE_GENERATION": "Data was restored or reset. Synchronizing the interface.",
  "DATABASE_GENERATION_CHANGED": "Data was restored or reset. Synchronizing the interface.",
  "REVISION_CONFLICT": "This data changed elsewhere. Reload before editing.",
  "RESTORE_INVALID": "This backup is invalid or cannot be restored.",
  "BACKUP_FAILED": "Could not create the backup.",
  "RESOURCE_UNAVAILABLE": "The resource or source file is unavailable.",
  "INSTANCE_LOCKED": "Another app instance is using this data folder.",
  "STALE_STATE": "The state changed. Please try again.",
  "READ_ONLY_MODE": "The app is read-only or undergoing maintenance.",
  "NOT_FOUND": "The requested item was not found.",
  "DUPLICATE_NAME": "This name already exists. Choose another name.",
  "DUPLICATE_TOPIC": "A topic with this name already exists in the folder.",
  "SYSTEM_FOLDER_PROTECTED": "The system Unclassified folder cannot be renamed or deleted.",
  "GATE_LOCKED": "Complete the lessons and chapter summary before practicing.",
  "LEARNING_GATE_LOCKED": "Complete the lessons and chapter summary before practicing.",
  "SLIDES_NOT_ALL_SEEN": "View every required slide before completing the lesson.",
  "NO_DUE_CARDS": "There are no cards due for review.",
  "NO_ELIGIBLE_CONTENT": "There is no eligible unlocked content.",
  "UNDO_NOT_AVAILABLE": "This rating cannot be undone.",
  "INVALID_CONFIRMATION": "Enter DELETE exactly to confirm.",
  "SHORTCUT_CONFLICT": "This shortcut conflicts with another action or a system shortcut.",
  "ACTIVE_JOB_CONFLICT": "Another task is using this resource. Try again after it finishes.",
  "DISK_FULL": "There is not enough free disk space.",
  "CHECKSUM_MISMATCH": "The file does not match its SHA-256 checksum.",
  "CORRUPT_ARCHIVE": "The backup archive is invalid or corrupt.",
  "ARCHIVE_CORRUPT": "The backup archive is invalid or corrupt.",
  "BACKUP_BUSY": "A backup is running. Wait for it to finish.",
  "UNSUPPORTED_FORMAT": "This file format is not supported.",
  "PDF_PASSWORD_INVALID": "The PDF password is incorrect. Try again.",
  "JOB_CANCELLED": "The task was cancelled.",
  "PASSWORD_REQUIRED": "This PDF requires a password.",
  "PDF_PASSWORD_REQUIRED": "This PDF requires a password.",
  "PERMISSION_DENIED": "Access to this file or folder was denied.",
  "CLOCK_ROLLBACK": "The system clock moved backwards. Reopen the card to recalculate its schedule.",
  "CLOCK_ROLLBACK_DETECTED": "The system clock moved backwards. Reopen the card to recalculate its schedule.",
  "QUOTE_EXPIRED": "The review interval changed. Updating the schedule.",
  "SCHEDULE_VERSION_CONFLICT": "The card schedule changed elsewhere. Please try again.",
  "QUOTE_STALE_REVISION": "The card content changed. Reopen the card to update its schedule.",
  "SOURCE_NOT_FOUND": "The source document or original file was not found.",
  "INVALID_PACKAGE": "The JSON knowledge package is invalid.",
  "SCHEMA_UNSUPPORTED": "This data or backup version is not supported.",
  "INVALID_STATE": "The session or card is not in a valid state for this action.",
  "STORAGE_INSUFFICIENT": "There is not enough free disk space to finish this action.",
  "MODEL_DOWNLOAD_FAILED": "Could not download the offline AI model. Check your connection and retry.",
  "MODEL_HASH_MISMATCH": "The downloaded model does not match its SHA-256 checksum.",
  "MODEL_INCOMPATIBLE": "This model is incompatible, missing, or failed verification.",
  "IMPORT_PATH_FORBIDDEN": "This location cannot be used for import.",
  "INVALID_ANSWER": "The answer is invalid. Check the options and correct answer.",
  "SHORTCUT_RESERVED": "This is a reserved system shortcut.",
  "CONTENT_INVALID": "The content does not match the required format.",
  "INVALID_INPUT": "The input is invalid.",
  "INVALID_NAME": "The name is invalid. Please check it.",
  "INVALID_SHORTCUT": "The shortcut is invalid.",
  "INVALID_TEMPLATE": "The content template is invalid.",
  "STALE_IMPACT": "The topic changed. Confirm this action again.",
  "STALE_PROPOSAL": "The proposal is outdated because the content changed.",
  "READ_FAILED": "Could not read the data. Please try again.",
  "COMMIT_FAILED": "Could not save the changes. Please try again.",
  "SEARCH_FAILED": "Search failed. Try another query.",
  "EXPORT_FAILED": "Could not export the knowledge file. Check the destination folder.",
  "STORAGE_UNAVAILABLE": "The storage location is unavailable.",
  "INTERNAL_LOCK_ERROR": "Data is being synchronized. Please try again.",
  "SOURCE_RENDER_FAILED": "Could not display this source page.",
  "FOLDER_NOT_FOUND": "The folder no longer exists.",
  "TOPIC_NOT_FOUND": "The topic no longer exists.",
  "CONTENT_NOT_FOUND": "The requested content was not found."
};

const GENERIC_DETAIL_CODES = new Set([
  'INVALID_INPUT',
  'INVALID_NAME',
  'INVALID_SHORTCUT',
  'INVALID_TEMPLATE',
]);

function looksVietnameseOrLocalized(text: string): boolean {
  return /[àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđ]/i.test(text);
}

export function formatDomainError(err: DomainError | null | undefined, fallback = 'Không thể thực hiện thao tác.', locale?: string): string {
  const english = locale ? locale === 'en' : typeof document !== 'undefined' && document.documentElement.lang === 'en';
  if (english) return err ? (ERROR_MESSAGES_EN[err.code] ?? 'Could not complete the action. Please try again.') : 'Could not complete the action. Please try again.';
  if (!err) return fallback;
  const msg = err.message_key?.trim() ?? '';
  if (GENERIC_DETAIL_CODES.has(err.code) && msg && looksVietnameseOrLocalized(msg)) {
    return msg;
  }
  if (ERROR_MESSAGES_VI[err.code]) {
    return ERROR_MESSAGES_VI[err.code];
  }
  if (msg && looksVietnameseOrLocalized(msg)) return msg;
  return fallback;
}

export class IpcCallError extends Error {
  readonly code: string;
  readonly retryable: boolean;
  readonly raw: DomainError;

  constructor(raw: DomainError) {
    super(formatDomainError(raw));
    this.name = 'IpcCallError';
    this.code = raw.code;
    this.retryable = raw.retryable;
    this.raw = raw;
  }
}

function adoptGeneration(next: string, revision: number): void {
  if (next === currentGenerationId) {
    currentDataRevision = Math.max(currentDataRevision, revision);
    return;
  }
  const previous = currentGenerationId;
  if (previous) retiredGenerations.add(previous);
  currentGenerationId = next;
  currentDataRevision = revision;
  generationEpoch++;
  if (previous) {
    for (const listener of generationListeners) listener(next);
  }
}

export function onDatabaseGenerationChange(listener: (generation: string) => void): () => void {
  generationListeners.add(listener);
  return () => generationListeners.delete(listener);
}

export function confirmDatabaseTransition(previous: unknown, next: string, revision: number): Promise<BootstrapInfo | null> | null {
  if (!next || next === currentGenerationId || retiredGenerations.has(next)) return null;
  if (!reconciliation && currentGenerationId !== null && previous === currentGenerationId) {
    adoptGeneration(next, revision);
    return null;
  }
  // A different transition may have committed while the bootstrap read was outstanding.
  if (!pendingTransitions.has(next)) {
    pendingTransitions.add(next);
    generationEpoch++;
  }
  const pending = bootstrapApp();
  void pending.catch(() => {});
  return pending;
}

export function isCurrentDatabaseGeneration(generation: string): boolean {
  return !reconciliation && generation === currentGenerationId;
}

export async function invokeIpc<T>(
  command: string,
  args: Record<string, unknown> = {},
  options: { includeGeneration?: boolean; includeRequestId?: boolean } = {},
): Promise<IpcResult<T>> {
  const { includeGeneration = true, includeRequestId = true } = options;
  const reqId = typeof args.requestId === 'string' ? args.requestId : generateRequestId();
  const error = (code: string, message_key: string, retryable: boolean): IpcResult<T> => ({
    status: 'error',
    request_id: reqId,
    database_generation_id: currentGenerationId ?? '',
    error: { code, message_key, retryable },
  });
  if (!isTauriRuntime()) {
    return error('NON_TAURI_RUNTIME', 'Chạy ngoài môi trường desktop Tauri.', false);
  }

  const isTransition = command === 'restore_backup' || command === 'delete_all_knowledge';
  const stale = (discarded?: IpcResult<T>) => {
    if (command === 'register_import_paths' && discarded?.status === 'ok' && Array.isArray(discarded.data)) {
      const handleIds = discarded.data.flatMap(row => row && typeof row.handle_id === 'string' ? [row.handle_id] : []);
      if (handleIds.length) void import('@tauri-apps/api/core').then(({invoke}) =>
        invoke('release_import_handles', {requestId:generateRequestId(),handleIds})).catch(() => {});
    }
    return error('STALE_GENERATION', 'database generation changed', true);
  };
  if (reconciliation) await reconciliation.catch(() => null);
  const startedIn = currentGenerationId;
  const startedAt = generationEpoch;
  const payload: Record<string, unknown> = { ...args };
  if (includeRequestId && !('requestId' in payload)) payload.requestId = reqId;
  if (includeGeneration && !('generation' in payload)) payload.generation = startedIn;

  let res: IpcResult<T>;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    if (startedAt !== generationEpoch || reconciliation) return stale();
    res = await invoke<IpcResult<T>>(command, payload);
  } catch {
    if (startedAt !== generationEpoch || reconciliation) return stale();
    return { ...error('INTERNAL_ERROR','INTERNAL_ERROR',true),
      error:{code:'INTERNAL_ERROR',message_key:'INTERNAL_ERROR',retryable:true,details:{transport:true}} };
  }

  if (isTransition && res.status === 'ok' && res.database_generation_id) {
    if (res.previous_generation !== startedIn) return stale(res);
    const pending = confirmDatabaseTransition(res.previous_generation, res.database_generation_id, res.data_revision ?? 0);
    if (pending) await pending.catch(() => null);
    return res.database_generation_id === currentGenerationId ? res : stale();
  }
  if (startedAt !== generationEpoch || reconciliation) return stale(res);
  if (res.database_generation_id && startedIn && res.database_generation_id !== startedIn) {
    if (!retiredGenerations.has(res.database_generation_id)) void bootstrapApp(true).catch(() => {});
    return stale(res);
  }
  if (res.status === 'ok' && typeof res.data_revision === 'number') {
    currentDataRevision = Math.max(currentDataRevision, res.data_revision);
  }
  return res;
}

export async function invokeUnwrap<T>(
  command: string,
  args: Record<string, unknown> = {},
  options: { includeGeneration?: boolean; includeRequestId?: boolean } = {},
): Promise<T> {
  const res = await invokeIpc<T>(command, args, options);
  if (res.status === 'ok' && res.data !== undefined) {
    return res.data as T;
  }
  throw new IpcCallError(
    res.error ?? {
      code: res.status === 'cancelled' ? 'CANCELLED' : 'UNKNOWN_ERROR',
      message_key: 'Thao tác không thành công.',
      retryable: false,
    },
  );
}

export function bootstrapApp(resync = false): Promise<BootstrapInfo | null> {
  if (!isTauriRuntime()) return Promise.resolve(null);
  if (resync) generationEpoch++;
  if (reconciliation) return reconciliation;
  let task!: Promise<BootstrapInfo | null>;
  task = (async () => {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      let startedAt: number;
      let res: IpcResult<BootstrapInfo>;
      do {
        startedAt = generationEpoch;
        res = await invoke<IpcResult<BootstrapInfo>>('bootstrap_app');
      } while (startedAt !== generationEpoch);
      if (res.status !== 'ok' || !res.data) return null;
      currentDataDir = res.data.data_dir;
      // Clear before notifying listeners so new snapshots can start immediately.
      if (reconciliation === task) { reconciliation = null; pendingTransitions.clear(); }
      adoptGeneration(res.data.database_generation_id, res.data.data_revision);
      return res.data;
    } catch (error) {
      if (error instanceof IpcCallError) throw error;
      throw new IpcCallError({code:'INTERNAL_ERROR',message_key:'INTERNAL_ERROR',retryable:true,details:{transport:true}});
    } finally {
      if (reconciliation === task) { reconciliation = null; pendingTransitions.clear(); }
    }
  })();
  reconciliation = task;
  return task;
}
