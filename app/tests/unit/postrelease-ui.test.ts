import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import GameTemplateRenderer from '../../src/components/templates/GameTemplateRenderer.svelte';
import QaTemplateRenderer from '../../src/components/templates/QaTemplateRenderer.svelte';
import LibraryPopups from '../../src/components/library/LibraryPopups.svelte';
import ImportDialogs from '../../src/components/common/ImportDialogs.svelte';
import { tick } from 'svelte';
import LessonEditorPage from '../../src/components/library/LessonEditorPage.svelte';
import TopicDetailPage from '../../src/components/library/TopicDetailPage.svelte';
import { FIXTURE_FOLDERS, FIXTURE_TOPICS } from '../../src/lib/fixtures/app.fixture';
import { computeLayoutMetrics } from '../../src/lib/stores/layout';
import AiOfflineSection from '../../src/components/settings/AiOfflineSection.svelte';
import { registerModal, isTopModal } from '../../src/lib/ui/modal-stack';
import ReviewIssuesPanel from '../../src/components/library/ReviewIssuesPanel.svelte';
import LearningPopups from '../../src/components/learning/LearningPopups.svelte';

describe('post-release renderer regressions', () => {
  it('starts move with the current folder of the single selected topic', () => {
    const topic={...structuredClone(FIXTURE_TOPICS[0]),folderId:'folder-tech'};
    render(LibraryPopups,{spec:'POP-09',folders:FIXTURE_FOLDERS,targetTopic:topic,bulkCount:1,onClose:vi.fn()});
    expect(screen.getByRole('combobox')).toHaveValue('folder-tech');
  });

  it('keeps a closed proposal comparison closed when the filter changes', async () => {
    render(ReviewIssuesPanel,{issues:[{id:'proposal',kind:'proposal',title:'Proposal',reason:'Changed',oldText:'Before',newText:'After'},
      {id:'lesson',kind:'lesson',title:'Lesson',reason:'Review'}],onClose:vi.fn(),onOpenEditor:vi.fn(),onApplySelected:vi.fn()});
    expect(screen.getByText('Before')).toBeVisible();
    await fireEvent.click(screen.getByRole('button',{name:'So sánh'}));
    expect(screen.queryByText('Before')).toBeNull();
    await fireEvent.change(screen.getAllByRole('combobox')[0],{target:{value:'lesson'}});
    expect(screen.queryByText('Before')).toBeNull();
    expect(screen.getByText('Lesson')).toBeVisible();
  });

  it('allows selecting free response in the existing Q&A options dialog', async () => {
    const start=vi.fn();render(LearningPopups,{spec:'POP-28',sessionMode:'qa',onStartOptions:start});
    await fireEvent.change(screen.getByRole('combobox',{name:'Loại câu hỏi'}),{target:{value:'free'}});
    await fireEvent.click(screen.getByRole('button',{name:'Bắt đầu mới'}));
    expect(start).toHaveBeenCalledWith(expect.objectContaining({type:'free'}));
  });
  it('restores nested modal and pre-existing inert state in close order', () => {
    const background = document.createElement('main');
    const disabled = document.createElement('aside'); disabled.inert = true;
    const first = document.createElement('section');
    const search = document.createElement('section');
    document.body.append(background, disabled, first, search);
    const closeFirst = registerModal(first); const closeSearch = registerModal(search);
    try {
      expect(isTopModal(search)).toBe(true); expect(first.inert).toBe(true);
      closeSearch(); expect(first.inert).not.toBe(true); expect(background.inert).toBe(true);
      expect(isTopModal(first)).toBe(true);
      closeFirst(); expect(background.inert).not.toBe(true); expect(disabled.inert).toBe(true);
    } finally { closeSearch(); closeFirst(); background.remove(); disabled.remove(); first.remove(); search.remove(); }
  });
  it('keeps the persisted AI toggle and blocks duplicate saves when saving fails', async () => {
    let finish!: (ok: boolean) => void;
    const save = vi.fn(() => new Promise<boolean>(resolve => { finish = resolve; }));
    render(AiOfflineSection, { aiEnabled: false, onToggleAi: save });
    const toggle = screen.getByRole('switch', { name: 'Tự động phân tích bằng AI' });
    await fireEvent.click(toggle);
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAttribute('aria-checked', 'false');
    await fireEvent.click(toggle);
    expect(save).toHaveBeenCalledTimes(1);
    finish(false); await new Promise(resolve => setTimeout(resolve, 0)); await tick();
    expect(toggle).toBeEnabled();
    expect(toggle).toHaveAttribute('aria-checked', 'false');
  });
  it('resumes matching with an unmatched left tile selected', async () => {
    const submit = vi.fn().mockResolvedValue(true);
    render(GameTemplateRenderer, {
      roundKey: 'resumed', onSubmitAction: submit,
      data: { templateId: 'G-T01', roundLabel: 'Resume',
        pairs: [{ id: 'a', left: 'Alpha', right: 'First' }, { id: 'b', left: 'Beta', right: 'Second' }],
        matching: { rightItems: [{ id: 'a', right: 'First' }, { id: 'b', right: 'Second' }], matched: { a: 'a' }, missCount: 0, lastCorrect: null },
      },
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Second' }));
    expect(submit).toHaveBeenCalledWith({ match_pair: { left_id: 'b', right_id: 'b' } });
  });

  it('maps cloze input by token ID even when blank metadata is reordered', async () => {
    const change = vi.fn();
    render(QaTemplateRenderer, {
      item: { id: 'cloze', chapterId: 'chapter', templateId: 'Q-T04', question: 'Fill', clozeSentence: '{{blank:b2}} then {{blank:b1}}',
        clozeBlanks: [{ id: 'b1', accepted: ['First'] }, { id: 'b2', accepted: ['Second'] }],
        lessonTitle: 'Lesson', },
      onClozeChange: change,
    });
    await fireEvent.input(screen.getAllByRole('textbox')[0], { target: { value: 'Second' } });
    expect(change).toHaveBeenCalledWith('b2', 'Second');
  });

  it('does not keep an optional explanation from the previous entity', async () => {
    const view = render(LibraryPopups, { spec: 'POP-14', folders: [], onClose: vi.fn(),
      initialValues: { entityId: 'a', templateId: 'F-T02', front: 'Alpha', back: 'First', explanation: 'Old explanation' } });
    expect(screen.getByDisplayValue('Old explanation')).toBeVisible();
    await view.rerender({ initialValues: { entityId: 'b', templateId: 'F-T02', front: 'Beta', back: 'Second' } });
    expect(screen.queryByDisplayValue('Old explanation')).toBeNull();
  });

  it('does not let job A unlock a pending action on job B', async () => {
    let finishA!: () => void;
    let finishB!: () => void;
    const action = vi.fn().mockImplementationOnce(() => new Promise<void>(done => { finishA = done; }))
      .mockImplementationOnce(() => new Promise<void>(done => { finishB = done; }));
    const view = render(ImportDialogs, { kind: 'POP-03', jobId: 'a', onClose: vi.fn(), onAction: action });
    await fireEvent.click(screen.getByRole('button', { name: 'Bỏ qua' }));
    await view.rerender({ jobId: 'b' });
    await fireEvent.click(screen.getByRole('button', { name: 'Bỏ qua' }));
    finishA(); await new Promise(resolve => setTimeout(resolve, 0)); await tick();
    expect(screen.getByRole('button', { name: 'Bỏ qua' })).toBeDisabled();
    finishB(); await new Promise(resolve => setTimeout(resolve, 0)); await tick();
    expect(screen.getByRole('button', { name: 'Bỏ qua' })).toBeEnabled();
  });

  it('groups typing and uses the same undo/redo history for keyboard and toolbar', async () => {
    render(LessonEditorPage, { entityId: 'editor', initialMarkdown: '',
      layout: computeLayoutMetrics(1280, 800, 100, 'expanded', null),
      onBack: vi.fn(), onSaveDraft: vi.fn(), onApply: vi.fn(), onOpenSourceRef: vi.fn(), onCompareVersion: vi.fn() });
    const input = screen.getByRole('textbox', { name: 'Nội dung / Markdown' });
    for (let i = 1; i <= 40; i++) await fireEvent.input(input, { target: { value: 'a'.repeat(i) } });
    await fireEvent.keyDown(input, { key: 'z', metaKey: true });
    expect(input).toHaveValue('');
    await fireEvent.click(screen.getByRole('button', { name: 'Làm lại soạn thảo' }));
    expect(input).toHaveValue('a'.repeat(40));
  });

  it('expands the first chapter when topic detail arrives after initial render', async () => {
    const topic = structuredClone(FIXTURE_TOPICS[0]);
    const view = render(TopicDetailPage, { topic: { ...topic, chapters: [] },
      onBack: vi.fn(), onSelectSubTab: vi.fn(), onToggleAdvanced: vi.fn(), onStartStudy: vi.fn(),
      onAddDocument: vi.fn(), onOpenSourceViewer: vi.fn(), onOpenReviewPanel: vi.fn(), onOpenLessonEditor: vi.fn(), onOpenPopup: vi.fn() });
    await view.rerender({ topic });
    expect(screen.getByText(topic.chapters[0].lessons[0].title)).toBeVisible();
  });
});
