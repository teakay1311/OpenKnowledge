<script lang="ts">
  interface Props {
    value?: number;
    min?: number;
    max?: number;
    step?: number;
    unit?: string;
    ariaLabel: string;
    disabled?: boolean;
    actionId?: string;
    oninput?: (value: number) => void;
    onchange?: (value: number) => void;
  }

  let {
    value = $bindable(40),
    min = 0,
    max = 100,
    step = 5,
    unit = '%',
    ariaLabel,
    disabled = false,
    actionId,
    oninput,
    onchange,
  }: Props = $props();

  const percent = $derived(max > min ? ((value - min) / (max - min)) * 100 : 0);

  function handleInput(e: Event) {
    const next = Number((e.currentTarget as HTMLInputElement).value);
    value = next;
    oninput?.(next);
  }

  function handleChange(e: Event) {
    const next = Number((e.currentTarget as HTMLInputElement).value);
    value = next;
    onchange?.(next);
  }
</script>

<div class="k-slider-wrap">
  <input
    type="range"
    class="k-slider"
    {min}
    {max}
    {step}
    {value}
    {disabled}
    aria-label={ariaLabel}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={value}
    data-action-id={actionId}
    style="--slider-pct: {percent}%"
    oninput={handleInput}
    onchange={handleChange}
  />
  <span class="k-slider-value">{value}{unit}</span>
</div>

<style>
  .k-slider-wrap {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: 32px;
  }

  .k-slider {
    appearance: none;
    -webkit-appearance: none;
    width: 150px;
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--accent) 0%,
      var(--accent) var(--slider-pct),
      var(--track) var(--slider-pct),
      var(--track) 100%
    );
    cursor: pointer;
  }

  .k-slider:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .k-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--accent);
    border: 2px solid var(--surface);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
  }

  .k-slider-value {
    min-width: 38px;
    font-size: var(--text-body-sm);
    font-weight: 500;
    color: var(--muted);
    text-align: right;
  }
</style>
