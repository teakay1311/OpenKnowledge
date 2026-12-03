<script lang="ts">
  import { translateUi as localText } from "../../lib/i18n";
  import { settingsStore as localeSettings } from "../../lib/stores/settings.svelte";
  import Icon, { type IconName } from './Icon.svelte';

  interface Props {
    value?: string;
    label?: string;
    placeholder?: string;
    type?: 'text' | 'password' | 'search' | 'number' | 'time';
    error?: string;
    hint?: string;
    required?: boolean;
    disabled?: boolean;
    clearable?: boolean;
    leadingIcon?: IconName;
    forceFocus?: boolean;
    id?: string;
    actionId?: string;
    clearActionId?: string;
    class?: string;
    oninput?: (value: string) => void;
    onkeydown?: (e: KeyboardEvent) => void;
    onblur?: () => void;
  }

  let {
    value = $bindable(''),
    label,
    placeholder = '',
    type = 'text',
    error,
    hint,
    required = false,
    disabled = false,
    clearable = false,
    leadingIcon,
    forceFocus = false,
    id,
    actionId,
    clearActionId,
    class: className = '',
    oninput,
    onkeydown,
    onblur,
  }: Props = $props();

  const fallbackId = `k-input-${Math.random().toString(36).slice(2, 8)}`;
  const inputId = $derived(id ?? fallbackId);
  let showPassword = $state(false);
  const resolvedType = $derived(type === 'password' && showPassword ? 'text' : type);

  function handleInput(e: Event) {
    const next = (e.currentTarget as HTMLInputElement).value;
    value = next;
    oninput?.(next);
  }

  function handleClear() {
    value = '';
    oninput?.('');
  }
</script>

<div class="k-field {className}">
  {#if label}
    <label class="k-field__label" for={inputId}>
      {label}{#if required}<span class="k-field__req" aria-hidden="true"> *</span>{/if}
    </label>
  {/if}
  <div
    class="k-input-wrap"
    class:k-input-wrap--error={Boolean(error)}
    class:k-input-wrap--focus={forceFocus}
    class:k-input-wrap--disabled={disabled}
  >
    {#if leadingIcon}
      <span class="k-input-wrap__lead">
        <Icon name={leadingIcon} size={16} />
      </span>
    {/if}
    <input
      id={inputId}
      class="k-input"
      type={resolvedType}
      {value}
      {placeholder}
      {disabled}
      aria-invalid={Boolean(error) || undefined}
      aria-describedby={error ? `${inputId}-err` : undefined}
      data-action-id={actionId}
      oninput={handleInput}
      {onkeydown}
      {onblur}
    />
    {#if type === 'password'}
      <button
        type="button"
        class="k-input-wrap__trail"
        aria-label={localText(showPassword ? 'Ẩn mật khẩu' : 'Hiện mật khẩu', localeSettings.values['appearance.locale'])}
        onclick={() => (showPassword = !showPassword)}
      >
        <Icon name={showPassword ? 'eye-off' : 'eye'} size={16} />
      </button>
    {:else if clearable && value.length > 0 && !disabled}
      <button
        type="button"
        class="k-input-wrap__trail"
        aria-label={localText('Xóa từ khóa', localeSettings.values['appearance.locale'])}
        data-action-id={clearActionId}
        onclick={handleClear}
      >
        <Icon name="x" size={14} />
      </button>
    {/if}
  </div>
  {#if error}
    <p id="{inputId}-err" class="k-field__error" role="alert">{error}</p>
  {:else if hint}
    <p class="k-field__hint">{hint}</p>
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

  .k-field__req {
    color: var(--error);
  }

  .k-input-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: calc(36px * var(--ui-scale));
    padding: 0 12px;
    background: var(--surface);
    border: 1px solid var(--control-border);
    border-radius: var(--radius-button);
    transition: border-color var(--dur-hover) var(--ease-standard);
  }

  .k-input-wrap:focus-within,
  .k-input-wrap--focus {
    outline: var(--focus-width) solid var(--focus);
    outline-offset: var(--focus-offset);
    border-color: var(--focus);
  }

  .k-input-wrap--error {
    border-color: var(--error);
    border-width: 1.5px;
  }

  .k-input-wrap--disabled {
    background: var(--disabled-bg);
    border-color: var(--border);
    color: var(--disabled-text);
  }

  .k-input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: var(--text-body);
    padding: 6px 0;
    outline: none;
  }

  .k-input::placeholder {
    color: var(--muted);
  }

  .k-input-wrap__lead,
  .k-input-wrap__trail {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    flex-shrink: 0;
  }

  .k-input-wrap__trail {
    width: 24px;
    height: 24px;
    border-radius: 4px;
  }

  .k-input-wrap__trail:hover {
    background: var(--hover);
    color: var(--text);
  }

  .k-field__error {
    font-size: var(--text-caption);
    color: var(--error);
  }

  .k-field__hint {
    font-size: var(--text-caption);
    color: var(--muted);
  }
</style>
