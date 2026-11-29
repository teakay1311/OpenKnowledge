<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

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
    clozeAnswers?: Record<string, string>;
    selfRating?: 'correct' | 'partial' | 'wrong' | null;
    onSelectOption?: (id: string) => void;
    onSelectBoolean?: (val: boolean) => void;
    onFreeTextChange?: (val: string) => void;
    onClozeChange?: (blankId: string, val: string) => void;
    onCheck?: () => void | Promise<void>;
    onSelfRate?: (level: 'correct' | 'partial' | 'wrong') => void | Promise<void>;
    onPrev?: () => void;
    canGoPrev?: boolean;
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
    clozeAnswers = {},
    selfRating = null,
    onSelectOption,
    onSelectBoolean,
    onFreeTextChange,
    onClozeChange,
    onCheck,
    onSelfRate,
    onPrev,
    canGoPrev = true,
    onSkip,
    onNext,
    onOpenSource,
  }: Props = $props();

  const typeLabel = $derived.by(() => {
    if (item.templateId === 'Q-T01') return t('TRẮC NGHIỆM · CHỌN MỘT ĐÁP ÁN');
    if (item.templateId === 'Q-T02') return t('ĐÚNG / SAI');
    if (item.templateId === 'Q-T03') return t('TỰ LUẬN · TỰ ĐỐI CHIẾU');
    return t('ĐIỀN TỪ');
  });

  const isLockedAfterSubmit = $derived(
    phase === 'after-correct' || phase === 'after-wrong' || phase === 'self-compare',
  );

  let submitting = $state(false);

  async function handleCheckClick() {
    if (submitting) return;
    submitting = true;
    try {
      await onCheck?.();
    } finally {
      submitting = false;
    }
  }

  async function handleSelfRateClick(level: 'correct' | 'partial' | 'wrong') {
    if (submitting || selfRating) return;
    submitting = true;
    try {
      await onSelfRate?.(level);
    } finally {
      submitting = false;
    }
  }

  const displayHeading = $derived(
    item.templateId === 'Q-T04' &&
      (!item.question || item.question === item.clozeSentence || /\{\{blank:[^}]+\}\}/.test(item.question))
      ? t('Điền từ thích hợp vào ô trống')
      : item.question,
  );

  const clozeBlankIds = $derived((item.clozeBlanks ?? []).map((b) => b.id));

  const canCheck = $derived.by(() => {
    if (item.templateId === 'Q-T01') return selectedOptionId !== null;
    if (item.templateId === 'Q-T02') return selectedBoolean !== null;
    if (item.templateId === 'Q-T03') return freeText.trim().length > 0;
    return clozeBlankIds.length > 0 && clozeBlankIds.every((id) => (clozeAnswers[id] ?? '').trim().length > 0);
  });

  type ClozeSegment = { key: string; text?: string; blankId?: string; order?: number };
  const clozeSegments = $derived.by<ClozeSegment[]>(() => {
    const raw = item.clozeSentence ?? '';
    const chunks = raw.split(/(\{\{blank:[^}]+\}\})/g).filter((part) => part.length > 0);
    let blankOrder = 0;
    const segments: ClozeSegment[] = [];
    for (let i = 0; i < chunks.length; i += 1) {
      const match = chunks[i].match(/^\{\{blank:([^}]+)\}\}$/);
      if (match) {
        const blankId = match[1].trim();
        blankOrder += 1;
        segments.push({ key: `blank-${blankId}-${i}`, blankId, order: blankOrder });
      } else {
        segments.push({ key: `text-${i}`, text: chunks[i] });
      }
    }
    if (blankOrder === 0) {
      for (const blank of item.clozeBlanks ?? []) {
        blankOrder += 1;
        segments.push({ key: `blank-fallback-${blank.id}`, blankId: blank.id, order: blankOrder });
      }
    }
    return segments;
  });
</script>

