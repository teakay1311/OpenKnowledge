import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import GameTemplateRenderer from '../../src/components/templates/GameTemplateRenderer.svelte';

describe('GameTemplateRenderer regression tests (BUG-01, BUG-15)', () => {
  it('keeps G-T03 retryable and blocks Next when backend returns false (wrong), then unlocks on true', async () => {
    const onSubmitAction = vi
      .fn()
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);
    render(GameTemplateRenderer, {
      roundKey: 'r-gt03',
      data: {
        templateId: 'G-T03',
        roundLabel: 'Vòng 1',
        question: 'Chọn đáp án đúng?',
        options: [
          { id: 'a', text: 'Đáp án A' },
          { id: 'b', text: 'Đáp án B' },
        ],
        correctId: '',
        explanation: 'Giải thích chuẩn',
      },
      onSubmitAction,
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Đáp án A' }));
    expect(onSubmitAction).toHaveBeenCalledWith({ option_id: 'a' });
    expect(screen.getByRole('button', { name: 'Câu tiếp theo' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Bỏ qua' })).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Đáp án B' })).toBeEnabled();

    await fireEvent.click(screen.getByRole('button', { name: 'Đáp án B' }));
    expect(screen.getByRole('button', { name: 'Câu tiếp theo' })).toBeEnabled();
    expect(screen.getByText('Giải thích chuẩn')).toBeVisible();
  });

  it('does not commit G-T02 or G-T03 solved state when IPC throws (returns null)', async () => {
    const onSubmitAction = vi.fn().mockResolvedValue(null);
    render(GameTemplateRenderer, {
      roundKey: 'r-gt02-err',
      data: {
        templateId: 'G-T02',
        roundLabel: 'Vòng 1',
        instruction: 'Sắp xếp',
        steps: [
          { id: 's1', text: 'Bước 1', correctIndex: 0 },
          { id: 's2', text: 'Bước 2', correctIndex: 1 },
        ],
      },
      onSubmitAction,
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Kiểm tra' }));
    expect(screen.queryByRole('button', { name: 'Vòng tiếp theo' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Kiểm tra' })).toBeEnabled();
  });

  it('does not treat empty G-T01 pairs as allMatched', () => {
    render(GameTemplateRenderer, {
      roundKey: 'r-gt01-empty',
      data: {
        templateId: 'G-T01',
        roundLabel: 'Vòng 1',
        pairs: [],
      },
    });
    expect(screen.getByRole('button', { name: 'Vòng tiếp theo' })).toBeDisabled();
  });

  it('sends reveal_answer: true when clicking G-T02 Hiện đáp án (CRITICAL-01)', async () => {
    const onAssist = vi.fn().mockResolvedValue(undefined);
    const onSubmitAction = vi.fn().mockResolvedValue(true);
    render(GameTemplateRenderer, {
      roundKey: 'r-gt02-assist',
      data: {
        templateId: 'G-T02',
        roundLabel: 'Vòng 1',
        instruction: 'Sắp xếp',
        steps: [
          { id: 's2', text: 'Bước 2', correctIndex: 0 },
          { id: 's1', text: 'Bước 1', correctIndex: 1 },
        ],
      },
      onAssist,
      onSubmitAction,
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Hiện đáp án' }));
    expect(onAssist).toHaveBeenCalledTimes(1);
    expect(onSubmitAction).toHaveBeenCalledWith({ reveal_answer: true });
    expect(screen.getByRole('button', { name: 'Vòng tiếp theo' })).toBeVisible();
  });
});
