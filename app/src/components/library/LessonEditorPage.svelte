<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Input from '../primitives/Input.svelte';
  import SegmentedControl from '../primitives/SegmentedControl.svelte';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import SourceViewer from './SourceViewer.svelte';
  import { TEMPLATE_SLIDE_SAMPLES } from '../../lib/fixtures/app.fixture';
  import type { LayoutMetrics } from '../../lib/stores/layout';

  export type EditorCompactPane = 'soan' | 'preview' | 'source';

  interface Props {
    chapterLabel?: string;
    initialTitle?: string;
    initialMarkdown?: string;
    initialKeywords?: string;
    sourceVersionId?: string | null;
    sourceFilename?: string;
    layout: LayoutMetrics;
    initialCompactPane?: EditorCompactPane;
    onBack: (dirty?: boolean) => void;
    onSaveDraft: (draft: { title: string; markdown: string; keywords: string }) => void;
    onApply: (draft: { title: string; markdown: string; keywords: string }) => void;
    onOpenSourceRef: () => void;
    onCompareVersion: () => void;
  }

  let {
    chapterLabel = 'Chương 1',
    initialTitle = 'Nguyên tắc viết Prompt',
    initialMarkdown = '## Nguyên tắc viết Prompt\n- Xác định mục tiêu cụ thể\n- Cung cấp đủ thông tin ngữ cảnh\n- Mô tả rõ kết quả mong muốn',
    initialKeywords = 'Prompt, Context, Output',
    sourceVersionId = null,
    sourceFilename = 'Prompt.pdf',
    layout,
    initialCompactPane = 'soan',
    onBack,
    onSaveDraft,
    onApply,
    onOpenSourceRef,
    onCompareVersion,
  }: Props = $props();

  let title = $state('');
  let markdown = $state('');
  let keywords = $state('');
  let rightPane = $state<'preview' | 'source'>('preview');
  let compactPane = $state<EditorCompactPane>('soan');

  $effect(() => {
    title = initialTitle;
    markdown = initialMarkdown;
    keywords = initialKeywords;
    compactPane = initialCompactPane;
  });

  const isDirty = $derived(
    title !== initialTitle || markdown !== initialMarkdown || keywords !== initialKeywords,
  );

  const liveSlide = $derived.by(() => {
    const bullets = markdown
      .split('\n')
      .map((l) => l.trim().replace(/^[-*•]\s+/, ''))
      .filter((l) => l.length > 0 && !l.startsWith('#'));
    if (bullets.length > 0) {
      return {
        ...TEMPLATE_SLIDE_SAMPLES['S-T03'],
        title: title || 'Nguyên tắc viết Prompt',
        points: bullets.map((text, idx) => ({ id: `pt-${idx}`, heading: `Ý ${idx + 1}`, body: text })),
      };
    }
    return {
      ...TEMPLATE_SLIDE_SAMPLES['S-T03'],
      title: title || 'Nguyên tắc viết Prompt',
    };
  });
</script>

<div class="ed" data-ui-id="UI-010">
  <header class="ed__header">
    <div class="ed__left">
      <button type="button" class="ed__back" data-action-id="UI-010.back" onclick={() => onBack(isDirty)}>
        ← Quay lại
      </button>
      <span class="ed__heading">Chỉnh sửa bài · {chapterLabel}</span>
    </div>
    <div class="ed__right">
      <Button
        variant="secondary"
        actionId="UI-010.save-draft"
        onclick={() => onSaveDraft({ title, markdown, keywords })}
      >
        Lưu nháp
      </Button>
      <Button variant="primary" actionId="UI-010.apply" onclick={() => onApply({ title, markdown, keywords })}>
        Lưu áp dụng
      </Button>
    </div>
  </header>

  <div class="ed__body">
    <Input label="Tiêu đề" bind:value={title} actionId="UI-010.title" />

    {#if !layout.editorTwoColumns}
      <SegmentedControl
        ariaLabel="Chế độ trình biên tập"
        bind:value={compactPane}
        options={[
          { value: 'soan', label: 'Soạn' },
          { value: 'preview', label: 'Xem trước' },
          { value: 'source', label: 'Nguồn' },
        ]}
      />
    {/if}

    <div class="ed__split" class:ed__split--single={!layout.editorTwoColumns}>
      {#if layout.editorTwoColumns || compactPane === 'soan'}
        <section class="k-card ed__pane">
          <div class="ed__pane-head">Nội dung / Markdown</div>
          <div class="ed__toolbar" aria-label="Công cụ định dạng">
            <button type="button" class="ed__tb-btn">B</button>
            <button type="button" class="ed__tb-btn">I</button>
            <button type="button" class="ed__tb-btn">H</button>
            <button type="button" class="ed__tb-btn">List</button>
            <button type="button" class="ed__tb-btn">Code</button>
            <button type="button" class="ed__tb-btn">Table</button>
            <button type="button" class="ed__tb-btn">↶</button>
            <button type="button" class="ed__tb-btn">↷</button>
          </div>
          <textarea class="ed__textarea" bind:value={markdown} rows={12}></textarea>
          <div>
            <Button variant="secondary" size="sm" actionId="UI-010.add-source-ref" onclick={onOpenSourceRef}>
              + Tham chiếu nguồn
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
              Xem trước
            </button>
            <button
              type="button"
              class="ed__tab"
              class:ed__tab--active={rightPane === 'source'}
              onclick={() => (rightPane = 'source')}
            >
              Nguồn
            </button>
          </div>
          {#if rightPane === 'preview'}
            <SlideTemplateRenderer payload={liveSlide} compact />
          {:else}
            <div class="ed__src-embed">
              <SourceViewer {sourceVersionId} filename={sourceFilename} onClose={() => (rightPane = 'preview')} />
            </div>
          {/if}
        </section>
      {:else if compactPane === 'preview'}
        <section class="k-card ed__pane">
          <SlideTemplateRenderer payload={liveSlide} compact />
        </section>
      {:else if compactPane === 'source'}
        <section class="k-card ed__pane ed__pane--flush">
          <SourceViewer {sourceVersionId} filename={sourceFilename} onClose={() => (compactPane = 'soan')} />
        </section>
      {/if}
    </div>

    <div class="ed__bottom">
      <div class="ed__keywords">
        <Input label="Từ khóa / ghi chú" bind:value={keywords} />
      </div>
      <Button variant="secondary" actionId="UI-010.compare" onclick={onCompareVersion}>
        So sánh phiên bản
      </Button>
    </div>
  </div>
</div>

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
</style>
