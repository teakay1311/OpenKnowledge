import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import LibraryPopups from '../../src/components/library/LibraryPopups.svelte';
import SettingsPopups from '../../src/components/settings/SettingsPopups.svelte';
import ConfirmDialog from '../../src/components/primitives/ConfirmDialog.svelte';
import SourceViewer from '../../src/components/library/SourceViewer.svelte';
import { settingsStore } from '../../src/lib/stores/settings.svelte';
import { formatDomainError } from '../../src/lib/ipc/client';

afterEach(async () => { await settingsStore.update('appearance.locale', 'vi'); });

describe('Nov 27 fixes', () => {
  it('rejects duplicate blank IDs for drafts but permits an incomplete valid draft', async () => {
    render(LibraryPopups, {spec:'POP-14',folders:[],onClose:vi.fn(),initialValues:{templateId:'F-T03',front:'{{blank:a}} {{blank:a}}',clozeBlanks:[{id:'a',answer:'A'}]}});
    expect(screen.getByRole('button',{name:'Lưu nháp'})).toBeDisabled();
    await fireEvent.input(screen.getByLabelText('Câu có ô trống'),{target:{value:'{{blank:a}} {{blank:b}}'}});
    expect(screen.getByRole('button',{name:'Lưu nháp'})).toBeEnabled();
    expect(screen.getByRole('button',{name:'Áp dụng'})).toBeDisabled();
  });
  it('blocks all destructive confirmation exits while busy', async () => {
    const close=vi.fn(),confirm=vi.fn();
    const view=render(ConfirmDialog,{title:'Delete',description:'Confirm deletion',confirmLabel:'Delete',busy:true,onCancel:close,onConfirm:confirm});
    expect(screen.getByRole('button',{name:'Delete'})).toBeDisabled();
    expect(screen.getByRole('button',{name:'Hủy'})).toBeDisabled();
    await fireEvent.keyDown(screen.getByRole('dialog'),{key:'Escape'});
    await fireEvent.mouseDown(view.container.querySelector('.k-dialog-backdrop')!);
    expect(close).not.toHaveBeenCalled();expect(confirm).not.toHaveBeenCalled();
    await view.rerender({busy:false});await fireEvent.keyDown(screen.getByRole('dialog'),{key:'Escape'});expect(close).toHaveBeenCalledTimes(1);
  });
  it('does not offer restore using missing or sample impact counts', () => {
    render(SettingsPopups,{spec:'POP-41',onClose:vi.fn(),onConfirm:vi.fn()});
    expect(screen.queryByText(/8 chủ đề|24 chương|96 bài/)).toBeNull();
    expect(screen.getByRole('button',{name:/^Khôi phục$/})).toBeDisabled();
  });
  it('updates an open editor and validation labels when locale changes', async () => {
    render(LibraryPopups,{spec:'POP-14',folders:[],onClose:vi.fn(),initialValues:{templateId:'F-T03',front:'{{blank:a}} {{blank:a}}'}});
    await settingsStore.update('appearance.locale','en');
    await waitFor(()=>expect(screen.getByRole('dialog',{name:'Edit Flashcard'})).toBeVisible());
    expect(screen.getByRole('button',{name:'Save draft'})).toBeDisabled();
    expect(screen.getByRole('status')).toHaveTextContent('Each blank needs a unique, nonempty ID.');
    expect(formatDomainError({code:'RESTORE_INVALID',message_key:'Gói lỗi',retryable:false})).toContain('backup');
  });
  it('focuses source search without opening a second dialog', async () => {
    render(SourceViewer,{filename:'Source',handlesGlobalFind:true,onClose:vi.fn()});
    window.dispatchEvent(new CustomEvent('knowledge:source-find'));
    await waitFor(()=>expect(screen.getByPlaceholderText(/Tìm văn bản trong nguồn/)).toHaveFocus());
  });
});

