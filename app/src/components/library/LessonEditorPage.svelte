<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { untrack } from 'svelte';
  import Button from '../primitives/Button.svelte';
  import Input from '../primitives/Input.svelte';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import SegmentedControl from '../primitives/SegmentedControl.svelte';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import SourceViewer from './SourceViewer.svelte';
  import type { LayoutMetrics } from '../../lib/stores/layout';
  import { buildSlidePayload } from '../../lib/content/payloads';
  import { mapSlidePayload } from '../../lib/ipc/commands';
  import type { SlidePayload, SlideTemplateId } from '../../lib/types/domain';

  export type EditorCompactPane = 'soan' | 'preview' | 'source';

  interface Props {
    entityId?: string | null;
    templateId?: SlideTemplateId;
    chapterLabel?: string;
    initialTitle?: string;
    initialMarkdown?: string;
    publishedMarkdown?: string;
    publishedTitle?: string;
    initialKeywords?: string;
    draftKey?: string;
    sourceVersionId?: string | null;
    sourceFilename?: string;
    layout: LayoutMetrics;
    initialCompactPane?: EditorCompactPane;
    onBack: (dirty?: boolean, draft?: { title: string; markdown: string; keywords: string }) => void;
    onDirtyChange?: (dirty: boolean) => void;
    onSaveDraft: (draft: { title: string; markdown: string; keywords: string }) => boolean | void | Promise<boolean | void>;
    onApply: (draft: { title: string; markdown: string; keywords: string }) => void;
    onOpenSourceRef: () => void;
    onOpenExternal?: () => void;
    onCompareVersion: () => boolean | void;
  }

  let {
    entityId = null,
    templateId = 'S-T03',
    chapterLabel = '',
    initialTitle = '',
    initialMarkdown = '',
    publishedMarkdown,
    publishedTitle,
    initialKeywords = '',
    draftKey = '',
    sourceVersionId = null,
    sourceFilename = '',
    layout,
    initialCompactPane = 'soan',
    onBack,
    onDirtyChange,
    onSaveDraft,
    onApply,
    onOpenSourceRef,
    onOpenExternal,
    onCompareVersion,
  }: Props = $props();

  let title = $state('');
  let markdown = $state('');
  let keywords = $state('');
  let rightPane = $state<'preview' | 'source'>('preview');
  let compactPane = $state<EditorCompactPane>('soan');
  let textareaEl: HTMLTextAreaElement | undefined = $state();
  let undoStack = $state<string[]>([]);
  let redoStack = $state<string[]>([]);
  let compareModalOpen = $state(false);
  let lastLoadedKey = '';
  let lastDraftKey = '';
  let lastLoadedTitle = $state('');
  let lastLoadedMarkdown = $state('');
  let lastLoadedKeywords = $state('');

  $effect(() => {
    const key = `${entityId ?? ''}::${chapterLabel}`;
    const dirtyNow = untrack(
      () => title !== lastLoadedTitle || markdown !== lastLoadedMarkdown || keywords !== lastLoadedKeywords,
    );
    const entityChanged = key !== lastLoadedKey;
    const draftArrived = !entityChanged && draftKey !== '' && draftKey !== lastDraftKey && !dirtyNow;
    const initialEmptySync =
      !entityChanged &&
      !dirtyNow &&
      lastLoadedTitle === '' &&
      lastLoadedMarkdown === '' &&
      lastLoadedKeywords === '' &&
      (initialTitle !== '' || initialMarkdown !== '' || initialKeywords !== '');
    if (entityChanged || draftArrived || initialEmptySync) {
      lastLoadedKey = key;
      lastDraftKey = draftKey;
      title = initialTitle;
      markdown = initialMarkdown;
      keywords = initialKeywords;
      lastLoadedTitle = initialTitle;
      lastLoadedMarkdown = initialMarkdown;
      lastLoadedKeywords = initialKeywords;
      compactPane = initialCompactPane;
      if (entityChanged) {
        undoStack = [];
        redoStack = [];
      }
    }
  });

  function pushHistory(prev: string) {
    undoStack = [...undoStack.slice(-29), prev];
    redoStack = [];
  }

  function applyMarkdownAction(kind: 'bold' | 'italic' | 'heading' | 'list' | 'code' | 'table' | 'undo' | 'redo') {
    if (kind === 'undo') {
      if (undoStack.length === 0) return;
      const prev = undoStack[undoStack.length - 1];
      undoStack = undoStack.slice(0, -1);
      redoStack = [...redoStack, markdown];
      markdown = prev;
      return;
    }
    if (kind === 'redo') {
      if (redoStack.length === 0) return;
      const next = redoStack[redoStack.length - 1];
      redoStack = redoStack.slice(0, -1);
      undoStack = [...undoStack, markdown];
      markdown = next;
      return;
    }

    const start = textareaEl?.selectionStart ?? markdown.length;
    const end = textareaEl?.selectionEnd ?? markdown.length;
    const selected = markdown.slice(start, end);
    let inserted = '';
    if (kind === 'bold') inserted = `**${selected || t('chữ đậm')}**`;
    else if (kind === 'italic') inserted = `*${selected || t('chữ nghiêng')}*`;
    else if (kind === 'heading') inserted = `\n## ${selected || t('Tiêu đề mục')}\n`;
    else if (kind === 'list') inserted = selected ? selected.split('\n').map((l) => `- ${l}`).join('\n') : '\n- Ý chính';
    else if (kind === 'code') inserted = selected.includes('\n') ? `\n\`\`\`\n${selected}\n\`\`\`\n` : `\`${selected || 'code'}\``;
    else if (kind === 'table') inserted = `\n| Khái niệm | Giải thích |\n| --- | --- |\n| Mục 1 | Nội dung |\n`;

    pushHistory(markdown);
    markdown = markdown.slice(0, start) + inserted + markdown.slice(end);
  }

  const isDirty = $derived(
    title !== lastLoadedTitle || markdown !== lastLoadedMarkdown || keywords !== lastLoadedKeywords,
  );

  $effect(() => {
    onDirtyChange?.(isDirty);
    return () => onDirtyChange?.(false);
  });

  export async function saveCurrentDraft(): Promise<boolean> {
    const snap = { title, markdown, keywords };
    try {
      const res = await onSaveDraft(snap);
      if (res !== false) {
        lastLoadedTitle = snap.title;
        lastLoadedMarkdown = snap.markdown;
        lastLoadedKeywords = snap.keywords;
        return true;
      }
      return false;
    } catch {
      return false;
    }
  }

  const liveSlide = $derived.by<SlidePayload>(() => {
    const raw = buildSlidePayload(templateId, title.trim() || 'Nội dung bài học', markdown, keywords);
    return mapSlidePayload({
      id: entityId ?? 'preview',
      kind: 'slide',
      parent_id: null,
      title: title.trim() || 'Nội dung bài học',
      template_id: templateId,
      status: 'valid',
      sort_order: 0,
      completed: false,
      payload: raw,
    });
  });
