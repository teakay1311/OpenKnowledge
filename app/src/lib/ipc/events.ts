import { isTauriRuntime } from '../adapters/tauri-native';
import { confirmDatabaseTransition, getDatabaseGenerationId, isCurrentDatabaseGeneration, onDatabaseGenerationChange } from './client';

export interface DomainEventEnvelope<T = Record<string, unknown>> {
  event_id: string;
  event_type: string;
  database_generation_id: string;
  data_revision: number;
  sequence: number;
  payload: T;
}

export interface DomainEventHandlers {
  onKnowledgeChanged?: (ev: DomainEventEnvelope) => void;
  onTaskUpdated?: (ev: DomainEventEnvelope) => void;
  onTaskFinished?: (ev: DomainEventEnvelope) => void;
  onSessionChanged?: (ev: DomainEventEnvelope) => void;
  onSettingsChanged?: (ev: DomainEventEnvelope) => void;
  onStorageChanged?: (ev: DomainEventEnvelope) => void;
  onGenerationReset?: (ev: DomainEventEnvelope) => void;
}

const MAX_SEEN_IDS = 512;

export class DomainEventDispatcher {
  private seenIds = new Set<string>();
  private seenQueue: string[] = [];
  private lastSequenceByGen = new Map<string, number>();
  private coalescedTypes = new Map<string, DomainEventEnvelope>();
  private flushTimer: ReturnType<typeof setTimeout> | null = null;
  private handlers: DomainEventHandlers;
  private coalesceMs: number;
  private stopGenerationListener: () => void;
  private transitionEvent: DomainEventEnvelope | null = null;

  constructor(handlers: DomainEventHandlers, coalesceMs = 100) {
    this.handlers = handlers;
    this.coalesceMs = coalesceMs;
    this.stopGenerationListener = onDatabaseGenerationChange((generation) => {
      this.lastSequenceByGen.clear();
      this.clearPendingCoalesced();
      const event = this.transitionEvent;
      this.handlers.onGenerationReset?.(event?.database_generation_id === generation ? event : {
        event_id: '',
        event_type: 'data.restored',
        database_generation_id: generation,
        data_revision: 0,
        sequence: 0,
        payload: {},
      });
    });
  }

  ingest(ev: DomainEventEnvelope): boolean {
    if (!ev || !ev.event_id) return false;
    if (this.seenIds.has(ev.event_id)) return false;
    this.seenIds.add(ev.event_id);
    this.seenQueue.push(ev.event_id);
    if (this.seenQueue.length > MAX_SEEN_IDS) {
      const oldest = this.seenQueue.shift();
      if (oldest) this.seenIds.delete(oldest);
    }

    const isGenerationReset =
      ev.event_type === 'data.restored' ||
      (ev.event_type === 'knowledge.changed' &&
        (ev.payload as { subtype?: string } | undefined)?.subtype === 'delete_all');

    if (isGenerationReset) {
      if (!ev.database_generation_id || ev.database_generation_id === getDatabaseGenerationId()) return false;
      this.transitionEvent = ev;
      confirmDatabaseTransition(ev.payload?.previous_generation, ev.database_generation_id, ev.data_revision);
      this.transitionEvent = null;
      return true;
    }

    const curGen = getDatabaseGenerationId();
    if (curGen && ev.database_generation_id && !isCurrentDatabaseGeneration(ev.database_generation_id)) {
      return false;
    }

    // Guard monotonic sequence per (generation, event_type) when sequence > 0,
    // so non-transactional events (sequence === 0, e.g. clear_cache) and cross-thread distinct event types are never dropped (M-2)
    const genKey = ev.database_generation_id || curGen || '';
    if (genKey && typeof ev.sequence === 'number' && ev.sequence > 0) {
      const seqKey = `${genKey}::${ev.event_type}`;
      const prevSeq = this.lastSequenceByGen.get(seqKey) ?? 0;
      if (ev.sequence < prevSeq) {
        return false;
      }
      this.lastSequenceByGen.set(seqKey, ev.sequence);
    }

    // High-priority real-time streaming events bypass coalescing
    if (ev.event_type === 'task.updated' || ev.event_type === 'import.job_updated') {
      this.handlers.onTaskUpdated?.(ev);
      return true;
    }
    if (ev.event_type === 'task.finished' || ev.event_type === 'import.job_finished') {
      this.handlers.onTaskFinished?.(ev);
      return true;
    }

    // Coalesce routine invalidations at 100ms
    this.coalescedTypes.set(ev.event_type, ev);
    if (this.flushTimer === null) {
      this.flushTimer = setTimeout(() => {
        this.flush();
      }, this.coalesceMs);
    }
    return true;
  }

  flush(): void {
    if (this.flushTimer !== null) {
      clearTimeout(this.flushTimer);
      this.flushTimer = null;
    }
    const batch = Array.from(this.coalescedTypes.entries());
    this.coalescedTypes.clear();
    for (const [type, ev] of batch) {
      if (
        type === 'knowledge.changed' ||
        type === 'library.metadata_changed' ||
        type === 'topic.deleted' ||
        type === 'review_issues.changed' ||
        type === 'topic.access_changed'
      ) {
        this.handlers.onKnowledgeChanged?.(ev);
      } else if (
        type === 'session.changed' ||
        type === 'learning.changed' ||
        type === 'learning.progress_changed' ||
        type === 'learning.session_changed' ||
        type === 'learning.schedule_changed'
      ) {
        this.handlers.onSessionChanged?.(ev);
      } else if (type === 'settings.changed') this.handlers.onSettingsChanged?.(ev);
      else if (type === 'data.storage_changed') this.handlers.onStorageChanged?.(ev);
    }
  }

  clearPendingCoalesced(): void {
    if (this.flushTimer !== null) {
      clearTimeout(this.flushTimer);
      this.flushTimer = null;
    }
    this.coalescedTypes.clear();
  }

  dispose(): void {
    this.stopGenerationListener();
    this.clearPendingCoalesced();
    this.seenIds.clear();
    this.seenQueue = [];
    this.lastSequenceByGen.clear();
  }
}

export async function subscribeDomainEvents(
  handlers: DomainEventHandlers,
): Promise<() => void> {
  const dispatcher = new DomainEventDispatcher(handlers, 100);
  if (!isTauriRuntime()) {
    return () => dispatcher.dispose();
  }
  try {
    const { listen } = await import('@tauri-apps/api/event');
    const unlisten = await listen<DomainEventEnvelope>('knowledge://domain-event', (event) => {
      dispatcher.ingest(event.payload);
    });
    return () => {
      unlisten();
      dispatcher.dispose();
    };
  } catch {
    return () => dispatcher.dispose();
  }
}
