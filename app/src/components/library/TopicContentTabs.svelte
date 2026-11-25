<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Input from '../primitives/Input.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import { TEMPLATE_SLIDE_SAMPLES } from '../../lib/fixtures/app.fixture';
  import type { SlidePayload, SlideTemplateId, TopicItem } from '../../lib/types/domain';

  export type ContentTabKey = 'slides' | 'flashcards' | 'qa' | 'games';

  interface Props {
    tab: ContentTabKey;
    topic: TopicItem;
    advanced?: boolean;
    onStartStudy: () => void;
    onOpenPopup: (popId: string) => void;
    onOpenEditor?: () => void;
  }

  let { tab, topic, advanced = false, onStartStudy, onOpenPopup, onOpenEditor }: Props = $props();

  let selectedSlideIdx = $state(0);
  let chapterFilter = $state('all');
  let typeFilter = $state('all');
  let search = $state('');
  let previewCardId = $state<string | null>(null);

  const chapterOptions = $derived([
    { value: 'all', label: 'Tất cả chương' },
    ...topic.chapters.map((c) => ({ value: c.id, label: c.title })),
  ]);

  const realSlides = $derived.by(() => {
    const list: { id: string; order: number; title: string; templateId: SlideTemplateId; payload: SlidePayload }[] = [];
    let ord = 1;
    for (const ch of topic.chapters) {
      if (chapterFilter !== 'all' && ch.id !== chapterFilter) continue;
      for (const les of ch.lessons) {
        for (const sl of les.slides) {
          list.push({
            id: sl.id,
            order: ord++,
            title: sl.title,
            templateId: sl.templateId,
            payload: sl.payload,
          });
        }
      }
    }
    return list;
  });

  const sampleSlides = $derived(
    realSlides.length > 0
      ? realSlides
      : [
          { id: 'sl-1', order: 1, title: 'Tổng quan Prompt', templateId: 'S-T01' as const, payload: TEMPLATE_SLIDE_SAMPLES['S-T01'] },
          { id: 'sl-2', order: 2, title: 'Context là gì?', templateId: 'S-T02' as const, payload: TEMPLATE_SLIDE_SAMPLES['S-T02'] },
          { id: 'sl-3', order: 3, title: 'Nguyên tắc viết Prompt', templateId: 'S-T03' as const, payload: TEMPLATE_SLIDE_SAMPLES['S-T03'] },
          { id: 'sl-4', order: 4, title: 'Zero-shot và Few-shot', templateId: 'S-T04' as const, payload: TEMPLATE_SLIDE_SAMPLES['S-T04'] },
        ],
  );

  const activeSlidePayload = $derived(
    sampleSlides[selectedSlideIdx]?.payload ?? TEMPLATE_SLIDE_SAMPLES['S-T03'],
  );

  const filteredFlashcards = $derived(
    topic.flashcards.filter((fc) => {
      if (typeFilter !== 'all' && fc.templateId !== typeFilter) return false;
      if (search.trim()) {
        const q = search.trim().toLowerCase();
        return fc.frontPrompt.toLowerCase().includes(q) || fc.backAnswer.toLowerCase().includes(q);
      }
      return true;
    }),
  );

  const filteredQuestions = $derived(
    topic.questions.filter((qItem) => {
      if (typeFilter !== 'all' && qItem.templateId !== typeFilter) return false;
      if (search.trim()) {
        return qItem.question.toLowerCase().includes(search.trim().toLowerCase());
      }
      return true;
    }),
  );

  const gameRows = $derived.by(() => {
    const games = topic.games ?? [];
    if (games.length > 0) {
      const c1 = games.filter((g) => g.templateId === 'G-T01').length;
      const c2 = games.filter((g) => g.templateId === 'G-T02').length;
      const c3 = games.filter((g) => g.templateId === 'G-T03').length;
      const c4 = games.filter((g) => g.templateId === 'G-T04').length;
      return [
        { id: 'G-T01', name: 'Ghép cặp', count: c1 > 0 ? `${c1} bộ khả dụng` : 'Chưa có bộ ghép cặp', status: c1 > 0 ? 'Khả dụng' : 'Thiếu dữ liệu', playable: c1 > 0 },
        { id: 'G-T02', name: 'Sắp xếp quy trình', count: c2 > 0 ? `${c2} bộ trình tự` : 'Chưa có bộ sắp xếp', status: c2 > 0 ? 'Khả dụng' : 'Thiếu dữ liệu', playable: c2 > 0 },
        { id: 'G-T03', name: 'Tìm đáp án', count: c3 > 0 ? `${c3} câu hỏi` : 'Chưa có câu tìm đáp án', status: c3 > 0 ? 'Khả dụng' : 'Thiếu dữ liệu', playable: c3 > 0 },
        { id: 'G-T04', name: 'Hoàn thiện kiến thức', count: c4 > 0 ? `${c4} câu hoàn thiện` : 'Chưa đủ dữ liệu điền từ', status: c4 > 0 ? 'Khả dụng' : 'Thiếu dữ liệu', playable: c4 > 0 },
      ];
    }
    return [
      { id: 'G-T01', name: 'Ghép cặp', count: '3 bộ · 12 cặp', status: 'Khả dụng', playable: true },
      { id: 'G-T02', name: 'Sắp xếp quy trình', count: '2 bộ · 6 bước', status: 'Khả dụng', playable: true },
      { id: 'G-T03', name: 'Tìm đáp án', count: '10 câu liên kết Q&A', status: 'Khả dụng', playable: true },
      { id: 'G-T04', name: 'Hoàn thiện kiến thức', count: 'Chưa đủ dữ liệu điền từ', status: 'Thiếu dữ liệu', playable: false },
    ];
  });
