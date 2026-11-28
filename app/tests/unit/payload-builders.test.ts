import { describe, it, expect } from 'vitest';
import {
  buildFlashcardPayload,
  buildGamePayload,
  buildQaPayload,
  buildSlidePayload,
  gameRawFromRound,
  slideKeywordsOf,
  slideMarkdownOf,
} from '../../src/lib/content/payloads';

describe('template payload builders', () => {
  it('keeps the exact answers of ordered F-T03 blanks', () => {
    const payload = buildFlashcardPayload('F-T03', {
      front: 'A {{blank:b1}} B {{blank:b2}}',
      back: '',
      clozeBlanks: [{ id: 'b1', answer: 'một, hai' }, { id: 'b2', answer: ' ba ' }],
    }) as Record<string, any>;
    expect(payload.text).toBe('A {{blank:b1}} B {{blank:b2}}');
    expect(payload.blanks).toEqual([
      { id: 'b1', answer: 'một, hai' },
      { id: 'b2', answer: ' ba ' },
    ]);
    expect(payload.mapping).toEqual({ b1: 'một, hai', b2: ' ba ' });
  });

  it('keeps every Q-T04 blank and preserves per-blank accepted answers', () => {
    const payload = buildQaPayload('Q-T04', {
      question: 'A {{blank:b1}} B {{blank:b2}}',
      clozeAnswer: 'một',
      clozeAnswers: ['một', 'hai'],
    }) as Record<string, any>;
    expect(payload.text).toBe('A {{blank:b1}} B {{blank:b2}}');
    expect(payload.blanks).toEqual([
      { id: 'b1', accepted_answers: ['một'] },
      { id: 'b2', accepted_answers: ['hai'] },
    ]);
  });

  it('maps every G-T04 blank to a distinct word-bank token', () => {
    const payload = buildGamePayload('G-T04', 'A {{blank:b1}} B {{blank:b2}} | một, hai') as Record<string, any>;
    expect(payload.sentence).toBe('A {{blank:b1}} B {{blank:b2}}');
    expect(payload.blanks).toEqual(['b1', 'b2']);
    expect(payload.mapping).toEqual({ b1: 'tok-1-1', b2: 'tok-1-2' });
    expect(new Set(payload.word_bank.map((token: { id: string }) => token.id)).size).toBe(2);
  });

  it('emits two S-T05 steps for a single-line slide', () => {
    const payload = buildSlidePayload('S-T05', 'Quy trình', 'Bước duy nhất') as Record<string, any>;
    expect(payload.ordered_steps).toHaveLength(2);
    expect(payload.ordered_steps.map((step: { id: string }) => step.id)).toEqual(['step-1', 'step-2']);
  });

  it('rejects Q-T01 placeholders and a selected option that is empty', () => {
    expect(() => buildQaPayload('Q-T01', { question: 'Chọn đáp án', options: [] })).toThrow();
    const values = {
      question: 'Thủ đô Việt Nam?',
      options: ['Đà Nẵng', '', 'Huế'],
      optionIds: ['kept-a', 'blank-b', 'kept-c'],
      correctIndex: 1,
    };
    expect(() => buildQaPayload('Q-T01', values)).toThrow();
    expect(buildQaPayload('Q-T01', { ...values, draft: true })).toMatchObject({
      options: [{ id: 'kept-a', text: 'Đà Nẵng' }, { id: 'blank-b', text: '' }, { id: 'kept-c', text: 'Huế' }],
      correct_id: '',
    });
    expect(buildQaPayload('Q-T01', { ...values, correctIndex: 0 })).toMatchObject({
      options: [{ id: 'kept-a', text: 'Đà Nẵng' }, { id: 'kept-c', text: 'Huế' }],
      correct_id: 'kept-a',
    });

    const g3 = buildGamePayload('G-T03', 'Câu hỏi | Đáp án đúng\nSai | Đáp án sai') as Record<string, any>;
    expect(g3.options.every((opt: Record<string, unknown>) => Object.keys(opt).sort().join(',') === 'id,text')).toBe(true);

    const s3 = buildSlidePayload('S-T03', 'Tiêu đề', 'Ý 1', 'từ khóa mẫu') as Record<string, any>;
    expect(s3.example).toBe('từ khóa mẫu');
  });

  it('validates F-T03 IDs, allows incomplete drafts and preserves a single answer with punctuation', () => {
    const front = 'A {{blank:b1}} B {{blank:b2}}';
    const first = { id: 'b1', answer: 'một' };
    const second = { id: 'b2', answer: 'hai' };
    const empty = { id: 'b1', answer: '' };
    for (const blanks of [[first], [empty, second], [second, first], [first, second, first]]) {
      expect(() => buildFlashcardPayload('F-T03', { front, back: '', clozeBlanks: blanks })).toThrow();
    }
    expect(() => buildFlashcardPayload('F-T03', {
      front: front + ' {{blank:b1}}', back: '', clozeBlanks: [first, second, first],
    })).toThrow();
    expect(buildFlashcardPayload('F-T03', {
      front, back: '', clozeBlanks: [empty, second], draft: true,
    }).mapping).toEqual({ b1: '', b2: 'hai' });
    expect(buildFlashcardPayload('F-T03', {
      front: 'Hai màu', back: '', clozeBlanks: [{ id: 'b1', answer: 'đỏ, vàng,' }],
    })).toMatchObject({ text: 'Hai màu {{blank:b1}}', mapping: { b1: 'đỏ, vàng,' } });
  });

  it('preserves remaining Q-T04 blank answers when editing blank 1', () => {
    const payload = buildQaPayload('Q-T04', {
      question: 'A {{blank:b1}} B {{blank:b2}}',
      clozeAnswer: 'đổi mới',
      clozeAnswers: ['cũ', 'giữ nguyên'],
    }) as Record<string, any>;
    expect(payload.blanks).toEqual([
      { id: 'b1', accepted_answers: ['đổi mới'] },
      { id: 'b2', accepted_answers: ['giữ nguyên'] },
    ]);
  });

  it('keeps Q-T01 correct_id aligned when leading option is blank and preserves Q-T03/Q-T04 edge cases', () => {
    const qt01 = buildQaPayload('Q-T01', {
      question: 'Chọn B',
      options: ['', 'Đáp án đúng', 'Nhiễu'],
      correctIndex: 1,
    }) as Record<string, any>;
    expect(qt01.options.map((o: { text: string }) => o.text)).toEqual(['Đáp án đúng', 'Nhiễu']);
    expect(qt01.correct_id).toBe('a');

    const qt03 = buildQaPayload('Q-T03', {
      question: 'Giải thích prompt?',
      refAnswer: '',
      explanation: 'Đáp án tham chiếu',
    }) as Record<string, any>;
    expect(qt03.reference_answer).toBe('Đáp án tham chiếu');

    expect(() =>
      buildQaPayload('Q-T04', {
        question: 'A {{blank:b1}} B {{blank:b2}} C {{blank:b3}}',
        clozeAnswer: 'một',
        clozeAnswers: ['', '', 'ba'],
      }),
    ).toThrow();

    const qt04Draft = buildQaPayload('Q-T04', {
      question: 'A {{blank:b1}} B {{blank:b2}} C {{blank:b3}}',
      clozeAnswer: 'một',
      clozeAnswers: ['', '', 'ba'],
      draft: true,
    }) as Record<string, any>;
    expect(qt04Draft.blanks).toEqual([
      { id: 'b1', accepted_answers: ['một'] },
      { id: 'b2', accepted_answers: [] },
      { id: 'b3', accepted_answers: ['ba'] },
    ]);
  });

  it('round-trips S-T04/S-T05/S-T06 slides, preserves heading text, and keeps G-T04 expected tokens first (BUG-14, BUG-43)', () => {
    const s6 = buildSlidePayload('S-T06', 'Bảng', '- Cột A | Cột B\n- Cột C | Cột D') as Record<string, any>;
    expect(s6.rows).toEqual([
      ['Cột A', 'Cột B'],
      ['Cột C', 'Cột D'],
    ]);

    const s5 = buildSlidePayload('S-T05', 'Quy trình', 'Bước 1: Chuẩn bị\nBước 2: Thực thi') as Record<string, any>;
    expect(s5.ordered_steps[0].text).toBe('Chuẩn bị');
    expect(s5.ordered_steps[1].text).toBe('Thực thi');
    expect(slideMarkdownOf(s5)).toBe('- Chuẩn bị\n- Thực thi');

    const s4Md = slideMarkdownOf({
      template_id: 'S-T04',
      labels: ['Zero-shot', 'Few-shot'],
      blocks: [{ title: 'A', body: 'X' }],
      criteria: [
        { id: 'c1', label: 'Tốc độ', values: ['Nhanh', 'Chậm'] },
        { id: 'c2', label: 'Độ chính xác', values: ['Khá', 'Cao'] },
      ],
    });
    expect(s4Md).toBe('- Zero-shot | Few-shot\n- Tốc độ | Nhanh | Chậm\n- Độ chính xác | Khá | Cao');
    const s4Built = buildSlidePayload('S-T04', 'So sánh', s4Md) as Record<string, any>;
    expect(s4Built.labels).toEqual(['Zero-shot', 'Few-shot']);
    expect(s4Built.criteria).toHaveLength(2);
    expect(s4Built.criteria[1]).toEqual({ id: 'c2', label: 'Độ chính xác', values: ['Khá', 'Cao'] });

    // HIGH-06: editing Q-T04 explanation preserves alternate accepted_answers
    const q4Edited = buildQaPayload('Q-T04', {
      question: 'Điền {{blank:b1}}',
      clozeAnswer: 'đáp án',
      explanation: 'Giải thích mới',
      existingBlanks: [{ id: 'b1', accepted_answers: ['đáp án', 'lời giải'] }],
    }) as Record<string, any>;
    expect(q4Edited.blanks[0].accepted_answers).toEqual(['đáp án', 'lời giải']);
    expect(q4Edited.explanation).toBe('Giải thích mới');

    const s3Heading = buildSlidePayload('S-T03', 'Tiêu đề', '## Phần một\n- Chi tiết') as Record<string, any>;
    expect(s3Heading.items.map((x: { text: string }) => x.text)).toContain('Phần một');

    const g4Raw = gameRawFromRound({
      templateId: 'G-T04',
      roundLabel: 'Vòng 1',
      sentenceParts: ['A ', ' B ', ''],
      blanks: [
        { id: 'b1', expectedTokenId: 't2' },
        { id: 'b2', expectedTokenId: 't1' },
      ],
      wordBank: [
        { id: 't1', text: 'hai' },
        { id: 't2', text: 'một' },
        { id: 't3', text: 'nhiễu' },
      ],
      explanation: '',
    });
    expect(g4Raw).toBe('A {{blank:b1}} B {{blank:b2}} | một, hai, nhiễu');
  });

  it('extracts markdown and keywords cleanly for S-T02, S-T03, S-T06, S-T07, S-T08 without prefix compounding', () => {
    expect(slideMarkdownOf({ template_id: 'S-T06', rows: [['Cột 1', 'Cột 2']] })).toBe('- Cột 1 | Cột 2');
    expect(slideMarkdownOf({ template_id: 'S-T07', situation: 'Tình huống', application: 'Ứng dụng' })).toBe(
      'Tình huống\nỨng dụng',
    );
    expect(slideMarkdownOf({ template_id: 'S-T08', keyPoints: [{ id: 'k1', text: 'Điểm chính' }] })).toBe(
      '- Điểm chính',
    );
    expect(slideKeywordsOf({ template_id: 'S-T08', applicationNote: 'Áp dụng ngay' })).toBe('Áp dụng ngay');
    expect(slideMarkdownOf({ template_id: 'S-T02', definition: 'Định nghĩa', explanation: 'Diễn giải' })).toBe(
      'Định nghĩa\nDiễn giải',
    );
    expect(slideMarkdownOf({ template_id: 'S-T03', items: [{ id: 'i1', heading: 'Ý 1', text: 'Nội dung gốc' }] })).toBe(
      '- Nội dung gốc',
    );
  });

  it('produces non-empty S-T02 fallback fields when title and markdown are whitespace (M-26)', () => {
    const s2 = buildSlidePayload('S-T02', '   ', '   ') as Record<string, any>;
    expect(s2.title).toBe('Nội dung bài học');
    expect(s2.definition).toBe('Nội dung bài học');
    expect(s2.explanation).toBe('Nội dung bài học');
  });
});
