import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import LibraryPopups from '../../src/components/library/LibraryPopups.svelte';
import { buildFlashcardPayload, buildGamePayload, buildQaPayload } from '../../src/lib/content/payloads';

describe('existing library editors', () => {
  it('opens existing Q-T01, preserves the correct option ID and requires reselection when removed', async () => {
    const confirm = vi.fn();
    render(LibraryPopups, {
      spec: 'POP-15', folders: [], onClose: vi.fn(), onConfirm: confirm,
      initialValues: {
        templateId: 'Q-T01', question: 'Nước chuyển thành gì?',
        options: ['Chất rắn', 'Hơi', 'Dung dịch'],
        optionIds: ['old-a', 'original-correct', 'old-c'], correctIndex: 1,
      },
    });
    const remove = await screen.findAllByRole('button', { name: 'Xóa' });
    await fireEvent.click(remove[0]);
    await fireEvent.click(screen.getByRole('button', { name: 'Áp dụng' }));
    expect(buildQaPayload('Q-T01', confirm.mock.calls[0][0])).toMatchObject({
      correct_id: 'original-correct',
      options: [{ id: 'original-correct', text: 'Hơi' }, { id: 'old-c', text: 'Dung dịch' }],
    });
    await fireEvent.input(screen.getByLabelText('Phương án A'), { target: { value: '' } });
    expect(screen.getByRole('button', { name: 'Áp dụng' })).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: 'Lưu nháp' }));
    expect(buildQaPayload('Q-T01', confirm.mock.calls[1][0])).toMatchObject({
      correct_id: '', options: [{ id: 'original-correct', text: '' }, { id: 'old-c', text: 'Dung dịch' }],
    });
  });

  it('opens and saves existing Q-T02 with an empty options array', async () => {
    const confirm = vi.fn();
    render(LibraryPopups, {
      spec: 'POP-15-tf', folders: [], onClose: vi.fn(), onConfirm: confirm,
      initialValues: {
        templateId: 'Q-T02', question: 'Nước chuyển thành hơi.', options: [],
        optionIds: [], correctIndex: -1, correctBoolean: true,
      },
    });
    await fireEvent.click(await screen.findByRole('button', { name: 'Áp dụng' }));
    expect(confirm).toHaveBeenCalledWith(expect.objectContaining({ correctBoolean: true }));
  });

  it('carries the edited single answer when switching Flashcard templates', async () => {
    render(LibraryPopups, { spec: 'POP-14', folders: [], onClose: vi.fn() });
    const type = screen.getByLabelText('Loại thẻ');
    await fireEvent.change(type, { target: { value: 'F-T03' } });
    await fireEvent.input(screen.getByLabelText('Mặt sau (Đáp án)'), { target: { value: 'đỏ, vàng' } });
    await fireEvent.change(type, { target: { value: 'F-T01' } });
    expect(screen.getByLabelText('Mặt sau (Đáp án)')).toHaveValue('đỏ, vàng');
    await fireEvent.input(screen.getByLabelText('Mặt sau (Đáp án)'), { target: { value: 'xanh' } });
    await fireEvent.change(type, { target: { value: 'F-T03' } });
    expect(screen.getByLabelText('Mặt sau (Đáp án)')).toHaveValue('xanh');
  });

  it('converts a matching flat answer list and reopens the saved blanks', async () => {
    const confirm = vi.fn();
    const front = 'Màu {{blank:a}} và {{blank:b}}.';
    const modal = render(LibraryPopups, {
      spec: 'POP-14', folders: [], onClose: vi.fn(), onConfirm: confirm,
      initialValues: { templateId: 'F-T01', front, back: '' },
    });
    await fireEvent.input(screen.getByLabelText('Mặt sau (Đáp án)'), { target: { value: 'đỏ, xanh' } });
    await fireEvent.change(screen.getByLabelText('Loại thẻ'), { target: { value: 'F-T03' } });
    const apply = screen.getByRole('button', { name: 'Áp dụng' });
    expect(apply).toBeEnabled();
    await fireEvent.click(apply);
    const payload = buildFlashcardPayload('F-T03', confirm.mock.calls[0][0]);
    expect(payload.mapping).toEqual({ a: 'đỏ', b: 'xanh' });
    await modal.rerender({
      initialValues: { templateId: 'F-T03', front, back: 'đỏ, xanh', clozeBlanks: payload.blanks },
    });
    expect(screen.getByLabelText('Đáp án (a)')).toHaveValue('đỏ');
    expect(screen.getByLabelText('Đáp án (b)')).toHaveValue('xanh');
  });

  it('preserves literal answers on round trips and blocks an ambiguous conversion until an explicit edit', async () => {
    render(LibraryPopups, {
      spec: 'POP-14-cloze', folders: [], onClose: vi.fn(),
      initialValues: {
        templateId: 'F-T03', front: '{{blank:a}} và {{blank:b}}', back: 'đỏ, vàng, xanh',
        clozeBlanks: [{ id: 'a', answer: 'đỏ, vàng' }, { id: 'b', answer: 'xanh' }],
      },
    });
    const type = screen.getByLabelText('Loại thẻ');
    const apply = screen.getByRole('button', { name: 'Áp dụng' });
    const draft = screen.getByRole('button', { name: 'Lưu nháp' });
    const switchTo = (value: string) => fireEvent.change(type, { target: { value } });
    await switchTo('F-T02');
    await fireEvent.input(screen.getByLabelText('Thuật ngữ'), { target: { value: '{{blank:b}} và {{blank:a}}' } });
    await switchTo('F-T03');
    expect(screen.getByLabelText('Đáp án (a)')).toHaveValue('đỏ, vàng');
    expect(apply).toBeEnabled();

    await switchTo('F-T02');
    const ambiguous = 'đen, trắng,';
    await fireEvent.input(screen.getByLabelText('Định nghĩa'), { target: { value: ambiguous } });
    await switchTo('F-T03');
    expect(screen.getByRole('status')).toBeVisible();
    expect(screen.getByLabelText('Đáp án (a)')).toHaveValue('đỏ, vàng');
    expect(apply).toBeDisabled();
    expect(draft).toBeDisabled();
    await switchTo('F-T02');
    expect(screen.getByLabelText('Định nghĩa')).toHaveValue(ambiguous);
    await switchTo('F-T03');
    await fireEvent.input(screen.getByLabelText('Đáp án (b)'), { target: { value: '' } });
    expect(draft).toBeEnabled();
    expect(apply).toBeDisabled();
    await fireEvent.input(screen.getByLabelText('Đáp án (b)'), { target: { value: 'tím' } });
    expect(apply).toBeEnabled();
  });

  it('edits saved F-T03 without splitting literal commas and keeps answers by marker ID', async () => {
    const confirm = vi.fn();
    const blanks = [{ id: 'a', answer: 'đỏ, vàng' }, { id: 'b', answer: 'xanh' }];
    const modal = render(LibraryPopups, {
      spec: 'POP-14-cloze', folders: [], onClose: vi.fn(), onConfirm: confirm,
      initialValues: {
        templateId: 'F-T03', front: 'Hai loại: {{blank:a}} và {{blank:b}}.',
        back: 'đỏ, vàng, xanh', clozeBlanks: blanks,
      },
    });
    const apply = await screen.findByRole('button', { name: 'Áp dụng' });
    expect(apply).toBeEnabled();
    expect(screen.getByLabelText('Đáp án (a)')).toHaveValue('đỏ, vàng');
    await fireEvent.input(screen.getByLabelText('Câu có ô trống'), {
      target: { value: 'Hai loại: {{blank:b}} và {{blank:a}}.' },
    });
    await fireEvent.click(apply);
    expect(confirm.mock.calls[0][0].clozeBlanks).toEqual([blanks[1], blanks[0]]);
    await fireEvent.input(screen.getByLabelText('Đáp án (b)'), { target: { value: '' } });
    expect(apply).toBeDisabled();
    await fireEvent.click(screen.getByRole('button', { name: 'Lưu nháp' }));
    expect(confirm.mock.calls[1][0]).toMatchObject({
      draft: true, clozeBlanks: [{ id: 'b', answer: '' }, blanks[0]],
    });
    await modal.rerender({ initialValues: confirm.mock.calls[1][0] });
    expect(screen.getByLabelText('Đáp án (a)')).toHaveValue('đỏ, vàng');
    expect(screen.getByLabelText('Đáp án (b)')).toHaveValue('');
    expect(apply).toBeDisabled();
  });

  it('disables Q-T01 radio on empty option, blocks empty Q-T04 multi-blanks, and preserves edits across folder refreshes (BUG-20, BUG-42)', async () => {
    const modal = render(LibraryPopups, {
      spec: 'POP-15',
      folders: [{ id: 'f1', name: 'Gốc', topicCount: 0, isSystem: true }],
      onClose: vi.fn(),
    });
    const radioA = screen.getByLabelText('Đúng (A)');
    expect(radioA).toBeDisabled();
    await fireEvent.input(screen.getByLabelText('Câu hỏi'), { target: { value: 'Đang nhập câu hỏi' } });
    // Background folder refresh should not reset form input
    await modal.rerender({
      folders: [
        { id: 'f1', name: 'Gốc', topicCount: 1, isSystem: true },
        { id: 'f2', name: 'Mới', topicCount: 0, isSystem: false },
      ],
    });
    expect(screen.getByLabelText('Câu hỏi')).toHaveValue('Đang nhập câu hỏi');

    // Switch to Q-T04 multi-blank: blank 2 must start empty and block Apply
    await fireEvent.change(screen.getByLabelText('Loại câu'), { target: { value: 'Q-T04' } });
    await fireEvent.input(screen.getByLabelText('Câu hỏi'), {
      target: { value: 'A {{blank:b1}} và {{blank:b2}}' },
    });
    await fireEvent.input(screen.getByLabelText('Đáp án ô trống 1'), { target: { value: 'một' } });
    expect(screen.getByLabelText('Đáp án ô trống 2')).toHaveValue('');
    expect(screen.getByRole('button', { name: 'Áp dụng' })).toBeDisabled();
    await fireEvent.input(screen.getByLabelText('Đáp án ô trống 2'), { target: { value: 'hai' } });
    expect(screen.getByRole('button', { name: 'Áp dụng' })).toBeEnabled();
  });
});

