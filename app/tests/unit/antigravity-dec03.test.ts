import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import AiOfflineSection from '../../src/components/settings/AiOfflineSection.svelte';
import ResultAndTotalViews from '../../src/components/learning/ResultAndTotalViews.svelte';
import ReviewIssuesPanel from '../../src/components/library/ReviewIssuesPanel.svelte';
import LibraryPopups from '../../src/components/library/LibraryPopups.svelte';
import Sidebar from '../../src/components/common/Sidebar.svelte';
import { FIXTURE_TOPICS } from '../../src/lib/fixtures/app.fixture';
import { settingsStore } from '../../src/lib/stores/settings.svelte';
import { appStore } from '../../src/lib/stores/app-state.svelte';
import { formatDomainError } from '../../src/lib/ipc/client';
import { translateUi } from '../../src/lib/i18n';
import { GAME_COMPLETION_INPUT_ERROR } from '../../src/lib/content/payloads';
import type { ModelRowSnapshot } from '../../src/lib/ipc/commands';
import { resolveEscapeOwner } from '../../src/lib/ui/modal-stack';

afterEach(async () => { cleanup(); await settingsStore.update('appearance.locale', 'vi'); });

it('P1-03 user cannot bulk apply a non-proposal from the panel', async () => {
 const apply=vi.fn();
 render(ReviewIssuesPanel,{issues:[{id:'wrong',kind:'flashcard',title:'Wrong answer',reason:'answer_wrong'}],onApplySelected:apply,onOpenEditor:vi.fn(),onClose:vi.fn()});
 expect(screen.queryByRole('checkbox')).toBeNull();
 const button = screen.getByRole('button',{name:/Áp dụng mục hợp lệ/}) as HTMLButtonElement;
 expect(button).toBeDisabled();
 button.click();
 expect(apply).not.toHaveBeenCalled();
 console.log('P1-03 non-proposal cannot be included in bulk apply');
});

it('Audit #2 closes a non-proposal issue as resolved or dismissed', async () => {
 const resolve = vi.fn().mockResolvedValue(undefined);
 render(ReviewIssuesPanel, {
   issues: [{ id: 'wrong', kind: 'flashcard', title: 'Wrong answer', reason: 'answer_wrong' }],
   onApplySelected: vi.fn(), onOpenEditor: vi.fn(), onResolveIssue: resolve, onClose: vi.fn(),
 });
 await fireEvent.click(screen.getByRole('button', { name: /Đã xử lý/ }));
 await fireEvent.click(screen.getByRole('button', { name: /Bỏ qua/ }));
 expect(resolve.mock.calls.map(([issue, action]) => [issue.id, action])).toEqual([
   ['wrong', 'resolve'], ['wrong', 'dismiss'],
 ]);
});

it('P1-06 checks precisely the reported error catalog coverage and fallback',()=>{
 const codes=['SESSION_LEASE_CONFLICT','SESSION_VERSION_CONFLICT','SESSION_NOT_FOUND','JOB_NOT_FOUND','SETTINGS_SAVE_FAILED','SEARCH_CURSOR_STALE','INVALID_DRAFT','INVALID_LOCATOR','IDEMPOTENCY_CONFLICT','CONFLICT','DATA_CONSISTENCY_ERROR','SCHEDULER_ERROR','SOURCE_CHANGED_DURING_COPY','CANCELLED','PAUSED','RESTORE_RECOVERY_REQUIRED'];
 const raw='diagnostic from backend';
 for (const code of codes) {
   const err={code,message_key:raw,retryable:false};
   expect(formatDomainError(err,undefined,'en')).not.toBe('Could not complete the action. Please try again.');
   expect(formatDomainError(err,undefined,'vi')).not.toBe(raw);
 }
 const err={code:'SYSTEM_FOLDER_PROTECTED',message_key:'Không thể đổi tên thư mục hệ thống.',retryable:false};
 expect(formatDomainError(err,undefined,'en')).toContain('Unclassified');
 console.log('P1-06 all 16 codes mapped in both locales, protected folder has its own message');
});

