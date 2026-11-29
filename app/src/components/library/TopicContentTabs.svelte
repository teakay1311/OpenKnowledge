<script lang="ts">
  import { tick } from 'svelte';
  import { translateUi, normalizeSearchText } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);
  import Button from '../primitives/Button.svelte';
  import Select from '../primitives/Select.svelte';
  import Input from '../primitives/Input.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import SlideTemplateRenderer from '../templates/SlideTemplateRenderer.svelte';
  import type { GameTemplateId, SlidePayload, SlideTemplateId, TopicItem } from '../../lib/types/domain';

  export type ContentTabKey = 'slides' | 'flashcards' | 'qa' | 'games';

  interface Props {
    tab: ContentTabKey;
    topic: TopicItem;
    selectedEntityId?: string | null;
    selectedEntityLabel?: string;
    advanced?: boolean;
    onStartStudy: () => void;
    onStartPractice?: (kind: 'slide' | 'flashcard' | 'qa' | 'game', gameType?: GameTemplateId) => void;
    onOpenPopup: (popId: string, targetEntityId?: string | null) => void;
    onEditSlide?: (slideId: string) => void;
    onAddSlide?: (lessonId?: string) => void;
  }

  let { tab, topic, selectedEntityId = null, selectedEntityLabel = '', advanced = false, onStartStudy, onStartPractice, onOpenPopup, onEditSlide, onAddSlide }: Props = $props();

  let contentEl: HTMLElement | undefined = $state();
  let lastSearchSelection = '';
  $effect(() => {
    const key=`${topic.id}:${selectedEntityId ?? ''}:${tab}`;
    if(key===lastSearchSelection)return;
    lastSearchSelection=key;
    if(!selectedEntityId)return;
    chapterFilter='all';typeFilter='all';search='';previewCardId=null;
    const target=selectedEntityId;
    void tick().then(()=> {
      if(target!==selectedEntityId)return;
      const element=Array.from(contentEl?.querySelectorAll<HTMLElement>('[data-search-entity-id]') ?? []).find(el=>el.dataset.searchEntityId===target);
      element?.focus({preventScroll:true});element?.scrollIntoView?.({block:'nearest'});
    });
  });

  let selectedSlideIdx = $state(0);
  let chapterFilter = $state('all');
  let typeFilter = $state('all');
  let search = $state('');
  let previewCardId = $state<string | null>(null);
  let lastTab: ContentTabKey | null = null;

  $effect(() => {
    if (lastTab !== null && tab !== lastTab) {
      typeFilter = 'all';
      search = '';
      previewCardId = null;
    }
    lastTab = tab;
  });

  $effect(() => {
    if (chapterFilter !== 'all' && !topic.chapters.some((c) => c.id === chapterFilter)) {
      chapterFilter = 'all';
    }
  });

  const chapterOptions = $derived([
    { value: 'all', label: t("Tất cả chương") },
    ...topic.chapters.map((c) => ({ value: c.id, label: c.title })),
  ]);

  const realSlides = $derived.by(() => {
    const list: { id: string; lessonId: string; order: number; title: string; templateId: SlideTemplateId; payload: SlidePayload }[] = [];
    let ord = 1;
    for (const ch of topic.chapters) {
      if (chapterFilter !== 'all' && ch.id !== chapterFilter) continue;
      for (const les of ch.lessons) {
        for (const sl of les.slides) {
          list.push({
            id: sl.id,
            lessonId: les.id,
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

  const sampleSlides = $derived(realSlides);

  const activeSlide = $derived(sampleSlides[selectedSlideIdx] ?? null);

  $effect(() => {
    if (selectedSlideIdx > sampleSlides.length - 1) selectedSlideIdx = 0;
  });

  const anyChapterUnlocked = $derived(
    topic.chapters.length === 0 || topic.chapters.some((c) => c.practiceUnlocked),
  );

  function isChapterUnlocked(chapterId?: string | null, lessonTitle?: string): boolean {
    if (topic.chapters.length === 0) return true;
    if (chapterId) {
      const ch = topic.chapters.find((c) => c.id === chapterId);
      if (ch) return ch.practiceUnlocked;
    }
    if (lessonTitle) {
      const ch = topic.chapters.find((c) => c.lessons.some((l) => l.title === lessonTitle));
      if (ch) return ch.practiceUnlocked;
    }
    return anyChapterUnlocked;
  }

  const filteredFlashcards = $derived(
    topic.flashcards.filter((fc) => {
      if (typeFilter !== 'all' && fc.templateId !== typeFilter) return false;
      if (search.trim()) {
        const q = normalizeSearchText(search);
        return normalizeSearchText(fc.frontPrompt).includes(q) || normalizeSearchText(fc.backAnswer).includes(q);
      }
      return true;
    }),
  );

  const filteredQuestions = $derived(
    topic.questions.filter((qItem) => {
      if (typeFilter !== 'all' && qItem.templateId !== typeFilter) return false;
      if (search.trim()) {
        return normalizeSearchText(qItem.question).includes(normalizeSearchText(search));
      }
      return true;
    }),
  );

  const gameRows = $derived.by(() => {
    const allGames = topic.games ?? [];
    const games =
      chapterFilter === 'all'
        ? allGames
        : allGames.filter((g) => !g.chapterId || g.chapterId === chapterFilter);
    if (games.length > 0) {
      const c1 = games.filter((g) => g.templateId === 'G-T01').length;
      const c2 = games.filter((g) => g.templateId === 'G-T02').length;
      const c3 = games.filter((g) => g.templateId === 'G-T03').length;
      const c4 = games.filter((g) => g.templateId === 'G-T04').length;
      return [
        { id: 'G-T01' as GameTemplateId, matches: games.filter((g) => g.templateId === 'G-T01'), entityId: games.find((g) => g.templateId === 'G-T01')?.entityId ?? null, name: t("Ghép cặp"), count: c1 > 0 ? t(`${c1} bộ khả dụng`) : t("Chưa có bộ ghép cặp"), status: c1 > 0 ? t("Khả dụng") : t("Thiếu dữ liệu"), playable: c1 > 0 },
        { id: 'G-T02' as GameTemplateId, matches: games.filter((g) => g.templateId === 'G-T02'), entityId: games.find((g) => g.templateId === 'G-T02')?.entityId ?? null, name: t("Sắp xếp quy trình"), count: c2 > 0 ? t(`${c2} bộ trình tự`) : t("Chưa có bộ sắp xếp"), status: c2 > 0 ? t("Khả dụng") : t("Thiếu dữ liệu"), playable: c2 > 0 },
        { id: 'G-T03' as GameTemplateId, matches: games.filter((g) => g.templateId === 'G-T03'), entityId: games.find((g) => g.templateId === 'G-T03')?.entityId ?? null, name: t("Tìm đáp án"), count: c3 > 0 ? t(`${c3} câu hỏi`) : t("Chưa có câu tìm đáp án"), status: c3 > 0 ? t("Khả dụng") : t("Thiếu dữ liệu"), playable: c3 > 0 },
        { id: 'G-T04' as GameTemplateId, matches: games.filter((g) => g.templateId === 'G-T04'), entityId: games.find((g) => g.templateId === 'G-T04')?.entityId ?? null, name: t("Hoàn thiện kiến thức"), count: c4 > 0 ? t(`${c4} câu hoàn thiện`) : t("Chưa đủ dữ liệu điền từ"), status: c4 > 0 ? t("Khả dụng") : t("Thiếu dữ liệu"), playable: c4 > 0 },
      ];
    }
    return [
      { id: 'G-T01' as GameTemplateId, matches: [], entityId: null, name: t("Ghép cặp"), count: t("Chưa có bộ ghép cặp"), status: t("Thiếu dữ liệu"), playable: false },
      { id: 'G-T02' as GameTemplateId, matches: [], entityId: null, name: t("Sắp xếp quy trình"), count: t("Chưa có bộ sắp xếp"), status: t("Thiếu dữ liệu"), playable: false },
      { id: 'G-T03' as GameTemplateId, matches: [], entityId: null, name: t("Tìm đáp án"), count: t("Chưa có câu tìm đáp án"), status: t("Thiếu dữ liệu"), playable: false },
      { id: 'G-T04' as GameTemplateId, matches: [], entityId: null, name: t("Hoàn thiện kiến thức"), count: t("Chưa đủ dữ liệu điền từ"), status: t("Thiếu dữ liệu"), playable: false },
    ];
  });
</script>

{#if tab === 'slides'}
  <section bind:this={contentEl} class="ct-wrap" data-ui-id="UI-011" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Select bind:value={chapterFilter} options={chapterOptions} compact />
        <span class="t-caption">{sampleSlides.length} {t("Slide hợp lệ")}</span>
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <Button variant="secondary" size="sm" actionId="UI-011.add" onclick={() => onAddSlide?.(sampleSlides[selectedSlideIdx]?.lessonId || undefined)}>{t("+ Thêm Slide")}</Button>
          <Button variant="secondary" size="sm" actionId="UI-011.template" disabled={!activeSlide} onclick={() => onOpenPopup('POP-13', activeSlide?.id ?? null)}>
            {t("Đổi template")}
          </Button>
          <Button variant="secondary" size="sm" actionId="UI-011.edit" disabled={!activeSlide} onclick={() => onEditSlide?.(activeSlide?.id ?? '')}>{t("Chỉnh sửa")}</Button>
        {:else}
          <Button variant="primary" size="sm" actionId="UI-011.study" onclick={() => (onStartPractice ? onStartPractice('slide') : onStartStudy())}>{t("Học bài →")}</Button>
        {/if}
      </div>
    </div>

    {#if activeSlide}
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
          <SlideTemplateRenderer payload={activeSlide.payload} compact />
        </div>
      </div>
    {:else}
      <div class="ct-empty">
        <p class="t-card-title">{t("Chưa có Slide")}</p>
        <p class="t-caption">{t("Thêm Slide đầu tiên để bắt đầu biên soạn nội dung bài học.")}</p>
      </div>
    {/if}
  </section>
{:else if tab === 'flashcards'}
  <section bind:this={contentEl} class="ct-wrap" data-ui-id="UI-012" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Input type="search" leadingIcon="search" placeholder={t("Tìm Flashcard…")} bind:value={search} />
        <Select
          bind:value={typeFilter}
          compact
          options={[
            { value: 'all', label: t("Tất cả loại") },
            { value: 'F-T01', label: t("Hỏi đáp") },
            { value: 'F-T02', label: t("Thuật ngữ") },
            { value: 'F-T03', label: t("Điền khuyết") },
          ]}
        />
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <StatusBadge label={t("Chế độ biên tập (không ghi FSRS)")} tone="info" />
          <Button variant="primary" size="sm" actionId="UI-012.add" onclick={() => onOpenPopup('POP-14')}>
            {t("+ Thêm Flashcard")}
          </Button>
        {:else}
          <Button variant="secondary" size="sm" actionId="UI-012.practice" onclick={() => (onStartPractice ? onStartPractice('flashcard') : onStartStudy())}>
            {t("Ôn Flashcard")}
          </Button>
        {/if}
      </div>
    </div>

    <div class="ct-list">
      {#each filteredFlashcards as fc (fc.id)}
        {@const unlocked = isChapterUnlocked(fc.chapterId, fc.lessonTitle)}
        <div class="ct-row" tabindex="-1" data-search-entity-id={fc.id} class:ct-row--selected={selectedEntityId === fc.id}>
          <div class="ct-row__main">
            <span class="ct-row__title">{fc.frontPrompt}</span>
            <span class="t-caption">
              {fc.lessonTitle} · {fc.templateId} · {advanced ? `${t("Đáp án:")} ${fc.backAnswer}` : unlocked ? t("Đáp án hiện khi ôn tập") : t("Đáp án ẩn khi chưa mở khóa chương")}
            </span>
          </div>
          <div class="ct-row__actions">
            {#if advanced}
              <Button variant="secondary" size="sm" actionId="UI-012.edit" onclick={() => onOpenPopup('POP-14', fc.id)}>
                {t("Chỉnh sửa")}
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                actionId="UI-012.preview"
                onclick={() => (previewCardId = previewCardId === fc.id ? null : fc.id)}
              >
                {previewCardId === fc.id ? t("Ẩn xem trước") : t("Xem metadata")}
              </Button>
            {/if}
          </div>
        </div>
        {#if previewCardId === fc.id && !advanced}
          <div class="ct-meta-note">
            <span class="t-caption">
              {unlocked
                ? t("Xem trước metadata trong Thư viện")
                : t("Mục ôn chưa mở khóa ở luồng học chính thức — chỉ hiển thị metadata")}{#if fc.source?.filename} {t("& nguồn tham chiếu (")}{fc.source.filename}{#if fc.source.locationLabel} · {fc.source.locationLabel}{/if}){/if}{t(". Không chấm điểm trong xem trước.")}
            </span>
          </div>
        {/if}
      {:else}
        <p class="ct-empty t-body-sm t-text-muted">{t('Chưa có Flashcard')}</p>
      {/each}
    </div>
  </section>
{:else if tab === 'qa'}
  <section bind:this={contentEl} class="ct-wrap" data-ui-id="UI-013" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Input type="search" leadingIcon="search" placeholder={t("Tìm câu hỏi Q&A…")} bind:value={search} />
        <Select
          bind:value={typeFilter}
          compact
          options={[
            { value: 'all', label: t("Tất cả dạng") },
            { value: 'Q-T01', label: t("Trắc nghiệm") },
            { value: 'Q-T02', label: t("Đúng / Sai") },
            { value: 'Q-T03', label: t("Tự luận") },
            { value: 'Q-T04', label: t("Điền từ") },
          ]}
        />
      </div>
      <div class="ct-bar__right">
        {#if advanced}
          <StatusBadge label={t("Biên tập Q&A (không tính điểm)")} tone="info" />
          <Button variant="primary" size="sm" actionId="UI-013.add" onclick={() => onOpenPopup('POP-15')}>
            {t("+ Thêm câu hỏi")}
          </Button>
        {:else}
          <Button variant="secondary" size="sm" actionId="UI-013.practice" onclick={() => (onStartPractice ? onStartPractice('qa') : onStartStudy())}>
            {t("Bắt đầu Q&A")}
          </Button>
        {/if}
      </div>
    </div>

    <div class="ct-list">
      {#each filteredQuestions as q (q.id)}
        {@const unlocked = isChapterUnlocked(q.chapterId, q.lessonTitle)}
        <div class="ct-row" tabindex="-1" data-search-entity-id={q.id} class:ct-row--selected={selectedEntityId === q.id}>
          <div class="ct-row__main">
            <span class="ct-row__title">{q.question}</span>
            <span class="t-caption">
              {q.lessonTitle} · {q.templateId}{#if q.source?.filename} {t("· Nguồn:")} {q.source.filename}{#if q.source.locationLabel} ({q.source.locationLabel}){/if}{/if}
            </span>
          </div>
          <div class="ct-row__actions">
            {#if advanced}
              <Button variant="secondary" size="sm" actionId="UI-013.edit" onclick={() => onOpenPopup('POP-15', q.id)}>
                {t("Chỉnh sửa")}
              </Button>
            {:else}
              <StatusBadge label={unlocked ? t("Sẵn sàng ôn") : t("Chưa mở khóa chương")} tone={unlocked ? 'success' : 'neutral'} />
            {/if}
          </div>
        </div>
      {:else}
        <p class="ct-empty t-body-sm t-text-muted">{t('Chưa có câu hỏi')}</p>
      {/each}
    </div>
  </section>
{:else}
  <section bind:this={contentEl} class="ct-wrap" data-ui-id="UI-014" data-state={advanced ? 'advanced' : 'default'}>
    <div class="ct-bar">
      <div class="ct-bar__left">
        <Select bind:value={chapterFilter} options={chapterOptions} compact />
        <span class="t-caption">{t("Dữ liệu tái sử dụng từ kiến thức & Q&A hợp lệ")}</span>
      </div>
      {#if advanced}
        <div class="ct-bar__right">
          <StatusBadge label={t("Quản lý bộ dữ liệu Mini Game")} tone="info" />
          <Button variant="primary" size="sm" actionId="UI-014.add" onclick={() => onOpenPopup('POP-16')}>
            {t("+ Thêm Mini Game")}
          </Button>
        </div>
      {/if}
    </div>

    <div class="ct-list">
      {#each gameRows as g (g.id)}
        {@const selected = Boolean(selectedEntityId && g.matches.some(round => round.entityId === selectedEntityId))}
        <div class="ct-row" tabindex="-1" data-search-entity-id={selected ? selectedEntityId : g.entityId} class:ct-row--selected={selected}>
          <div class="ct-row__main">
            <span class="ct-row__title">{g.name}</span>
            {#if selected}<span class="t-caption">{selectedEntityLabel}</span>{/if}
            <span class="t-caption">{g.count}</span>
          </div>
          <div class="ct-row__actions">
            <StatusBadge label={g.status} tone={g.playable ? 'success' : 'neutral'} subtle />
            {#if advanced}
              {#if g.matches.length > 1}
                {#each g.matches as round, rIdx (round.entityId ?? rIdx)}
                  <Button variant="secondary" size="sm" actionId="UI-014.edit" onclick={() => onOpenPopup('POP-16', round.entityId ?? null)}>
                    {t("Sửa vòng")} {rIdx + 1}
                  </Button>
                {/each}
              {:else}
                <Button
                  variant="secondary"
                  size="sm"
                  actionId="UI-014.edit"
                  onclick={() =>
                    onOpenPopup(
                      g.entityId
                        ? 'POP-16'
                        : g.id === 'G-T02'
                          ? 'POP-16-order'
                          : g.id === 'G-T03'
                            ? 'POP-16-find'
                            : g.id === 'G-T04'
                              ? 'POP-16-complete'
                              : 'POP-16',
                      g.entityId ?? null,
                    )}
                >
                  {t("Chỉnh sửa dữ liệu")}
                </Button>
              {/if}
            {:else}
              <Button
                variant="secondary"
                size="sm"
                disabled={!g.playable}
                actionId="UI-014.play"
                onclick={() => (onStartPractice ? onStartPractice('game', g.id) : onStartStudy())}
              >
                {g.playable ? t("Mở trong Học tập") : t("Không khả dụng")}
              </Button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </section>
{/if}

<style>
  .ct-row--selected { outline: 2px solid var(--accent, #a6533a); outline-offset: 2px; }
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

  @media (max-width: 900px) {
    .ct-slide-split {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .ct-empty {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 32px 24px;
    border: 1px dashed var(--border);
    border-radius: var(--radius-card);
    text-align: center;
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
    flex-wrap: wrap;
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
    flex: 1 1 220px;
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
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
    flex: 0 1 auto;
    max-width: 100%;
  }

  .ct-meta-note {
    padding: 10px 16px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
</style>
