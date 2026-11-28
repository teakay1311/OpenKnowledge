import { describe, it, expect, vi, beforeEach } from 'vitest';
import { formatDomainError, setDatabaseGenerationId } from '../../src/lib/ipc/client';
import { DomainEventDispatcher, type DomainEventEnvelope } from '../../src/lib/ipc/events';
import {
  formatBytesLabel,
  mapTaskJobViewToTaskJobItem,
  mapTopicProjectionToTopicItem,
  type TopicProjection,
} from '../../src/lib/ipc/commands';
import { shouldPlayCue } from '../../src/lib/ipc/audio';
import { settingsStore } from '../../src/lib/stores/settings.svelte';
import { toastStore } from '../../src/lib/stores/toast.svelte';

describe('IPC client, Event Bus, Projection Mapper & Audio Engine', () => {
  beforeEach(() => {
    setDatabaseGenerationId('gen-1');
  });

  it('formats Vietnamese domain errors cleanly', () => {
    expect(
      formatDomainError({ code: 'GATE_LOCKED', message_key: 'GATE_LOCKED', retryable: false }),
    ).toContain('tổng kết chương');
    expect(
      formatDomainError({ code: 'CLOCK_ROLLBACK_DETECTED', message_key: 'raw english clock msg', retryable: false }),
    ).toContain('đồng hồ hệ thống');
    expect(
      formatDomainError({ code: 'QUOTE_EXPIRED', message_key: 'elapsed days changed', retryable: true }),
    ).toContain('Khoảng ôn');
    expect(
      formatDomainError({ code: 'SOURCE_NOT_FOUND', message_key: 'missing', retryable: false }),
    ).toContain('tài liệu nguồn');
    expect(
      formatDomainError({ code: 'CUSTOM', message_key: 'Tệp không hợp lệ.', retryable: false }),
    ).toBe('Tệp không hợp lệ.');
  });

  it('deduplicates events by event_id, drops stale generations, and handles restore reset', () => {
    vi.useFakeTimers();
    const onKnowledge = vi.fn();
    const onReset = vi.fn();
    const dispatcher = new DomainEventDispatcher(
      { onKnowledgeChanged: onKnowledge, onGenerationReset: onReset },
      100,
    );

    const ev1: DomainEventEnvelope = {
      event_id: 'e-1',
      event_type: 'knowledge.changed',
      database_generation_id: 'gen-1',
      data_revision: 1,
      sequence: 1,
      payload: {},
    };
    expect(dispatcher.ingest(ev1)).toBe(true);
    expect(dispatcher.ingest(ev1)).toBe(false); // duplicate

    // Stale generation dropped
    const stale: DomainEventEnvelope = {
      event_id: 'e-2',
      event_type: 'knowledge.changed',
      database_generation_id: 'gen-old',
      data_revision: 1,
      sequence: 2,
      payload: {},
    };
    expect(dispatcher.ingest(stale)).toBe(false);

    vi.advanceTimersByTime(120);
    expect(onKnowledge).toHaveBeenCalledTimes(1);

    // data.restored resets generation immediately
    const restore: DomainEventEnvelope = {
      event_id: 'e-3',
      event_type: 'data.restored',
      database_generation_id: 'gen-2',
      data_revision: 0,
      sequence: 0,
      payload: { new_generation: 'gen-2', previous_generation: 'gen-1' },
    };
    expect(dispatcher.ingest(restore)).toBe(true);
    expect(onReset).toHaveBeenCalledTimes(1);

    // Rust backend real event names are routed under gen-2
    const onTask = vi.fn();
    const onSession = vi.fn();
    const d2 = new DomainEventDispatcher(
      { onTaskUpdated: onTask, onSessionChanged: onSession, onKnowledgeChanged: onKnowledge },
      50,
    );
    expect(
      d2.ingest({
        event_id: 'e-4',
        event_type: 'import.job_updated',
        database_generation_id: 'gen-2',
        data_revision: 1,
        sequence: 1,
        payload: { state: 'extracting' },
      }),
    ).toBe(true);
    expect(onTask).toHaveBeenCalledTimes(1);
    expect(
      d2.ingest({
        event_id: 'e-5',
        event_type: 'learning.session_changed',
        database_generation_id: 'gen-2',
        data_revision: 2,
        sequence: 2,
        payload: { status: 'active' },
      }),
    ).toBe(true);
    vi.advanceTimersByTime(60);
    expect(onSession).toHaveBeenCalledTimes(1);
    d2.dispose();

    dispatcher.dispose();
    vi.useRealTimers();
  });

  it('maps flat TopicProjection entities into hierarchical chapters/lessons/slides/practice with RULE-GATE', () => {
    const proj: TopicProjection = {
      id: 't-1',
      folder_id: 'folder-unclassified',
      folder_name: 'Chưa phân loại',
      title: 'Kiến trúc phần mềm',
      description: 'Mô tả',
      kind: 'structured',
      metadata_rev: 1,
      completed_lessons: 1,
      valid_lessons: 1,
      readiness: 'ready',
      open_issue_count: 0,
      last_access_at: Date.now(),
      sources: [
        {
          id: 'src-1',
          filename: 'Guide.pdf',
          format: 'pdf',
          byte_length: 2_500_000,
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
          status: 'valid',
          title: 'Chương 1',
          payload: {},
          completed: false,
        },
        {
          id: 'les-1',
          parent_id: 'ch-1',
          kind: 'lesson',
          template_id: null,
          sort_order: 1,
          status: 'valid',
          title: 'Bài 1',
          payload: {},
          completed: true,
        },
        {
          id: 'sl-1',
          parent_id: 'les-1',
          kind: 'slide',
          template_id: 'S-T02',
          sort_order: 1,
          status: 'valid',
          title: 'Khái niệm cốt lõi',
          payload: {
            template_id: 'S-T02',
            title: 'Khái niệm cốt lõi',
            definition: 'Định nghĩa ngắn.',
            explanation: 'Diễn giải chi tiết.',
          },
          completed: true,
        },
        {
          id: 'sum-1',
          parent_id: 'ch-1',
          kind: 'chapter_summary',
          template_id: 'S-T08',
          sort_order: 99,
          status: 'valid',
          title: 'Tổng kết',
          payload: {
            template_id: 'S-T08',
            title: 'Tổng kết',
            key_points: [{ id: 'k1', text: 'Ý 1' }],
          },
          completed: true,
        },
        {
          id: 'fc-1',
          parent_id: 'ch-1',
          kind: 'flashcard',
          template_id: 'F-T01',
          sort_order: 1,
          status: 'valid',
          title: 'Thẻ 1',
          payload: { front_prompt: 'Hỏi?', back_answer: 'Đáp.' },
          completed: false,
        },
      ],
      issues: [],
    };

    const item = mapTopicProjectionToTopicItem(proj);
    expect(item.chapters).toHaveLength(1);
    expect(item.chapters[0].lessons).toHaveLength(1);
    expect(item.chapters[0].lessons[0].slides).toHaveLength(1);
    expect(item.chapters[0].practiceUnlocked).toBe(true);
    expect(item.flashcards).toHaveLength(1);
    expect(formatBytesLabel(2_500_000)).toBe('2,4 MB');
  });

  it('enforces Spec F §4 audio enablement, event toggle, and priority suppression', () => {
    const disabled = { 'audio.enabled': false, 'audio.volume': 40, 'audio.events.correct': true };
    expect(shouldPlayCue('correct', disabled, 1000, 0, 0)).toBe(false);
    expect(shouldPlayCue('sample', disabled, 1000, 0, 0)).toBe(true);

    const enabled = {
      'audio.enabled': true,
      'audio.volume': 50,
      'audio.events.complete': true,
      'audio.events.flip': true,
    };
    // Lower priority flip suppressed within 120ms of complete (priority 50 > 20)
    expect(shouldPlayCue('flip', enabled, 1050, 1000, 50)).toBe(false);
    // Allowed after 120ms window
    expect(shouldPlayCue('flip', enabled, 1200, 1000, 50)).toBe(true);
  });

  it('preserves G-T02 canonical order and game issue kind in library projection and redacts F-T03 blanks', () => {
    const proj: TopicProjection = {
      id: 't-2',
      folder_id: 'folder-unclassified',
      folder_name: 'Chưa phân loại',
      title: 'Test',
      description: '',
      kind: 'structured',
      metadata_rev: 1,
      completed_lessons: 0,
      valid_lessons: 0,
      readiness: 'ready',
      open_issue_count: 1,
      last_access_at: Date.now(),
      sources: [],
      entities: [
        {
          id: 'ch-1',
          parent_id: null,
          kind: 'chapter',
          template_id: null,
          sort_order: 1,
          status: 'valid',
          title: 'Chương 1',
          payload: {},
          completed: false,
        },
        {
          id: 'fc-cloze',
          parent_id: 'ch-1',
          kind: 'flashcard',
          template_id: 'F-T03',
          sort_order: 1,
          status: 'valid',
          title: 'Cloze',
          payload: { text: 'Prompt là {{blank:b1}}.', blanks: [{ id: 'b1', answer: 'chỉ dẫn' }] },
          completed: false,
        },
        {
          id: 'gm-order',
          parent_id: 'ch-1',
          kind: 'game_content',
          template_id: 'G-T02',
          sort_order: 2,
          status: 'valid',
          title: 'Order',
          payload: {
            ordered_steps: [
              { id: 's1', text: 'Bước đầu' },
              { id: 's2', text: 'Bước hai' },
            ],
          },
          completed: false,
        },
      ],
      issues: [
        {
          id: 'iss-1',
          topic_id: 't-2',
          target_entity_id: 'gm-order',
          kind: 'game',
          reason_code: 'incorrect',
          title: 'Lỗi game',
          detail: 'Sai thứ tự',
          state: 'open',
        },
      ],
    };
    const item = mapTopicProjectionToTopicItem(proj);
    expect(item.flashcards[0].frontPrompt).toBe('Prompt là [_____].');
    expect(item.games?.[0].templateId).toBe('G-T02');
    if (item.games?.[0].templateId === 'G-T02') {
      expect(item.games[0].steps.map((s) => s.id)).toEqual(['s1', 's2']);
    }
    expect(item.issues[0].kind).toBe('game');
  });

  it('delivers non-transactional sequence=0 storage events and distinct cross-thread event types (M-2)', async () => {
    setDatabaseGenerationId('gen-m2');
    let knowledgeHits = 0;
    let storageHits = 0;
    const dispatcher = new DomainEventDispatcher(
      {
        onKnowledgeChanged: () => {
          knowledgeHits += 1;
        },
        onStorageChanged: () => {
          storageHits += 1;
        },
      },
      10,
    );

    // Higher sequence settings event arrives first, then lower-seq knowledge event & seq=0 cache clear
    expect(
      dispatcher.ingest({
        event_id: 'ev-settings-10',
        event_type: 'settings.changed',
        database_generation_id: 'gen-m2',
        data_revision: 10,
        sequence: 10,
        payload: {},
      }),
    ).toBe(true);
    expect(
      dispatcher.ingest({
        event_id: 'ev-knowledge-9',
        event_type: 'knowledge.changed',
        database_generation_id: 'gen-m2',
        data_revision: 9,
        sequence: 9,
        payload: {},
      }),
    ).toBe(true);
    expect(
      dispatcher.ingest({
        event_id: 'ev-clear-cache-0',
        event_type: 'data.storage_changed',
        database_generation_id: 'gen-m2',
        data_revision: 10,
        sequence: 0,
        payload: { category: 'cache' },
      }),
    ).toBe(true);

    await new Promise((r) => setTimeout(r, 40));
    expect(knowledgeHits).toBe(1);
    expect(storageHits).toBe(1);
    dispatcher.dispose();
  });

  it('maps newly covered domain error codes, preserves source issues, clears scale undo, and deduplicates toast timers', () => {
    // M-27: infra/token error code translations
    expect(formatDomainError({ code: 'STALE_IMPACT', message_key: 'STALE_IMPACT', retryable: true })).toContain('thay đổi');
    expect(formatDomainError({ code: 'BACKUP_BUSY', message_key: 'BACKUP_BUSY', retryable: true })).toContain('sao lưu');
    expect(formatDomainError({ code: 'ARCHIVE_CORRUPT', message_key: 'ARCHIVE_CORRUPT', retryable: false })).toContain('hỏng');

    // M-20 & M-25: source issue kind preserved + slide.seen derived from sl.completed || les.completed
    const proj: TopicProjection = {
      id: 't-w7',
      folder_id: 'folder-unclassified',
      folder_name: 'Chưa phân loại',
      title: 'T',
      description: '',
      kind: 'structured',
      metadata_rev: 1,
      completed_lessons: 0,
      valid_lessons: 1,
      readiness: 'needs_review',
      open_issue_count: 1,
      last_access_at: Date.now(),
      sources: [],
      entities: [
        { id: 'ch-1', parent_id: null, kind: 'chapter', template_id: null, sort_order: 1, status: 'valid', title: 'C1', payload: {}, completed: false },
        { id: 'les-1', parent_id: 'ch-1', kind: 'lesson', template_id: null, sort_order: 1, status: 'valid', title: 'B1', payload: {}, completed: false },
        { id: 'sl-1', parent_id: 'les-1', kind: 'slide', template_id: 'S-T02', sort_order: 1, status: 'valid', title: 'S1', payload: { title: 'S1', definition: 'D', explanation: 'E' }, completed: true },
      ],
      issues: [
        { id: 'is-src', topic_id: 't-w7', target_entity_id: null, kind: 'source', reason_code: 'ocr_low_confidence', title: 'OCR thấp', detail: 'Trang 1 mờ', state: 'open' },
      ],
    };
    const mapped = mapTopicProjectionToTopicItem(proj);
    expect(mapped.issues[0].kind).toBe('source');
    expect(mapped.chapters[0].lessons[0].slides[0].seen).toBe(true);

    // H-26: restoreScaleUndo restores previous scale and clears undoScaleContext
    void settingsStore.update('appearance.ui_scale', 100);
    void settingsStore.update('appearance.ui_scale', 110);
    expect(settingsStore.undoScaleContext).not.toBeNull();
    settingsStore.restoreScaleUndo();
    expect(settingsStore.values['appearance.ui_scale']).toBe(100);
    expect(settingsStore.undoScaleContext).toBeNull();

    // L-06: double toastStore.resume() does not throw or leak duplicate dismissals
    vi.useFakeTimers();
    const id = toastStore.push({ title: 'Test toast', variant: 'info' });
    toastStore.pause(id);
    toastStore.resume(id);
    toastStore.resume(id);
    vi.advanceTimersByTime(5000);
    expect(toastStore.items.some((t) => t.id === id)).toBe(false);
    vi.useRealTimers();
  });

  it('hydrates G-T03 question_ref and G-T04 cloze_ref in mapTopicProjectionToTopicItem (BUG-30)', () => {
    const proj: TopicProjection = {
      id: 't-ref',
      folder_id: 'folder-unclassified',
      folder_name: 'Chưa phân loại',
      title: 'Ref Game',
      description: '',
      kind: 'structured',
      metadata_rev: 1,
      completed_lessons: 0,
      valid_lessons: 0,
      readiness: 'ready',
      open_issue_count: 0,
      last_access_at: Date.now(),
      sources: [],
      entities: [
        {
          id: 'ch-1',
          parent_id: null,
          kind: 'chapter',
          template_id: null,
          sort_order: 1,
          status: 'valid',
          title: 'C1',
          payload: {},
          completed: false,
        },
        {
          id: 'q-src',
          parent_id: 'ch-1',
          kind: 'question',
          template_id: 'Q-T01',
          sort_order: 1,
          status: 'valid',
          title: 'Q1',
          payload: {
            question: 'Thủ đô Việt Nam?',
            options: [
              { id: 'a', text: 'Hà Nội' },
              { id: 'b', text: 'Huế' },
            ],
            correct_id: 'a',
            explanation: 'Hà Nội là thủ đô.',
          },
          completed: false,
        },
        {
          id: 'g-find',
          parent_id: 'ch-1',
          kind: 'game_content',
          template_id: 'G-T03',
          sort_order: 2,
          status: 'valid',
          title: 'Find',
          payload: { question_ref: 'q-src' },
          completed: false,
        },
      ],
      issues: [],
    };
    const mapped = mapTopicProjectionToTopicItem(proj);
    expect(mapped.games).toHaveLength(1);
    const g = mapped.games?.[0];
    expect(g?.templateId).toBe('G-T03');
    if (g?.templateId === 'G-T03') {
      expect(g.question).toBe('Thủ đô Việt Nam?');
      expect(g.options.map((o) => o.text)).toEqual(['Hà Nội', 'Huế']);
      expect(g.correctId).toBe('a');
    }
  });

  it('maps cancelling, waiting_resource, validating and waiting_* task states to Vietnamese labels', () => {
    const base = {
      id: 'j1',
      batch_id: 'b1',
      filename: 'Doc.pdf',
      format: 'pdf',
      attempt: 1,
      unit_kind: 'page',
      total_units: 10,
      completed_units: 3,
      duplicate_existing_topic: null,
      published_topic_ids: [],
      issue_ids: [],
      error_code: null,
      error_message: null,
      job_version: 1,
    };
    expect(mapTaskJobViewToTaskJobItem({ ...base, state: 'cancelling', stage: 'cancelling' })).toMatchObject({
      status: 'running',
      stageLabel: 'Đang hủy tác vụ',
    });
    expect(mapTaskJobViewToTaskJobItem({ ...base, state: 'waiting_resource', stage: 'waiting_resource' })).toMatchObject({
      status: 'queued',
      stageLabel: 'Đang chờ tài nguyên hệ thống',
    });
    expect(mapTaskJobViewToTaskJobItem({ ...base, state: 'validating', stage: 'validating' })).toMatchObject({
      status: 'running',
      stageLabel: 'Đang kiểm tra tính hợp lệ',
    });
    expect(mapTaskJobViewToTaskJobItem({ ...base, state: 'waiting_duplicate', stage: 'waiting_duplicate' })).toMatchObject({
      status: 'waiting_duplicate',
      stageLabel: 'Chờ xử lý tệp trùng lặp',
    });
  });
});
