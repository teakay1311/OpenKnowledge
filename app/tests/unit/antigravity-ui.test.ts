import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import LearningPopups from '../../src/components/learning/LearningPopups.svelte';
import ResultAndTotalViews from '../../src/components/learning/ResultAndTotalViews.svelte';
import QaTemplateRenderer from '../../src/components/templates/QaTemplateRenderer.svelte';
import DataSection from '../../src/components/settings/DataSection.svelte';
import AiOfflineSection from '../../src/components/settings/AiOfflineSection.svelte';
import { FIXTURE_TOPICS } from '../../src/lib/fixtures/app.fixture';
import type { ModelRowSnapshot } from '../../src/lib/ipc/commands';

afterEach(cleanup);

it('B13 keeps standalone total review and an empty gate checklist free of sample chapters', async () => {
  const topic = { ...structuredClone(FIXTURE_TOPICS[0]), chapters: [] };
  render(ResultAndTotalViews, { view: 'total-review', topic });
  expect(screen.queryByText(/Chương 1\. Kiến thức nền tảng/)).toBeNull();
  render(LearningPopups, { spec: 'POP-23', lessonChecklist: [] });
  expect(screen.getByTestId('popup-pop-23').querySelector('.lp-checklist')).toBeNull();
  expect(screen.queryByText(/Bài 1\. Prompt là gì/)).toBeNull();
});

it('B14 renders an explicit native storage failure without sample byte counts', () => {
  render(DataSection, { storage: null, storageState: 'error', storageError: 'Storage offline' });
  expect(screen.queryByText('1,74 GB')).toBeNull();
  expect(screen.getByText('Storage offline')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Dọn dẹp' })).toBeDisabled();
});

it('B19 keeps a committed QA self rating read-only', async () => {
  const rate = vi.fn();
  const item = { ...structuredClone(FIXTURE_TOPICS[0].questions[0]), templateId: 'Q-T03' as const, referenceAnswer: 'Answer' };
  render(QaTemplateRenderer, { item, phase: 'self-compare', selfRating: 'correct', onSelfRate: rate });
  const button = screen.getByRole('button', { name: 'Đúng' });
  expect(button).toBeDisabled();
  await fireEvent.click(button);
  expect(rate).not.toHaveBeenCalled();
});

it('B31 shows durable progress from a downloading catalog before a progress event', () => {
  const model = { id:'qwen3-0.6b', name:'QA model', repo:'qa', filename:'qa.gguf', revision:'r',
    expected_bytes:100, sha256:'a'.repeat(64), quantization:'Q4', tier_label:'', size_label:'100 B',
    license:'MIT', manifest_approved:true, transfer_state:'downloading', integrity_state:'unchecked',
    installation_state:'absent', compatibility_state:'unknown', runtime_state:'unloaded', durable_bytes:50,
    is_selected:false } as ModelRowSnapshot;
  render(AiOfflineSection, { models: [model], activeDownload: null });
  expect(screen.getByRole('button', { name: 'Tạm dừng' })).toBeEnabled();
  expect(screen.getByText('50%')).toBeVisible();
});

it('B10 disables retry when a completed Q&A has no wrong answers', () => {
  render(ResultAndTotalViews, { view:'result-session', variant:'qa',
    sessionSummary:{ total:1, processedCount:1, correct:1, wrong:0, skipped:0, assisted:0 } });
  expect(screen.getByRole('button', { name: 'Làm lại câu sai' })).toBeDisabled();
});

it('B32 omits the unavailable chapter and retry scope from standalone options', () => {
  render(LearningPopups, { spec:'POP-28', scopeOptions:[{ value:'learned', label:'Chủ đề' }] });
  expect(screen.queryByRole('option',{ name:/Chỉ Chương/ })).toBeNull();
  expect(screen.queryByRole('option',{ name:/Chỉ các câu đã làm sai/ })).toBeNull();
});

it('P12 normalizes Vietnamese cloze answers without dropping accents or explicit spacing rules', async () => {
  const { normalizeClozeAnswer } = await import('../../src/lib/learning/qa-feedback');
  expect(normalizeClozeAnswer('  ĐIỆN\u00A0 TOÁN  '.normalize('NFD'))).toBe('điện toán');
  expect(normalizeClozeAnswer('  ĐIỆN\tTOÁN  ', { trim: false, collapse_whitespace: false, case_insensitive: false }))
    .toBe('  ĐIỆN\tTOÁN  ');
  expect(normalizeClozeAnswer('điện toán')).not.toBe(normalizeClozeAnswer('dien toan'));
});
