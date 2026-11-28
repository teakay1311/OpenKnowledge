import { getDatabaseGenerationId, IpcCallError } from '../ipc/client';
import type { ReadingScale, SidebarPref, UiScale } from './layout';
import { isTauriRuntime } from '../adapters/tauri-native';
import { ipcCommands, type SettingsSnapshot } from '../ipc/commands';

export type ThemePreference = 'light' | 'dark' | 'system';
export type Locale = 'vi' | 'en';
export type PerformanceMode = 'auto' | 'low' | 'normal';
export type MotionMode = 'system' | 'reduce';
export type BackupFrequency = 'daily' | 'weekly';

/** Authoritative 31 default keys from Master Functional Spec Part O */
export interface AppSettings {
  'appearance.theme': ThemePreference;
  'appearance.locale': Locale;
  'appearance.ui_scale': UiScale;
  'appearance.reading_scale': ReadingScale;
  'audio.enabled': boolean;
  'audio.volume': number;
  'audio.events.correct': boolean;
  'audio.events.wrong': boolean;
  'audio.events.complete': boolean;
  'audio.events.flip': boolean;
  'audio.events.game': boolean;
  'audio.events.task': boolean;
  'notification.enabled': boolean;
  'notification.daily_review': boolean;
  'notification.reminder_local_time': string;
  'notification.task_completion': boolean;
  'notification.quiet_while_learning': boolean;
  'advanced.performance': PerformanceMode;
  'advanced.motion': MotionMode;
  'advanced.sidebar': SidebarPref;
  'advanced.remember_window': boolean;
  'advanced.prefer_resume': boolean;
  'advanced.focus_on_entry': boolean;
  'advanced.show_fsrs_intervals': boolean;
  'ai.enabled': boolean;
  'ai.selected_model_id': string | null;
  'backup.enabled': boolean;
  'backup.frequency': BackupFrequency;
  'backup.retention': 3 | 5 | 10;
  'backup.folder': string | null;
  'shortcuts.overrides': Record<string, string>;
}

export const DEFAULT_SETTINGS: AppSettings = {
  'appearance.theme': 'system',
  'appearance.locale': 'vi',
  'appearance.ui_scale': 100,
  'appearance.reading_scale': 100,
  'audio.enabled': false,
  'audio.volume': 40,
  'audio.events.correct': true,
  'audio.events.wrong': true,
  'audio.events.complete': true,
  'audio.events.flip': false,
  'audio.events.game': false,
  'audio.events.task': false,
  'notification.enabled': false,
  'notification.daily_review': false,
  'notification.reminder_local_time': '20:00',
  'notification.task_completion': true,
  'notification.quiet_while_learning': true,
  'advanced.performance': 'auto',
  'advanced.motion': 'system',
  'advanced.sidebar': 'auto',
  'advanced.remember_window': true,
  'advanced.prefer_resume': true,
  'advanced.focus_on_entry': false,
  'advanced.show_fsrs_intervals': true,
  'ai.enabled': false,
  'ai.selected_model_id': null,
  'backup.enabled': false,
  'backup.frequency': 'weekly',
  'backup.retention': 3,
  'backup.folder': null,
  'shortcuts.overrides': {},
};

export const UI_SCALE_STEPS: readonly UiScale[] = [90, 100, 110, 125, 150];
export const READING_SCALE_STEPS: readonly ReadingScale[] = [
  100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200,
];

function detectSystemTheme(): 'light' | 'dark' {
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'light';
}

