<script lang="ts">
  import type { TopicItem } from '../../lib/types/domain';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import SidePanel from '../primitives/SidePanel.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';

  export type ResultSessionVariant = 'slide' | 'flash' | 'qa' | 'game' | 'partial';

  interface Props {
    view: 'result-session' | 'result-progress' | 'total-review';
    variant?: ResultSessionVariant;
    topic?: TopicItem;
    detailOpen?: boolean;
    onPrimaryAction?: () => void;
    onSecondaryAction?: () => void;
    onUndoLastCard?: () => void;
    onToggleDetail?: (open: boolean) => void;
    onBackToLearning?: () => void;
    onStartPractice?: (kind: 'flashcard' | 'qa' | 'game') => void;
  }

  let {
    view,
    variant = 'qa',
    topic,
    detailOpen = false,
    onPrimaryAction,
    onSecondaryAction,
    onUndoLastCard,
    onToggleDetail,
    onBackToLearning,
    onStartPractice,
  }: Props = $props();

  let detailFilter = $state<'all' | 'correct' | 'wrong'>('all');

  const sessionMeta = $derived.by(() => {
    if (variant === 'slide') {
      return {
        title: 'Đã hoàn thành bài học',
        subtitle: `${topic?.title ?? 'AI & Prompt'} · Chương 1`,
        stats: [
          { value: '8/8', label: 'Slide đã xem' },
          { value: '6 phút', label: 'Thời gian học' },
          { value: '3/9', label: 'Tiến độ chủ đề' },
        ],
        primary: 'Học bài tiếp theo',
        secondary: 'Ôn lại kiến thức',
      };
    }
    if (variant === 'flash') {
      return {
        title: 'Hoàn thành phiên ghi nhớ',
        subtitle: `${topic?.title ?? 'AI & Prompt'} · Chương 1`,
        stats: [
          { value: '12', label: 'Thẻ đã đánh giá' },
          { value: '9', label: 'Tốt hoặc dễ' },
          { value: '3', label: 'Quên hoặc khó' },
        ],
        primary: 'Tiếp tục ôn tập',
        secondary: 'Xem thẻ cần luyện thêm',
      };
    }
    if (variant === 'game') {
      return {
        title: 'Hoàn thành trò chơi',
        subtitle: `${topic?.title ?? 'AI & Prompt'} · Chương 1`,
        stats: [
          { value: '5/5', label: 'Vòng đã chơi' },
          { value: '4/5', label: 'Đúng lần đầu' },
          { value: '1', label: 'Cần luyện lại' },
        ],
        primary: 'Chơi lại',
        secondary: 'Chọn trò chơi khác',
      };
    }
    if (variant === 'partial') {
      return {
        title: 'Kết quả phần đã học',
        subtitle: `${topic?.title ?? 'AI & Prompt'} · Chương 1`,
        stats: [
          { value: '6/10', label: 'Đã xử lý' },
          { value: '4/6', label: 'Đúng độc lập' },
          { value: '4', label: 'Chưa xử lý' },
        ],
        primary: 'Làm lại câu sai',
        secondary: 'Bắt đầu phiên mới',
      };
    }
    return {
      title: 'Hoàn thành kiểm tra kiến thức',
      subtitle: `${topic?.title ?? 'AI & Prompt'} · Chương 1`,
      stats: [
        { value: '8/10', label: 'Trả lời đúng' },
        { value: '80%', label: 'Độ chính xác' },
        { value: '2', label: 'Câu cần luyện lại' },
      ],
      primary: 'Làm lại câu sai',
      secondary: 'Bắt đầu phiên mới',
    };
  });

  const detailItems = [
    { id: 'q1', text: 'Prompt có chức năng gì?', correct: true },
    { id: 'q2', text: 'Few-shot Prompting là gì?', correct: false },
    { id: 'q3', text: 'Context là gì?', correct: true },
    { id: 'q4', text: 'Zero-shot sử dụng bao nhiêu ví dụ?', correct: false },
  ];

  const filteredDetails = $derived(
    detailItems.filter((item) => {
      if (detailFilter === 'correct') return item.correct;
      if (detailFilter === 'wrong') return !item.correct;
      return true;
    }),
  );
</script>

