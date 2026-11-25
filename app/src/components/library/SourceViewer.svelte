<script lang="ts">
  import IconButton from '../primitives/IconButton.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { ipcCommands, type SourcePageRender } from '../../lib/ipc/commands';

  interface Props {
    sourceVersionId?: string | null;
    filename?: string;
    page?: number;
    totalPages?: number;
    missing?: boolean;
    onOpenExternal?: () => void;
    onOpenLibrary?: () => void;
    onClose: () => void;
  }

  let {
    sourceVersionId = null,
    filename = 'Prompt.pdf',
    page = 7,
    totalPages = 24,
    missing = false,
    onOpenExternal,
    onOpenLibrary,
    onClose,
  }: Props = $props();

  let currentPage = $state(7);
  let zoom = $state(100);
  let showFind = $state(false);
  let findText = $state('');
  let rendered = $state<SourcePageRender | null>(null);

  $effect(() => {
    currentPage = page;
  });

  $effect(() => {
    if (!sourceVersionId || !isTauriRuntime()) {
      rendered = null;
      return;
    }
    let cancelled = false;
    void ipcCommands
      .renderSourcePage(sourceVersionId, currentPage, zoom)
      .then((res) => {
        if (!cancelled) rendered = res;
      })
      .catch(() => {
        if (!cancelled) rendered = null;
      });
    return () => {
      cancelled = true;
    };
  });

  const effectiveMissing = $derived(missing || Boolean(rendered?.is_missing));
  const effectiveFilename = $derived(rendered?.filename || filename);
  const effectiveTotalPages = $derived(rendered?.total_pages || totalPages);
</script>

<aside class="sv" aria-label="Xem tài liệu nguồn" data-ui-id="UI-009" data-state={effectiveMissing ? 'missing-source' : 'default'}>
  <div class="sv__head">
    <span class="sv__title">{effectiveFilename}</span>
    <IconButton icon="x" ariaLabel="Đóng xem nguồn" actionId="UI-009.close" onclick={onClose} />
  </div>

  {#if effectiveMissing}
    <div class="sv__missing">
      <div class="sv__missing-icon">
        <Icon name="alert-triangle" size={24} />
      </div>
      <h3 class="t-card-title">Nguồn không khả dụng</h3>
      <p class="t-muted">
        Không tìm thấy bản lưu tài liệu nguồn để đối chiếu. Nội dung học hợp lệ vẫn sử dụng bình thường.
      </p>
      <div class="sv__missing-btns">
        <Button variant="secondary" onclick={onClose}>Đóng</Button>
        {#if onOpenLibrary}
          <Button variant="primary" onclick={onOpenLibrary}>Mở Thư viện</Button>
        {/if}
      </div>
    </div>
  {:else}
    <div class="sv__toolbar">
      <div class="sv__tool-row">
        <div class="sv__pager">
          <button
            type="button"
            class="sv__tool-btn"
            disabled={currentPage <= 1}
            aria-label="Trang trước"
            data-action-id="UI-009.page-prev"
            onclick={() => (currentPage = Math.max(1, currentPage - 1))}
          >
            ‹
          </button>
          <span class="sv__page-num">{currentPage} / {effectiveTotalPages}</span>
          <button
            type="button"
            class="sv__tool-btn"
            disabled={currentPage >= effectiveTotalPages}
            aria-label="Trang sau"
            data-action-id="UI-009.page-next"
            onclick={() => (currentPage = Math.min(effectiveTotalPages, currentPage + 1))}
          >
            ›
          </button>
          <span class="sv__sep"></span>
          <button
            type="button"
            class="sv__tool-btn"
            aria-label="Thu nhỏ"
            onclick={() => (zoom = Math.max(50, zoom - 10))}
          >
            −
          </button>
          <span class="sv__page-num">{zoom}%</span>
          <button
            type="button"
            class="sv__tool-btn"
            aria-label="Phóng to"
            onclick={() => (zoom = Math.min(200, zoom + 10))}
          >
            +
          </button>
        </div>
        <button type="button" class="sv__accent-link" data-action-id="UI-009.open-external" onclick={onOpenExternal}>
          Mở ngoài
        </button>
      </div>

      <div class="sv__tool-row">
        <button type="button" class="sv__accent-link" onclick={() => (zoom = 100)}>Vừa chiều rộng</button>
        <button type="button" class="sv__accent-link" onclick={() => (showFind = !showFind)}>Tìm trong nguồn</button>
      </div>

      {#if showFind}
        <input
          type="search"
          class="sv__find"
          placeholder="Tìm văn bản trong nguồn (⌘F)…"
          bind:value={findText}
        />
      {/if}
    </div>

    <div class="sv__body">
      <div class="sv__page">
        {#if rendered?.image_data_url}
          <img
            src={rendered.image_data_url}
            alt={`Trang ${currentPage} — ${effectiveFilename}`}
            class="sv__pdf-img"
            style:width={`${zoom}%`}
          />
        {:else if rendered?.text_content}
          <pre class="sv__doc-pre">{rendered.text_content}</pre>
        {:else}
          <h3 class="sv__doc-h">2. Context</h3>
          <p class="sv__doc-p sv__doc-highlight">
            Context provides background information to help the model understand the request.
          </p>
          <p class="sv__doc-p">
            The context may contain relevant details about the task, expected output and constraints.
          </p>
        {/if}
        <span class="sv__doc-page-num">{currentPage}</span>
      </div>
    </div>
  {/if}
</aside>

<style>
  .sv {
    width: 100%;
    height: 100%;
    background: var(--sidebar);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .sv__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px 10px 18px;
    border-bottom: 1px solid var(--border);
  }

  .sv__title {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
  }

  .sv__toolbar {
    padding: 10px 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-bottom: 1px solid var(--border);
  }

  .sv__tool-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .sv__pager {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-body-sm);
    color: var(--text);
  }

  .sv__tool-btn {
    width: 24px;
    height: 24px;
    border-radius: 4px;
    color: var(--text);
    font-weight: 600;
  }

  .sv__tool-btn:hover:not(:disabled) {
    background: var(--hover);
  }

  .sv__sep {
    width: 1px;
    height: 14px;
    background: var(--border);
    margin: 0 4px;
  }

  .sv__page-num {
    font-size: var(--text-caption);
    font-weight: 500;
  }

  .sv__accent-link {
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--accent);
  }

  .sv__find {
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    font-size: var(--text-caption);
  }

  .sv__body {
    flex: 1;
    overflow-y: auto;
    padding: 16px;
  }

  .sv__page {
    min-height: 460px;
    background: #FFFFFF;
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    padding: 24px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .sv__doc-h {
    font-size: 18px;
    font-weight: 600;
    color: #292925;
  }

  .sv__doc-p {
    font-size: 14px;
    line-height: 1.55;
    color: #292925;
  }

  .sv__doc-highlight {
    background: #F1E3BC;
    color: #292925;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
  }

  .sv__doc-page-num {
    margin-top: auto;
    text-align: center;
    font-size: var(--text-caption);
    color: #6E6C65;
  }

  .sv__pdf-img {
    max-width: 100%;
    height: auto;
    display: block;
    margin: 0 auto;
    border-radius: 2px;
  }

  .sv__doc-pre {
    margin: 0;
    font-family: var(--font-ui);
    font-size: 14px;
    line-height: 1.6;
    color: #292925;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .sv__missing {
    padding: 28px 20px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
  }

  .sv__missing-icon {
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: var(--warning-soft);
    color: var(--warning);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .sv__missing-btns {
    display: flex;
    gap: 10px;
    margin-top: 6px;
  }
</style>
