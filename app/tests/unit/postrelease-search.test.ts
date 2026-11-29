import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, expect, it, vi } from 'vitest';
import GlobalSearch from '../../src/components/common/GlobalSearch.svelte';
import { IpcCallError } from '../../src/lib/ipc/client';

const { search } = vi.hoisted(() => ({ search: vi.fn() }));
vi.mock('../../src/lib/adapters/tauri-native', () => ({ isTauriRuntime: () => true }));
vi.mock('../../src/lib/ipc/commands', async original => {
  const module = await original<typeof import('../../src/lib/ipc/commands')>();
  return { ...module, ipcCommands: { ...module.ipcCommands, getSearchPage: search } };
});
const hit = (id: string) => ({ entity_id: id, topic_id: 'topic', group_kind: 'lesson', title: id, subtitle: 'Topic · Chapter', entity_kind: 'lesson' });
beforeEach(() => { search.mockReset(); });

it('distinguishes backend failure from empty results and retries the same query', async () => {
  search.mockRejectedValueOnce(new IpcCallError({ code: 'SEARCH_FAILED', message_key: 'SEARCH_FAILED', retryable: true }))
    .mockResolvedValueOnce({ items: [hit('Found lesson')], next_cursor: null });
  const select = vi.fn();
  render(GlobalSearch, { topics: [], initialQuery: 'zebra', onSelect: select, onClose: vi.fn() });
  await fireEvent.click(await screen.findByRole('button', { name: 'Thử lại' }));
  await screen.findByText('Found lesson');
  expect(screen.queryByText(/Không tìm thấy kết quả/)).toBeNull();
  expect(search).toHaveBeenLastCalledWith('zebra', 20);
  await fireEvent.click(screen.getByText('Found lesson'));
  expect(select).toHaveBeenCalledWith(expect.objectContaining({ entityId: 'Found lesson', entityKind: 'lesson' }));
});

it('loads the next page and deduplicates entity IDs', async () => {
  const cursor = { query_key: 'zebra', generation_id: 'gen', data_revision: 1, offset: 20 };
  search.mockResolvedValueOnce({ items: [hit('First')], next_cursor: cursor })
    .mockResolvedValueOnce({ items: [hit('First'), hit('Second')], next_cursor: null });
  render(GlobalSearch, { topics: [], initialQuery: 'zebra', onSelect: vi.fn(), onClose: vi.fn() });
  const more=await screen.findByRole('button', { name: 'Tải thêm' });
  // Enter on a button must reach its native activation, not select the highlighted result.
  const enter=new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true});
  more.dispatchEvent(enter);
  expect(enter.defaultPrevented).toBe(false);
  await fireEvent.click(more);
  await screen.findByText('Second');
  expect(document.querySelectorAll('[data-action-id="POP-01.select"]')).toHaveLength(2);
  expect(search).toHaveBeenLastCalledWith('zebra', 20, cursor);
});

it('discards an old query response after a newer query completes', async () => {
  let finish!: (value: unknown) => void;
  search.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValueOnce({ items: [hit('New result')], next_cursor: null });
  render(GlobalSearch, { topics: [], initialQuery: 'old', onSelect: vi.fn(), onClose: vi.fn() });
  await waitFor(() => expect(search).toHaveBeenCalledTimes(1));
  await fireEvent.input(screen.getByRole('searchbox'), { target: { value: 'new' } });
  await screen.findByText('New result');
  finish({ items: [hit('Old result')], next_cursor: null });
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(screen.queryByText('Old result')).toBeNull();
});
