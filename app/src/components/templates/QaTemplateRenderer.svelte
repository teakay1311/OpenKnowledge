<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import Textarea from '../primitives/Textarea.svelte';
  import Input from '../primitives/Input.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import type { QaItem } from '../../lib/types/domain';

  export type QaPhaseState =
    | 'before'
    | 'after-correct'
    | 'after-wrong'
    | 'self-compare'
    | 'skipped'
    | 'assisted'
    | 'empty-answer';

  interface Props {
    item: QaItem;
    phase?: QaPhaseState;
    selectedOptionId?: string | null;
    selectedBoolean?: boolean | null;
    freeText?: string;
    clozeAnswer?: string;
    selfRating?: 'correct' | 'partial' | 'wrong' | null;
    onSelectOption?: (id: string) => void;
    onSelectBoolean?: (val: boolean) => void;
    onFreeTextChange?: (val: string) => void;
    onClozeChange?: (val: string) => void;
    onCheck?: () => void;
    onSelfRate?: (level: 'correct' | 'partial' | 'wrong') => void;
    onPrev?: () => void;
    onSkip?: () => void;
    onNext?: () => void;
    onOpenSource?: () => void;
  }

  let {
    item,
    phase = 'before',
    selectedOptionId = null,
    selectedBoolean = null,
    freeText = '',
    clozeAnswer = '',
    selfRating = null,
    onSelectOption,
    onSelectBoolean,
    onFreeTextChange,
    onClozeChange,
    onCheck,
    onSelfRate,
    onPrev,
    onSkip,
    onNext,
    onOpenSource,
  }: Props = $props();

  const typeLabel = $derived.by(() => {
    if (item.templateId === 'Q-T01') return 'TRẮC NGHIỆM · CHỌN MỘT ĐÁP ÁN';
    if (item.templateId === 'Q-T02') return 'ĐÚNG / SAI';
    if (item.templateId === 'Q-T03') return 'TỰ LUẬN · TỰ ĐỐI CHIẾU';
    return 'ĐIỀN TỪ';
  });

  const isLockedAfterSubmit = $derived(
    phase === 'after-correct' || phase === 'after-wrong' || phase === 'self-compare',
  );

  const canCheck = $derived.by(() => {
    if (item.templateId === 'Q-T01') return selectedOptionId !== null;
    if (item.templateId === 'Q-T02') return selectedBoolean !== null;
    if (item.templateId === 'Q-T03') return freeText.trim().length > 0;
    return clozeAnswer.trim().length > 0;
  });
</script>

