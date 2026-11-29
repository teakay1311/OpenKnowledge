<script lang="ts">
  import { translateUi } from '../../lib/i18n';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  const t = (text: string) => translateUi(text, settingsStore.values['appearance.locale']);

  import { untrack } from 'svelte';
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import type { GameRoundData } from '../../lib/types/domain';

  export type GameVisualMode = 'before' | 'after' | 'wrong-retry' | 'incomplete';

  interface Props {
    data: GameRoundData;
    roundKey?: string;
    mode?: GameVisualMode;
    compact?: boolean;
    onSubmitAction?: (action: Record<string, unknown>) => boolean | null | void | Promise<boolean | null | void>;
    onAssist?: () => void | Promise<void>;
    onSkip?: () => void;
    onPause?: () => void;
    onFinish?: () => void;
    onNextRound?: () => void;
  }

  let {
    data,
    roundKey,
    mode = 'before',
    compact = false,
    onSubmitAction,
    onAssist,
    onSkip,
    onPause,
    onFinish,
    onNextRound,
  }: Props = $props();

  // G-T01 Matching local interactive state
  let selectedLeftId = $state<string | null>(null);
  let matchedIds = $state<string[]>([]);
  let wrongRightId = $state<string | null>(null);
  let missCount = $state(0);

  // G-T02 Order local interactive state
  let orderSteps = $state<{ id: string; text: string; correctIndex: number }[]>([]);
  let orderChecked = $state<'idle' | 'correct' | 'wrong'>('idle');

  // G-T03 Find local interactive state
  let findSelectedId = $state<string | null>(null);
  let findResolved = $state(false);

  // G-T04 Complete local interactive state
  let assignedByBlank = $state<Record<string, string>>({});
  let activeBlankIndex = $state(0);
  let completeChecked = $state<'idle' | 'correct' | 'wrong'>('idle');
  let submitting = $state(false);

  let lastInitKey = '';

  $effect(() => {
    const roundIdentity = roundKey ?? data.templateId;
    const changedRound = !lastInitKey.startsWith(`${roundIdentity}:`);
    const initKey = `${roundIdentity}:${mode}`;
    if (initKey === lastInitKey) return;
    lastInitKey = initKey;
    submitting = false;
    if (data.templateId === 'G-T01') {
      if (mode === 'after') {
        matchedIds = data.pairs.map((p) => p.id);
        selectedLeftId = null;
        wrongRightId = null;
        if (changedRound) missCount = 0;
      } else if (mode === 'incomplete') {
        matchedIds = [data.pairs[0]?.id ?? ''];
        selectedLeftId = data.pairs[1]?.id ?? null;
        wrongRightId = null;
        if (changedRound) missCount = 0;
      } else if (mode === 'wrong-retry') {
        matchedIds = [data.pairs[0]?.id ?? ''];
        selectedLeftId = data.pairs[1]?.id ?? null;
        wrongRightId = data.pairs[2]?.id ?? null;
        missCount = 1;
      } else {
        matchedIds = [];
        selectedLeftId = data.pairs[0]?.id ?? null;
        wrongRightId = null;
        if (changedRound) missCount = 0;
      }
    } else if (data.templateId === 'G-T02') {
      if (mode === 'after') {
        orderSteps = [...data.steps].sort((a, b) => a.correctIndex - b.correctIndex);
        orderChecked = 'correct';
      } else if (mode === 'wrong-retry') {
        orderSteps = [...data.steps];
        orderChecked = 'wrong';
      } else {
        orderSteps = [...data.steps];
        orderChecked = 'idle';
      }
    } else if (data.templateId === 'G-T03') {
      if (mode === 'after') {
        findSelectedId = data.correctId;
        findResolved = true;
      } else if (mode === 'wrong-retry') {
        findSelectedId = data.options[0]?.id ?? null;
        findResolved = false;
      } else {
        findSelectedId = null;
        findResolved = false;
      }
    } else if (data.templateId === 'G-T04') {
      activeBlankIndex = 0;
      if (mode === 'after') {
        const filled: Record<string, string> = {};
        for (const blank of data.blanks) filled[blank.id] = blank.expectedTokenId;
        assignedByBlank = filled;
        completeChecked = 'correct';
      } else if (mode === 'wrong-retry') {
        assignedByBlank = data.blanks[0] ? { [data.blanks[0].id]: data.wordBank[0]?.id ?? '' } : {};
        completeChecked = 'wrong';
      } else {
        assignedByBlank = {};
        completeChecked = 'idle';
      }
    }
  });

  $effect(() => {
    if (data.templateId === 'G-T01' && data.matching) {
      const matched = Object.keys(data.matching.matched);
      matchedIds = matched;
      missCount = data.matching.missCount;
      const selected = untrack(() => selectedLeftId);
      if (!selected || matched.includes(selected)) {
        selectedLeftId = data.pairs.find((pair) => !matched.includes(pair.id))?.id ?? null;
      }
    }
  });

  async function handleMatchRight(pairId: string) {
    if (!selectedLeftId || submitting) return;
    if (data.templateId === 'G-T01' && data.matching) {
      if (matchedIds.includes(selectedLeftId)) return;
      if (Object.values(data.matching.matched).includes(pairId)) return;
      submitting = true;
      try {
        const correct = await onSubmitAction?.({ match_pair: { left_id:selectedLeftId, right_id:pairId } });
        if (correct === null) return;
        if (correct) { selectedLeftId = null; wrongRightId = null; }
        else wrongRightId = pairId;
      } finally { submitting = false; }
      return;
    }
    if (matchedIds.includes(pairId)) return;
    if (selectedLeftId === pairId) {
      const nextMatched = [...matchedIds, pairId];
      if (data.templateId === 'G-T01' && data.pairs.length > 0 && nextMatched.length === data.pairs.length) {
        submitting = true;
        try {
          const pairsObj: Record<string, string> = {};
          for (const p of data.pairs) pairsObj[p.id] = p.id;
          const res = await onSubmitAction?.({ pairs: pairsObj });
          if (res === null || res === false) return;
          matchedIds = nextMatched;
          selectedLeftId = null;
          wrongRightId = null;
        } finally {
          submitting = false;
        }
        return;
      }
      matchedIds = nextMatched;
      selectedLeftId = null;
      wrongRightId = null;
    } else {
      wrongRightId = pairId;
      missCount += 1;
      submitting = true;
      try {
        await onSubmitAction?.({ pairs: {} });
      } finally {
        submitting = false;
      }
    }
  }

  function moveStep(idx: number, delta: -1 | 1) {
    if (submitting || orderChecked === 'correct') return;
    const nextIdx = idx + delta;
    if (nextIdx < 0 || nextIdx >= orderSteps.length) return;
    const copy = [...orderSteps];
    const tmp = copy[idx];
    copy[idx] = copy[nextIdx];
    copy[nextIdx] = tmp;
    orderSteps = copy;
    orderChecked = 'idle';
  }

  async function checkOrder() {
    if (submitting || orderSteps.length === 0) return;
    submitting = true;
    try {
      const res = await onSubmitAction?.({ step_ids: orderSteps.map((s) => s.id) });
      if (res === null) return;
      if (typeof res === 'boolean') {
        orderChecked = res ? 'correct' : 'wrong';
        return;
      }
      const ok = orderSteps.every((s, i) => s.correctIndex === i);
      orderChecked = ok ? 'correct' : 'wrong';
    } finally {
      submitting = false;
    }
  }

  async function selectFindOption(optId: string) {
    if (data.templateId !== 'G-T03' || findResolved || submitting) return;
    submitting = true;
    try {
      const res = await onSubmitAction?.({ option_id: optId });
      if (res === null) return;
      findSelectedId = optId;
      if (typeof res === 'boolean') {
        findResolved = res;
      } else {
        findResolved = optId === data.correctId;
      }
    } finally {
      submitting = false;
    }
  }

  function assignTokenToActiveBlank(tokenId: string) {
    if (submitting || data.templateId !== 'G-T04') return;
    const blank = data.blanks[activeBlankIndex];
    if (!blank) return;
    const next: Record<string, string> = { ...assignedByBlank };
    if (data.reusePolicy !== 'reusable') {
      for (const [blankId, assigned] of Object.entries(next)) {
        if (assigned === tokenId) delete next[blankId];
      }
    }
    next[blank.id] = tokenId;
    assignedByBlank = next;
    completeChecked = 'idle';
    const nextUnfilled = data.blanks.findIndex((b) => !next[b.id]);
    if (nextUnfilled >= 0) activeBlankIndex = nextUnfilled;
  }

  async function checkComplete() {
    if (data.templateId !== 'G-T04' || submitting) return;
    submitting = true;
    try {
      const assignments: Record<string, string> = {};
      for (const blank of data.blanks) {
        const tokenId = assignedByBlank[blank.id];
        if (tokenId) assignments[blank.id] = tokenId;
      }
      if (data.blanks.every((blank) => assignments[blank.id])) {
        const backendOk = await onSubmitAction?.({ assignments });
        if (backendOk === null) return;
        if (typeof backendOk === 'boolean') {
          completeChecked = backendOk ? 'correct' : 'wrong';
          return;
        }
      }
      const normalize = (text: string) => text.normalize('NFC').trim().replace(/\s+/gu,' ');
      const bank = new Map(data.wordBank.map(token => [token.id,token.text]));
      const used = new Set<string>();
      const ok = data.blanks.length > 0 && data.blanks.every(blank => {
        const id = assignments[blank.id];
        if (!bank.has(id) || !bank.has(blank.expectedTokenId)) return false;
        if (data.reusePolicy !== 'reusable' && used.has(id)) return false;
        used.add(id);
        return normalize(bank.get(id)!) === normalize(bank.get(blank.expectedTokenId)!);
      });
      completeChecked = ok ? 'correct' : 'wrong';
    } finally {
      submitting = false;
    }
  }

  const allBlanksAssigned = $derived(
    data.templateId === 'G-T04' &&
      data.blanks.length > 0 &&
      data.blanks.every((blank) => Boolean(assignedByBlank[blank.id])),
  );

  function tokenText(tokenId: string | undefined): string {
    if (!tokenId) return '_____';
    return data.templateId === 'G-T04'
      ? (data.wordBank.find((w) => w.id === tokenId)?.text ?? '_____')
      : '_____';
  }

  const allMatched = $derived(
    data.templateId === 'G-T01' && data.pairs.length > 0 && matchedIds.length === data.pairs.length,
  );
  const rightPairsOrder = $derived.by(() => {
    if (data.templateId !== 'G-T01') return [];
    if (data.matching) return data.matching.rightItems;
    // Stable deterministic display order matching SVG (p2, p3, p1)
    if (data.pairs.length === 3) return [data.pairs[1], data.pairs[2], data.pairs[0]];
    return [...data.pairs].reverse();
  });
