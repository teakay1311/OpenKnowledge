/** Unified Command & Shortcut Registry matching Master Spec §10.2 & §A.3 UI-039 */

export interface ShortcutEntry {
  id: string;
  group: 'Điều hướng' | 'Quản lý' | 'Học tập' | 'Hiển thị' | 'Hệ thống';
  label: string;
  defaultKeys: string;
  editable: boolean;
  context: 'global' | 'library' | 'learning' | 'editor' | 'system';
}

export const SHORTCUT_CATALOG: readonly ShortcutEntry[] = [
  // Điều hướng
  { id: 'nav.dashboard', group: 'Điều hướng', label: 'Tổng quan', defaultKeys: '⌘ 1', editable: true, context: 'global' },
  { id: 'nav.library', group: 'Điều hướng', label: 'Thư viện', defaultKeys: '⌘ 2', editable: true, context: 'global' },
  { id: 'nav.learning', group: 'Điều hướng', label: 'Học tập', defaultKeys: '⌘ 3', editable: true, context: 'global' },
  { id: 'nav.search', group: 'Điều hướng', label: 'Tìm kiếm toàn ứng dụng', defaultKeys: '⌘ K', editable: true, context: 'global' },
  { id: 'nav.settings', group: 'Điều hướng', label: 'Cài đặt', defaultKeys: '⌘ ,', editable: false, context: 'system' },

  // Quản lý
  { id: 'file.import', group: 'Quản lý', label: 'Nhập tài liệu', defaultKeys: '⌘ O', editable: true, context: 'global' },
  { id: 'file.new_topic', group: 'Quản lý', label: 'Tạo chủ đề mới', defaultKeys: '⌘ N', editable: true, context: 'library' },
  { id: 'edit.find', group: 'Quản lý', label: 'Tìm trong trang / nguồn', defaultKeys: '⌘ F', editable: false, context: 'system' },
  { id: 'file.save', group: 'Quản lý', label: 'Lưu bản nháp', defaultKeys: '⌘ S', editable: false, context: 'editor' },
  { id: 'edit.undo', group: 'Quản lý', label: 'Hoàn tác', defaultKeys: '⌘ Z', editable: false, context: 'system' },

  // Học tập
  { id: 'learn.slide_prev', group: 'Học tập', label: 'Slide trước', defaultKeys: '←', editable: true, context: 'learning' },
  { id: 'learn.slide_next', group: 'Học tập', label: 'Slide tiếp theo', defaultKeys: '→', editable: true, context: 'learning' },
  { id: 'learn.fc_flip', group: 'Học tập', label: 'Lật Flashcard', defaultKeys: 'Space', editable: true, context: 'learning' },
  { id: 'learn.fc_again', group: 'Học tập', label: 'Đánh giá Quên', defaultKeys: '1', editable: true, context: 'learning' },
  { id: 'learn.fc_hard', group: 'Học tập', label: 'Đánh giá Khó', defaultKeys: '2', editable: true, context: 'learning' },
  { id: 'learn.fc_good', group: 'Học tập', label: 'Đánh giá Tốt', defaultKeys: '3', editable: true, context: 'learning' },
  { id: 'learn.fc_easy', group: 'Học tập', label: 'Đánh giá Dễ', defaultKeys: '4', editable: true, context: 'learning' },
  { id: 'learn.qa_choice', group: 'Học tập', label: 'Chọn đáp án Q&A (A–D)', defaultKeys: 'A–D', editable: false, context: 'learning' },

  // Hiển thị
  { id: 'view.sidebar', group: 'Hiển thị', label: 'Ẩn/hiện thanh bên hoặc mục lục', defaultKeys: '⌘ B', editable: true, context: 'global' },
  { id: 'view.zoom_in', group: 'Hiển thị', label: 'Phóng to kích thước', defaultKeys: '⌘ +', editable: false, context: 'system' },
  { id: 'view.zoom_out', group: 'Hiển thị', label: 'Thu nhỏ kích thước', defaultKeys: '⌘ −', editable: false, context: 'system' },
  { id: 'view.zoom_reset', group: 'Hiển thị', label: 'Khôi phục kích thước 100%', defaultKeys: '⌘ 0', editable: false, context: 'system' },
  { id: 'view.fullscreen', group: 'Hiển thị', label: 'Toàn màn hình', defaultKeys: '⌃ ⌘ F', editable: false, context: 'system' },

  // Hệ thống
  { id: 'sys.esc', group: 'Hệ thống', label: 'Đóng hộp thoại / thoát tập trung', defaultKeys: 'Esc', editable: false, context: 'system' },
  { id: 'sys.close', group: 'Hệ thống', label: 'Đóng cửa sổ', defaultKeys: '⌘ W', editable: false, context: 'system' },
  { id: 'sys.quit', group: 'Hệ thống', label: 'Thoát ứng dụng', defaultKeys: '⌘ Q', editable: false, context: 'system' },
];

