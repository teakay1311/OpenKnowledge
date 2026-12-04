<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import { tick, untrack } from 'svelte';
  import { toastStore } from '../../lib/stores/toast.svelte';
  import Button from '../primitives/Button.svelte';
  import Input from '../primitives/Input.svelte';
  import ModalDialog from '../primitives/ModalDialog.svelte';
  import SegmentedControl from '../primitives/SegmentedControl.svelte';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import SourceViewer from './SourceViewer.svelte';
  import type { LayoutMetrics } from '../../lib/stores/layout';
  import { buildSlidePayload, ContentValidationError } from '../../lib/content/payloads';
  import { mapSlidePayload, type EditorSourceSelection } from '../../lib/ipc/commands';
  import type { SlidePayload, SlideTemplateId, SourceDocument } from '../../lib/types/domain';

  export type EditorCompactPane = 'soan' | 'preview' | 'source';

  interface Props {
    entityId?: string | null;
    templateId?: SlideTemplateId;
    revisionId?: string | null;
    chapterLabel?: string;
    initialTitle?: string;
    initialMarkdown?: string;
    publishedMarkdown?: string;
    publishedTitle?: string;
    initialKeywords?: string;
    draftKey?: string;
    sourceRefs?: EditorSourceSelection[];
    sourceDocuments?: SourceDocument[];
    sourceRefsDirty?: boolean;
    sourceVersionId?: string | null;
    sourceFilename?: string;
    layout: LayoutMetrics;
    toolbar?: HTMLElement;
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
    revisionId = null,
    chapterLabel = '',
    initialTitle = '',
    initialMarkdown = '',
    publishedMarkdown,
    publishedTitle,
    initialKeywords = '',
    draftKey = '',
    sourceRefs = [],
    sourceDocuments = [],
    sourceRefsDirty = false,
    sourceVersionId = null,
    sourceFilename = '',
    layout,
    toolbar = $bindable(),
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
  type EditSnapshot = { text: string; start: number; end: number };
  let undoStack = $state<EditSnapshot[]>([]);
  let redoStack = $state<EditSnapshot[]>([]);
  let beforeEdit: EditSnapshot | null = null;
  let inputKind = '';
  let lastEditAt = 0;
  let expectedCaret = -1;
  let composing = false;
  let compositionRecorded = false;
  let compareModalOpen = $state(false);
  let lastLoadedKey = '';
  let lastDraftKey = '';
  let lastLoadedRevision: string | null = null;
  let lastLoadedTitle = $state('');
  let lastLoadedMarkdown = $state('');
  let lastLoadedKeywords = $state('');

  $effect(() => {
    const key = `${entityId ?? ''}::${chapterLabel}`;
    const revision = revisionId ?? null;
    const dirtyNow = untrack(
      () => title !== lastLoadedTitle || markdown !== lastLoadedMarkdown || keywords !== lastLoadedKeywords,
    );
    const entityChanged = key !== lastLoadedKey;
    // Applying a proposal keeps the same entity but moves it to a new revision, so reload then.
    const revisionAdvanced = !entityChanged && !dirtyNow && lastLoadedRevision !== null
      && revision !== null && revision !== lastLoadedRevision;
    const draftArrived = !entityChanged && draftKey !== '' && draftKey !== lastDraftKey && !dirtyNow;
    const initialEmptySync =
      !entityChanged &&
      !dirtyNow &&
      lastLoadedTitle === '' &&
      lastLoadedMarkdown === '' &&
      lastLoadedKeywords === '' &&
      (initialTitle !== '' || initialMarkdown !== '' || initialKeywords !== '');
    if (entityChanged || revisionAdvanced || draftArrived || initialEmptySync) {
      lastLoadedKey = key;
      lastDraftKey = draftKey;
      lastLoadedRevision = revision;
      title = initialTitle;
      markdown = initialMarkdown;
      keywords = initialKeywords;
      lastLoadedTitle = initialTitle;
      lastLoadedMarkdown = initialMarkdown;
      lastLoadedKeywords = initialKeywords;
      if (entityChanged) compactPane = initialCompactPane;
      if (entityChanged || revisionAdvanced) {
        undoStack = [];
        redoStack = [];
        beforeEdit = null;
        inputKind = '';
        lastEditAt = 0;
        expectedCaret = -1;
        composing = false;
        compositionRecorded = false;
      }
    }
  });

  function snapshot(text = markdown): EditSnapshot {
    return { text, start: textareaEl?.selectionStart ?? text.length, end: textareaEl?.selectionEnd ?? text.length };
  }
  function pushHistory(prev = snapshot()) {
    undoStack = [...undoStack.slice(-99), prev];
    redoStack = [];
  }
  async function restoreSnapshot(value: EditSnapshot) {
    markdown = value.text;
    lastEditAt = 0; beforeEdit = null;
    await tick();
    textareaEl?.focus();
    textareaEl?.setSelectionRange(value.start, value.end);
  }
  function applyMarkdownAction(kind: 'bold' | 'italic' | 'heading' | 'list' | 'code' | 'table' | 'undo' | 'redo') {
    lastEditAt = 0;
    if (kind === 'undo') {
      if (!undoStack.length) return;
      const prev = undoStack.at(-1)!;
      undoStack = undoStack.slice(0, -1);
      redoStack = [...redoStack, snapshot()];
      void restoreSnapshot(prev);
      return;
    }
    if (kind === 'redo') {
      if (!redoStack.length) return;
      const next = redoStack.at(-1)!;
      redoStack = redoStack.slice(0, -1);
      undoStack = [...undoStack.slice(-99), snapshot()];
      void restoreSnapshot(next);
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

    pushHistory();
    markdown = markdown.slice(0, start) + inserted + markdown.slice(end);
  }

  const isDirty = $derived(
    sourceRefsDirty || title !== lastLoadedTitle || markdown !== lastLoadedMarkdown || keywords !== lastLoadedKeywords,
  );

  $effect(() => {
    onDirtyChange?.(isDirty);
    return () => onDirtyChange?.(false);
  });

  export async function saveCurrentDraft(): Promise<boolean> {
    if (preview.error) {
      toastStore.push({ title: t(preview.error), variant: 'error' });
      return false;
    }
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

  const preview = $derived.by<{ slide: SlidePayload; error: null } | { slide: null; error: string }>(() => {
    let payload;
    try {
      payload = buildSlidePayload(templateId, title.trim() || 'Nội dung bài học', markdown, keywords);
    } catch (error) {
      if (!(error instanceof ContentValidationError)) throw error;
      return { slide: null, error: error.message };
    }
    const slide = mapSlidePayload({
      id: entityId ?? 'preview',
      kind: 'slide',
      parent_id: null,
      title: title.trim() || 'Nội dung bài học',
      template_id: templateId,
      status: 'valid',
      sort_order: 0,
      completed: false,
      payload,
    });
    return { slide, error: null };
  });
</script>

<div class="ed" data-ui-id="UI-010">
  <header bind:this={toolbar} class="ed__header">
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
        disabled={Boolean(preview.error)}
        onclick={() => void saveCurrentDraft()}
      >
        {t("Lưu nháp")}
      </Button>
      <Button variant="primary" disabled={!title.trim() || Boolean(preview.error)} actionId="UI-010.apply" onclick={() => onApply({ title: title.trim(), markdown, keywords })}>
        {t("Lưu áp dụng")}
      </Button>
    </div>
  </header>

  <div class="ed__body">
    <Input label={t("Tiêu đề")} required bind:value={title} actionId="UI-010.title" />
    {#if preview.error}
      <p class="t-body-sm t-text-muted" role="status">{t(preview.error)}</p>
    {/if}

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
            aria-label={t("Nội dung / Markdown")}
            value={markdown}
            onbeforeinput={(event) => {
              if (event.inputType === 'historyUndo' || event.inputType === 'historyRedo') {
                event.preventDefault();
                applyMarkdownAction(event.inputType === 'historyUndo' ? 'undo' : 'redo');
                return;
              }
              beforeEdit = snapshot();
              inputKind = event.inputType;
            }}
            oninput={(event) => {
              const value = event.currentTarget.value;
              if (value === markdown) return;
              const prev = beforeEdit ?? { text: markdown, start: markdown.length, end: markdown.length };
              const now = Date.now();
              const continuous = ['insertText', 'deleteContentBackward', 'deleteContentForward', ''].includes(inputKind)
                && lastEditAt > 0 && now - lastEditAt <= 500 && prev.start === prev.end && prev.start === expectedCaret;
              if (composing ? !compositionRecorded : !continuous) pushHistory(prev);
              if (composing) compositionRecorded = true;
              markdown = value;
              expectedCaret = event.currentTarget.selectionStart;
              lastEditAt = now;
              beforeEdit = null;
            }}
            onkeydown={(event) => {
              if (event.isComposing || composing) return;
              if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'z') {
                event.preventDefault(); event.stopPropagation();
                applyMarkdownAction(event.shiftKey ? 'redo' : 'undo');
              } else if (event.key.startsWith('Arrow') || ['Home','End','PageUp','PageDown'].includes(event.key)) lastEditAt = 0;
            }}
            onpointerdown={() => { lastEditAt = 0; }}
            onblur={() => { lastEditAt = 0; }}
            oncompositionstart={() => { composing = true; compositionRecorded = false; lastEditAt = 0; }}
            oncompositionend={() => { composing = false; lastEditAt = 0; }}
            rows={12}
          ></textarea>
          <div>
            <Button variant="secondary" size="sm" actionId="UI-010.add-source-ref" onclick={onOpenSourceRef}>
              {t("+ Tham chiếu nguồn")}
            </Button>
            {#if sourceRefs.length}
              <ul class="t-caption">
                {#each sourceRefs as ref}
                  <li>
                    {sourceDocuments.find((source) => source.id === ref.source_version_id)?.filename ?? t("Tài liệu nguồn đã gỡ")}
                    · {ref.locator.kind === 'pdf_page' ? `${t("Trang")} ${ref.locator.page}`
                      : ref.locator.kind === 'text_block' ? ref.locator.block_id : ref.locator.pointer || '/'}
                    {#if ref.quote}<q>{ref.quote}</q>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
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
            {#if preview.slide}<SlideTemplateRenderer payload={preview.slide} compact />{/if}
          {:else}
            <div class="ed__src-embed">
              <SourceViewer {sourceVersionId} filename={sourceFilename} {onOpenExternal} onClose={() => (rightPane = 'preview')} />
            </div>
          {/if}
        </section>
      {:else if compactPane === 'preview'}
        <section class="k-card ed__pane">
          {#if preview.slide}<SlideTemplateRenderer payload={preview.slide} compact />{/if}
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
