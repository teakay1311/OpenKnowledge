<script lang="ts">
  import { translateUi as localText } from "../../lib/i18n";
  import { settingsStore as localeSettings } from "../../lib/stores/settings.svelte";
  import ProgressBar from '../primitives/ProgressBar.svelte';
  import StatusBadge from '../primitives/StatusBadge.svelte';
  import { settingsStore } from '../../lib/stores/settings.svelte';
  import type { TaskJobItem } from '../../lib/types/domain';

  interface Props {
    jobs: readonly TaskJobItem[];
    expanded?: boolean;
    inlinePreview?: boolean;
    onToggleExpand: () => void;
    onCancelJob: (id: string) => void;
    onCancelRemaining: () => void;
    onOpenTopic: (topicId: string) => void;
    onOpenDetails: (job: TaskJobItem) => void;
    onRetryJob?: (job: TaskJobItem) => void;
    onResolveWaiting?: (jobId: string) => void;
    onDismissCompleted?: () => void;
  }

  let {
    jobs,
    expanded = true,
    inlinePreview = false,
    onToggleExpand,
    onCancelJob,
    onCancelRemaining,
    onOpenTopic,
    onOpenDetails,
    onRetryJob,
    onResolveWaiting,
    onDismissCompleted,
  }: Props = $props();

  const isEn = $derived(settingsStore.values['appearance.locale'] === 'en');
  const runningCount = $derived(
    jobs.filter(
      (j) =>
        j.status === 'running' ||
        j.status === 'queued' ||
        j.status === 'waiting_duplicate' ||
        j.status === 'waiting_password',
    ).length,
  );
  const doneCount = $derived(jobs.filter((j) => j.status === 'success' || j.status === 'partial').length);
  const heading = $derived(
    runningCount > 0
      ? (isEn ? `Preparing knowledge · ${doneCount}/${jobs.length}` : `Đang chuẩn bị kiến thức · ${doneCount}/${jobs.length}`)
      : (isEn ? `Import results · ${doneCount}/${jobs.length}` : `Kết quả tác vụ nhập · ${doneCount}/${jobs.length}`),
  );
</script>

