<script lang="ts">
  import LearningCanvas from './LearningCanvas.svelte';
  import Icon from '../primitives/Icon.svelte';
  import type { SlidePayload } from '../../lib/types/domain';

  interface Props {
    payload: SlidePayload;
    compact?: boolean;
    onOpenSource?: () => void;
  }

  let { payload, compact = false, onOpenSource }: Props = $props();
</script>

<LearningCanvas {compact} templateId={payload.templateId}>
  <span class="r-eyebrow">{payload.eyebrow}</span>
  <h2 class="r-slide-title">{payload.title}</h2>

  {#if payload.templateId === 'S-T01'}
    {#if payload.intro}
      <p class="r-body st-muted">{payload.intro}</p>
    {/if}
    <div class="st-warm-box">
      <div class="st-box-label">MỤC TIÊU BÀI HỌC</div>
      <ul class="st-obj-list">
        {#each payload.objectives as obj (obj)}
          <li class="st-obj-item">
            <span class="st-obj-check"><Icon name="check" size={14} /></span>
            <span class="r-answer">{obj}</span>
          </li>
        {/each}
      </ul>
    </div>
    {#if payload.scope}
      <p class="r-source">{payload.scope}</p>
    {/if}
  {:else if payload.templateId === 'S-T02'}
    <div class="st-def-box">
      <p class="r-body st-def-text">{payload.definition}</p>
    </div>
    <p class="r-body">{payload.explanation}</p>
    {#if payload.example}
      <div class="st-warm-box">
        <div class="st-box-label">VÍ DỤ</div>
        <p class="r-answer">{payload.example}</p>
      </div>
    {/if}
  {:else if payload.templateId === 'S-T03'}
    {#if payload.intro}
      <p class="r-body st-muted">{payload.intro}</p>
    {/if}
    <ol class="st-num-list">
      {#each payload.items as item, idx (item.id)}
        <li class="st-num-row">
          <span class="st-num-badge">{idx + 1}</span>
          <div class="st-num-body">
            {#if item.heading}
              <div class="st-num-heading">{item.heading}</div>
            {/if}
            <p class="st-num-text">{item.text}</p>
          </div>
        </li>
      {/each}
    </ol>
    {#if payload.example}
      <div class="st-warm-box">
        <div class="st-box-label">VÍ DỤ THỰC TẾ</div>
        <p class="r-answer">{payload.example}</p>
      </div>
    {/if}
  {:else if payload.templateId === 'S-T04'}
    <div class="st-compare-grid" class:st-compare-grid--stack={compact}>
      {#each payload.blocks as blk (blk.title)}
        <div class="st-compare-card" class:st-compare-card--warm={blk.highlight}>
          <h3 class="st-compare-title">{blk.title}</h3>
          <p class="r-answer">{blk.body}</p>
        </div>
      {/each}
    </div>
    {#if payload.criteria && payload.criteria.length > 0}
      <div class="st-table-wrap">
        <table class="st-table">
          <thead>
            <tr>
              <th>Tiêu chí</th>
              {#each payload.labels as label (label)}
                <th>{label}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each payload.criteria as row (row.id)}
              <tr>
                <td class="st-td-bold">{row.label}</td>
                {#each row.values as val, i (i)}
                  <td>{val}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    {#if payload.takeaway}
      <p class="r-answer st-muted">{payload.takeaway}</p>
    {/if}
  {:else if payload.templateId === 'S-T05'}
    {#if payload.intro}
      <p class="r-body st-muted">{payload.intro}</p>
    {/if}
    <div class="st-process" class:st-process--vertical={compact}>
      {#each payload.steps as step, idx (step.id)}
        <div class="st-step-card">
          <span class="st-num-badge">{idx + 1}</span>
          <h3 class="st-step-title">{step.title}</h3>
          <p class="st-num-text">{step.text}</p>
        </div>
        {#if idx < payload.steps.length - 1}
          <span class="st-step-arrow" aria-hidden="true">
            <Icon name={compact ? 'arrow-down' : 'arrow-right'} size={18} />
          </span>
        {/if}
      {/each}
    </div>
    {#if payload.note}
      <div class="st-warm-box">
        <p class="r-answer">{payload.note}</p>
      </div>
    {/if}
  {:else if payload.templateId === 'S-T06'}
    <div class="st-table-wrap">
      <table class="st-table">
        <thead>
          <tr>
            {#each payload.columns as col (col)}
              <th>{col}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each payload.rows as row, rIdx (rIdx)}
            <tr>
              {#each row as cell, cIdx (cIdx)}
                <td class:st-td-bold={cIdx === 0}>{cell}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if payload.caption}
      <p class="r-source">{payload.caption}</p>
    {/if}
  {:else if payload.templateId === 'S-T07'}
    <div class="st-example-block">
      <div class="st-box-label">TÌNH HUỐNG</div>
      <p class="r-body">{payload.situation}</p>
    </div>
    <div class="st-warm-box">
      <div class="st-box-label">CÁCH ÁP DỤNG</div>
      <p class="r-body">{payload.application}</p>
    </div>
    {#if payload.result}
      <div class="st-result-box">
        <div class="st-box-label st-box-label--success">KẾT QUẢ</div>
        <p class="r-answer">{payload.result}</p>
      </div>
    {/if}
  {:else if payload.templateId === 'S-T08'}
    <ul class="st-summary-list">
      {#each payload.keyPoints as pt (pt.id)}
        <li class="st-summary-row">
          <span class="st-summary-icon"><Icon name="check" size={16} /></span>
          <div class="st-summary-text">
            <p class="r-answer">{pt.text}</p>
            {#if pt.lessonRef}
              <span class="r-source">{pt.lessonRef}</span>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    {#if payload.applicationNote}
      <div class="st-warm-box">
        <p class="r-answer">{payload.applicationNote}</p>
      </div>
    {/if}
  {/if}

  {#if payload.source}
    <div class="st-source-foot">
      <span class="r-source">
        Nguồn minh họa: {payload.source.filename} · {payload.source.locationLabel}
      </span>
      {#if onOpenSource}
        <button type="button" class="st-source-link" data-action-id="SLD-11" onclick={onOpenSource}>
          Xem nguồn
        </button>
      {/if}
    </div>
  {/if}
</LearningCanvas>

<style>
  .st-muted {
    color: var(--muted);
  }

  .st-warm-box {
    padding: 16px 20px;
    background: var(--warm);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .st-def-box {
    padding: 16px 20px;
    background: var(--bg);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-button);
  }

  .st-def-text {
    font-weight: 500;
  }

  .st-example-block {
    padding: 16px 20px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .st-result-box {
    padding: 16px 20px;
    background: var(--success-soft);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .st-box-label {
    font-size: calc(12px * var(--reading-scale));
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--accent);
  }

  .st-box-label--success {
    color: var(--success);
  }

  .st-obj-list,
  .st-num-list,
  .st-summary-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .st-obj-item,
  .st-summary-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .st-obj-check,
  .st-summary-icon {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--success-soft);
    color: var(--success);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    margin-top: 2px;
  }

  .st-num-row {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }

  .st-num-badge {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--active);
    color: var(--accent);
    font-weight: 600;
    font-size: calc(14px * var(--reading-scale));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .st-num-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .st-num-heading {
    font-size: calc(16px * var(--reading-scale));
    font-weight: 600;
    color: var(--text);
  }

  .st-num-text {
    font-size: calc(15px * var(--reading-scale));
    color: var(--muted);
    line-height: 1.5;
  }

  .st-compare-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
  }

  .st-compare-grid--stack {
    grid-template-columns: 1fr;
  }

  .st-compare-card {
    padding: 20px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .st-compare-card--warm {
    background: var(--warm);
  }

  .st-compare-title,
  .st-step-title {
    font-size: calc(18px * var(--reading-scale));
    font-weight: 600;
    color: var(--text);
  }

  .st-process {
    display: flex;
    align-items: stretch;
    gap: 12px;
  }

  .st-process--vertical {
    flex-direction: column;
  }

  .st-step-card {
    flex: 1;
    padding: 16px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .st-step-arrow {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    flex-shrink: 0;
  }

  .st-table-wrap {
    width: 100%;
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-button);
  }

  .st-table {
    width: 100%;
    border-collapse: collapse;
    font-size: calc(15px * var(--reading-scale));
  }

  .st-table th {
    background: var(--active);
    color: var(--text);
    font-weight: 600;
    text-align: left;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }

  .st-table td {
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
    color: var(--text);
  }

  .st-table tr:last-child td {
    border-bottom: none;
  }

  .st-td-bold {
    font-weight: 600;
  }

  .st-summary-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .st-source-foot {
    margin-top: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .st-source-link {
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--accent);
  }
</style>
