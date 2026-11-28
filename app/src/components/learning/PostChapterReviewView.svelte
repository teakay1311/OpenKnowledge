<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    chapterOrder?: number;
    flashcardCount?: number;
    flashcardAction?: "resume" | "scheduled" | "extra" | "unavailable";
    qaCount?: number;
    gameTypeCount?: number;
    onStartFlashcard?: () => void;
    onStartQa?: () => void;
    onStartGame?: () => void;
    onReplayContent?: () => void;
    onViewResults?: () => void;
    onNextChapter?: () => void;
  }

  let {
    chapterOrder = 1,
    flashcardCount = 12,
    flashcardAction,
    qaCount = 10,
    gameTypeCount = 3,
    onStartFlashcard,
    onStartQa,
    onStartGame,
    onReplayContent,
    onViewResults,
    onNextChapter,
  }: Props = $props();
</script>

<div class="post-ch" data-testid="post-chapter-review">
  <header class="post-ch__head">
    <div class="post-ch__badge" aria-hidden="true">
      <Icon name="check" size={18} />
    </div>
    <div>
      <h1 class="t-page-title">Đã học xong nội dung chương {chapterOrder}</h1>
      <p class="t-body-sm t-text-muted">Các hình thức ôn luyện đã được mở khóa.</p>
    </div>
  </header>

  <div class="k-card post-ch__list">
    <div class="post-ch__row">
      <div class="post-ch__row-info">
        <div class="post-ch__row-title">Flashcard</div>
        <div class="t-caption t-text-muted">{flashcardCount} thẻ ghi nhớ · {flashcardAction === 'resume' ? 'Đang ôn' : flashcardAction === 'extra' ? 'Đã có lịch' : flashcardAction === 'unavailable' ? 'Chưa khả dụng' : 'Chưa luyện'}</div>
      </div>
      <Button variant="primary" size="sm" disabled={flashcardCount <= 0 || flashcardAction === 'unavailable'} onclick={onStartFlashcard}>{flashcardAction === 'resume' ? 'Tiếp tục' : flashcardAction === 'extra' ? 'Ôn lại' : 'Bắt đầu'}</Button>
    </div>

    <div class="post-ch__row post-ch__row--bordered">
      <div class="post-ch__row-info">
        <div class="post-ch__row-title">Q&amp;A</div>
        <div class="t-caption t-text-muted">{qaCount} câu hỏi · {qaCount > 0 ? 'Sẵn sàng luyện' : 'Chưa có câu hỏi'}</div>
      </div>
      <Button variant="secondary" size="sm" disabled={qaCount <= 0} onclick={onStartQa}>Bắt đầu</Button>
    </div>

    <div class="post-ch__row post-ch__row--bordered">
      <div class="post-ch__row-info">
        <div class="post-ch__row-title">Mini Game</div>
        <div class="t-caption t-text-muted">{gameTypeCount} loại game phù hợp · {gameTypeCount > 0 ? 'Sẵn sàng luyện' : 'Chưa có game'}</div>
      </div>
      <Button variant="secondary" size="sm" disabled={gameTypeCount <= 0} onclick={onStartGame}>Chọn game</Button>
    </div>
  </div>

  <footer class="post-ch__footer">
    <div class="post-ch__footer-left">
      <Button variant="ghost" onclick={onReplayContent}>Học lại nội dung</Button>
      <Button variant="ghost" onclick={onViewResults}>Xem kết quả</Button>
    </div>
    <Button variant="primary" onclick={onNextChapter}>
      Sang chương tiếp theo
      <Icon name="arrow-right" size={16} />
    </Button>
  </footer>
</div>

<style>
  .post-ch {
    width: 100%;
    max-width: 720px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding-top: 12px;
  }

  .post-ch__head {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .post-ch__head h1 {
    margin: 0 0 4px;
  }

  .post-ch__head p {
    margin: 0;
  }

  .post-ch__badge {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    background: var(--success-soft);
    color: var(--success);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .post-ch__list {
    padding: 0;
    overflow: hidden;
  }

  .post-ch__row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 16px 20px;
  }

  .post-ch__row--bordered {
    border-top: 1px solid var(--border);
  }

  .post-ch__row-title {
    font-size: var(--text-card-title);
    font-weight: 600;
    color: var(--text);
    margin-bottom: 2px;
  }

  .post-ch__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding-top: 6px;
  }

  .post-ch__footer-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
