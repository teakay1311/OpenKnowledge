<script lang="ts">
  import Button from '../primitives/Button.svelte';
  import Icon from '../primitives/Icon.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import type { GameRoundData } from '../../lib/types/domain';

  export type GameVisualMode = 'before' | 'after' | 'wrong-retry' | 'incomplete';

  interface Props {
    data: GameRoundData;
    mode?: GameVisualMode;
    compact?: boolean;
    onSubmitAction?: (action: Record<string, unknown>) => void | Promise<void>;
    onAssist?: () => void;
    onSkip?: () => void;
    onPause?: () => void;
    onFinish?: () => void;
    onNextRound?: () => void;
  }

  let {
    data,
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

  // G-T04 Complete local interactive state
  let assignedTokenId = $state<string | null>(null);
  let completeChecked = $state<'idle' | 'correct' | 'wrong'>('idle');

  $effect(() => {
    if (data.templateId === 'G-T01') {
      if (mode === 'after') {
        matchedIds = data.pairs.map((p) => p.id);
        selectedLeftId = null;
        wrongRightId = null;
        missCount = 0;
      } else if (mode === 'incomplete') {
        matchedIds = [data.pairs[0]?.id ?? ''];
        selectedLeftId = data.pairs[1]?.id ?? null;
        wrongRightId = null;
        missCount = 0;
      } else if (mode === 'wrong-retry') {
        matchedIds = [data.pairs[0]?.id ?? ''];
        selectedLeftId = data.pairs[1]?.id ?? null;
        wrongRightId = data.pairs[2]?.id ?? null;
        missCount = 1;
      } else {
        matchedIds = [];
        selectedLeftId = data.pairs[0]?.id ?? null;
        wrongRightId = null;
        missCount = 0;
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
      if (mode === 'after') findSelectedId = data.correctId;
      else if (mode === 'wrong-retry') findSelectedId = data.options[0]?.id ?? null;
      else findSelectedId = null;
    } else if (data.templateId === 'G-T04') {
      if (mode === 'after') {
        assignedTokenId = data.blanks[0]?.expectedTokenId ?? null;
        completeChecked = 'correct';
      } else if (mode === 'wrong-retry') {
        assignedTokenId = data.wordBank[0]?.id ?? null;
        completeChecked = 'wrong';
      } else {
        assignedTokenId = null;
        completeChecked = 'idle';
      }
    }
  });

  function handleMatchRight(pairId: string) {
    if (!selectedLeftId || matchedIds.includes(pairId)) return;
    if (selectedLeftId === pairId) {
      const nextMatched = [...matchedIds, pairId];
      matchedIds = nextMatched;
      selectedLeftId = null;
      wrongRightId = null;
      if (data.templateId === 'G-T01' && nextMatched.length === data.pairs.length) {
        const pairsObj: Record<string, string> = {};
        for (const p of data.pairs) pairsObj[p.id] = p.id;
        void onSubmitAction?.({ pairs: pairsObj });
      }
    } else {
      wrongRightId = pairId;
      missCount += 1;
      void onSubmitAction?.({ pairs: {} });
    }
  }

  function moveStep(idx: number, delta: -1 | 1) {
    if (orderChecked === 'correct') return;
    const nextIdx = idx + delta;
    if (nextIdx < 0 || nextIdx >= orderSteps.length) return;
    const copy = [...orderSteps];
    const tmp = copy[idx];
    copy[idx] = copy[nextIdx];
    copy[nextIdx] = tmp;
    orderSteps = copy;
    orderChecked = 'idle';
  }

  function checkOrder() {
    const ok = orderSteps.every((s, i) => s.correctIndex === i);
    orderChecked = ok ? 'correct' : 'wrong';
    void onSubmitAction?.({ step_ids: orderSteps.map((s) => s.id) });
  }

  function checkComplete() {
    if (data.templateId !== 'G-T04') return;
    const ok = assignedTokenId === data.blanks[0]?.expectedTokenId;
    completeChecked = ok ? 'correct' : 'wrong';
    if (assignedTokenId) {
      void onSubmitAction?.({
        assignments: { [data.blanks[0]?.id ?? 'b1']: assignedTokenId },
      });
    }
  }

  const allMatched = $derived(data.templateId === 'G-T01' && matchedIds.length === data.pairs.length);
  const rightPairsOrder = $derived.by(() => {
    if (data.templateId !== 'G-T01') return [];
    // Stable deterministic display order matching SVG (p2, p3, p1)
    if (data.pairs.length === 3) return [data.pairs[1], data.pairs[2], data.pairs[0]];
    return [...data.pairs].reverse();
  });
</script>

<div class="gm-wrap learning-canvas" data-template-id={data.templateId}>
  {#if data.templateId === 'G-T01'}
    <p class="t-muted">Chọn một thuật ngữ và định nghĩa tương ứng.</p>
    <div class="gm-match-grid" class:gm-match-grid--stack={compact}>
      <div class="gm-col">
        <div class="gm-col__head">THUẬT NGỮ</div>
        {#each data.pairs as pair (pair.id)}
          {@const done = matchedIds.includes(pair.id)}
          <button
            type="button"
            class="gm-tile"
            class:gm-tile--selected={selectedLeftId === pair.id && !done}
            class:gm-tile--done={done}
            disabled={done}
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
        <div class="gm-col__head">ĐỊNH NGHĨA</div>
        {#each rightPairsOrder as pair (pair.id)}
          {@const done = matchedIds.includes(pair.id)}
          {@const isWrong = wrongRightId === pair.id}
          <button
            type="button"
            class="gm-tile"
            class:gm-tile--done={done}
            class:gm-tile--wrong={isWrong}
            disabled={done}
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
        {matchedIds.length}/{data.pairs.length} cặp · Số lần ghép sai: {missCount}
      </span>
      {#if wrongRightId}
        <StatusBadge label="Chưa khớp — hãy chọn lại định nghĩa" tone="error" />
      {:else if allMatched}
        <StatusBadge label="Đã hoàn thành 3/3 cặp" tone="success" icon="check" />
      {/if}
    </div>

    <div class="gm-controls">
      <Button
        variant="secondary"
        actionId="GM-03"
        onclick={() => {
          onAssist?.();
          matchedIds = data.pairs.map((p) => p.id);
          selectedLeftId = null;
          wrongRightId = null;
        }}
      >
        Hiện đáp án
      </Button>
      <Button variant="primary" disabled={!allMatched} actionId="GM-04" onclick={onNextRound}>
        Vòng tiếp theo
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
              aria-label="Di chuyển lên"
              disabled={idx === 0 || orderChecked === 'correct'}
              data-action-id="GO-02"
              onclick={() => moveStep(idx, -1)}
            >
              <Icon name="arrow-up" size={14} />
            </button>
            <button
              type="button"
              class="gm-arrow-btn"
              aria-label="Di chuyển xuống"
              disabled={idx === orderSteps.length - 1 || orderChecked === 'correct'}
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
      <StatusBadge label="Thứ tự chính xác" tone="success" icon="check-circle" />
    {:else if orderChecked === 'wrong'}
      <StatusBadge label="Thứ tự chưa đúng — thử sắp xếp lại" tone="error" icon="alert-circle" />
    {/if}

    <div class="gm-controls">
      <div class="gm-controls__left">
        <Button
          variant="secondary"
          disabled={orderChecked === 'correct'}
          actionId="GO-04"
          onclick={() => {
            orderSteps = [...data.steps];
            orderChecked = 'idle';
          }}
        >
          Đặt lại
        </Button>
        <Button
          variant="secondary"
          actionId="GO-07"
          onclick={() => {
            onAssist?.();
            orderSteps = [...data.steps].sort((a, b) => a.correctIndex - b.correctIndex);
            orderChecked = 'correct';
          }}
        >
          Hiện đáp án
        </Button>
      </div>
      {#if orderChecked === 'correct'}
        <Button variant="primary" actionId="GO-08" onclick={onNextRound}>Vòng tiếp theo</Button>
      {:else}
        <Button variant="primary" actionId="GO-05" onclick={checkOrder}>Kiểm tra</Button>
      {/if}
    </div>
  {:else if data.templateId === 'G-T03'}
    <h2 class="r-question">{data.question}</h2>
    <div class="gm-find-grid" class:gm-find-grid--stack={compact}>
      {#each data.options as opt (opt.id)}
        {@const answered = findSelectedId !== null}
        {@const isCorrect = answered && opt.id === data.correctId}
        {@const isWrong = answered && findSelectedId === opt.id && opt.id !== data.correctId}
        <button
          type="button"
          class="gm-find-tile"
          class:gm-tile--done={isCorrect}
          class:gm-tile--wrong={isWrong}
          disabled={answered}
          data-action-id="GF-01"
          data-entity-id={opt.id}
          onclick={() => {
            findSelectedId = opt.id;
            void onSubmitAction?.({ option_id: opt.id });
          }}
        >
          <span class="r-answer">{opt.text}</span>
        </button>
      {/each}
    </div>
    {#if findSelectedId !== null}
      <div class="gm-find-fb">
        <StatusBadge
          label={findSelectedId === data.correctId ? 'Chính xác' : 'Chưa đúng'}
          tone={findSelectedId === data.correctId ? 'success' : 'error'}
        />
        <p class="r-answer">{data.explanation}</p>
      </div>
    {/if}
    <div class="gm-controls">
      <Button variant="secondary" actionId="GF-02" onclick={onSkip ?? onNextRound}>Bỏ qua</Button>
      <Button variant="primary" disabled={findSelectedId === null} actionId="GF-05" onclick={onNextRound}>
        Câu tiếp theo
      </Button>
    </div>
  {:else if data.templateId === 'G-T04'}
    <div class="gm-cloze-sentence r-body">
      <span>{data.sentenceParts[0]}</span>
      <span
        class="gm-blank"
        class:gm-blank--filled={assignedTokenId !== null}
        class:gm-tile--done={completeChecked === 'correct'}
        class:gm-tile--wrong={completeChecked === 'wrong'}
      >
        {data.wordBank.find((w) => w.id === assignedTokenId)?.text ?? '_____'}
      </span>
      <span>{data.sentenceParts[1]}</span>
    </div>

    <div class="gm-bank">
      {#each data.wordBank as token (token.id)}
        <button
          type="button"
          class="gm-chip"
          class:gm-chip--used={assignedTokenId === token.id}
          disabled={completeChecked === 'correct'}
          data-action-id="GC-02"
          data-entity-id={token.id}
          onclick={() => {
            assignedTokenId = token.id;
            completeChecked = 'idle';
          }}
        >
          {token.text}
        </button>
      {/each}
    </div>

    {#if completeChecked === 'correct'}
      <StatusBadge label="Chính xác — {data.explanation}" tone="success" icon="check-circle" />
    {:else if completeChecked === 'wrong'}
      <StatusBadge label="Chưa đúng — hãy chọn từ khác" tone="error" icon="alert-circle" />
    {/if}

    <div class="gm-controls">
      <div class="gm-controls__left">
        <Button
          variant="secondary"
          disabled={assignedTokenId === null || completeChecked === 'correct'}
          actionId="GC-04"
          onclick={() => {
            assignedTokenId = null;
            completeChecked = 'idle';
          }}
        >
          Xóa lựa chọn
        </Button>
        <Button
          variant="secondary"
          actionId="GC-07"
          onclick={() => {
            onAssist?.();
            assignedTokenId = data.blanks[0]?.expectedTokenId ?? null;
            completeChecked = 'correct';
          }}
        >
          Hiện đáp án
        </Button>
      </div>
      {#if completeChecked === 'correct'}
        <Button variant="primary" actionId="GC-08" onclick={onNextRound}>Vòng tiếp theo</Button>
      {:else}
        <Button variant="primary" disabled={assignedTokenId === null} actionId="GC-05" onclick={checkComplete}>
          Kiểm tra
        </Button>
      {/if}
    </div>
  {/if}

  {#if onPause || onFinish}
    <div class="gm-foot">
      {#if onPause}
        <button type="button" class="gm-foot-link" data-action-id="GAME.pause" onclick={onPause}>Tạm dừng</button>
      {/if}
      {#if onFinish}
        <button type="button" class="gm-foot-link" data-action-id="GAME.finish" onclick={onFinish}>Kết thúc</button>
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