<div class="qa-wrap learning-canvas" data-template-id={item.templateId}>
  <div class="qa-meta-row">
    <span class="r-eyebrow">{typeLabel}</span>
    {#if phase === 'skipped'}
      <StatusBadge label="Đã bỏ qua · Có thể quay lại" tone="warning" icon="alert-triangle" />
    {:else if phase === 'assisted'}
      <StatusBadge label="Đã xem nguồn trợ giúp (không tính đúng độc lập)" tone="info" icon="info" />
    {/if}
  </div>

  <h2 class="r-question">{item.question}</h2>

  {#if item.templateId === 'Q-T01' && item.options}
    <div class="qa-options" role="radiogroup" aria-label={item.question}>
      {#each item.options as opt (opt.id)}
        {@const isSelected = selectedOptionId === opt.id}
        {@const isCorrectOpt = isLockedAfterSubmit && opt.id === item.correctOptionId}
        {@const isWrongSelected = isLockedAfterSubmit && isSelected && opt.id !== item.correctOptionId}
        <button
          type="button"
          role="radio"
          aria-checked={isSelected}
          disabled={isLockedAfterSubmit}
          class="qa-opt"
          class:qa-opt--selected={isSelected && !isLockedAfterSubmit}
          class:qa-opt--correct={isCorrectOpt}
          class:qa-opt--wrong={isWrongSelected}
          data-action-id="QA-01"
          data-entity-id={opt.id}
          onclick={() => onSelectOption?.(opt.id)}
        >
          <span class="qa-opt__dot" aria-hidden="true"></span>
          <span class="r-answer">{opt.letter}. {opt.text}</span>
        </button>
      {/each}
    </div>
  {:else if item.templateId === 'Q-T02'}
    <div class="qa-tf-grid" role="radiogroup" aria-label={item.question}>
      {#each [{ val: true, label: 'Đúng' }, { val: false, label: 'Sai' }] as choice (choice.label)}
        {@const isSel = selectedBoolean === choice.val}
        {@const isCorr = isLockedAfterSubmit && item.correctBoolean === choice.val}
        {@const isWr = isLockedAfterSubmit && isSel && item.correctBoolean !== choice.val}
        <button
          type="button"
          role="radio"
          aria-checked={isSel}
          disabled={isLockedAfterSubmit}
          class="qa-opt"
          class:qa-opt--selected={isSel && !isLockedAfterSubmit}
          class:qa-opt--correct={isCorr}
          class:qa-opt--wrong={isWr}
          data-action-id="QA-02"
          onclick={() => onSelectBoolean?.(choice.val)}
        >
          <span class="qa-opt__dot" aria-hidden="true"></span>
          <span class="r-answer">{choice.label}</span>
        </button>
      {/each}
    </div>
  {:else if item.templateId === 'Q-T03'}
    <Textarea
      label="Câu trả lời của bạn"
      placeholder="Nhập phần trình bày của bạn…"
      value={freeText}
      rows={5}
      disabled={isLockedAfterSubmit}
      actionId="QA-03"
      oninput={(v) => onFreeTextChange?.(v)}
    />
  {:else if item.templateId === 'Q-T04'}
    <div class="qa-cloze">
      <p class="r-body">{item.clozeSentence?.replace('{{blank:b1}}', '[ _____ ]')}</p>
      <Input
        label="Từ cần điền"
        placeholder="Nhập đáp án (giữ nguyên dấu tiếng Việt)…"
        value={clozeAnswer}
        disabled={isLockedAfterSubmit}
        actionId="QA-03"
        oninput={(v) => onClozeChange?.(v)}
      />
    </div>
  {/if}

  {#if phase === 'empty-answer'}
    <p class="qa-inline-warn" role="alert">
      Hãy chọn hoặc nhập câu trả lời trước khi kiểm tra đáp án.
    </p>
  {/if}

  {#if isLockedAfterSubmit}
    <div
      class="qa-feedback"
      class:qa-feedback--correct={phase === 'after-correct'}
      class:qa-feedback--wrong={phase === 'after-wrong'}
      class:qa-feedback--self={phase === 'self-compare'}
    >
      <div class="qa-feedback__head">
        {#if phase === 'after-correct'}
          <Icon name="check-circle" size={18} />
          <span>Chính xác</span>
        {:else if phase === 'after-wrong'}
          <Icon name="alert-circle" size={18} />
          <span>Chưa chính xác</span>
        {:else}
          <Icon name="info" size={18} />
          <span>Đối chiếu đáp án tham khảo (tự đánh giá riêng, không chấm AI)</span>
        {/if}
      </div>

      {#if item.referenceAnswer}
        <p class="r-answer"><strong>Đáp án tham khảo:</strong> {item.referenceAnswer}</p>
      {/if}
      {#if item.rubricCriteria && item.rubricCriteria.length > 0}
        <ul class="qa-rubric">
          {#each item.rubricCriteria as crit (crit)}
            <li>• {crit}</li>
          {/each}
        </ul>
      {/if}
      {#if item.explanation}
        <p class="r-answer">{item.explanation}</p>
      {/if}
      {#if item.source}
        <span class="r-source">Nguồn: {item.source.filename} · {item.source.locationLabel}</span>
      {/if}

      {#if item.templateId === 'Q-T03'}
        <div class="qa-self-row">
          <span class="t-caption">Tự đánh giá của bạn:</span>
          <div class="qa-self-btns">
            <Button
              variant="secondary"
              size="sm"
              visualState={selfRating === 'correct' ? 'success' : 'default'}
              actionId="QA-06"
              onclick={() => onSelfRate?.('correct')}
            >
              Đúng
            </Button>
            <Button
              variant="secondary"
              size="sm"
              visualState={selfRating === 'partial' ? 'selected' : 'default'}
              actionId="QA-06"
              onclick={() => onSelfRate?.('partial')}
            >
              Một phần
            </Button>
            <Button
              variant="secondary"
              size="sm"
              visualState={selfRating === 'wrong' ? 'error' : 'default'}
              actionId="QA-06"
              onclick={() => onSelfRate?.('wrong')}
            >
              Chưa đúng
            </Button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <div class="qa-actions">
    <div class="qa-actions__left">
      {#if onPrev}
        <Button variant="secondary" actionId="QA-08" onclick={onPrev}>Câu trước</Button>
      {/if}
      {#if isLockedAfterSubmit && onOpenSource}
        <Button variant="secondary" actionId="QA-11" onclick={onOpenSource}>Xem nguồn</Button>
      {:else if !isLockedAfterSubmit && onSkip}
        <Button variant="secondary" actionId="QA-09" onclick={onSkip}>Bỏ qua</Button>
      {/if}
    </div>

    <div class="qa-actions__right">
      {#if !isLockedAfterSubmit}
        <Button
          variant="primary"
          disabled={!canCheck && phase !== 'empty-answer'}
          actionId={item.templateId === 'Q-T03' ? 'QA-05' : 'QA-04'}
          onclick={onCheck}
        >
          {item.templateId === 'Q-T03' ? 'Đối chiếu đáp án' : 'Kiểm tra đáp án'}
        </Button>
      {:else}
        <Button variant="primary" actionId="QA-07" onclick={onNext}>Câu tiếp theo</Button>
      {/if}
    </div>
  </div>
</div>

<style>
  .qa-wrap {
    width: 100%;
    max-width: 800px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .qa-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .qa-options {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .qa-tf-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .qa-opt {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    padding: 12px 16px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    text-align: left;
    transition:
      background-color var(--dur-answer) var(--ease-standard),
      border-color var(--dur-answer) var(--ease-standard);
  }

  .qa-opt:hover:not(:disabled) {
    background: var(--hover);
    border-color: var(--control-border);
  }

  .qa-opt__dot {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 1.5px solid var(--control-border);
    flex-shrink: 0;
  }

  .qa-opt--selected {
    background: var(--active);
    border-color: var(--accent);
  }
  .qa-opt--selected .qa-opt__dot {
    border-color: var(--accent);
    background: var(--text);
  }

  .qa-opt--correct {
    background: var(--success-soft);
    border-color: var(--success);
  }
  .qa-opt--correct .qa-opt__dot {
    border-color: var(--success);
    background: var(--success);
  }

  .qa-opt--wrong {
    background: var(--error-soft);
    border-color: var(--error);
  }
  .qa-opt--wrong .qa-opt__dot {
    border-color: var(--error);
    background: var(--error);
  }

  .qa-cloze {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .qa-inline-warn {
    font-size: var(--text-body-sm);
    color: var(--error);
  }

  .qa-feedback {
    padding: 16px 18px;
    border-radius: var(--radius-card);
    border: 1px solid var(--border);
    background: var(--warm);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .qa-feedback--correct {
    background: var(--success-soft);
    border-color: var(--success);
  }

  .qa-feedback--wrong {
    background: var(--error-soft);
    border-color: var(--error);
  }

  .qa-feedback__head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-size: var(--text-body);
  }

  .qa-feedback--correct .qa-feedback__head {
    color: var(--success);
  }
  .qa-feedback--wrong .qa-feedback__head {
    color: var(--error);
  }
  .qa-feedback--self .qa-feedback__head {
    color: var(--accent);
  }

  .qa-rubric {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-body-sm);
    color: var(--text);
  }

  .qa-self-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }

  .qa-self-btns {
    display: flex;
    gap: 8px;
  }

  .qa-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding-top: 4px;
  }

  .qa-actions__left,
  .qa-actions__right {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