</script>

{#if tab === 'slides'}
  <section class="ct-wrap" data-ui-id="UI-011" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Select bind:value={chapterFilter} options={chapterOptions} compact />
        <span class="t-caption">{sampleSlides.length} Slide hợp lệ</span>
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <Button variant="secondary" size="sm" actionId="UI-011.add" onclick={onOpenEditor}>+ Thêm Slide</Button>
          <Button variant="secondary" size="sm" actionId="UI-011.template" onclick={() => onOpenPopup('POP-13')}>
            Đổi template
          </Button>
          <Button variant="secondary" size="sm" actionId="UI-011.edit" onclick={onOpenEditor}>Chỉnh sửa</Button>
        {:else}
          <Button variant="primary" size="sm" actionId="UI-011.study" onclick={onStartStudy}>Học bài →</Button>
        {/if}
      </div>
    </div>

    <div class="ct-slide-split">
      <div class="ct-thumbs">
        {#each sampleSlides as sl, idx (sl.id)}
          <button
            type="button"
            class="ct-thumb"
            class:ct-thumb--active={idx === selectedSlideIdx}
            onclick={() => (selectedSlideIdx = idx)}
          >
            <span class="ct-thumb__num">{sl.order}</span>
            <div class="ct-thumb__meta">
              <span class="ct-thumb__title">{sl.title}</span>
              <span class="t-caption">{sl.templateId}</span>
            </div>
          </button>
        {/each}
      </div>
      <div class="ct-preview">
        <SlideTemplateRenderer payload={activeSlidePayload} compact />
      </div>
    </div>
  </section>
{:else if tab === 'flashcards'}
  <section class="ct-wrap" data-ui-id="UI-012" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Input type="search" leadingIcon="search" placeholder="Tìm Flashcard…" bind:value={search} />
        <Select
          bind:value={typeFilter}
          compact
          options={[
            { value: 'all', label: 'Tất cả loại' },
            { value: 'F-T01', label: 'Hỏi đáp' },
            { value: 'F-T02', label: 'Thuật ngữ' },
            { value: 'F-T03', label: 'Điền khuyết' },
          ]}
        />
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <StatusBadge label="Chế độ biên tập (không ghi FSRS)" tone="info" />
          <Button variant="primary" size="sm" actionId="UI-012.add" onclick={() => onOpenPopup('POP-14')}>
            + Thêm Flashcard
          </Button>
        {:else}
          <Button variant="secondary" size="sm" actionId="UI-012.practice" onclick={onStartStudy}>
            Ôn Flashcard
          </Button>
        {/if}
      </div>
    </div>

    <div class="ct-list">
      {#each filteredFlashcards as fc (fc.id)}
        <div class="ct-row">
          <div class="ct-row__main">
            <span class="ct-row__title">{fc.frontPrompt}</span>
            <span class="t-caption">
              {fc.lessonTitle} · {fc.templateId} · {advanced ? `Đáp án: ${fc.backAnswer}` : 'Đáp án ẩn khi chưa mở khóa chương'}
            </span>
          </div>
          <div class="ct-row__actions">
            {#if advanced}
              <Button variant="secondary" size="sm" actionId="UI-012.edit" onclick={() => onOpenPopup('POP-14')}>
                Chỉnh sửa
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                actionId="UI-012.preview"
                onclick={() => (previewCardId = previewCardId === fc.id ? null : fc.id)}
              >
                {previewCardId === fc.id ? 'Ẩn xem trước' : 'Xem metadata'}
              </Button>
            {/if}
          </div>
        </div>
        {#if previewCardId === fc.id && !advanced}
          <div class="ct-meta-note">
            <span class="t-caption">
              Mục ôn chưa mở khóa ở luồng học chính thức — chỉ hiển thị metadata & nguồn tham chiếu ({fc.source?.filename} · {fc.source?.locationLabel}). Không chấm điểm trong xem trước.
            </span>
          </div>
        {/if}
      {/each}
    </div>
  </section>
{:else if tab === 'qa'}
  <section class="ct-wrap" data-ui-id="UI-013" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Input type="search" leadingIcon="search" placeholder="Tìm câu hỏi Q&A…" bind:value={search} />
        <Select
          bind:value={typeFilter}
          compact
          options={[
            { value: 'all', label: 'Tất cả dạng' },
            { value: 'Q-T01', label: 'Trắc nghiệm' },
            { value: 'Q-T02', label: 'Đúng / Sai' },
            { value: 'Q-T03', label: 'Tự luận' },
            { value: 'Q-T04', label: 'Điền từ' },
          ]}
        />
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <StatusBadge label="Biên tập Q&A (không tính điểm)" tone="info" />
          <Button variant="primary" size="sm" actionId="UI-013.add" onclick={() => onOpenPopup('POP-15')}>
            + Thêm câu hỏi
          </Button>
        {:else}
          <Button variant="secondary" size="sm" actionId="UI-013.practice" onclick={onStartStudy}>
            Bắt đầu Q&A
          </Button>
        {/if}
      </div>
    </div>

    <div class="ct-list">
      {#each filteredQuestions as q (q.id)}
        <div class="ct-row">
          <div class="ct-row__main">
            <span class="ct-row__title">{q.question}</span>
            <span class="t-caption">
              {q.lessonTitle} · {q.templateId} · Nguồn: {q.source?.filename} ({q.source?.locationLabel})
            </span>
          </div>
          <div class="ct-row__actions">
            {#if advanced}
              <Button variant="secondary" size="sm" actionId="UI-013.edit" onclick={() => onOpenPopup('POP-15')}>
                Chỉnh sửa
              </Button>
            {:else}
              <StatusBadge label="Chưa mở khóa chương" tone="neutral" />
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </section>
{:else}
  <section class="ct-wrap" data-ui-id="UI-014" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Select bind:value={chapterFilter} options={chapterOptions} compact />
        <span class="t-caption">Dữ liệu tái sử dụng từ kiến thức & Q&A hợp lệ</span>
      </div>
      {#if advanced}
        <StatusBadge label="Quản lý bộ dữ liệu Mini Game" tone="info" />
      {/if}
    </div>

    <div class="ct-list">
      {#each gameRows as g (g.id)}
        <div class="ct-row">
          <div class="ct-row__main">
            <span class="ct-row__title">{g.name}</span>
            <span class="t-caption">{g.count}</span>
          </div>
          <div class="ct-row__actions">
            <StatusBadge label={g.status} tone={g.playable ? 'success' : 'neutral'} subtle />
            {#if advanced}
              <Button variant="secondary" size="sm" actionId="UI-014.edit" onclick={() => onOpenPopup('POP-16')}>
                Chỉnh sửa dữ liệu
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                disabled={!g.playable}
                actionId="UI-014.play"
                onclick={onStartStudy}
              >
                {g.playable ? 'Mở trong Học tập' : 'Không khả dụng'}
              </Button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .ct-wrap {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .ct-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
  }

  .ct-bar__left,
  .ct-bar__right {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .ct-slide-split {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }

  .ct-thumbs {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ct-thumb {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    text-align: left;
  }

  .ct-thumb--active {
    background: var(--active);
    border-color: var(--accent);
  }

  .ct-thumb__num {
    width: 24px;
    height: 24px;
    border-radius: 6px;
    background: var(--track);
    color: var(--text);
    font-size: var(--text-caption);
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .ct-thumb__meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .ct-thumb__title {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ct-list {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    overflow: hidden;
  }

  .ct-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    min-height: 64px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
  }

  .ct-row:last-child {
    border-bottom: none;
  }

  .ct-row__main {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .ct-row__title {
    font-size: var(--text-body);
    font-weight: 600;
    color: var(--text);
  }

  .ct-row__actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .ct-meta-note {
    padding: 10px 16px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
</style>
