import { render, screen } from '@testing-library/svelte';
import { afterEach, expect, it } from 'vitest';
import LearningHomePage from '../../src/components/learning/LearningHomePage.svelte';
import FlashcardTemplateRenderer from '../../src/components/templates/FlashcardTemplateRenderer.svelte';
import QaTemplateRenderer from '../../src/components/templates/QaTemplateRenderer.svelte';
import ResultAndTotalViews from '../../src/components/learning/ResultAndTotalViews.svelte';
import { settingsStore } from '../../src/lib/stores/settings.svelte';
import { FIXTURE_TOPICS } from '../../src/lib/fixtures/app.fixture';
import { formatBytesLabel, formatSystemTitle } from '../../src/lib/ipc/commands';
import { translateUi } from '../../src/lib/i18n';

afterEach(async () => { await settingsStore.update('appearance.locale', 'vi'); });

it('localizes learning labels without translating user content', async () => {
  await settingsStore.update('appearance.locale', 'en');
  const topic = structuredClone(FIXTURE_TOPICS[0]);
  render(LearningHomePage, { topic, dueCount: 24, dueTopicCount: 3 });
  expect(screen.getByText('CONTINUE LEARNING')).toBeVisible();
  expect(screen.getByRole('button', { name: /Review now/ })).toBeVisible();
  expect(screen.getAllByText(topic.chapters[0].title)[0]).toBeVisible();
  expect(screen.queryByText('ÔN TẬP ĐẾN HẠN')).toBeNull();
});

it('localizes flashcard controls and ARIA while keeping the original prompt', async () => {
  await settingsStore.update('appearance.locale', 'en');
  const card = structuredClone(FIXTURE_TOPICS[0].flashcards[0]);
  render(FlashcardTemplateRenderer, { card, onFlip: () => {} });
  expect(screen.getByRole('button', { name: 'Reveal back answer' })).toBeVisible();
  expect(screen.getByText(card.frontPrompt)).toBeVisible();
});

it('requires provenance and an exact original title before localizing a system prefix', () => {
  expect(formatSystemTitle('Trắc nghiệm: Dữ liệu', { prefix_key: 'mcq', suffix: 'Dữ liệu' }, 'en')).toBe('Multiple choice: Dữ liệu');
  expect(formatSystemTitle('Tiêu đề người dùng', { prefix_key: 'mcq', suffix: 'Dữ liệu' }, 'en')).toBe('Tiêu đề người dùng');
  expect(formatSystemTitle('Trắc nghiệm: Dữ liệu', null, 'en')).toBe('Trắc nghiệm: Dữ liệu');
  expect(formatBytesLabel(1.5 * 1024 ** 2, 'en')).toBe('1.5 MB');
  expect(formatBytesLabel(1.5 * 1024 ** 2, 'vi')).toBe('1,5 MB');
  expect(translateUi('Đã tạo chủ đề “Nội dung tiếng Việt”', 'en')).toBe('Created topic “Nội dung tiếng Việt”');
});

it('updates mounted rating controls when locale changes', async () => {
  const card = structuredClone(FIXTURE_TOPICS[0].flashcards[0]);
  render(FlashcardTemplateRenderer, { card, flipped: true, onFlip: () => {} });
  expect(screen.getByRole('button', { name: /^Tốt/ })).toBeVisible();
  await settingsStore.update('appearance.locale', 'en');
  expect(screen.getByRole('button', { name: /^Good/ })).toBeVisible();
  expect(screen.queryByRole('button', { name: /^Tốt/ })).toBeNull();
});

it('localizes both boolean choices without changing the question', async () => {
  await settingsStore.update('appearance.locale', 'en');
  render(QaTemplateRenderer, { item: {id:'qa',chapterId:'c',templateId:'Q-T02',question:'Câu hỏi người dùng',lessonTitle:'Bài'} });
  expect(screen.getByRole('radio', { name: 'True' })).toBeVisible();
  expect(screen.getByRole('radio', { name: 'False' })).toBeVisible();
  expect(screen.getByText('Câu hỏi người dùng')).toBeVisible();
});

it('localizes incorrect-result controls and question navigation status', async () => {
  await settingsStore.update('appearance.locale', 'en');
  render(ResultAndTotalViews,{view:'result-session',variant:'qa',detailOpen:true});
  expect(screen.getByRole('button',{name:'Incorrect'})).toBeVisible();
  expect(translateUi('Câu 2: Sai','en')).toBe('Question 2: Incorrect');
  expect(translateUi('Câu 3: Chưa làm','en')).toBe('Question 3: Not attempted');
});

it('translates audit feedback and practice context without leaking internal labels', () => {
  expect(translateUi('Đã đánh dấu đã xử lý', 'en')).toBe('Marked as resolved');
  expect(translateUi('Đã bỏ qua mục cần kiểm tra', 'en')).toBe('Review item dismissed');
  expect(translateUi('Dữ liệu chủ đề vừa thay đổi; vui lòng xác nhận lại thao tác.', 'en')).toBe('The topic data changed. Please confirm again.');
  expect(translateUi('Ôn tập hằng ngày', 'en')).toBe('Daily review');
  expect(translateUi('Vòng 4', 'en')).toBe('Round 4');
  expect(translateUi('Tổng kết chương', 'en')).toBe('Chapter summary');
});

it('localizes page counts and issue actions without translating document names', async () => {
  const topic = structuredClone(FIXTURE_TOPICS[0]);
  topic.sources = [
    { id: 'a', filename: 'Tài liệu A.pdf', format: 'pdf', pageCount: 1, status: 'ready', sizeLabel: '10 KB' },
    { id: 'b', filename: 'Tài liệu B.pdf', format: 'pdf', pageCount: 2, status: 'ready', sizeLabel: '20 KB' },
  ];
  const { default: LibraryPopups } = await import('../../src/components/library/LibraryPopups.svelte');
  const { default: ReviewIssuesPanel } = await import('../../src/components/library/ReviewIssuesPanel.svelte');
  render(LibraryPopups, { spec: 'POP-17', folders: [], targetTopic: topic, onClose: () => {} });
  render(ReviewIssuesPanel, {
    issues: [{ id: 'review', kind: 'lesson', title: 'Nội dung gốc', reason: 'Review' }],
    onResolveIssue: async () => {}, onClose: () => {}, onOpenEditor: () => {}, onApplySelected: () => {},
  });
  expect(screen.getByRole('option', { name: 'Tài liệu A.pdf (1 trang)' })).toBeInTheDocument();
  await settingsStore.update('appearance.locale', 'en');
  expect(screen.getByRole('option', { name: 'Tài liệu A.pdf (1 page)' })).toBeInTheDocument();
  expect(screen.getByRole('option', { name: 'Tài liệu B.pdf (2 pages)' })).toBeInTheDocument();
  expect(screen.getByRole('textbox', { name: 'Page' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Resolve' })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Dismiss' })).toBeInTheDocument();
  expect(screen.getByText('Nội dung gốc')).toBeInTheDocument();
  expect(translateUi('Không thể đọc dữ liệu lúc này. Vui lòng thử lại.', 'en')).toBe('Could not read the data. Try again.');
  expect(translateUi('Không thể tải bản nháp.', 'en')).toBe('Could not load the draft.');
  expect(translateUi('Không thể tải lại bài học.', 'en')).toBe('Could not reload the lesson.');
});
