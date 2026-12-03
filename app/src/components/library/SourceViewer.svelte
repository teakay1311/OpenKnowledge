<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { tick, untrack } from 'svelte';
  import ImportDialogs from '../common/ImportDialogs.svelte';
  import { IpcCallError } from '../../lib/ipc/client';
  import IconButton from '../primitives/IconButton.svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import { isTauriRuntime } from '../../lib/adapters/tauri-native';
  import { ipcCommands, type SourcePageRender } from '../../lib/ipc/commands';

  interface Props {
    sourceVersionId?: string | null;
    refreshKey?: number;
    filename?: string;
    page?: number;
    totalPages?: number;
    missing?: boolean;
    onOpenExternal?: () => void;
    onOpenLibrary?: () => void;
    onClose: () => void;
    onContentReady?: (sourceId: string) => Promise<boolean>;
    onSourceUnavailable?: (sourceId: string) => boolean;
    closeDisabled?: boolean;
    handlesGlobalFind?: boolean;
  }

  let {
    sourceVersionId = null,
    filename = '',
    refreshKey = 0,
    page = 1,
    totalPages = 1,
    missing = false,
    onOpenExternal,
    onOpenLibrary,
    onClose,
    onContentReady,
    onSourceUnavailable,
    closeDisabled = false,
    handlesGlobalFind = false,
  }: Props = $props();

  let currentPage = $state(1);
  let zoom = $state(100);
  let renderZoom = $state(100);
  let contentApproved = $state(false);
  let findInput = $state<HTMLInputElement | undefined>();
  $effect(() => {
    if (!handlesGlobalFind) return;
    const openFind = async () => { showFind = true; await tick(); findInput?.focus(); findInput?.select(); };
    // The app-level Escape handler runs first, so it asks the viewer to close only the find bar.
    const closeFind = () => {
      if (!showFind) return;
      findText = '';
      showFind = false;
    };
    window.addEventListener('knowledge:source-find', openFind);
    window.addEventListener('knowledge:source-close-find', closeFind);
    return () => {
      window.removeEventListener('knowledge:source-find', openFind);
      window.removeEventListener('knowledge:source-close-find', closeFind);
      window.dispatchEvent(new CustomEvent('knowledge:source-find-state', { detail: { open: false } }));
    };
  });
  let showFind = $state(false);
  let findText = $state('');
  // The app-level Escape handler runs first, so publish whether the find bar is the top layer.
  $effect(() => {
    if (!handlesGlobalFind) return;
    const open = showFind;
    window.dispatchEvent(new CustomEvent('knowledge:source-find-state', { detail: { open } }));
  });
  let debouncedFind = $state('');
  let rendered = $state<SourcePageRender | null>(null);
  let lastSourceVersionId: string | null = null;
  let password: string | null = null;
  let unlockAttempt = $state(0);
  let pdfLock = $state<'POP-04' | 'POP-04-wrong' | null>(null);
  let renderError = $state<string | null>(null);

  $effect(() => {
    const srcChanged = sourceVersionId !== lastSourceVersionId;
    lastSourceVersionId = sourceVersionId;
    currentPage = page;
    if (srcChanged) {
      rendered = null;
      zoom = 100;
      renderZoom = 100;
      contentApproved = false;
      findText = '';
      debouncedFind = '';
      password = null;
      pdfLock = null;
      renderError = null;
    }
  });

  $effect(() => {
    const q = findText;
    if (!q.trim()) {
      debouncedFind = '';
      return;
    }
    const timer = setTimeout(() => {
      debouncedFind = q;
    }, 150);
    return () => clearTimeout(timer);
  });

  function changeZoom(next: number) {
    zoom = next;
    if (rendered?.format === 'pdf') renderZoom = next;
  }

  let renderSequence = 0;
  async function loadPage(sourceId: string, requestedPage: number, requestedZoom: number, secret: string | null) {
    const sequence = ++renderSequence;
    renderError = null;
    try {
      const res = await ipcCommands.renderSourcePage(sourceId, requestedPage, requestedZoom, secret);
      if (sequence !== renderSequence || sourceVersionId !== sourceId) return;
      if (res.is_missing && onSourceUnavailable?.(sourceId)) return;
      pdfLock = null;
      if (!res.is_missing && (res.image_data_url || res.text_content?.trim()) && onContentReady && !contentApproved) {
        if (res.image_data_url) {
          const img = new Image();
          img.src = res.image_data_url;
          await img.decode();
        }
        if (sequence !== renderSequence || sourceVersionId !== sourceId) return;
        const approved = await onContentReady(sourceId);
        if (sequence !== renderSequence || sourceVersionId !== sourceId) return;
        if (!approved) {
          rendered = null;
          renderError = t('Không thể đọc tài liệu nguồn.');
          return;
        }
        contentApproved = true;
      }
      rendered = res;
      const maxPage = Math.max(1, res.total_pages || 1);
      currentPage = Math.min(Math.max(1,currentPage),maxPage);
    } catch (error) {
      if (sequence !== renderSequence || sourceVersionId !== sourceId) return;
      if (error instanceof IpcCallError && error.code === 'SOURCE_NOT_FOUND' && onSourceUnavailable?.(sourceId)) return;
      rendered = null;
      if (error instanceof IpcCallError && ['PDF_PASSWORD_REQUIRED','PDF_PASSWORD_INVALID'].includes(error.code)) {
        pdfLock = error.code === 'PDF_PASSWORD_INVALID' ? 'POP-04-wrong' : 'POP-04';
        password = null; unlockAttempt++;
      } else {
        pdfLock = null;
        renderError = error instanceof Error ? error.message : t("Không thể đọc tài liệu nguồn.");
      }
    }
  }
  $effect(() => {
    const sourceId = sourceVersionId;
    if (!sourceId || !isTauriRuntime()) { rendered = null; return; }
    void refreshKey;
    void loadPage(sourceId,currentPage,renderZoom,untrack(() => password));
    return () => { renderSequence++; };
  });
  async function handlePassword(action: string, payload?: Record<string, unknown>) {
    if (action === 'skip') { renderSequence++; password = null; onClose(); }
    else if (action === 'unlock' && sourceVersionId && typeof payload?.password === 'string' && payload.password.length > 0) {
      password = payload.password;
      await loadPage(sourceVersionId,currentPage,renderZoom,password);
    }
  }

  const effectiveMissing = $derived(missing || Boolean(rendered?.is_missing));
  const effectiveFilename = $derived(rendered?.filename || filename);
  const effectiveTotalPages = $derived(rendered?.total_pages || totalPages);

  let activeFindIndex = $state(0);
  let viewerEl: HTMLElement | undefined = $state();
  $effect(() => { void findQuery; void currentPage; void sourceVersionId; void textMatchInfo.count; activeFindIndex = 0; });
  async function moveFind(delta: number) {
    if (!textMatchInfo.count) return;
    activeFindIndex = (activeFindIndex + delta + textMatchInfo.count) % textMatchInfo.count;
    await tick();
    viewerEl?.querySelector(`[data-find-index="${activeFindIndex}"]`)?.scrollIntoView?.({ block: 'nearest' });
  }
  type TextMatchSegment = { text: string; hit: boolean; index?: number };
  const findQuery = $derived(debouncedFind.trim());
  const textMatchInfo = $derived.by(() => {
    const raw = rendered?.text_content ?? '';
    if (!raw || !findQuery) {
      return { segments: [{ text: raw, hit: false }] as TextMatchSegment[], count: 0 };
    }
    const lowerRaw = raw.toLowerCase();
    const lowerQ = findQuery.toLowerCase();
    const segments: TextMatchSegment[] = [];
    let cursor = 0;
    let count = 0;
    while (cursor < raw.length) {
      const idx = lowerRaw.indexOf(lowerQ, cursor);
      if (idx === -1) {
        segments.push({ text: raw.slice(cursor), hit: false });
        break;
      }
      if (idx > cursor) {
        segments.push({ text: raw.slice(cursor, idx), hit: false });
      }
      segments.push({ text: raw.slice(idx, idx + findQuery.length), hit: true, index: count });
      count += 1;
      cursor = idx + findQuery.length;
    }
    return { segments, count };
  });
