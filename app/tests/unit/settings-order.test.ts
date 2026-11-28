import { beforeEach, expect, it, vi } from 'vitest';
import { settingsStore } from '../../src/lib/stores/settings.svelte';

const backend = vi.hoisted(() => ({
  generation: 'first',
  getSettingsSnapshot: vi.fn(),
  updateSettings: vi.fn(),
  resetSettings: vi.fn(),
}));
const { getSettingsSnapshot, updateSettings, resetSettings } = backend;
vi.mock('../../src/lib/ipc/client', async (importOriginal) => ({
  ...await importOriginal<typeof import('../../src/lib/ipc/client')>(),
  getDatabaseGenerationId: () => backend.generation,
}));
vi.mock('../../src/lib/adapters/tauri-native', () => ({ isTauriRuntime: () => true }));
vi.mock('../../src/lib/ipc/commands', () => ({ ipcCommands: backend }));

function snapshot(data_revision: number, values: Record<string, unknown>) {
  return { data_revision, values };
}

beforeEach(async () => {
  backend.generation = 'first';
  updateSettings.mockReset();
  resetSettings.mockReset();
  getSettingsSnapshot.mockReset().mockResolvedValue(snapshot(0, {
    'appearance.theme': 'system',
    'appearance.locale': 'vi',
  }));
  settingsStore.resetAfterGenerationChange();
  await settingsStore.hydrateFromBackend();
});

it('keeps two independently saved fields when full responses arrive in reverse order', async () => {
  let deliverOlder!: (snapshot: unknown) => void;
  let deliverNewer!: (snapshot: unknown) => void;
  updateSettings
    .mockImplementationOnce(() => new Promise((resolve) => { deliverOlder = resolve; }))
    .mockImplementationOnce(() => new Promise((resolve) => { deliverNewer = resolve; }));
  const theme = settingsStore.update('appearance.theme', 'dark');
  const language = settingsStore.update('appearance.locale', 'en');
  await vi.waitFor(() => expect(updateSettings).toHaveBeenCalledTimes(2));
  deliverNewer({ data_revision: 2, values: { 'appearance.theme': 'dark', 'appearance.locale': 'en' } });
  expect(await language).toBe(true);
  expect(document.documentElement.lang).toBe('en');
  deliverOlder({ data_revision: 1, values: { 'appearance.theme': 'dark', 'appearance.locale': 'vi' } });
  expect(await theme).toBe(true);
  expect(settingsStore.saveStatus).toBe('saved');
  expect(document.documentElement.lang).toBe('en');
  getSettingsSnapshot.mockResolvedValueOnce(snapshot(1, { 'appearance.locale': 'vi' }));
  await settingsStore.hydrateFromBackend();
  expect(document.documentElement.lang).toBe('en');
});

it('queues a reset between the older and newer writes to the same field', async () => {
  let finishFirst!: (value: unknown) => void;
  updateSettings
    .mockImplementationOnce(() => new Promise((resolve) => { finishFirst = resolve; }))
    .mockResolvedValueOnce(snapshot(3, { 'appearance.theme': 'light', 'appearance.locale': 'vi' }));
  resetSettings.mockResolvedValueOnce(snapshot(2, { 'appearance.theme': 'system', 'appearance.locale': 'vi' }));
  const first = settingsStore.update('appearance.theme', 'dark');
  await vi.waitFor(() => expect(updateSettings).toHaveBeenCalledTimes(1));
  const reset = settingsStore.resetAll();
  const last = settingsStore.update('appearance.theme', 'light');
  expect(resetSettings).not.toHaveBeenCalled();
  expect(updateSettings).toHaveBeenCalledTimes(1);
  finishFirst(snapshot(1, { 'appearance.theme': 'dark', 'appearance.locale': 'en' }));
  await Promise.all([first, reset, last]);
  expect(resetSettings.mock.invocationCallOrder[0]).toBeLessThan(updateSettings.mock.invocationCallOrder[1]);
  expect(settingsStore.values['appearance.theme']).toBe('light');
  expect(settingsStore.values['appearance.locale']).toBe('vi');
  expect(settingsStore.saveStatus).toBe('saved');
});

it('keeps a separately saved value and the error status after another key fails', async () => {
  getSettingsSnapshot.mockResolvedValue(snapshot(1, { 'appearance.theme': 'dark', 'appearance.locale': 'vi' }));
  updateSettings
    .mockRejectedValueOnce(new Error('save failed'))
    .mockResolvedValueOnce(snapshot(1, { 'appearance.theme': 'dark', 'appearance.locale': 'vi' }));
  const failed = settingsStore.update('appearance.locale', 'en');
  const saved = settingsStore.update('appearance.theme', 'dark');
  expect(await failed).toBe(false);
  expect(await saved).toBe(true);
  expect(settingsStore.values['appearance.locale']).toBe('vi');
  expect(settingsStore.values['appearance.theme']).toBe('dark');
  expect(settingsStore.saveStatus).toBe('error');
});

it('ignores a delayed response from a retired database generation', async () => {
  let finish!: (value: unknown) => void;
  updateSettings.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const update = settingsStore.update('appearance.locale', 'en');
  await vi.waitFor(() => expect(updateSettings).toHaveBeenCalledTimes(1));
  backend.generation = 'second';
  getSettingsSnapshot.mockResolvedValue(snapshot(1, { 'appearance.locale': 'vi' }));
  settingsStore.resetAfterGenerationChange();
  await settingsStore.hydrateFromBackend();
  finish(snapshot(90, { 'appearance.locale': 'en' }));
  await update;
  expect(document.documentElement.lang).toBe('vi');
});
