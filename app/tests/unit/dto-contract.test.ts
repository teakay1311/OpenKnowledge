import { describe, it, expect } from 'vitest';
import {
  mapTopicProjectionToTopicItem,
  mapSessionFlashcardItem,
  mapSessionQaItem,
  mapSessionGameRound,
  type TopicProjection,
  type SessionItemView,
  type BackupCreatedReceipt,
  type RestorePreflightReport,
  type ModelTestResult,
} from '../../src/lib/ipc/commands';

describe('Rust <-> TypeScript DTO Contracts', () => {
  it('maps canonical TopicProjection with summary, flashcard, question, game_content, and linked review issue', () => {
    const rustTopic: TopicProjection = {
      id: 'top-1',
      folder_id: 'folder-unclassified',
      folder_name: 'Chưa phân loại',
      title: 'Kỹ thuật Prompt',
      description: 'Tài liệu chuẩn',
      kind: 'structured',
      metadata_rev: 2,
      completed_lessons: 1,
      valid_lessons: 1,
      readiness: 'needs_review',
      open_issue_count: 1,
      last_access_at: 1700000000000,
      sources: [
        {
          id: 'src-1',
          filename: 'Prompt.pdf',
          format: 'pdf',
          byte_length: 204800,
          page_count: 12,
          is_missing: false,
        },
      ],
      entities: [
        {
          id: 'ch-1',
          parent_id: null,
          kind: 'chapter',
          template_id: null,
          sort_order: 1,
          current_revision_id: 'r-ch1',
          status: 'valid',
          title: 'Chương 1',
          payload: {},
          completed: true,
        },
        {
          id: 'les-1',
          parent_id: 'ch-1',
          kind: 'lesson',
          template_id: null,
          sort_order: 2,
          current_revision_id: 'r-l1',
          status: 'valid',
          title: 'Bài 1',
          payload: {},
          completed: true,
        },
        {
          id: 'sum-1',
          parent_id: 'ch-1',
          kind: 'summary',
          template_id: 'S-T08',
          sort_order: 3,
          current_revision_id: 'r-s1',
          status: 'valid',
          title: 'Tổng kết',
          payload: {
            template_id: 'S-T08',
            title: 'Tổng kết chương 1',
            key_points: ['Prompt là đầu vào', 'Context quyết định độ chính xác'],
            takeaways: ['Cung cấp ví dụ cụ thể'],
          },
          completed: true,
        },
        {
          id: 'sl-4',
          parent_id: 'les-1',
          kind: 'slide',
          template_id: 'S-T04',
          sort_order: 4,
          current_revision_id: 'r-sl4',
          status: 'valid',
          title: 'So sánh Zero-shot vs Few-shot',
          payload: {
            template_id: 'S-T04',
            title: 'So sánh Zero-shot vs Few-shot',
            labels: ['Zero-shot', 'Few-shot'],
            criteria: [
              { id: 'c1', label: 'Số lượng ví dụ', values: ['0 ví dụ', '2-3 ví dụ'] },
              { id: 'c2', label: 'Độ ổn định', values: ['Trung bình', 'Cao'] },
            ],
          },
          completed: false,
        },
        {
          id: 'fc-1',
          parent_id: 'les-1',
          kind: 'flashcard',
          template_id: 'F-T03',
          sort_order: 5,
          current_revision_id: 'r-fc1',
          status: 'valid',
          title: 'Điền khuyết Prompt',
          payload: {
            template_id: 'F-T03',
            text: '{{blank:b1}} là thông tin nền.',
            blanks: [{ id: 'b1', answer: 'Context' }],
            explanation: 'Ngữ cảnh định hướng mô hình.',
          },
          completed: false,
        },
        {
          id: 'qa-1',
          parent_id: 'les-1',
          kind: 'question',
          template_id: 'Q-T02',
          sort_order: 6,
          current_revision_id: 'r-qa1',
          status: 'valid',
          title: 'Câu Đúng/Sai',
          payload: {
            template_id: 'Q-T02',
            statement: 'Few-shot dùng ít nhất một ví dụ mẫu.',
            correct: true,
            explanation: 'Few-shot cung cấp ví dụ minh họa.',
          },
          completed: false,
        },
        {
          id: 'gm-1',
          parent_id: 'les-1',
          kind: 'game_content',
          template_id: 'G-T02',
          sort_order: 7,
          current_revision_id: 'r-gm1',
          status: 'valid',
          title: 'Quy trình 3 bước',
          payload: {
            template_id: 'G-T02',
            ordered_steps: [
              { id: 'st-1', text: 'Xác định mục tiêu' },
              { id: 'st-2', text: 'Bổ sung ngữ cảnh' },
            ],
            note: 'Sắp xếp thứ tự chuẩn.',
          },
          completed: false,
        },
      ],
      issues: [
        {
          id: 'iss-1',
          topic_id: 'top-1',
          target_entity_id: 'sl-4',
          kind: 'proposal',
          reason_code: 'reprocess_proposal',
          title: 'Đề xuất cập nhật Slide',
          detail: 'Cập nhật nội dung mới từ nguồn',
          state: 'open',
          old_text: 'Bản cũ',
          proposed_text: 'Bản mới',
          source_label: 'Prompt.pdf',
        },
      ],
    };

    const topic = mapTopicProjectionToTopicItem(rustTopic);
    expect(topic.chapters).toHaveLength(1);
    expect(topic.chapters[0].summaryEntityId).toBe(rustTopic.entities.find(e => e.kind === 'summary')?.id);
    expect(topic.chapters[0].summaryCompleted).toBe(true);
    expect(topic.chapters[0].summarySlide?.templateId).toBe('S-T08');
    const slidePayload = topic.chapters[0].lessons[0].slides[0].payload;
    expect(slidePayload.templateId).toBe('S-T04');
    if (slidePayload.templateId === 'S-T04') {
      expect(slidePayload.labels).toEqual(['Zero-shot', 'Few-shot']);
      expect(slidePayload.criteria?.length).toBeGreaterThan(0);
    }
    expect(topic.flashcards).toHaveLength(1);
    expect(topic.flashcards[0].backAnswer).toBe('Context');
    expect(topic.questions).toHaveLength(1);
    expect(topic.questions[0].correctBoolean).toBe(true);
    expect(topic.games).toHaveLength(1);
    expect(topic.issues[0].targetEntityId).toBe('sl-4');
    expect(topic.issues[0].oldText).toBe('Bản cũ');
    expect(topic.issues[0].newText).toBe('Bản mới');
  });

  it('redacts flashcard answer before reveal and exposes intervals after reveal', () => {
    const frontOnly: SessionItemView = {
      id: 'si-1',
      ordinal: 0,
      entity_id: 'fc-1',
      revision_id: 'rev-1',
      item_kind: 'F-T01',
      phase: 'front',
      assisted: false,
      first_revealed: false,
      skip_count: 0,
      public_payload: { template_id: 'F-T01', question: 'Prompt là gì?' },
      quote: null,
    };
    const mappedFront = mapSessionFlashcardItem(frontOnly, 'Chương 1');
    expect(mappedFront.frontPrompt).toBe('Prompt là gì?');
    expect(mappedFront.backAnswer).toBe('');
    expect(mappedFront.locked).toBe(true);
    expect(mappedFront.sampleIntervals).toBeUndefined();

    const revealed: SessionItemView = {
      ...frontOnly,
      phase: 'back',
      first_revealed: true,
      public_payload: { template_id: 'F-T01', question: 'Prompt là gì?', answer: 'Chỉ dẫn đầu vào' },
      quote: {
        quote_id: 'q-1',
        generation_id: 'gen-1',
        card_id: 'fc-1',
        recall_revision_id: 'rev-1',
        expected_schedule_version: 0,
        elapsed_days: 0,
        computed_at_ms: 1700000000000,
        again: { rating: 1, next_state: 'learning', stability: 0.5, difficulty: 5, duration_secs: 60, is_short_step: true, display_label: '1 phút' },
        hard: { rating: 2, next_state: 'learning', stability: 1.0, difficulty: 4.5, duration_secs: 360, is_short_step: true, display_label: '6 phút' },
        good: { rating: 3, next_state: 'learning', stability: 2.0, difficulty: 4.0, duration_secs: 600, is_short_step: true, display_label: '10 phút' },
        easy: { rating: 4, next_state: 'review', stability: 4.0, difficulty: 3.0, duration_secs: 345600, is_short_step: false, display_label: '4 ngày' },
      },
    };
    const mappedBack = mapSessionFlashcardItem(revealed, 'Chương 1');
    expect(mappedBack.backAnswer).toBe('Chỉ dẫn đầu vào');
    expect(mappedBack.locked).toBe(false);
    expect(mappedBack.sampleIntervals?.good).toBe('10 phút');
  });

  it('expands F-T03 markers once with literal answers and leaves unanswered markers intact', () => {
    const text = 'Ký hiệu {{blank:a}} ở đây. Màu {{blank: b }} ở cuối. Chuỗi {{blank:c}}. {{blank:d}}';
    const front: SessionItemView = {
      id: 'si-cloze', ordinal: 0, entity_id: 'fc-cloze', revision_id: 'rev-cloze',
      item_kind: 'F-T03', phase: 'front', assisted: false, first_revealed: false, skip_count: 0,
      public_payload: { template_id: 'F-T03', text },
      quote: null,
    };
    const hidden = mapSessionFlashcardItem(front);
    expect(hidden.backAnswer).toBe('');
    expect(hidden.fullSentence).toBeUndefined();
    expect(hidden.frontPrompt).toBe('Ký hiệu [_____] ở đây. Màu [_____] ở cuối. Chuỗi [_____]. [_____]');
    const back = mapSessionFlashcardItem({
      ...front, phase: 'back', first_revealed: true,
      public_payload: {
        ...front.public_payload,
        blanks: [{ id: 'c', answer: '{{blank:b}}' }, { id: 'a', answer: '$&' }, { id: 'b', answer: 'xanh' }],
      },
    });
    expect(back.fullSentence).toBe('Ký hiệu $& ở đây. Màu xanh ở cuối. Chuỗi {{blank:b}}. {{blank:d}}');
  });

  it('maps Q-T01..04 & G-T01..04 session items faithfully', () => {
    const qaItem: SessionItemView = {
      id: 'si-qa',
      ordinal: 0,
      entity_id: 'q-1',
      revision_id: 'rev-q1',
      item_kind: 'Q-T03',
      phase: 'ready',
      assisted: false,
      first_revealed: false,
      skip_count: 0,
      public_payload: {
        template_id: 'Q-T03',
        question: 'Giải thích vai trò ngữ cảnh?',
        reference_answer: 'Giúp AI hiểu mục tiêu.',
        criteria: ['Nêu rõ mục tiêu'],
      },
    };
    const mappedQa = mapSessionQaItem(qaItem);
    expect(mappedQa.templateId).toBe('Q-T03');
    expect(mappedQa.referenceAnswer).toBe('Giúp AI hiểu mục tiêu.');
    expect(mappedQa.rubricCriteria).toEqual(['Nêu rõ mục tiêu']);

    const gameItem: SessionItemView = {
      id: 'si-gm',
      ordinal: 1,
      entity_id: 'gm-1',
      revision_id: 'rev-gm1',
      item_kind: 'G-T04',
      phase: 'ready',
      assisted: false,
      first_revealed: false,
      skip_count: 0,
      public_payload: {
        template_id: 'G-T04',
        sentence: 'Chọn {{blank:b1}} phù hợp.',
        blanks: ['b1'],
        word_bank: [
          { id: 'w1', text: 'Context' },
          { id: 'w2', text: 'Noise' },
        ],
        mapping: { b1: 'w1' },
      },
    };
    const mappedGame = mapSessionGameRound(gameItem);
    expect(mappedGame.templateId).toBe('G-T04');
    if (mappedGame.templateId === 'G-T04') {
      expect(mappedGame.blanks[0].expectedTokenId).toBe('w1');
    }
  });

  it('validates BackupCreatedReceipt, RestorePreflightReport, and ModelTestResult match Rust fields', () => {
    const backup: BackupCreatedReceipt = {
      backup_id: 'bk-1',
      archive_path: '/tmp/b.kbackup',
      archive_sha256: 'abc123',
      size_bytes: 1024,
      counts: { topics: 3, chapters: 6, lessons: 12, flashcards: 20 },
      includes_models: false,
      created_at: '2026-11-25T10:00:00Z',
    };
    const preflight: RestorePreflightReport = {
      valid: true,
      manifest: {
        format: 'kbackup',
        format_version: 1,
        schema_version: 1,
        backup_id: 'bk-1',
        created_at: '2026-11-25T10:00:00Z',
        app_build: '0.1.0',
        snapshot_revision: 1,
        kind: 'manual',
        includes_models: false,
        counts: { topics: 3, chapters: 6, lessons: 12, flashcards: 20 },
      },
      archive_sha256: 'abc123',
      size_bytes: 1024,
    };
    const testRes: ModelTestResult = {
      passed: true,
      latency_ms: 120,
      sample_output: 'OK',
      backend_label: 'Apple Metal',
    };
    expect(backup.counts.topics).toBe(3);
    expect(preflight.size_bytes).toBe(1024);
    expect(testRes.backend_label).toBe('Apple Metal');
  });
});
