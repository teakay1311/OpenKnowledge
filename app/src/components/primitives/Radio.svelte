<script lang="ts">
  interface Props {
    checked?: boolean;
    label: string;
    name?: string;
    value?: string;
    disabled?: boolean;
    actionId?: string;
    onchange?: () => void;
  }

  let {
    checked = false,
    label,
    name,
    value,
    disabled = false,
    actionId,
    onchange,
  }: Props = $props();
</script>

<label class="k-radio-row" class:k-radio-row--disabled={disabled}>
  <input
    type="radio"
    class="k-radio-native"
    {name}
    {value}
    {checked}
    {disabled}
    data-action-id={actionId}
    onchange={(e) => {
      onchange?.();
      e.currentTarget.checked = checked;
    }}
  />
  <span class="k-radio-dot" class:k-radio-dot--checked={checked} aria-hidden="true"></span>
  <span class="k-radio-row__label">{label}</span>
</label>

<style>
  .k-radio-row {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    cursor: pointer;
  }

  .k-radio-row--disabled {
    cursor: not-allowed;
    color: var(--disabled-text);
  }

  .k-radio-native {
    position: absolute;
    opacity: 0;
    width: 18px;
    height: 18px;
    margin: 0;
  }

  .k-radio-dot {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1.5px solid var(--control-border);
    background: var(--surface);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .k-radio-native:focus-visible + .k-radio-dot {
    outline: var(--focus-width) solid var(--focus);
    outline-offset: var(--focus-offset);
  }

  .k-radio-dot--checked {
    border-color: var(--accent);
  }

  .k-radio-dot--checked::after {
    content: '';
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--accent);
  }

  .k-radio-row__label {
    font-size: var(--text-body);
    line-height: 1.4;
  }
</style>