it('English detach confirmation must not contain untranslated explanatory UI text',async()=>{
 await settingsStore.update('appearance.locale','en');
 render(LibraryPopups,{spec:'POP-12',folders:[],onClose:vi.fn()});
 const dialog=screen.getByRole('dialog',{name:'Detach source?'});
 console.log('DETACH_DIALOG',dialog.textContent);
 expect(dialog).not.toHaveTextContent('khỏi chủ đề này');
});
it('English Q&A validation must not contain untranslated system messages',async()=>{
 await settingsStore.update('appearance.locale','en');
 render(LibraryPopups,{spec:'POP-15',folders:[],onClose:vi.fn(),initialValues:{templateId:'Q-T01',question:'Question',options:['A','A'],correctIndex:0}});
 console.log('QA_VALIDATION',screen.getByRole('status').textContent);
 expect(screen.getByRole('status')).not.toHaveTextContent(/[àáạảãâăđĐ]/);
});

it.each(['POP-11','POP-12'] as const)('uses localized Cancel in %s without changing the shared dialog default',async(spec)=>{
 await settingsStore.update('appearance.locale','en');
 render(LibraryPopups,{spec,folders:[],onClose:vi.fn()});
 expect(screen.getByRole('button',{name:'Cancel'})).toBeVisible();
 expect(screen.queryByRole('button',{name:'Hủy'})).toBeNull();
});
it('switches validation locale in an open Q&A editor without resetting answers or selection',async()=>{
 render(LibraryPopups,{spec:'POP-15',folders:[],onClose:vi.fn(),initialValues:{templateId:'Q-T01',question:'Giữ nguyên câu hỏi',options:['Giữ A','Giữ A'],optionIds:['original-a','original-b'],correctIndex:1}});
 expect(screen.getByRole('status')).toHaveTextContent('Cần ít nhất hai phương án');
 await settingsStore.update('appearance.locale','en');
 expect(screen.getByRole('status')).toHaveTextContent('At least two distinct answer options are required.');
 expect(screen.getByLabelText('Question')).toHaveValue('Giữ nguyên câu hỏi');
 expect(screen.getAllByRole('radio').find((radio)=> (radio as HTMLInputElement).checked)).toBeTruthy();
 await settingsStore.update('appearance.locale','vi');
 expect(screen.getByLabelText('Câu hỏi')).toHaveValue('Giữ nguyên câu hỏi');
 expect(screen.getByRole('status')).toHaveTextContent('Cần ít nhất hai phương án');
});

it.each([
  ['vi', 'Hãy chọn một phương án đúng có nội dung.'],
  ['en', 'Select a correct answer option with nonempty text.'],
] as const)('localizes missing Q&A selection in %s and preserves the draft payload', async (locale, message) => {
  await settingsStore.update('appearance.locale', locale);
  const confirm = vi.fn();
  render(LibraryPopups, {
    spec: 'POP-15', folders: [], onClose: vi.fn(), onConfirm: confirm,
    initialValues: { templateId: 'Q-T01', question: 'Giữ câu hỏi', explanation: 'Giữ giải thích', options: ['Alpha', 'Beta'], optionIds: ['a', 'b'], correctIndex: null },
  });
  expect(screen.getByRole('status')).toHaveTextContent(message);
  expect(screen.getByRole('button', { name: locale === 'en' ? 'Apply' : 'Áp dụng' })).toBeDisabled();
  const draft = screen.getByRole('button', { name: locale === 'en' ? 'Save draft' : 'Lưu nháp' });
  expect(draft).toBeEnabled();
  await fireEvent.click(draft);
  expect(confirm).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
    draft: true, templateId: 'Q-T01', question: 'Giữ câu hỏi', explanation: 'Giữ giải thích',
    options: ['Alpha', 'Beta'], optionIds: ['a', 'b'], correctIndex: null,
  }));
});

