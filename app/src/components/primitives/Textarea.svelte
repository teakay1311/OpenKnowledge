<script lang="ts">
  interface Props {
    value?: string;
    label?: string;
    placeholder?: string;
    error?: string;
    rows?: number;
    disabled?: boolean;
    id?: string;
    actionId?: string;
    class?: string;
    oninput?: (value: string) => void;
  }

  let {
    value = $bindable(''),
    label,
    placeholder = '',
    error,
    rows = 4,
    disabled = false,
    id,
    actionId,
    class: className = '',
    oninput,
  }: Props = $props();

  const fallbackId = `k-ta-${Math.random().toString(36).slice(2, 8)}`;
  const areaId = $derived(id ?? fallbackId);

  function handleInput(e: Event) {
    const next = (e.currentTarget as HTMLTextAreaElement).value;
    value = next;
    oninput?.(next);
  }
</script>

<div class="k-field {className}">
  {#if label}
    <label class="k-field__label" for={areaId}>{label}</label>
  {/if}
  <textarea
    id={areaId}
    class="k-textarea"
    class:k-textarea--error={Boolean(error)}
    {rows}
    {value}
    {placeholder}
    {disabled}
    aria-invalid={Boolean(error) || undefined}
    data-action-id={actionId}
    oninput={handleInput}
  ></textarea>
  {#if error}
    <p class="k-field__error" role="alert">{error}</p>
  {/if}
</div>

<style>
  .k-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
  }

  .k-field__label {
    font-size: var(--text-body-sm);
    font-weight: 600;
    color: var(--text);
  }

  .k-textarea {
    width: 100%;
    min-height: 54px;
    padding: 8px 12px;
    background: var(--surface);
    border: 1px solid var(--control-border);
    border-radius: var(--radius-button);
    color: var(--text);
    font-size: var(--text-body);
    line-height: 1.45;
    resize: vertical;
  }

  .k-textarea::placeholder {
    color: var(--muted);
  }

  .k-textarea--error {
    border-color: var(--error);
    border-width: 1.5px;
  }

  .k-textarea:disabled {
    background: var(--disabled-bg);
    color: var(--disabled-text);
    border-color: var(--border);
  }

  .k-field__error {
    font-size: var(--text-caption);
    color: var(--error);
  }
</style>