</script>

<aside bind:this={viewerEl} class="sv" aria-label={t("Xem tài liệu nguồn")} data-ui-id="UI-009" data-state={effectiveMissing ? 'missing-source' : 'default'}>
  <div class="sv__head">
    <span class="sv__title">{effectiveFilename}</span>
    <IconButton icon="x" ariaLabel={t("Đóng xem nguồn")} actionId="UI-009.close" disabled={closeDisabled} onclick={onClose} />
  </div>

  {#if effectiveMissing}
    <div class="sv__missing">
      <div class="sv__missing-icon">
        <Icon name="alert-triangle" size={24} />
      </div>
      <h3 class="t-card-title">{t("Nguồn không khả dụng")}</h3>
      <p class="t-muted">
        {t("Không tìm thấy bản lưu tài liệu nguồn để đối chiếu. Nội dung học hợp lệ vẫn sử dụng bình thường.")}
      </p>
      <div class="sv__missing-btns">
        <Button variant="secondary" onclick={onClose}>{t("Đóng")}</Button>
        {#if onOpenLibrary}
          <Button variant="primary" onclick={onOpenLibrary}>{t("Mở Thư viện")}</Button>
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
            aria-label={t("Trang trước")}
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
            aria-label={t("Thu nhỏ")}
            onclick={() => changeZoom(Math.max(50, zoom - 10))}
          >
            −
          </button>
          <span class="sv__page-num">{zoom}%</span>
          <button
            type="button"
            class="sv__tool-btn"
            aria-label={t("Phóng to")}
            onclick={() => changeZoom(Math.min(200, zoom + 10))}
          >
            +
          </button>
        </div>
        {#if onOpenExternal && (!onContentReady || contentApproved)}
          <button type="button" class="sv__accent-link" data-action-id="UI-009.open-external" onclick={onOpenExternal}>
            {t("Mở ngoài")}
          </button>
        {/if}
      </div>

      <div class="sv__tool-row">
        <button type="button" class="sv__accent-link" onclick={() => changeZoom(100)}>{t("Vừa chiều rộng")}</button>
        <button type="button" class="sv__accent-link" onclick={() => (showFind = !showFind)}>{t("Tìm trong nguồn")}</button>
      </div>

      {#if showFind}
        <div class="sv__find-row">
          <input
            type="search"
            class="sv__find"
            bind:this={findInput}
            placeholder={t("Tìm văn bản trong nguồn (⌘F)…")}
            bind:value={findText}
            onkeydown={(event) => {
              if (event.isComposing) return;
              if (event.key === 'Enter') { event.preventDefault(); void moveFind(event.shiftKey ? -1 : 1); }
              else if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); findText = ''; showFind = false; }
            }}
          />
          {#if findQuery}
            <span class="t-caption t-text-muted" role="status">{textMatchInfo.count ? activeFindIndex + 1 : 0}/{textMatchInfo.count} {t("kết quả")}</span>
            <button type="button" aria-label={t("Kết quả trước")} disabled={!textMatchInfo.count} onclick={() => void moveFind(-1)}>↑</button>
            <button type="button" aria-label={t("Kết quả tiếp theo")} disabled={!textMatchInfo.count} onclick={() => void moveFind(1)}>↓</button>
            <button type="button" aria-label={t("Xóa từ khóa")} onclick={() => { findText = ''; findInput?.focus(); }}>×</button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="sv__body">
      <div class="sv__page">
        {#if renderError}
          <p class="t-body-sm t-text-muted" role="status">{renderError}</p>
        {:else if rendered?.image_data_url}
          <img
            src={rendered.image_data_url}
            alt={`Trang ${currentPage} — ${effectiveFilename}`}
            class="sv__pdf-img"
            style:width={`${zoom}%`}
          />
          {#if findQuery}
            {#if rendered.text_content?.trim()}
              <div class="sv__find-snippets" aria-label={t("Kết quả tìm kiếm trong trang")}>
                {#each textMatchInfo.segments as segment, index}
                  {#if segment.hit}
                    <p data-find-index={segment.index} aria-current={activeFindIndex === segment.index ? 'true' : undefined}>
                      …{textMatchInfo.segments[index - 1]?.text.slice(-60) ?? ''}<mark>{segment.text}</mark>{textMatchInfo.segments[index + 1]?.text.slice(0, 60) ?? ''}…
                    </p>
                  {/if}
                {/each}
              </div>
            {:else}
              <p role="status">{t("Trang ảnh không có văn bản trích xuất để tìm kiếm.")}</p>
            {/if}
          {/if}
        {:else if rendered?.text_content !== undefined && rendered?.text_content !== null}
          {#if rendered.text_content.trim().length > 0}
            <pre class="sv__doc-pre" style:font-size={`${Math.round((14 * zoom) / 100)}px`}>{#each textMatchInfo.segments as seg}{#if seg.hit}<mark class="sv__mark" data-find-index={seg.index} aria-current={activeFindIndex === seg.index ? 'true' : undefined}>{seg.text}</mark>{:else}{seg.text}{/if}{/each}</pre>
          {:else}
            <div class="sv__empty">
              <Icon name="file-text" size={24} />
              <p class="t-card-title">{t("Chưa có nội dung văn bản")}</p>
              <p class="t-caption t-text-muted">{t("Tài liệu không có văn bản trích xuất được để hiển thị trực tiếp.")}</p>
            </div>
          {/if}
        {:else}
          <div class="sv__empty">
            <Icon name="file-text" size={24} />
            <p class="t-card-title">{t("Chưa có bản xem trước")}</p>
            <p class="t-caption t-text-muted">
              {sourceVersionId
                ? t("Không thể hiển thị trang nguồn này. Bạn có thể mở tài liệu gốc bên ngoài ứng dụng.")
                : t("Tài liệu nguồn chưa được liên kết với chủ đề này.")}
            </p>
          </div>
        {/if}
        <span class="sv__doc-page-num">{currentPage}</span>
      </div>
    </div>
  {/if}
</aside>

{#if pdfLock}
  <ImportDialogs
    kind={pdfLock}
    filename={effectiveFilename}
    jobId={String(unlockAttempt)}
    onAction={handlePassword}
    onClose={() => { password = null; onClose(); }}
  />
{/if}

<style>
  .sv__find-snippets { margin-top: 12px; text-align: left; }
  [aria-current="true"] { outline: 2px solid var(--accent, #a6533a); outline-offset: 2px; }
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
    overflow: auto;
    padding: 16px;
  }

  .sv__page {
    min-height: 460px;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    background: #FFFFFF;
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    padding: 24px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .sv__empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 48px 24px;
    text-align: center;
    color: var(--muted);
  }

  .sv__doc-page-num {
    margin-top: auto;
    text-align: center;
    font-size: var(--text-caption);
    color: #6E6C65;
  }

  .sv__pdf-img {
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

  .sv__find-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sv__find-row .sv__find {
    flex: 1;
  }

  .sv__mark {
    background: var(--warning-soft);
    color: inherit;
    padding: 0 2px;
    border-radius: 2px;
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
