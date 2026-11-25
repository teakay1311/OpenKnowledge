<script lang="ts">
  /** Dev-only schematic preview for native macOS dialogs/menus (strictly excluded from prod build). */
  import Button from '../components/primitives/Button.svelte';
  import Checkbox from '../components/primitives/Checkbox.svelte';

  interface Props {
    id: string;
    stateName: string;
  }

  let { id, stateName }: Props = $props();

  const menus: Record<string, string[]> = {
    knowledge: ['Giới thiệu Knowledge', 'Cài đặt… (⌘,)', 'Ẩn Knowledge (⌘H)', 'Thoát Knowledge (⌘Q)'],
    file: ['Nhập tài liệu… (⌘O)', 'Tạo chủ đề mới (⌘N)', 'Xuất kiến thức…', 'Đóng cửa sổ (⌘W)'],
    edit: ['Hoàn tác (⌘Z)', 'Làm lại (⇧⌘Z)', 'Cắt / Sao chép / Dán', 'Tìm kiếm toàn ứng dụng (⌘K)'],
    view: ['Ẩn/hiện thanh bên (⌘B)', 'Phóng to (⌘+)', 'Thu nhỏ (⌘−)', 'Toàn màn hình (⌃⌘F)'],
    window: ['Thu nhỏ (⌘M)', 'Thu phóng', 'Cửa sổ chính', 'Cài đặt'],
    help: ['Hướng dẫn sử dụng (Offline)', 'Danh sách phím tắt', 'Kiểm tra thư mục dữ liệu'],
  };

  const activeMenuKey = $derived(stateName === 'default' ? 'view' : stateName);
  const activeMenuItems = $derived(menus[activeMenuKey] ?? menus.view);
</script>

