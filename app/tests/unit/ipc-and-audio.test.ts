import { describe, it, expect, vi, beforeEach } from 'vitest';
import { formatDomainError, setDatabaseGenerationId } from '../../src/lib/ipc/client';
import { DomainEventDispatcher, type DomainEventEnvelope } from '../../src/lib/ipc/events';
import {
  formatBytesLabel,
  mapTopicProjectionToTopicItem,
  type TopicProjection,
} from '../../src/lib/ipc/commands';
import { shouldPlayCue } from '../../src/lib/ipc/audio';

describe('IPC client, Event Bus, Projection Mapper & Audio Engine', () => {
  beforeEach(() => {
    setDatabaseGenerationId('gen-1');
  });

  it('formats Vietnamese domain errors cleanly', () => {
    expect(
      formatDomainError({ code: 'GATE_LOCKED', message_key: 'GATE_LOCKED', retryable: false }),
    ).toContain('tổng kết chương');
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
      payload: { new_generation: 'gen-2' },
    };
    expect(dispatcher.ingest(restore)).toBe(true);
    expect(onReset).toHaveBeenCalledTimes(1);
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
});
