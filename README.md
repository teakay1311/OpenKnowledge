<p align="center">
  <img src="app/src-tauri/icons/icon.png" width="128" alt="Icon OpenKnowledge">
</p>

<h1 align="center">OpenKnowledge</h1>

<p align="center">Biến tài liệu thành không gian học tập cá nhân, lưu dữ liệu ngay trên máy.</p>

<p align="center">
  <a href="https://github.com/teakay1311/OpenKnowledge/releases/latest">Tải bản DMG mới nhất</a> ·
  <a href="LICENSE">Giấy phép MIT</a>
</p>

## Ứng dụng làm được gì?

- **Quản lý kiến thức:** sắp xếp tài liệu theo thư mục, chủ đề, chương và bài học; tìm kiếm nội dung đã lưu.
- **Nhập tài liệu:** hỗ trợ PDF, DOCX, Markdown, văn bản và gói kiến thức JSON; xem lại tài liệu nguồn.
- **Học và ôn tập:** đọc bài, học Flashcard với lịch ôn FSRS, làm Q&A và chơi 4 dạng Mini Game.
- **Dữ liệu liên kết:** nội dung học, tài liệu nguồn và tiến độ được quản lý trong cùng hệ thống; có mục rà soát nội dung cần kiểm tra.
- **Lưu trữ cục bộ:** sao lưu, khôi phục và xuất/nhập kiến thức. AI ngoại tuyến là tùy chọn; cần tải mô hình riêng trước khi dùng.

Không cần tài khoản. Dữ liệu học được lưu trên máy; kết nối mạng cần thiết khi chủ động tải mô hình AI.

## Giao diện

Ảnh chụp từ giao diện ứng dụng với **dữ liệu minh họa**, không phải dữ liệu cá nhân.

### Tổng quan

![Giao diện tổng quan](docs/images/giao-dien-tong-quan.png)

### Thư viện kiến thức

![Giao diện thư viện](docs/images/giao-dien-thu-vien.png)

## Cài đặt trên macOS

1. Tải file **OpenKnowledge_0.1.1_aarch64.dmg** trong [Releases](https://github.com/teakay1311/OpenKnowledge/releases/latest).
2. Mở DMG, kéo **Knowledge.app** vào **Applications**.
3. Mở ứng dụng từ Applications.

Bản này dành cho **Mac Apple Silicon (M1/M2/M3/M4 và các dòng tiếp theo), macOS 13 trở lên**. Chưa có bản Intel hoặc Windows trong Release này. Ứng dụng hiện hiển thị tên **Knowledge** trên macOS.

Bản phát hành được ký ad-hoc, **chưa được Apple notarize**. Nếu macOS chặn lần mở đầu, vào **System Settings → Privacy & Security → Open Anyway** sau khi đã kiểm tra đúng nguồn tải. Không cần tắt Gatekeeper toàn hệ thống. File `SHA256SUMS.txt` đi kèm Release để đối chiếu checksum.

## Chạy từ mã nguồn

Cần Node.js/pnpm, Rust, Xcode Command Line Tools và môi trường build Tauri 2 trên macOS.

```sh
cd app
pnpm install --frozen-lockfile
pnpm tauri dev
```

Build DMG trên Mac Apple Silicon:

```sh
cd app
pnpm install --frozen-lockfile
pnpm tauri build --target aarch64-apple-darwin --bundles app,dmg -- --locked
```

Ứng dụng dùng Svelte 5, TypeScript, Tauri 2, Rust và SQLite. Mô hình GGUF không nằm trong repo hoặc DMG.

## Giấy phép

Mã nguồn OpenKnowledge được phát hành theo [MIT](LICENSE). Các thư viện và mô hình AI đi kèm/được tải riêng tuân theo giấy phép riêng của chúng; giấy phép MIT của dự án không thay thế các giấy phép đó.