</script>

<div class="gm-wrap learning-canvas" data-template-id={data.templateId}>
  {#if data.templateId === 'G-T01'}
    <p class="t-muted">{t("Chọn một thuật ngữ và định nghĩa tương ứng.")}</p>
    <div class="gm-match-grid" class:gm-match-grid--stack={compact}>
      <div class="gm-col">
        <div class="gm-col__head">{t("THUẬT NGỮ")}</div>
        {#each data.pairs as pair (pair.id)}
          {@const done = matchedIds.includes(pair.id)}
          <button
            type="button"
            class="gm-tile"
            class:gm-tile--selected={selectedLeftId === pair.id && !done}
            class:gm-tile--done={done}
            disabled={done || submitting}
            data-action-id="GM-01"
            data-entity-id={pair.id}
            onclick={() => {
              selectedLeftId = pair.id;
              wrongRightId = null;
            }}
          >
            {#if done}<Icon name="check" size={16} />{/if}
            <span>{pair.left}</span>
          </button>
        {/each}
      </div>

      <div class="gm-col">
        <div class="gm-col__head">{t("ĐỊNH NGHĨA")}</div>
        {#each rightPairsOrder as pair (pair.id)}
          {@const done = data.matching ? Object.values(data.matching.matched).includes(pair.id) : matchedIds.includes(pair.id)}
          {@const isWrong = wrongRightId === pair.id}
          <button
            type="button"
            class="gm-tile"
            class:gm-tile--done={done}
            class:gm-tile--wrong={isWrong}
            disabled={done || submitting || !selectedLeftId}
            data-action-id="GM-02"
            data-entity-id={pair.id}
            onclick={() => handleMatchRight(pair.id)}
          >
            {#if done}<Icon name="check" size={16} />{/if}
            <span>{pair.right}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="gm-status-row">
      <span class="t-caption">
        {matchedIds.length}/{data.pairs.length} {t("cặp · Số lần ghép sai:")} {missCount}
      </span>
      {#if wrongRightId}
        <StatusBadge label={t("Chưa khớp — hãy chọn lại định nghĩa")} tone="error" />
      {:else if allMatched}
        <StatusBadge label={t(`Đã hoàn thành ${matchedIds.length}/${data.pairs.length} cặp`)} tone="success" icon="check" />
      {/if}
    </div>

    <div class="gm-controls">
      <Button
        variant="secondary"
        disabled={allMatched || submitting}
        actionId="GM-03"
        onclick={async () => {
          if (allMatched || submitting) return;
          submitting = true;
          try {
            const res = await onSubmitAction?.({ reveal_answer: true });
            if (res !== null && res !== false) {
              matchedIds = data.pairs.map((p) => p.id);
              selectedLeftId = null;
              wrongRightId = null;
            }
          } finally {
            submitting = false;
          }
        }}
      >
        {t("Hiện đáp án")}
      </Button>
      <Button variant="primary" disabled={!allMatched} actionId="GM-04" onclick={onNextRound}>
        {t("Vòng tiếp theo")}
      </Button>
    </div>
  {:else if data.templateId === 'G-T02'}
    <p class="t-muted">{data.instruction}</p>
    <div class="gm-order-list">
      {#each orderSteps as step, idx (step.id)}
        <div
          class="gm-order-row"
          class:gm-tile--done={orderChecked === 'correct'}
          class:gm-tile--wrong={orderChecked === 'wrong'}
        >
          <span class="gm-order-grip"><Icon name="grip" size={16} /></span>
          <span class="gm-order-num">{idx + 1}.</span>
          <span class="gm-order-text r-answer">{step.text}</span>
          <div class="gm-order-arrows">
            <button
              type="button"
              class="gm-arrow-btn"
              aria-label={t("Di chuyển lên")}
              disabled={submitting || idx === 0 || orderChecked === 'correct'}
              data-action-id="GO-02"
              onclick={() => moveStep(idx, -1)}
            >
              <Icon name="arrow-up" size={14} />
            </button>
            <button
              type="button"
              class="gm-arrow-btn"
              aria-label={t("Di chuyển xuống")}
              disabled={submitting || idx === orderSteps.length - 1 || orderChecked === 'correct'}
              data-action-id="GO-03"
              onclick={() => moveStep(idx, 1)}
            >
              <Icon name="arrow-down" size={14} />
            </button>
          </div>
        </div>
      {/each}
    </div>

    {#if orderChecked === 'correct'}
      <StatusBadge label={t("Thứ tự chính xác")} tone="success" icon="check-circle" />
    {:else if orderChecked === 'wrong'}
      <StatusBadge label={t("Thứ tự chưa đúng — thử sắp xếp lại")} tone="error" icon="alert-circle" />
    {/if}

    <div class="gm-controls">
      <div class="gm-controls__left">
        <Button
          variant="secondary"
          disabled={submitting || orderChecked === 'correct'}
          actionId="GO-04"
          onclick={() => {
            orderSteps = [...data.steps];
            orderChecked = 'idle';
          }}
        >
          {t("Đặt lại")}
        </Button>
        <Button
          variant="secondary"
          disabled={orderChecked === 'correct' || submitting}
          actionId="GO-07"
          onclick={async () => {
            if (orderChecked === 'correct' || submitting) return;
            submitting = true;
            try {
              await onAssist?.();
              if (onSubmitAction) {
                const res = await onSubmitAction({ reveal_answer: true });
                if (res !== null && res !== false) {
                  orderSteps = [...data.steps].sort((a, b) => a.correctIndex - b.correctIndex);
                  orderChecked = 'correct';
                }
              } else {
                orderSteps = [...data.steps].sort((a, b) => a.correctIndex - b.correctIndex);
                orderChecked = 'correct';
              }
            } finally {
              submitting = false;
            }
          }}
        >
          {t("Hiện đáp án")}
        </Button>
      </div>
      {#if orderChecked === 'correct'}
        <Button variant="primary" actionId="GO-08" onclick={onNextRound}>{t("Vòng tiếp theo")}</Button>
      {:else}
        <Button variant="primary" disabled={submitting} actionId="GO-05" onclick={() => void checkOrder()}>{t("Kiểm tra")}</Button>
      {/if}
    </div>
  {:else if data.templateId === 'G-T03'}
    <h2 class="r-question">{data.question}</h2>
    <div class="gm-find-grid" class:gm-find-grid--stack={compact}>
      {#each data.options as opt (opt.id)}
        {@const isCorrect = findResolved && (opt.id === data.correctId || opt.id === findSelectedId)}
        {@const isWrong = !findResolved && findSelectedId === opt.id}
        <button
          type="button"
          class="gm-find-tile"
          class:gm-tile--done={isCorrect}
          class:gm-tile--wrong={isWrong}
          disabled={findResolved || submitting}
          data-action-id="GF-01"
          data-entity-id={opt.id}
          onclick={() => void selectFindOption(opt.id)}
        >
          <span class="r-answer">{opt.text}</span>
        </button>
      {/each}
    </div>
    {#if findSelectedId !== null}
      <div class="gm-find-fb">
        <StatusBadge
          label={findResolved ? t('Chính xác') : t('Chưa đúng — hãy chọn đáp án khác')}
          tone={findResolved ? 'success' : 'error'}
        />
        {#if findResolved && data.explanation}
          <p class="r-answer">{data.explanation}</p>
        {/if}
      </div>
    {/if}
    <div class="gm-controls">
      <Button variant="secondary" disabled={findResolved || submitting} actionId="GF-02" onclick={onSkip ?? onNextRound}>{t("Bỏ qua")}</Button>
      <Button variant="primary" disabled={!findResolved} actionId="GF-05" onclick={onNextRound}>
        {t("Câu tiếp theo")}
      </Button>
    </div>
  {:else if data.templateId === 'G-T04'}
    <div class="gm-cloze-sentence r-body">
      {#each data.blanks as blank, blankIndex (blank.id)}
        <span>{data.sentenceParts[blankIndex] ?? ''}</span>
        <button
          type="button"
          class="gm-blank"
          class:gm-blank--filled={Boolean(assignedByBlank[blank.id])}
          class:gm-blank--active={activeBlankIndex === blankIndex && completeChecked !== 'correct'}
          class:gm-tile--done={completeChecked === 'correct'}
          class:gm-tile--wrong={completeChecked === 'wrong'}
          disabled={submitting || completeChecked === 'correct'}
          data-action-id="GC-01"
          onclick={() => { activeBlankIndex = blankIndex; }}
        >
          {tokenText(assignedByBlank[blank.id])}
        </button>
      {/each}
      <span>{data.sentenceParts[data.blanks.length] ?? ''}</span>
    </div>

    <div class="gm-bank">
      {#each data.wordBank as token (token.id)}
        {@const used = Object.values(assignedByBlank).includes(token.id)}
        <button
          type="button"
          class="gm-chip"
          class:gm-chip--used={used}
          disabled={submitting || completeChecked === 'correct'}
          data-action-id="GC-02"
          data-entity-id={token.id}
          onclick={() => assignTokenToActiveBlank(token.id)}
        >
          {token.text}
        </button>
      {/each}
    </div>

    {#if completeChecked === 'correct'}
      <StatusBadge
        label={data.explanation?.trim() ? t(`Chính xác — ${data.explanation}`) : t('Chính xác')}
        tone="success"
        icon="check-circle"
      />
    {:else if completeChecked === 'wrong'}
      <StatusBadge label={t("Chưa đúng — hãy chọn từ khác")} tone="error" icon="alert-circle" />
    {/if}

    <div class="gm-controls">
      <div class="gm-controls__left">
        <Button
          variant="secondary"
          disabled={submitting || Object.keys(assignedByBlank).length === 0 || completeChecked === 'correct'}
          actionId="GC-04"
          onclick={() => {
            const activeBlank = data.blanks[activeBlankIndex];
            const next = { ...assignedByBlank };
            if (activeBlank && next[activeBlank.id]) {
              delete next[activeBlank.id];
            } else {
              // If activeBlankIndex auto-advanced to an empty slot, clear the last filled blank
              for (let i = data.blanks.length - 1; i >= 0; i -= 1) {
                const b = data.blanks[i];
                if (next[b.id]) {
                  delete next[b.id];
                  activeBlankIndex = i;
                  break;
                }
              }
            }
            assignedByBlank = next;
            completeChecked = 'idle';
          }}
        >
          {t("Xóa lựa chọn")}
        </Button>
        <Button
          variant="secondary"
          disabled={completeChecked === 'correct' || submitting}
          actionId="GC-07"
          onclick={async () => {
            if (completeChecked === 'correct' || submitting) return;
            submitting = true;
            try {
              await onAssist?.();
              const hasExpected = data.blanks.every((b) => Boolean(b.expectedTokenId));
              if (hasExpected) {
                const filled: Record<string, string> = {};
                for (const blank of data.blanks) filled[blank.id] = blank.expectedTokenId;
                const res = await onSubmitAction?.({ assignments: filled });
                if (res !== null && res !== false) {
                  assignedByBlank = filled;
                  completeChecked = 'correct';
                }
              } else {
                const res = await onSubmitAction?.({ reveal_answer: true });
                if (res !== null && res !== false) {
                  const filled: Record<string, string> = {};
                  for (const blank of data.blanks) {
                    if (blank.expectedTokenId) filled[blank.id] = blank.expectedTokenId;
                  }
                  assignedByBlank = filled;
                  completeChecked = 'correct';
                }
              }
            } finally {
              submitting = false;
            }
          }}
        >
          {t("Hiện đáp án")}
        </Button>
      </div>
      {#if completeChecked === 'correct'}
        <Button variant="primary" actionId="GC-08" onclick={onNextRound}>{t("Vòng tiếp theo")}</Button>
      {:else}
        <Button variant="primary" disabled={!allBlanksAssigned || submitting} actionId="GC-05" onclick={() => void checkComplete()}>
          {t("Kiểm tra")}
        </Button>
      {/if}
    </div>
  {/if}

  {#if onPause || onFinish}
    <div class="gm-foot">
      {#if onPause}
        <button type="button" class="gm-foot-link" data-action-id="GAME.pause" onclick={onPause}>{t("Tạm dừng")}</button>
      {/if}
      {#if onFinish}
        <button type="button" class="gm-foot-link" data-action-id="GAME.finish" onclick={onFinish}>{t("Kết thúc")}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .gm-wrap {
    width: 100%;
    max-width: 880px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .gm-match-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
  }

  .gm-match-grid--stack {
    grid-template-columns: 1fr;
  }

  .gm-col {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .gm-col__head {
    font-size: var(--text-caption);
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .gm-tile,
  .gm-order-row,
  .gm-find-tile {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 12px 16px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
    text-align: left;
    font-size: var(--text-body);
    color: var(--text);
  }

  .gm-tile:hover:not(:disabled),
  .gm-find-tile:hover:not(:disabled) {
    background: var(--hover);
    border-color: var(--control-border);
  }

  .gm-tile--selected {
    background: var(--active);
    border-color: var(--accent);
    font-weight: 600;
  }

  .gm-tile--done {
    background: var(--success-soft);
    border-color: var(--success);
    color: var(--success);
  }

  .gm-tile--wrong {
    background: var(--error-soft);
    border-color: var(--error);
    color: var(--error);
  }

  .gm-status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .gm-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
  }

  .gm-controls__left {
    display: flex;
    gap: 10px;
  }

  .gm-order-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .gm-order-grip {
    color: var(--muted);
    display: inline-flex;
  }

  .gm-order-num {
    font-weight: 600;
    color: var(--muted);
  }

  .gm-order-text {
    flex: 1;
  }

  .gm-order-arrows {
    display: inline-flex;
    gap: 6px;
  }

  .gm-arrow-btn {
    width: 30px;
    height: 30px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--text);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .gm-arrow-btn:disabled {
    color: var(--disabled-text);
    background: var(--disabled-bg);
  }

  .gm-find-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }

  .gm-find-grid--stack {
    grid-template-columns: 1fr;
  }

  .gm-find-tile {
    min-height: 64px;
    justify-content: center;
    font-weight: 500;
  }

  .gm-find-fb {
    padding: 14px 16px;
    background: var(--warm);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .gm-cloze-sentence {
    padding: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    line-height: 1.8;
  }

  .gm-blank {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 110px;
    min-height: 38px;
    padding: 2px 14px;
    margin: 0 4px;
    border: 1.5px dashed var(--accent);
    border-radius: var(--radius-button);
    background: var(--bg);
    font-weight: 600;
    color: var(--accent);
  }

  .gm-blank--filled {
    border-style: solid;
    background: var(--active);
  }

  .gm-blank--active {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--focus);
  }

  .gm-bank {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }

  .gm-chip {
    min-height: 38px;
    padding: 6px 16px;
    background: var(--surface);
    border: 1px solid var(--control-border);
    border-radius: var(--radius-button);
    font-size: var(--text-body);
    font-weight: 500;
    color: var(--text);
  }

  .gm-chip--used {
    background: var(--active);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .gm-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .gm-foot-link {
    font-size: var(--text-body-sm);
    color: var(--muted);
  }
</style>