it('accepts a one-line G-T04 and keeps malformed input blocked', async () => {
  const onConfirm = vi.fn();
  const raw = 'Nước sôi thành {{blank:b1}} | hơi nước';
  render(LibraryPopups, { spec: 'POP-16-complete', folders: [], onClose: vi.fn(), onConfirm });
  const save = screen.getByRole('button', { name: 'Lưu' });
  const input = screen.getByRole('textbox');
  await fireEvent.input(input, { target: { value: ' | hơi nước' } });
  expect(save).toBeDisabled();
  await fireEvent.input(input, { target: { value: raw } });
  expect(save).toBeEnabled();
  await fireEvent.click(save);
  const submitted = onConfirm.mock.calls[0][0];
  expect(buildGamePayload(submitted.templateId, submitted.raw)).toMatchObject({
    template_id: 'G-T04',
    blanks: ['b1'],
    word_bank: [{ id: 'tok-1-1', text: 'hơi nước' }],
    mapping: { b1: 'tok-1-1' },
  });
});

it('keeps a typed definition when a draft for the same card arrives after the popup opens', async () => {
  const initialValues = {
    entityId: 'term-1', templateId: 'F-T02', front: 'Thuật toán', back: 'Định nghĩa đã xuất bản',
  };
  const modal = render(LibraryPopups, { spec: 'POP-14-term', folders: [], onClose: vi.fn(), initialValues });
  const definition = screen.getByLabelText('Định nghĩa');
  await fireEvent.input(definition, { target: { value: 'Định nghĩa đang soạn' } });
  await modal.rerender({ initialValues: { ...initialValues, back: 'Nháp tải muộn', draftKey: 'term-draft' } });
  expect(definition).toHaveValue('Định nghĩa đang soạn');
});