<div class="qa-wrap learning-canvas" data-template-id={item.templateId}>
  <div class="qa-meta-row">
    <span class="r-eyebrow">{typeLabel}</span>
    {#if phase === 'skipped'}
      <StatusBadge label={t("Đã bỏ qua · Có thể quay lại")} tone="warning" icon="alert-triangle" />
    {:else if phase === 'assisted'}
      <StatusBadge label={t("Đã xem nguồn trợ giúp (không tính đúng độc lập)")} tone="info" icon="info" />
    {/if}
  </div>

  <h2 class="r-question">{displayHeading}</h2>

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
      {#each [{ val: true, label: settingsStore.values['appearance.locale'] === 'en' ? 'True' : 'Đúng' }, { val: false, label: settingsStore.values['appearance.locale'] === 'en' ? 'False' : 'Sai' }] as choice (choice.label)}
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
      label={t("Câu trả lời của bạn")}
      placeholder={t("Nhập phần trình bày của bạn…")}
      value={freeText}
      rows={5}
      disabled={isLockedAfterSubmit}
      actionId="QA-03"
      oninput={(v) => onFreeTextChange?.(v)}
    />
  {:else if item.templateId === 'Q-T04'}
    <div class="qa-cloze">
      <p class="r-body">
        {#each clozeSegments as segment (segment.key)}
          {#if segment.blankId}
            <span class="qa-cloze__slot">[ {segment.order} ]</span>
          {:else}
            {segment.text}
          {/if}
        {/each}
      </p>
      {#each clozeSegments.filter((segment) => segment.blankId) as segment (segment.key)}
        <Input
          label={t(`Ô trống ${segment.order}`)}
          placeholder={t("Nhập đáp án (giữ nguyên dấu tiếng Việt)…")}
          value={clozeAnswers[segment.blankId ?? ''] ?? ''}
          disabled={isLockedAfterSubmit}
          actionId="QA-03"
          oninput={(v) => onClozeChange?.(segment.blankId ?? '', v)}
        />
      {/each}
    </div>
  {/if}

  {#if phase === 'empty-answer'}
    <p class="qa-inline-warn" role="alert">
      {t("Hãy chọn hoặc nhập câu trả lời trước khi kiểm tra đáp án.")}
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
          <span>{t("Chính xác")}</span>
        {:else if phase === 'after-wrong'}
          <Icon name="alert-circle" size={18} />
          <span>{t("Chưa chính xác")}</span>
        {:else}
          <Icon name="info" size={18} />
          <span>{t("Đối chiếu đáp án tham khảo (tự đánh giá riêng, không chấm AI)")}</span>
        {/if}
      </div>

      {#if item.referenceAnswer}
        <p class="r-answer"><strong>{t("Đáp án tham khảo:")}</strong> {item.referenceAnswer}</p>
      {/if}
      {#if item.templateId === 'Q-T04' && item.clozeBlanks && item.clozeBlanks.some((b) => b.accepted.length > 0)}
        <p class="r-answer">
          <strong>{t("Đáp án đúng:")}</strong>
          {item.clozeBlanks
            .map((b, idx) =>
              item.clozeBlanks!.length > 1 ? `[${idx + 1}] ${b.accepted.join(' / ')}` : b.accepted.join(' / '),
            )
            .join(' · ')}
        </p>
      {/if}
      {#if item.rubricCriteria && item.rubricCriteria.length > 0}
        <ul class="qa-rubric">
          {#each item.rubricCriteria as crit, idx (idx)}
            <li>• {crit}</li>
          {/each}
        </ul>
      {/if}
      {#if item.explanation}
        <p class="r-answer">{item.explanation}</p>
      {/if}
      {#if item.source}
        <span class="r-source">{t("Nguồn:")} {item.source.filename} · {item.source.locationLabel}</span>
      {/if}

      {#if item.templateId === 'Q-T03'}
        <div class="qa-self-row">
          <span class="t-caption">{t("Tự đánh giá của bạn:")}</span>
          <div class="qa-self-btns">
            <Button
              variant="secondary"
              size="sm"
              disabled={submitting || selfRating !== null}
              visualState={selfRating === 'correct' ? 'success' : 'default'}
              actionId="QA-06"
              onclick={() => void handleSelfRateClick('correct')}
            >
              {t("Đúng")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={submitting || selfRating !== null}
              visualState={selfRating === 'partial' ? 'selected' : 'default'}
              actionId="QA-06"
              onclick={() => void handleSelfRateClick('partial')}
            >
              {t("Một phần")}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={submitting || selfRating !== null}
              visualState={selfRating === 'wrong' ? 'error' : 'default'}
              actionId="QA-06"
              onclick={() => void handleSelfRateClick('wrong')}
            >
              {t("Chưa đúng")}
            </Button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <div class="qa-actions">
    <div class="qa-actions__left">
      {#if onPrev}
        <Button variant="secondary" disabled={submitting || !canGoPrev} actionId="QA-08" onclick={onPrev}>{t("Câu trước")}</Button>
      {/if}
      {#if isLockedAfterSubmit && onOpenSource}
        <Button variant="secondary" disabled={submitting} actionId="QA-11" onclick={onOpenSource}>{t("Xem nguồn")}</Button>
      {:else if !isLockedAfterSubmit && onSkip}
        <Button
          variant="secondary"
          disabled={submitting}
          actionId="QA-09"
          onclick={async () => {
            if (submitting) return;
            submitting = true;
            try {
              await onSkip?.();
            } finally {
              submitting = false;
            }
          }}
        >{t("Bỏ qua")}</Button>
      {/if}
    </div>

    <div class="qa-actions__right">
      {#if !isLockedAfterSubmit}
        <Button
          variant="primary"
          disabled={(!canCheck && phase !== 'empty-answer') || submitting}
          actionId={item.templateId === 'Q-T03' ? 'QA-05' : 'QA-04'}
          onclick={() => void handleCheckClick()}
        >
          {item.templateId === 'Q-T03' ? t('Đối chiếu đáp án') : t('Kiểm tra đáp án')}
        </Button>
      {:else}
        <Button
          variant="primary"
          disabled={submitting}
          actionId="QA-07"
          onclick={async () => {
            if (submitting) return;
            submitting = true;
            try {
              await onNext?.();
            } finally {
              submitting = false;
            }
          }}
        >{t("Câu tiếp theo")}</Button>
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
