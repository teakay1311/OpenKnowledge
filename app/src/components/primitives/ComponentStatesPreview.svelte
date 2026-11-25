<script lang="ts">
  import Button from './Button.svelte';
  import Input from './Input.svelte';
</script>

<div class="cs-page" data-ui-id="UI-001" data-state="component-states">
  <h1 class="cs-title">Trạng thái Component dùng chung</h1>
  <p class="cs-sub">Mẫu thiết kế, không phải trang trong ứng dụng.</p>

  <div class="cs-grid">
    <div class="cs-cell">
      <span class="cs-label">Default</span>
      <Button variant="primary" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Hover</span>
      <Button variant="primary" visualState="hover" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Pressed</span>
      <Button variant="primary" visualState="pressed" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Focus</span>
      <Button variant="secondary" visualState="focus" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Selected</span>
      <Button variant="secondary" visualState="selected" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Disabled</span>
      <Button variant="secondary" disabled fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Loading</span>
      <Button variant="primary" loading fullWidth>Đang lưu…</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Error</span>
      <Button variant="secondary" visualState="error" fullWidth>Thao tác</Button>
    </div>
    <div class="cs-cell">
      <span class="cs-label">Success</span>
      <Button variant="secondary" visualState="success" fullWidth>Thao tác</Button>
    </div>
  </div>

  <div class="cs-inputs">
    <Input label="Input / Focus" value="Tìm kiếm" forceFocus />
    <Input label="Input / Error" value="" error="Trường bắt buộc." />
  </div>
</div>

<style>
  .cs-page {
    padding: 24px 28px;
    background: var(--bg);
    min-height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .cs-title {
    font-size: 22px;
    font-weight: 600;
    color: var(--text);
  }

  .cs-sub {
    font-size: 13px;
    color: var(--muted);
    margin-top: -8px;
  }

  .cs-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 16px 24px;
    margin-top: 8px;
  }

  .cs-cell {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .cs-label {
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .cs-inputs {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 24px;
    margin-top: 10px;
  }
</style>