it('keeps a typed blank answer when a draft arrives before other fields are edited', async () => {
  const initialValues = {
    entityId: 'cloze-1', templateId: 'F-T03', front: 'Màu {{blank:a}}', back: 'đỏ',
    clozeBlanks: [{ id: 'a', answer: 'đỏ' }],
  };
  const modal = render(LibraryPopups, { spec: 'POP-14-cloze', folders: [], onClose: vi.fn(), initialValues });
  const answer = screen.getByLabelText('Mặt sau (Đáp án)');
  await fireEvent.input(answer, { target: { value: 'vàng' } });
  await modal.rerender({
    initialValues: { ...initialValues, back: 'xanh', clozeBlanks: [{ id: 'a', answer: 'xanh' }], draftKey: 'cloze-draft' },
  });
  expect(answer).toHaveValue('vàng');
});

it('renders explanation field in POP-14 and blocks empty required submits in POP-08/POP-14/POP-15', async () => {
  const onConfirm = vi.fn();
  render(LibraryPopups, {
    spec: 'POP-14',
    folders: [],
    onClose: vi.fn(),
    onConfirm,
    initialValues: { entityId: 'fc-1', templateId: 'F-T01', front: 'Câu hỏi', back: 'Đáp án', explanation: 'Giải thích mẫu' },
  });
  const explain = screen.getByLabelText('Giải thích');
  expect(explain).toHaveValue('Giải thích mẫu');
  await fireEvent.input(explain, { target: { value: 'Giải thích mới' } });
  const apply = screen.getByRole('button', { name: 'Áp dụng' });
  expect(apply).toBeEnabled();
  await fireEvent.input(screen.getByLabelText('Mặt trước (Câu hỏi)'), { target: { value: '   ' } });
  expect(apply).toBeDisabled();
});

describe('REG-P10 matching and ordering use the same row validation as the saved payload', () => {
  for (const spec of ['POP-16', 'POP-16-order'] as const) {
    it(`blocks malformed rows and accepts corrected rows in ${spec}`, async () => {
      const onConfirm = vi.fn();
      render(LibraryPopups, { spec, folders: [], onConfirm, onClose: vi.fn() });
      const input = screen.getByRole('textbox');
      const save = screen.getByRole('button', { name: /^Lưu$/ });
      for (const raw of ['A | X | thừa\nB | Y', 'A X\nB | Y', 'A |\nB | Y', 'A | X']) {
        await fireEvent.input(input, { target: { value: raw } });
        expect((save as HTMLButtonElement).disabled).toBe(true);
        expect(screen.getByRole('status').textContent).toContain('hai');
        if (!(save as HTMLButtonElement).disabled) await fireEvent.click(save);
      }
      expect(onConfirm).not.toHaveBeenCalled();
      const raw = 'A | X\nB | Y';
      await fireEvent.input(input, { target: { value: raw } });
      expect((save as HTMLButtonElement).disabled).toBe(false);
      await fireEvent.click(save);
      expect(onConfirm).toHaveBeenCalledOnce();
      expect(onConfirm).toHaveBeenCalledWith({
        templateId: spec === 'POP-16-order' ? 'G-T02' : 'G-T01',
        raw,
      });
    });
  }
});
