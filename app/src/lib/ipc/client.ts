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

export function getDatabaseGenerationId(): string | null {
  return currentGenerationId;
}

export function setDatabaseGenerationId(gen: string | null): void {
  currentGenerationId = gen;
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
  STALE_GENERATION: 'Dữ liệu vừa được khôi phục hoặc đặt lại. Đang đồng bộ lại giao diện.',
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
  PASSWORD_REQUIRED: 'Tài liệu PDF được bảo vệ bằng mật khẩu.',
  PERMISSION_DENIED: 'Không có quyền truy cập tệp hoặc thư mục này.',
  CLOCK_ROLLBACK: 'Phát hiện đồng hồ hệ thống bị lùi; cần mở lại thẻ để tính lịch ôn.',
};

export function formatDomainError(err: DomainError | null | undefined, fallback = 'Không thể thực hiện thao tác.'): string {
  if (!err) return fallback;
  if (err.message_key && !/^[A-Z0-9_]+$/.test(err.message_key) && err.message_key.length > 3) {
    return err.message_key;
  }
  return ERROR_MESSAGES_VI[err.code] ?? err.message_key ?? fallback;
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

export async function invokeIpc<T>(
  command: string,
  args: Record<string, unknown> = {},
  options: { includeGeneration?: boolean; includeRequestId?: boolean } = {},
): Promise<IpcResult<T>> {
  const { includeGeneration = true, includeRequestId = true } = options;
  const reqId = generateRequestId();
  if (!isTauriRuntime()) {
    return {
      status: 'error',
      request_id: reqId,
      database_generation_id: currentGenerationId ?? '',
      error: {
        code: 'NON_TAURI_RUNTIME',
        message_key: 'Chạy ngoài môi trường desktop Tauri.',
        retryable: false,
      },
    };
  }

  const payload: Record<string, unknown> = { ...args };
  if (includeRequestId && !('requestId' in payload)) {
    payload.requestId = reqId;
  }
  if (includeGeneration && !('generation' in payload)) {
    payload.generation = currentGenerationId;
  }

  const { invoke } = await import('@tauri-apps/api/core');
  const res = await invoke<IpcResult<T>>(command, payload);

  if (res.database_generation_id) {
    currentGenerationId = res.database_generation_id;
  }
  if (typeof res.data_revision === 'number') {
    currentDataRevision = res.data_revision;
  }
  return res;
}

export async function invokeUnwrap<T>(
  command: string,
  args: Record<string, unknown> = {},
  options: { includeGeneration?: boolean; includeRequestId?: boolean } = {},
): Promise<T> {
  const res = await invokeIpc<T>(command, args, options);
  if (res.status === 'ok' && res.data !== undefined && res.data !== null) {
    return res.data;
  }
  throw new IpcCallError(
    res.error ?? {
      code: res.status === 'cancelled' ? 'CANCELLED' : 'UNKNOWN_ERROR',
      message_key: 'Thao tác không thành công.',
      retryable: false,
    },
  );
}

export async function bootstrapApp(): Promise<BootstrapInfo | null> {
  if (!isTauriRuntime()) return null;
  const res = await invokeIpc<BootstrapInfo>(
    'bootstrap_app',
    {},
    { includeGeneration: false, includeRequestId: false },
  );
  if (res.status === 'ok' && res.data) {
    currentGenerationId = res.data.database_generation_id;
    currentDataRevision = res.data.data_revision;
    currentDataDir = res.data.data_dir;
    return res.data;
  }
  return null;
}