{#if view === 'result-session'}
  <div class="res-session" data-testid="result-session-view">
    <div class="res-session__icon" aria-hidden="true">
      <Icon name="check" size={24} />
    </div>
    <h1 class="k-page-title">{sessionMeta.title}</h1>
    <p class="k-body-sm k-text-muted">{sessionMeta.subtitle}</p>

    <div class="res-session__stats">
      {#each sessionMeta.stats as stat}
        <div class="k-card res-stat">
          <div class="res-stat__val k-tabular">{stat.value}</div>
          <div class="k-caption k-text-muted">{stat.label}</div>
        </div>
      {/each}
    </div>

    {#if variant === 'flash'}
      <div class="k-card res-undo-banner">
        <div>
          <div class="res-undo-banner__title">Hoàn tác lượt cuối</div>
          <div class="k-caption k-text-muted">Nếu còn hợp lệ</div>
        </div>
        <Button variant="secondary" size="sm" onclick={onUndoLastCard}>
          <Icon name="rotate-ccw" size={14} />
          Hoàn tác
        </Button>
      </div>
    {/if}

    <div class="res-session__actions">
      <Button variant="primary" onclick={onPrimaryAction}>{sessionMeta.primary}</Button>
      <Button variant="secondary" onclick={onSecondaryAction}>{sessionMeta.secondary}</Button>
    </div>

    <div class="res-session__links">
      <Button variant="ghost" size="sm" onclick={() => onToggleDetail?.(true)}>Xem chi tiết</Button>
      <Button variant="ghost" size="sm" onclick={onBackToLearning}>Quay về Học tập</Button>
    </div>
  </div>
{:else if view === 'result-progress'}
  <div class="res-progress" data-testid="result-progress-view">
    <header class="res-progress__head">
      <h1 class="k-page-title">Kết quả chương 1</h1>
      <p class="k-body-sm k-text-muted">{topic?.title ?? 'AI & Prompt'} · Kiến thức nền tảng</p>
    </header>

    <div class="res-progress__cards">
      <div class="k-card res-progress__kpi">
        <div class="k-caption k-text-muted">Tiếp nhận kiến thức</div>
        <div class="res-progress__kpi-val k-tabular">3/9 bài · 1/3 chương</div>
      </div>
      <div class="k-card res-progress__kpi">
        <div class="k-caption k-text-muted">Ôn luyện chương đã học</div>
        <div class="res-progress__kpi-val k-tabular">2/3 hình thức</div>
      </div>
    </div>

    <section class="k-card res-progress__table">
      <div class="res-progress__table-head">Kết quả</div>
      <div class="res-progress__row">
        <span>Bài học</span>
        <span class="k-body-sm k-text-secondary">3/3 bài hoàn thành</span>
      </div>
      <div class="res-progress__row">
        <span>Flashcard</span>
        <span class="k-body-sm k-text-secondary">12 thẻ đã đánh giá</span>
      </div>
      <div class="res-progress__row">
        <span>Q&amp;A</span>
        <span class="k-body-sm k-text-secondary">8/10 câu đúng độc lập</span>
      </div>
      <div class="res-progress__row">
        <span>Mini Game</span>
        <span class="k-body-sm k-text-muted">Chưa luyện</span>
      </div>
    </section>

    <footer class="res-progress__footer">
      <div class="res-progress__footer-left">
        <Button variant="ghost" onclick={onSecondaryAction}>Học lại</Button>
        <Button variant="ghost" onclick={() => onToggleDetail?.(true)}>Xem chi tiết</Button>
      </div>
      <div class="res-progress__footer-right">
        <Button variant="secondary" onclick={onBackToLearning}>Sang chương tiếp theo</Button>
        <Button variant="primary" onclick={() => onStartPractice?.('game')}>Tiếp tục Mini Game</Button>
      </div>
    </footer>
  </div>
{:else}
  <div class="total-review" data-testid="total-review-view">
    <header class="total-review__head">
      <h1 class="k-page-title">Tổng ôn {topic?.title ?? 'AI & Prompt'}</h1>
      <p class="k-body-sm k-text-muted">Phạm vi: 1/3 chương đã hoàn thành phần đọc</p>
    </header>

    <section class="total-review__section">
      <h2 class="k-section-title">Phạm vi kiến thức</h2>
      <div class="k-card total-review__list">
        <div class="total-review__row">
          <div class="total-review__ch">
            <span class="total-review__mark total-review__mark--done">✓</span>
            <span>Chương 1. Kiến thức nền tảng</span>
          </div>
          <StatusBadge tone="success" label="Được ôn" />
        </div>
        <div class="total-review__row total-review__row--bordered">
          <div class="total-review__ch k-text-muted">
            <span class="total-review__mark">○</span>
            <span>Chương 2. Kỹ thuật Prompt</span>
          </div>
          <span class="k-caption k-text-muted">Chưa học xong</span>
        </div>
        <div class="total-review__row total-review__row--bordered">
          <div class="total-review__ch k-text-muted">
            <span class="total-review__mark">○</span>
            <span>Chương 3. Ứng dụng thực tế</span>
          </div>
          <span class="k-caption k-text-muted">Chưa học xong</span>
        </div>
      </div>
    </section>

    <section class="total-review__section">
      <h2 class="k-section-title">Ôn luyện</h2>
      <div class="k-card total-review__list">
        <button type="button" class="total-review__action" onclick={() => onStartPractice?.('flashcard')}>
          <span>Ôn Flashcard</span>
          <span class="total-review__action-meta">12 thẻ <Icon name="chevron-right" size={14} /></span>
        </button>
        <button type="button" class="total-review__action total-review__row--bordered" onclick={() => onStartPractice?.('qa')}>
          <span>Kiểm tra tổng hợp</span>
          <span class="total-review__action-meta">10 câu <Icon name="chevron-right" size={14} /></span>
        </button>
        <button type="button" class="total-review__action total-review__row--bordered" onclick={() => onStartPractice?.('game')}>
          <span>Mini Game tổng hợp</span>
          <span class="total-review__action-meta">3 loại game <Icon name="chevron-right" size={14} /></span>
        </button>
      </div>
    </section>
  </div>
{/if}

{#if detailOpen}
  <SidePanel title="Chi tiết kết quả Q&A" width={640} onClose={() => onToggleDetail?.(false)}>
    <div class="res-detail" data-testid="result-detail-panel">
      <div class="res-detail__bar">
        <span class="k-body-sm k-text-secondary k-tabular">Tất cả 10 · Đúng 8 · Sai 2</span>
        <div class="res-detail__filters" role="group" aria-label="Bộ lọc kết quả">
          <Button variant={detailFilter === 'all' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'all'; }}>Tất cả</Button>
          <Button variant={detailFilter === 'correct' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'correct'; }}>Đúng</Button>
          <Button variant={detailFilter === 'wrong' ? 'secondary' : 'ghost'} size="sm" onclick={() => { detailFilter = 'wrong'; }}>Sai</Button>
        </div>
      </div>

      <div class="res-detail__list">
        {#each filteredDetails as item}
          <div class="res-detail__row">
            <div class="res-detail__q">
              <span class="res-detail__mark" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={!item.correct}>
                {item.correct ? '✓' : '×'}
              </span>
              <span>{item.text}</span>
            </div>
            <span class="k-caption" class:res-detail__mark--ok={item.correct} class:res-detail__mark--err={!item.correct}>
              {item.correct ? 'Đúng · Xem lại' : 'Sai · Xem lại'}
            </span>
          </div>
        {/each}
      </div>

      <footer class="res-detail__footer">
        <Button variant="secondary" onclick={() => onToggleDetail?.(false)}>Đóng</Button>
        <Button variant="primary" onclick={onPrimaryAction}>Làm lại các câu sai</Button>
      </footer>
    </div>
  </SidePanel>
{/if}

<style>
  .res-session {
    width: 100%;
    max-width: 680px;
    padding-top: 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 14px;
  }

  .res-session__icon {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--success-soft);
    color: var(--success);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .res-session h1,
  .res-session p {
    margin: 0;
  }

  .res-session__stats {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    margin: 8px 0;
  }

  .res-stat {
    padding: 18px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .res-stat__val {
    font-size: 26px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .res-undo-banner {
    width: 100%;
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    text-align: left;
  }

  .res-undo-banner__title {
    font-size: var(--font-body);
    font-weight: 500;
    color: var(--text-primary);
  }

  .res-session__actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 4px;
  }

  .res-session__links {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .res-progress,
  .total-review {
    width: 100%;
    max-width: 760px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .res-progress__head h1,
  .res-progress__head p,
  .total-review__head h1,
  .total-review__head p {
    margin: 0 0 4px;
  }

  .res-progress__cards {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }

  .res-progress__kpi {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .res-progress__kpi-val {
    font-size: var(--font-h2);
    font-weight: 600;
    color: var(--text-primary);
  }

  .res-progress__table {
    padding: 0;
    overflow: hidden;
  }

  .res-progress__table-head {
    padding: 12px 18px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
    background: var(--bg-subtle);
    border-bottom: 1px solid var(--border);
  }

  .res-progress__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 13px 18px;
    border-top: 1px solid var(--border);
    font-size: var(--font-body);
    color: var(--text-primary);
  }

  .res-progress__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .res-progress__footer-left,
  .res-progress__footer-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .total-review__section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .total-review__section h2 {
    margin: 0;
  }

  .total-review__list {
    padding: 0;
    overflow: hidden;
  }

  .total-review__row,
  .total-review__action {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
    font-size: var(--font-body);
    color: var(--text-primary);
  }

  .total-review__action {
    border: none;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-weight: 500;
  }

  .total-review__action:hover {
    background: var(--surface-hover);
  }

  .total-review__row--bordered {
    border-top: 1px solid var(--border);
  }

  .total-review__ch {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 500;
  }

  .total-review__mark {
    width: 16px;
    text-align: center;
  }

  .total-review__mark--done {
    color: var(--success);
  }

  .total-review__action-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
    font-size: 13px;
  }

  .res-detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .res-detail__bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .res-detail__filters {
    display: flex;
    gap: 4px;
  }

  .res-detail__list {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    overflow: hidden;
  }

  .res-detail__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    background: var(--surface);
    border-top: 1px solid var(--border);
  }

  .res-detail__row:first-child {
    border-top: none;
  }

  .res-detail__q {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--font-body);
    color: var(--text-primary);
  }

  .res-detail__mark--ok {
    color: var(--success);
    font-weight: 600;
  }

  .res-detail__mark--err {
    color: var(--error);
    font-weight: 600;
  }

  .res-detail__footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 8px;
  }
</style>