function createSettingsStore() {
  let state = $state<AppSettings>({ ...DEFAULT_SETTINGS, 'shortcuts.overrides': {} });
  let systemTheme = $state<'light' | 'dark'>(detectSystemTheme());
  let saveStatus = $state<'idle' | 'saving' | 'saved' | 'error'>('saved');
  let undoScaleContext = $state<{
    field: 'appearance.ui_scale' | 'appearance.reading_scale';
    previousValue: number;
  } | null>(null);

  const effectiveTheme = $derived<'light' | 'dark'>(
    state['appearance.theme'] === 'system' ? systemTheme : state['appearance.theme'],
  );

  const effectiveReduceMotion = $derived<boolean>(
    state['advanced.motion'] === 'reduce' || state['advanced.performance'] === 'low',
  );

  function applyDocumentAttributes() {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    root.dataset.theme = effectiveTheme;
    root.dataset.reduceMotion = String(effectiveReduceMotion);
    root.lang = state['appearance.locale'];
    root.style.setProperty('--ui-scale', String(state['appearance.ui_scale'] / 100));
    root.style.setProperty('--reading-scale', String(state['appearance.reading_scale'] / 100));
  }

  let generationEpoch = 0;
  let snapshotRevision = -1;
  let updateSeq = 0;
  let resetsPending = 0;
  let resetBarrier = Promise.resolve();
  const keyUpdateSeq = new Map<keyof AppSettings, number>();
  const keyWrites = new Map<keyof AppSettings, Promise<void>>();
  const persistedSnapshot: Record<string, unknown> = { ...DEFAULT_SETTINGS };

  function isCurrent(epoch: number, generation: string | null): boolean {
    return epoch === generationEpoch && generation === getDatabaseGenerationId();
  }

  function applySnapshot(snapshot: SettingsSnapshot) {
    if (snapshot.data_revision < snapshotRevision) return;
    snapshotRevision = snapshot.data_revision;
    const values = state as unknown as Record<string, unknown>;
    for (const [key, value] of Object.entries(snapshot.values)) {
      if (!Object.hasOwn(DEFAULT_SETTINGS, key)) continue;
      persistedSnapshot[key] = value;
      if (!keyUpdateSeq.has(key as keyof AppSettings)) values[key] = value;
    }
    applyDocumentAttributes();
  }

  function resetAfterGenerationChange() {
    generationEpoch += 1;
    snapshotRevision = -1;
    keyUpdateSeq.clear();
    keyWrites.clear();
    resetsPending = 0;
    resetBarrier = Promise.resolve();
    Object.assign(persistedSnapshot, DEFAULT_SETTINGS);
    undoScaleContext = null;
    saveStatus = 'idle';
    void hydrateFromBackend();
  }

  async function hydrateFromBackend(): Promise<void> {
    if (!isTauriRuntime()) return;
    const epoch = generationEpoch;
    const generation = getDatabaseGenerationId();
    try {
      const snapshot = await ipcCommands.getSettingsSnapshot();
      if (isCurrent(epoch, generation)) applySnapshot(snapshot);
    } catch {
      // Keep current values if the backend is unavailable.
    }
  }

  function updateSaveStatus() {
    if (saveStatus !== 'error') {
      saveStatus = keyUpdateSeq.size > 0 || resetsPending > 0 ? 'saving' : 'saved';
    }
  }

  function staleGenerationError(): IpcCallError {
    return new IpcCallError({
      code: 'STALE_GENERATION',
      message_key: 'database_generation_changed',
      retryable: false,
    });
  }

  async function writeKey(key: keyof AppSettings, write: () => Promise<SettingsSnapshot>): Promise<void> {
    const epoch = generationEpoch;
    const generation = getDatabaseGenerationId();
    const seq = ++updateSeq;
    keyUpdateSeq.set(key, seq);
    saveStatus = 'saving';
    const request = Promise.all([resetBarrier, keyWrites.get(key)]).then(() => {
      if (!isCurrent(epoch, generation)) throw staleGenerationError();
      return write();
    });
    const settled = request.then(() => {}, () => {});
    keyWrites.set(key, settled);

    try {
      const snapshot = await request;
      if (isCurrent(epoch, generation)) applySnapshot(snapshot);
    } catch (err) {
      if (isCurrent(epoch, generation) && keyUpdateSeq.get(key) === seq) {
        saveStatus = 'error';
        void hydrateFromBackend();
      }
      throw err;
    } finally {
      if (isCurrent(epoch, generation)) {
        if (keyWrites.get(key) === settled) keyWrites.delete(key);
        if (keyUpdateSeq.get(key) === seq) {
          keyUpdateSeq.delete(key);
          (state as unknown as Record<string, unknown>)[key] = persistedSnapshot[key];
          applyDocumentAttributes();
          updateSaveStatus();
        }
      }
    }
  }

  function saveShortcut(actionId: string, keys: string): Promise<void> {
    return writeKey('shortcuts.overrides', () => ipcCommands.saveShortcut(actionId, keys));
  }

  function update<K extends keyof AppSettings>(
    key: K,
    value: AppSettings[K],
    persist = true,
    recordUndo = true,
  ): Promise<boolean> {
    if (recordUndo && (key === 'appearance.ui_scale' || key === 'appearance.reading_scale')) {
      if (!undoScaleContext || undoScaleContext.field !== key) {
        undoScaleContext = {
          field: key,
          previousValue: state[key] as number,
        };
      }
    }
    state[key] = value;
    applyDocumentAttributes();
    if (persist && isTauriRuntime()) {
      return writeKey(key, () => ipcCommands.updateSettings({ [key]: value })).then(
        () => true,
        () => false,
      );
    }
    persistedSnapshot[key] = value;
    saveStatus = 'saved';
    return Promise.resolve(true);
  }

  function restoreScaleUndo() {
    if (!undoScaleContext) return;
    const { field, previousValue } = undoScaleContext;
    undoScaleContext = null;
    if (field === 'appearance.ui_scale') {
      void update('appearance.ui_scale', previousValue as UiScale, true, false);
    } else {
      void update('appearance.reading_scale', previousValue as ReadingScale, true, false);
    }
  }

  function clearScaleUndo() {
    undoScaleContext = null;
  }

  async function resetAll(persist = true): Promise<void> {
    if (persist && isTauriRuntime()) {
      const epoch = generationEpoch;
      const generation = getDatabaseGenerationId();
      resetsPending += 1;
      saveStatus = 'saving';
      const pending = Promise.all([resetBarrier, ...keyWrites.values()]).then(async () => {
        if (!isCurrent(epoch, generation)) throw staleGenerationError();
        const snapshot = await ipcCommands.resetSettings();
        if (isCurrent(epoch, generation)) {
          undoScaleContext = null;
          applySnapshot(snapshot);
        }
      });
      resetBarrier = pending.then(() => {}, () => {});
      try {
        await pending;
      } catch (err) {
        if (isCurrent(epoch, generation)) saveStatus = 'error';
        throw err;
      } finally {
        if (isCurrent(epoch, generation)) {
          resetsPending -= 1;
          updateSaveStatus();
        }
      }
      return;
    }
    state = { ...DEFAULT_SETTINGS, 'shortcuts.overrides': {} };
    Object.assign(persistedSnapshot, { ...DEFAULT_SETTINGS, 'shortcuts.overrides': {} });
    undoScaleContext = null;
    applyDocumentAttributes();
    saveStatus = 'saved';
  }

  function stepUiScale(delta: -1 | 1) {
    const idx = UI_SCALE_STEPS.indexOf(state['appearance.ui_scale']);
    const next = UI_SCALE_STEPS[Math.min(UI_SCALE_STEPS.length - 1, Math.max(0, idx + delta))];
    if (next !== state['appearance.ui_scale']) {
      update('appearance.ui_scale', next);
    }
  }

  function stepReadingScale(delta: -1 | 1) {
    const idx = READING_SCALE_STEPS.indexOf(state['appearance.reading_scale']);
    const next =
      READING_SCALE_STEPS[Math.min(READING_SCALE_STEPS.length - 1, Math.max(0, idx + delta))];
    if (next !== state['appearance.reading_scale']) {
      update('appearance.reading_scale', next);
    }
  }

  function bindSystemThemeListener(): () => void {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return () => {};
    }
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = (e: MediaQueryListEvent) => {
      systemTheme = e.matches ? 'dark' : 'light';
      applyDocumentAttributes();
    };
    mq.addEventListener('change', handler);
    applyDocumentAttributes();
    return () => mq.removeEventListener('change', handler);
  }

  return {
    get values() {
      return state;
    },
    get effectiveTheme() {
      return effectiveTheme;
    },
    get effectiveReduceMotion() {
      return effectiveReduceMotion;
    },
    get saveStatus() {
      return saveStatus;
    },
    setSaveStatus(next: 'idle' | 'saving' | 'saved' | 'error') {
      saveStatus = next;
    },
    get undoScaleContext() {
      return undoScaleContext;
    },
    saveShortcut,
    hydrateFromBackend,
    resetAfterGenerationChange,
    update,
    restoreScaleUndo,
    clearScaleUndo,
    resetAll,
    stepUiScale,
    stepReadingScale,
    applyDocumentAttributes,
    bindSystemThemeListener,
  };
}

export const settingsStore = createSettingsStore();