it('keeps Q&A values and correct-answer identity across live locale changes', async () => {
  const confirm = vi.fn();
  const view = render(LibraryPopups, {
    spec: 'POP-15', folders: [], onClose: vi.fn(), onConfirm: confirm,
    initialValues: { templateId: 'Q-T01', question: 'Giữ câu hỏi', explanation: 'Giữ giải thích', options: ['Alpha', 'Beta'], optionIds: ['a', 'b'], correctIndex: null },
  });
  for (const locale of ['en', 'vi'] as const) {
    await settingsStore.update('appearance.locale', locale);
    expect(screen.getByRole('status')).toHaveTextContent(locale === 'en'
      ? 'Select a correct answer option with nonempty text.' : 'Hãy chọn một phương án đúng có nội dung.');
    expect(screen.getByLabelText(locale === 'en' ? 'Question' : 'Câu hỏi')).toHaveValue('Giữ câu hỏi');
    expect(screen.getByLabelText(locale === 'en' ? 'Explanation' : 'Giải thích')).toHaveValue('Giữ giải thích');
    expect(Array.from(view.container.querySelectorAll<HTMLInputElement>('.lp-opt-row input[type="text"]'), input => input.value)).toEqual(['Alpha', 'Beta']);
    expect(screen.getAllByRole('radio').every(radio => !(radio as HTMLInputElement).checked)).toBe(true);
  }
  await fireEvent.click(screen.getAllByRole('radio')[1]);
  for (const locale of ['en', 'vi'] as const) {
    await settingsStore.update('appearance.locale', locale);
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.getAllByRole('radio')[1]).toBeChecked();
    expect(screen.getByRole('button', { name: locale === 'en' ? 'Apply' : 'Áp dụng' })).toBeEnabled();
  }
  await fireEvent.click(screen.getByRole('button', { name: 'Áp dụng' }));
  expect(confirm).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
    templateId: 'Q-T01', question: 'Giữ câu hỏi', explanation: 'Giữ giải thích',
    options: ['Alpha', 'Beta'], optionIds: ['a', 'b'], correctIndex: 1,
  }));
  expect(confirm.mock.calls[0][0]).not.toHaveProperty('draft');
});

it('clears a deleted correct option and preserves the remaining option IDs when selecting again', async () => {
  await settingsStore.update('appearance.locale', 'en');
  const confirm = vi.fn();
  render(LibraryPopups, {
    spec: 'POP-15', folders: [], onClose: vi.fn(), onConfirm: confirm,
    initialValues: { templateId: 'Q-T01', question: 'Question', options: ['Alpha', 'Beta', 'Gamma'], optionIds: ['a', 'b', 'c'], correctIndex: 1 },
  });
  expect(screen.getAllByRole('radio')[1]).toBeChecked();
  await fireEvent.click(screen.getAllByRole('button', { name: 'Delete' })[1]);
  expect(screen.getAllByRole('radio')).toHaveLength(2);
  expect(screen.getAllByRole('radio').every(radio => !(radio as HTMLInputElement).checked)).toBe(true);
  expect(screen.getByRole('status')).toHaveTextContent('Select a correct answer option with nonempty text.');
  expect(screen.getByRole('button', { name: 'Apply' })).toBeDisabled();
  await fireEvent.click(screen.getByRole('button', { name: 'Save draft' }));
  expect(confirm).toHaveBeenLastCalledWith(expect.objectContaining({
    draft: true, options: ['Alpha', 'Gamma'], optionIds: ['a', 'c'], correctIndex: null,
  }));
  await fireEvent.click(screen.getAllByRole('radio')[1]);
  expect(screen.queryByRole('status')).toBeNull();
  expect(screen.getByRole('button', { name: 'Apply' })).toBeEnabled();
  await fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
  expect(confirm).toHaveBeenCalledTimes(2);
  expect(confirm).toHaveBeenLastCalledWith(expect.objectContaining({
    options: ['Alpha', 'Gamma'], optionIds: ['a', 'c'], correctIndex: 1,
  }));
  expect(confirm.mock.calls[1][0]).not.toHaveProperty('draft');
});