</script>

<div class="ed" data-ui-id="UI-010">
  <header class="ed__header">
    <div class="ed__left">
      <button
        type="button"
        class="ed__back"
        data-action-id="UI-010.back"
        onclick={() => onBack(isDirty, { title, markdown, keywords })}
      >
        {t("← Quay lại")}
      </button>
      <span class="ed__heading">{t("Chỉnh sửa bài ·")} {chapterLabel}</span>
    </div>
    <div class="ed__right">
      <Button
        variant="secondary"
        actionId="UI-010.save-draft"
        onclick={() => void saveCurrentDraft()}
      >
        {t("Lưu nháp")}
      </Button>
      <Button variant="primary" disabled={!title.trim()} actionId="UI-010.apply" onclick={() => onApply({ title: title.trim(), markdown, keywords })}>
        {t("Lưu áp dụng")}
      </Button>
    </div>
  </header>

  <div class="ed__body">
    <Input label={t("Tiêu đề")} required bind:value={title} actionId="UI-010.title" />

    {#if !layout.editorTwoColumns}
      <SegmentedControl
        ariaLabel={t("Chế độ trình biên tập")}
        bind:value={compactPane}
        options={[
          { value: 'soan', label: t("Soạn") },
          { value: 'preview', label: t("Xem trước") },
          { value: 'source', label: t("Nguồn") },
        ]}
      />
    {/if}

    <div class="ed__split" class:ed__split--single={!layout.editorTwoColumns}>
      {#if layout.editorTwoColumns || compactPane === 'soan'}
        <section class="k-card ed__pane">
          <div class="ed__pane-head">{t("Nội dung / Markdown")}</div>
          <div class="ed__toolbar" aria-label={t("Công cụ định dạng")}>
            <button type="button" class="ed__tb-btn" aria-label={t("In đậm")} onclick={() => applyMarkdownAction('bold')}>B</button>
            <button type="button" class="ed__tb-btn" aria-label={t("In nghiêng")} onclick={() => applyMarkdownAction('italic')}>I</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Tiêu đề")} onclick={() => applyMarkdownAction('heading')}>H</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Danh sách")} onclick={() => applyMarkdownAction('list')}>List</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Mã nguồn")} onclick={() => applyMarkdownAction('code')}>Code</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Bảng")} onclick={() => applyMarkdownAction('table')}>Table</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Hoàn tác soạn thảo")} disabled={undoStack.length === 0} onclick={() => applyMarkdownAction('undo')}>↶</button>
            <button type="button" class="ed__tb-btn" aria-label={t("Làm lại soạn thảo")} disabled={redoStack.length === 0} onclick={() => applyMarkdownAction('redo')}>↷</button>
          </div>
          <textarea
            bind:this={textareaEl}
            class="ed__textarea"
            value={markdown}
            oninput={(e) => {
              pushHistory(markdown);
              markdown = e.currentTarget.value;
            }}
            rows={12}
          ></textarea>
          <div>
            <Button variant="secondary" size="sm" actionId="UI-010.add-source-ref" onclick={onOpenSourceRef}>
              {t("+ Tham chiếu nguồn")}
            </Button>
          </div>
        </section>
      {/if}

      {#if layout.editorTwoColumns}
        <section class="k-card ed__pane">
          <div class="ed__pane-tabs">
            <button
              type="button"
              class="ed__tab"
              class:ed__tab--active={rightPane === 'preview'}
              onclick={() => (rightPane = 'preview')}
            >
              {t("Xem trước")}
            </button>
            <button
              type="button"
              class="ed__tab"
              class:ed__tab--active={rightPane === 'source'}
              onclick={() => (rightPane = 'source')}
            >
              {t("Nguồn")}
            </button>
          </div>
          {#if rightPane === 'preview'}
            <SlideTemplateRenderer payload={liveSlide} compact />
          {:else}
            <div class="ed__src-embed">
              <SourceViewer {sourceVersionId} filename={sourceFilename} {onOpenExternal} onClose={() => (rightPane = 'preview')} />
            </div>
          {/if}
        </section>
      {:else if compactPane === 'preview'}
        <section class="k-card ed__pane">
          <SlideTemplateRenderer payload={liveSlide} compact />
        </section>
      {:else if compactPane === 'source'}
        <section class="k-card ed__pane ed__pane--flush">
          <SourceViewer {sourceVersionId} filename={sourceFilename} {onOpenExternal} onClose={() => (compactPane = 'soan')} />
        </section>
      {/if}
    </div>

    <div class="ed__bottom">
      <div class="ed__keywords">
        <Input label={t("Từ khóa / ghi chú")} bind:value={keywords} />
      </div>
      <Button
        variant="secondary"
        actionId="UI-010.compare"
        onclick={() => {
          const handled = onCompareVersion();
          if (!handled) compareModalOpen = true;
        }}
      >
        {t("So sánh phiên bản")}
      </Button>
    </div>
  </div>
</div>

{#if compareModalOpen}
  <ModalDialog title={t("So sánh thay đổi hiện tại")} width={560} onClose={() => { compareModalOpen = false; }}>
    <div class="ed__cmp">
      <div class="ed__cmp-box">
        <span class="t-caption t-text-muted">{t("Bản đang lưu ·")} {(publishedTitle ?? initialTitle) || t("Chưa đặt tiêu đề")}</span>
        <pre class="ed__cmp-pre">{(publishedMarkdown ?? initialMarkdown) || t("(Trống)")}</pre>
      </div>
      <div class="ed__cmp-box ed__cmp-box--new">
        <span class="t-caption t-text-muted">{t("Bản đang soạn ·")} {title || t("Chưa đặt tiêu đề")}</span>
        <pre class="ed__cmp-pre">{markdown || t("(Trống)")}</pre>
      </div>
    </div>
    {#snippet footer()}
      <Button variant="primary" onclick={() => { compareModalOpen = false; }}>{t("Đóng")}</Button>
    {/snippet}
  </ModalDialog>
{/if}

<style>
  .ed {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }

  .ed__header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 56px;
    padding: 8px 24px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
  }

  .ed__left,
  .ed__right {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .ed__back {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .ed__heading {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
  }

  .ed__body {
    flex: 1;
    overflow-y: auto;
    padding: 20px 24px 28px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .ed__split {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
    min-height: 440px;
  }

  .ed__split--single {
    grid-template-columns: 1fr;
  }

  .ed__pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
  }

  .ed__pane--flush {
    padding: 0;
    overflow: hidden;
  }

  .ed__pane-head {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }

  .ed__pane-tabs {
    display: flex;
    gap: 16px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }

  .ed__tab {
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--muted);
  }

  .ed__tab--active {
    color: var(--accent);
    font-weight: 600;
  }

  .ed__toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .ed__tb-btn {
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--muted);
  }

  .ed__tb-btn:hover {
    background: var(--hover);
    color: var(--text);
  }

  .ed__textarea {
    flex: 1;
    min-height: 240px;
    border: none;
    background: transparent;
    color: var(--text);
    font-family: var(--font-ui);
    font-size: var(--text-body);
    line-height: 1.6;
    resize: vertical;
    outline: none;
  }

  .ed__src-embed {
    min-height: 360px;
  }

  .ed__bottom {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 16px;
  }

  .ed__keywords {
    flex: 1;
    min-width: 260px;
    max-width: 520px;
  }

  .ed__cmp {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .ed__cmp-box {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ed__cmp-box--new {
    border-color: var(--accent);
  }

  .ed__cmp-pre {
    margin: 0;
    white-space: pre-wrap;
    font-family: var(--font-ui);
    font-size: var(--text-body-sm);
    color: var(--text);
  }
</style>
