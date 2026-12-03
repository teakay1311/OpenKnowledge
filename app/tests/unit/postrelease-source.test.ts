import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { expect, it, vi } from 'vitest';
import SourceViewer from '../../src/components/library/SourceViewer.svelte';

vi.mock('../../src/lib/adapters/tauri-native', () => ({ isTauriRuntime: () => true }));
vi.mock('../../src/lib/ipc/commands', () => ({ ipcCommands: { renderSourcePage: vi.fn().mockResolvedValue({
  source_version_id: 'doc', filename: 'scan.pdf', format: 'pdf', page: 1, total_pages: 1,
  is_missing: false, image_data_url: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a5ioAAAAASUVORK5CYII=', text_content: 'Alpha first, Alpha second.',
}) } }));

it('shows searchable text snippets beside a PDF image without inventing image coordinates', async () => {
  render(SourceViewer, { sourceVersionId: 'doc', handlesGlobalFind: true, onClose: vi.fn() });
  await waitFor(() => expect(screen.getByRole('img')).toBeVisible());
  window.dispatchEvent(new CustomEvent('knowledge:source-find'));
  const input = await screen.findByRole('searchbox');
  await fireEvent.input(input, { target: { value: 'Alpha' } });
  await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('1/2'));
  expect(document.querySelectorAll('mark')).toHaveLength(2);
  await fireEvent.keyDown(input, { key: 'Enter' });
  expect(screen.getByRole('status')).toHaveTextContent('2/2');
  await fireEvent.click(screen.getByRole('button', { name: 'Xóa từ khóa' }));
  await waitFor(() => expect(document.querySelectorAll('mark')).toHaveLength(0));
});