it('P2-12 store and progress view normalize chapter index',()=>{
 const topic=structuredClone(FIXTURE_TOPICS.find(t=>t.chapters.length>0)!);
 expect(topic.chapters[0].lessons.length).toBeGreaterThan(0);
 appStore.learningChapterIndex=-1;
 appStore.exitLearningSession();
 expect(appStore.learningChapterIndex).toBe(0);
 render(ResultAndTotalViews,{view:'result-progress',variant:'slide',topic,chapterIndex:appStore.learningChapterIndex});
 expect(screen.queryByText('0/0 bài hoàn thành')).toBeNull();
 console.log('P2-12 existing chapter has',topic.chapters[0].lessons.length,'lessons; no phantom 0/0');
});

it('P3-16 model row hides Download while it receives installing',async()=>{
 const model = { id:'qwen3-0.6b', name:'QA model', repo:'qa', filename:'qa.gguf', revision:'r',
    expected_bytes:100, sha256:'a'.repeat(64), quantization:'Q4', tier_label:'', size_label:'100 B',
    license:'MIT', manifest_approved:true, transfer_state:'verifying', integrity_state:'unchecked',
    installation_state:'absent', compatibility_state:'unknown', runtime_state:'unloaded', durable_bytes:100,
    is_selected:false } as ModelRowSnapshot;
 const progress={modelId:model.id,downloadedBytes:100,expectedBytes:100,phase:'verifying' as const};
 const view=render(AiOfflineSection,{models:[model],activeDownload:progress});
 expect(screen.queryByRole('button',{name:'Tải xuống'})).toBeNull();
 await view.rerender({activeDownload:{...progress,phase:'installing'}});
 expect(screen.queryByRole('button',{name:'Tải xuống'})).toBeNull();
 console.log('P3-16 verifying → installing keeps Download unavailable');
});

it('P3-17 untranslated control labels with English and actual toast translation key', async()=>{
 await settingsStore.update('appearance.locale','en');
 const {container}=render(Sidebar,{activeTab:'dashboard',onSelectTab:vi.fn(),onOpenSearch:vi.fn(),onOpenSettings:vi.fn()});
 const labels=[...container.querySelectorAll('[aria-label]')].map(node=>node.getAttribute('aria-label'));
 expect(labels).toEqual(['Main navigation','Main sections']);
 expect(translateUi(GAME_COMPLETION_INPUT_ERROR,'en')).not.toBe(GAME_COMPLETION_INPUT_ERROR);
 console.log('P3-17 English Sidebar labels:',labels,'G-T04 translation exists:',translateUi(GAME_COMPLETION_INPUT_ERROR,'en'));
});

it('P3-18 browser fixture games match chapter counts',()=>{
 const withDeclaredCount=FIXTURE_TOPICS.filter(t=>t.chapters.some(c=>c.gameCount>0));
 expect(withDeclaredCount.length).toBeGreaterThan(0);
 for (const topic of FIXTURE_TOPICS) {
  for (const game of topic.games ?? []) {
   expect(topic.chapters.some(chapter => chapter.id === game.chapterId)).toBe(true);
  }
 }
 for (const topic of withDeclaredCount) {
  for (const chapter of topic.chapters) {
   expect(topic.games?.filter(game => game.chapterId === chapter.id)).toHaveLength(chapter.gameCount);
  }
 }
 console.log('P3-18 counts match fixture games in',withDeclaredCount.length,'fixture topics');
});

it('P3-17 malformed G-T04 displays English inline and blocks submission in English',async()=>{
 await settingsStore.update('appearance.locale','en');
 const onConfirm=vi.fn();
 render(LibraryPopups,{spec:'POP-16-complete',folders:[],onClose:vi.fn(),onConfirm});
 await fireEvent.input(screen.getByRole('textbox'),{target:{value:' | empty sentence'}});
 expect(screen.getByRole('status')).toHaveTextContent(translateUi(GAME_COMPLETION_INPUT_ERROR,'en'));
 const save=screen.getByRole('button',{name:'Save'});
 expect(save).toBeDisabled();
 (save as HTMLButtonElement).click();
 expect(onConfirm).not.toHaveBeenCalled();
 console.log('P3-17 G-T04 translation exists but real popup renders the English inline validation; normal Save is disabled');
});

it('P2-14 keeps the app in charge of its own top layer only', () => {
 expect(resolveEscapeOwner(undefined, null, false)).toBe('app');
 expect(resolveEscapeOwner('POP-02', 'POP-02', true)).toBe('app');
 expect(resolveEscapeOwner('POP-14', 'POP-14', true)).toBe('app');
 expect(resolveEscapeOwner('POP-40', null, true)).toBe('modal');
 expect(resolveEscapeOwner('POP-40', 'POP-14', true)).toBe('modal');
 expect(resolveEscapeOwner(undefined, 'POP-14', true)).toBe('modal');
 console.log('P2-14 child dialog above an app overlay keeps Escape; the app keeps its own layer');
});