{#if id === 'UI-045'}
  <div class="nat-menubar-wrap" data-testid="native-schematic-ui-045">
    <div class="nat-bar">
      <span class="nat-apple"></span>
      {#each ['Knowledge', 'File', 'Edit', 'View', 'Window', 'Help'] as label}
        {@const key = label.toLowerCase()}
        <span class="nat-bar__item" class:nat-bar__item--active={activeMenuKey === key}>{label}</span>
      {/each}
    </div>
    <div class="nat-stage">
      <div class="k-card nat-dropdown">
        {#each activeMenuItems as item}
          <div class="nat-dropdown__item">{item}</div>
        {/each}
      </div>
      <div class="nat-caption k-caption k-text-muted">
        Sơ đồ native macOS Menu Bar (được đăng ký thật bằng Tauri 2 Menu API trong src-tauri/src/menu.rs)
      </div>
    </div>
  </div>
{:else if id === 'POP-21'}
  <div class="k-card nat-dialog" style="width: 560px">
    <header class="nat-dialog__head"><h2>Xuất kiến thức</h2></header>
    <p class="k-caption k-text-muted">Sơ đồ cửa sổ Save native macOS (tauri-plugin-dialog)</p>
    <div class="nat-kv"><span>Tên tệp</span><strong>AI-va-Prompt.kpkg</strong></div>
    <div class="nat-kv"><span>Vị trí</span><span>Documents / Knowledge Exports</span></div>
    <Checkbox checked={true} label="Bao gồm tài liệu nguồn đính kèm" />
    <footer class="nat-dialog__foot">
      <Button variant="secondary">Hủy</Button>
      <Button variant="primary">Xuất</Button>
    </footer>
  </div>
{:else if id === 'POP-33'}
  <div class="k-card nat-dialog" style="width: 420px">
    <header class="nat-dialog__head"><h2>Quyền thông báo macOS</h2></header>
    <p class="k-caption k-text-muted">Sơ đồ native permission · nội dung và nút do macOS quyết định</p>
    <p class="k-body-sm">Knowledge muốn gửi thông báo nhắc ôn tập và thông báo tác vụ.</p>
    <footer class="nat-dialog__foot">
      <Button variant="secondary">Không cho phép</Button>
      <Button variant="primary">Cho phép</Button>
    </footer>
  </div>
{:else if id === 'POP-38'}
  <div class="k-card nat-dialog" style="width: 560px">
    <header class="nat-dialog__head"><h2>Tạo bản sao lưu</h2></header>
    <p class="k-caption k-text-muted">Sơ đồ cửa sổ Save native macOS</p>
    <div class="nat-kv"><span>Lưu dưới tên</span><strong>Knowledge-Backup</strong></div>
    <div class="nat-kv"><span>Vị trí</span><span>Documents/Knowledge Backups</span></div>
    <Checkbox checked={false} label="Bao gồm model AI đã tải" />
    <p class="k-caption k-text-muted">Kiến thức, tài liệu nguồn, lịch sử và cài đặt được bao gồm.</p>
    <footer class="nat-dialog__foot">
      <Button variant="secondary">Hủy</Button>
      <Button variant="primary">Lưu</Button>
    </footer>
  </div>
{:else if id === 'POP-39'}
  <div class="k-card nat-dialog" style="width: 560px">
    <header class="nat-dialog__head"><h2>Chọn thư mục sao lưu</h2></header>
    <p class="k-caption k-text-muted">Sơ đồ Folder Picker native macOS</p>
    <div class="nat-kv"><span>Thư mục</span><strong>Documents/Knowledge Backups</strong></div>
    <p class="k-caption k-text-muted">Xác minh quyền ghi trước khi bật lịch tự động.</p>
    <footer class="nat-dialog__foot">
      <Button variant="secondary">Hủy</Button>
      <Button variant="primary">Chọn</Button>
    </footer>
  </div>
{:else if id === 'POP-40'}
  <div class="k-card nat-dialog" style="width: 560px">
    <header class="nat-dialog__head"><h2>Chọn gói khôi phục</h2></header>
    <p class="k-caption k-text-muted">Sơ đồ Open native macOS</p>
    <div class="nat-kv"><span>Vị trí</span><strong>Documents/Knowledge Backups</strong></div>
    <p class="k-caption k-text-muted">Kiểm tra manifest, phiên bản và checksum trước xác nhận.</p>
    <footer class="nat-dialog__foot">
      <Button variant="secondary">Hủy</Button>
      <Button variant="primary">Chọn</Button>
    </footer>
  </div>
{:else}
  <div class="k-card nat-dialog" style="width: 420px; text-align: center;">
    <header class="nat-dialog__head" style="justify-content: center;"><h2>Giới thiệu Knowledge</h2></header>
    <p class="k-body-sm"><strong>Knowledge · v1.0</strong></p>
    <p class="k-body-sm k-text-secondary">Ứng dụng học tập cá nhân offline cho macOS.</p>
    <p class="k-caption k-text-muted">Giấy phép ứng dụng, runtime và model</p>
    <footer class="nat-dialog__foot" style="justify-content: center;">
      <Button variant="secondary">Đóng</Button>
    </footer>
  </div>
{/if}

<style>
  .nat-menubar-wrap {
    width: 100%;
    height: 100vh;
    background: var(--bg-main);
    display: flex;
    flex-direction: column;
  }

  .nat-bar {
    height: 32px;
    background: var(--bg-sidebar);
    border-bottom: 1px solid var(--border);
    padding: 0 16px;
    display: flex;
    align-items: center;
    gap: 14px;
    font-size: 13px;
    color: var(--text-primary);
  }

  .nat-apple {
    font-weight: 700;
  }

  .nat-bar__item {
    padding: 2px 8px;
    border-radius: 4px;
  }

  .nat-bar__item--active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .nat-stage {
    flex: 1;
    padding: 16px 24px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }

  .nat-dropdown {
    width: 280px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nat-dropdown__item {
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-primary);
  }

  .nat-dialog {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .nat-dialog__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .nat-dialog__head h2 {
    margin: 0;
    font-size: var(--font-h2);
  }

  .nat-kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    font-size: 13px;
  }

  .nat-dialog__foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 6px;
  }
</style>