{#if jobs.length > 0}
  <section
    class="tp-card"
    class:tp-card--floating={!inlinePreview}
    aria-label={localText('Panel tác vụ toàn ứng dụng', localeSettings.values['appearance.locale'])}
    data-ui-id="UI-004"
  >
    <div class="tp-header">
      <span class="tp-title">{heading}</span>
      <div class="tp-header__actions">
        {#if runningCount === 0 && onDismissCompleted}
          <button
            type="button"
            class="tp-collapse"
            data-action-id="UI-004.dismiss-completed"
            onclick={onDismissCompleted}
          >
            {isEn ? 'Close' : 'Đóng'}
          </button>
        {/if}
        <button
          type="button"
          class="tp-collapse"
          data-action-id="UI-004.toggle"
          onclick={onToggleExpand}
        >
          {expanded ? (isEn ? 'Collapse' : 'Thu gọn') : (isEn ? 'Expand' : 'Mở rộng')}
        </button>
      </div>
    </div>

    {#if expanded}
      <div class="tp-list">
        {#each jobs as job (job.id)}
          <div class="tp-row">
            <div class="tp-row__top">
              <span class="tp-row__name">{job.filename}</span>
              {#if job.status === 'running'}
                <span class="tp-row__stage">{job.stageLabel}</span>
              {:else if job.status === 'success'}
                <StatusBadge label={job.stageLabel} tone="success" subtle />
              {:else if job.status === 'partial' || job.status === 'waiting_duplicate' || job.status === 'waiting_password'}
                <StatusBadge label={job.stageLabel} tone="warning" subtle />
              {:else if job.status === 'error'}
                <StatusBadge label={job.stageLabel} tone="error" subtle />
              {:else}
                <span class="tp-row__stage">{job.stageLabel}</span>
              {/if}
            </div>

            {#if job.status === 'running'}
              <div class="tp-row__prog">
                <div class="tp-row__bar">
                  <ProgressBar value={job.progressPercent} height={6} ariaLabel={job.filename} />
                </div>
                {#if job.progressPercent !== null}
                  <span class="tp-row__pct">{job.progressPercent}%</span>
                {/if}
                <button
                  type="button"
                  class="tp-link"
                  data-action-id="UI-004.cancel-job"
                  data-entity-id={job.id}
                  onclick={() => onCancelJob(job.id)}
                >
                  {isEn ? 'Cancel' : 'Hủy'}
                </button>
              </div>
            {:else if job.status === 'waiting_duplicate' || job.status === 'waiting_password'}
              <div class="tp-row__actions">
                {#if onResolveWaiting}
                  <button
                    type="button"
                    class="tp-link tp-link--accent"
                    data-action-id="UI-004.resolve-waiting"
                    data-entity-id={job.id}
                    onclick={() => onResolveWaiting(job.id)}
                  >
                    {isEn ? 'Resolve' : 'Xử lý'}
                  </button>
                {/if}
                <button
                  type="button"
                  class="tp-link"
                  data-action-id="UI-004.cancel-job"
                  data-entity-id={job.id}
                  onclick={() => onCancelJob(job.id)}
                >
                  {isEn ? 'Cancel' : 'Hủy'}
                </button>
              </div>
            {:else if job.status === 'success' && job.topicId}
              <div class="tp-row__actions">
                <button
                  type="button"
                  class="tp-link tp-link--accent"
                  data-action-id="UI-004.open-topic"
                  data-entity-id={job.id}
                  onclick={() => job.topicId && onOpenTopic(job.topicId)}
                >
                  {isEn ? 'Open' : 'Mở'}
                </button>
              </div>
            {:else if job.status === 'partial' || job.status === 'error'}
              <div class="tp-row__actions">
                {#if onRetryJob && (job.state === 'interrupted' || job.state === 'failed')}
                  <button
                    type="button"
                    class="tp-link tp-link--accent"
                    data-action-id="UI-004.retry-job"
                    data-entity-id={job.id}
                    onclick={() => onRetryJob(job)}
                  >
                    {job.state === 'interrupted' ? (isEn ? 'Resume' : 'Tiếp tục') : (isEn ? 'Retry' : 'Thử lại')}
                  </button>
                {/if}
                <button
                  type="button"
                  class="tp-link"
                  data-action-id="UI-004.details"
                  data-entity-id={job.id}
                  onclick={() => onOpenDetails(job)}
                >
                  {isEn ? 'Details' : 'Chi tiết'}
                </button>
              </div>
            {/if}
          </div>
        {/each}
      </div>

      {#if runningCount > 0}
        <div class="tp-footer">
          <button
            type="button"
            class="tp-link"
            data-action-id="UI-004.cancel-remaining"
            onclick={onCancelRemaining}
          >
            {isEn ? 'Cancel remaining' : 'Hủy phần còn lại'}
          </button>
        </div>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .tp-card {
    width: min(400px, calc(100vw - 32px));
    max-height: min(60vh, 460px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    box-shadow: var(--shadow-popover);
    overflow: hidden;
  }

  .tp-card--floating {
    position: fixed;
    right: 24px;
    bottom: 20px;
    z-index: 70;
  }

  .tp-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
  }

  .tp-header__actions {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .tp-title {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .tp-collapse {
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--muted);
  }

  .tp-list {
    padding: 10px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    min-height: 0;
  }

  .tp-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .tp-row__top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .tp-row__name {
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tp-row__stage {
    font-size: var(--text-caption);
    color: var(--muted);
    white-space: nowrap;
  }

  .tp-row__prog {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .tp-row__bar {
    flex: 1;
  }

  .tp-row__pct {
    font-size: var(--text-caption);
    color: var(--muted);
    min-width: 32px;
    text-align: right;
  }

  .tp-row__actions {
    gap: 12px;
    align-items: center;
    display: flex;
    justify-content: flex-end;
  }

  .tp-link {
    font-size: var(--text-caption);
    font-weight: 600;
    color: var(--muted);
  }

  .tp-link--accent {
    color: var(--accent);
  }

  .tp-footer {
    padding: 10px 16px;
    border-top: 1px solid var(--border);
    display: flex;
    justify-content: flex-end;
  }
</style>
