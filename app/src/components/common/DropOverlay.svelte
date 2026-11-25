<script lang="ts">
  import Icon from '../primitives/Icon.svelte';

  interface Props {
    visible: boolean;
  }

  let { visible }: Props = $props();
</script>

{#if visible}
  <div class="drop-overlay" data-ui-id="UI-003" data-state="drop" role="region" aria-label="Vùng thả tài liệu">
    <div class="drop-overlay__box">
      <div class="drop-overlay__icon">
        <Icon name="upload" size={28} />
      </div>
      <h2 class="drop-overlay__title">Thả tài liệu vào đây để nhập</h2>
      <p class="drop-overlay__desc">Hỗ trợ PDF, DOCX, Markdown, TXT và gói JSON của Knowledge.</p>
    </div>
  </div>
{/if}

<style>
  .drop-overlay {
    position: fixed;
    inset: 0;
    background: var(--overlay);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 32px;
    z-index: 95;
  }

  .drop-overlay__box {
    width: min(560px, 100%);
    padding: 48px 32px;
    background: var(--surface);
    border: 2px dashed var(--accent);
    border-radius: var(--radius-dialog);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
  }

  .drop-overlay__icon {
    width: 56px;
    height: 56px;
    border-radius: 50%;
    background: var(--active);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .drop-overlay__title {
    font-size: var(--text-section-title);
    font-weight: 600;
    color: var(--text);
  }

  .drop-overlay__desc {
    font-size: var(--text-body);
    color: var(--muted);
  }
</style>