export const SHORTCUT_LABELS_EN: Record<string, string> = {
  'nav.dashboard': 'Dashboard',
  'nav.library': 'Library',
  'nav.learning': 'Learning',
  'nav.search': 'Global search',
  'nav.settings': 'Settings',
  'file.import': 'Import documents',
  'file.new_topic': 'Create new topic',
  'edit.find': 'Find in page / source',
  'file.save': 'Save draft',
  'edit.undo': 'Undo',
  'learn.slide_prev': 'Previous slide',
  'learn.slide_next': 'Next slide',
  'learn.fc_flip': 'Flip flashcard',
  'learn.fc_again': 'Rate Again',
  'learn.fc_hard': 'Rate Hard',
  'learn.fc_good': 'Rate Good',
  'learn.fc_easy': 'Rate Easy',
  'learn.qa_choice': 'Select Q&A option (A–D)',
  'view.sidebar': 'Toggle sidebar or outline',
  'view.zoom_in': 'Zoom in',
  'view.zoom_out': 'Zoom out',
  'view.zoom_reset': 'Reset zoom to 100%',
  'view.fullscreen': 'Full screen',
  'sys.esc': 'Close dialog / exit focus mode',
  'sys.close': 'Close window',
  'sys.quit': 'Quit application',
};

export function getShortcutLabel(entry: ShortcutEntry, locale?: string): string {
  return locale === 'en' ? (SHORTCUT_LABELS_EN[entry.id] ?? entry.label) : entry.label;
}

export const RESERVED_SHORTCUTS = new Set([
  '⌘ ,',
  '⌘ C',
  '⌘ X',
  '⌘ V',
  '⌘ A',
  '⌘ Z',
  '⇧ ⌘ Z',
  '⌘ F',
  '⌘ S',
  '⌘ W',
  '⌘ Q',
  '⌘ M',
  '⌘ H',
  '⌘ Tab',
  '⌘ Space',
  '⌘ +',
  '⌘ =',
  '⌘ −',
  '⌘ 0',
  '⌃ ⌘ F',
  'Esc',
  'Tab',
]);

export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

export function normalizeShortcutArrows(keys: string): string {
  const arrows: Record<string, string> = { arrowleft: '←', arrowright: '→', arrowup: '↑', arrowdown: '↓' };
  return keys.replace(/\bArrow(?:Left|Right|Up|Down)\b/gi, key => arrows[key.toLowerCase()]);
}

export function formatCapturedShortcut(e: KeyboardEvent): string | null {
  if (e.isComposing) return null;
  if (['Meta', 'Control', 'Alt', 'Shift'].includes(e.key)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('⌃');
  if (e.altKey) parts.push('⌥');
  if (e.shiftKey) parts.push('⇧');
  if (e.metaKey) parts.push('⌘');

  let key = e.key;
  if (key === ' ') key = 'Space';
  else if (key === '-') key = '−';
  else if (key === 'Escape') key = 'Esc';
  else if (key.length === 1) key = key.toUpperCase();

  parts.push(normalizeShortcutArrows(key));
  return parts.join(' ');
}

export function matchesShortcut(
  e: KeyboardEvent,
  id: string,
  overrides: Record<string, string>,
): boolean {
  const entry = SHORTCUT_CATALOG.find((s) => s.id === id);
  if (!entry) return false;
  const bound = normalizeShortcutArrows(overrides[id] ?? entry.defaultKeys);
  const captured = formatCapturedShortcut(e);
  if (!captured) return false;
  if (captured === bound) return true;
  // Also allow Ctrl+<key> as cross-platform alias for ⌘ <key> in Chrome/tests
  if (e.ctrlKey && !e.metaKey && bound.startsWith('⌘ ')) {
    const asCmd = captured.replace(/^⌃ /, '⌘ ');
    if (asCmd === bound) return true;
  }
  return false;
}