it('P1-02 model row shows a localized message instead of the raw error code', async () => {
 const model = { id:'qwen3-0.6b', name:'QA model', repo:'qa', filename:'qa.gguf', revision:'r',
    expected_bytes:100, sha256:'a'.repeat(64), quantization:'Q4', tier_label:'', size_label:'100 B',
    license:'MIT', manifest_approved:true, transfer_state:'failed', integrity_state:'unchecked',
    installation_state:'absent', compatibility_state:'unknown', runtime_state:'unloaded', durable_bytes:0,
    last_error:'COMMIT_FAILED', is_selected:false } as ModelRowSnapshot;
 const cancel = vi.fn();
 render(AiOfflineSection,{models:[model],activeDownload:null,onCancelDownload:cancel,onStartDownload:vi.fn()});
 expect(screen.queryByText('COMMIT_FAILED')).toBeNull();
 expect(screen.getByText('Không thể lưu thay đổi vào cơ sở dữ liệu. Vui lòng thử lại.')).toBeTruthy();
 (screen.getByRole('button',{name:'Hủy tải'}) as HTMLButtonElement).click();
 expect(cancel).toHaveBeenCalledWith('qwen3-0.6b','QA model');
 expect(screen.getAllByRole('button',{name:'Thử lại'}).length).toBeGreaterThan(0);
 await settingsStore.update('appearance.locale','en');
 const english = await screen.findByText(/Could not (save the changes|complete the action)/);
 console.log('P1-02 english message: ' + english.textContent);
 expect(english.textContent).toBe('Could not save the changes. Please try again.');
 console.log('P1-02 the download row translates COMMIT_FAILED in both locales and keeps its actions');
});

// Audit 03/12/2026 #7: the OCR filter must match source issues by reason code, not by detail text.
it('filters OCR source issues by reason code even when the detail text has no label', async () => {
 const detail = 'Nội dung scan/nguồn có độ tin cậy thấp hoặc không đọc được. Giữ nguyên trang nguồn để kiểm tra.';
 const issues = [
   { id:'ocr-1', kind:'source' as const, title:'Trang 2 độ tin cậy thấp', reason:detail, reasonCode:'low_ocr_confidence_0.48' },
   { id:'md-1', kind:'source' as const, title:'Bảng Markdown quá lớn', reason:detail, reasonCode:'markdown_table_limit' },
   { id:'prop-1', kind:'proposal' as const, title:'Đề xuất không liên quan', reason:'Nguồn đã thay đổi' },
 ];
 render(ReviewIssuesPanel, { issues, onOpenEditor: vi.fn(), onApplySelected: vi.fn(), onClose: vi.fn() });
 await fireEvent.change(screen.getAllByRole('combobox')[1], { target: { value: 'ocr' } });
 expect(screen.getByText('Trang 2 độ tin cậy thấp')).toBeTruthy();
 expect(screen.getByText('Bảng Markdown quá lớn')).toBeTruthy();
 expect(screen.queryByText('Đề xuất không liên quan')).toBeNull();
 console.log('Audit #7 the OCR filter matches low_ocr_confidence_* and markdown_table_limit sources');
});

// Audit 03/12/2026 #4 and #10: every stored code shown to users must translate in both locales.
it('translates every model and import error code in both locales', async () => {
 const codes = ['DUPLICATE_SOURCE','MODEL_HASH_MISMATCH','MODEL_INCOMPATIBLE','MODEL_DOWNLOAD_FAILED',
   'STORAGE_INSUFFICIENT','CANCELLED','PAUSED','ACTIVE_JOB_CONFLICT','COMMIT_FAILED'];
 for (const code of codes) {
   const en = formatDomainError({ code, message_key:'', retryable:true }, 'FALLBACK-EN', 'en');
   const vi = formatDomainError({ code, message_key:'', retryable:true }, 'FALLBACK-VI', 'vi');
   expect(en, code).not.toBe('FALLBACK-EN');
   expect(en, code).not.toBe('Could not complete the action. Please try again.');
   expect(vi, code).not.toBe('FALLBACK-VI');
 }
 console.log('Audit #4/#10 stored model and import codes translate in vi and en');
});
