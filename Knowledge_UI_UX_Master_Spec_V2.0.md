# KNOWLEDGE — ĐẶC TẢ TỔNG THỂ UI/UX

**Master UI/UX Specification V2.0 — Implementation Ready**  
**Trạng thái:** Đặc tả triển khai UI đã chốt; các điều kiện nghiệm thu thực tế chưa được kiểm chứng  
**Nền tảng:** macOS desktop, offline-first, ứng dụng học tập cá nhân  
**Ngày hợp nhất:** 24/11/2026  
**Nguồn thiết kế:** Tổng quan V3.0 · Thư viện V2.0 · Học tập V2.0 · Cài đặt V2.0.

> Tài liệu này là đặc tả UI/UX chuẩn để triển khai, không phải báo cáo kiểm thử phần mềm. Mọi kích thước trong tài liệu là đơn vị logic (CSS px/point tương ứng ở tỷ lệ 100%), không phải pixel vật lý Retina. Wireframe dạng văn bản mô tả bố cục, không phải ảnh giao diện đã render. Knowledge là tên làm việc; Bundle ID được xác định khi phát triển.

## Lệnh triển khai bắt buộc dành cho AI Agent

- Chỉ triển khai phạm vi tài liệu này. V2.0 là nguồn sự thật duy nhất; không suy diễn từ bản cũ, không tự thiết kế lại. Giữ nguyên bốn mục điều hướng, ba nhóm Cài đặt, 19 template, bố cục và thứ tự CTA. Không thêm onboarding, báo cáo, chat, theme tùy ý, AI cloud, trang quản lý model riêng hoặc menu/tab mới.
- Đọc hết tài liệu trước khi viết code. Lập danh sách đối chiếu UI-001…046, POP-01…44 và 19 template; mỗi mục phải có component/route hoặc biến thể dùng chung và test tương ứng. Không biến biến thể, trạng thái hay wireframe thành màn hình riêng. Không làm thêm một màn hình để minh họa chức năng đã có.
- Triển khai shell, token, primitive, route/state dùng chung trước; tiếp đến Tổng quan → Thư viện → Học tập → Cài đặt; kết nối sự kiện và trạng thái thật. UI prototype được phép dùng fixture cố định chỉ trong môi trường phát triển/test; bản chạy thực không dùng số liệu mẫu, CTA giả, nút không hoạt động, nguồn giả, progress giả hay fake AI/FSRS. Nếu backend chưa có, nối interface có trạng thái unavailable rõ ràng; không tuyên bố hoàn thành tích hợp.
- Sử dụng wireframe, kích thước mặc định và bảng trạng thái để tái tạo giao diện đã minh họa. Ưu tiên đúng bố cục, thứ tự, phân cấp chữ, màu, spacing và hành vi hơn thêm hiệu ứng. Không sao chép nút chuyển demo sáng/tối, slider mô phỏng trạng thái hay khung ChatGPT vào app. Không vẽ traffic lights giả.
- Mỗi action có mã định danh ổn định (quy tắc §12.4), accessible label, đích, điều kiện enable và lỗi. Tái sử dụng component, không fork mỗi tab. Mọi điểm vào học dùng cùng gate và kho phiên; không bắt duyệt AI trước học; không tự đổi dữ liệu người dùng.
- Nghiệm thu bằng ảnh chụp UI ở các viewport quy định (§11), so sánh từng khu vực với wireframe và fixture (§12); chạy test hành vi. Báo cáo rõ mục thiếu hoặc blocker; không sửa phạm vi, đổi model, đổi màu hoặc bỏ qua test để tự nhận 10/10. Không đánh dấu checklist khi chưa chạy test. Các quyết định triển khai bổ sung tại §13.3 không phải tính năng mới.

## Mục lục

1. [Phạm vi và nguyên tắc](#1-phạm-vi-và-nguyên-tắc)
2. [Kiến trúc điều hướng và cửa sổ](#2-kiến-trúc-điều-hướng-và-cửa-sổ)
3. [Design System](#3-design-system)
4. [Component và quy tắc tương tác chung](#4-component-và-quy-tắc-tương-tác-chung)
5. [Smart Import, tìm kiếm và tác vụ chung](#5-smart-import-tìm-kiếm-và-tác-vụ-chung)
6. [Tab Tổng quan](#6-tab-tổng-quan)
7. [Tab Thư viện](#7-tab-thư-viện)
8. [Tab Học tập](#8-tab-học-tập)
9. [Tab Cài đặt](#9-tab-cài-đặt)
10. [Tích hợp macOS và phím tắt](#10-tích-hợp-macos-và-phím-tắt)
11. [Responsive, khả năng tiếp cận và hiệu năng](#11-responsive-khả-năng-tiếp-cận-và-hiệu-năng)
12. [Danh mục UI và popup](#12-danh-mục-ui-và-popup)
13. [Nghiệm thu và giới hạn xác nhận](#13-nghiệm-thu-và-giới-hạn-xác-nhận)

---

# 1. Phạm vi và nguyên tắc

## 1.1. Mục tiêu sản phẩm

Ứng dụng cài đặt trên Mac, phục vụ việc tích lũy kiến thức và phát triển kỹ năng cá nhân. Người dùng nhập tài liệu, ứng dụng tự động trích xuất, tổ chức, chuẩn bị nội dung học và ôn luyện. Không biến quá trình học thành công việc biên tập tài liệu hay cấu hình công cụ AI.

- Offline-first: đọc, học, chấm khách quan, FSRS, quản lý, sao lưu cục bộ không cần mạng. Chỉ tải model hoặc chủ động mở liên kết bên ngoài mới cần mạng.
- Automation First: tự động chia chương, bài, Slide; chọn template; liên kết kiến thức với Flashcard, Q&A, Mini Game; tự chọn số lượng phù hợp. Không yêu cầu thiết lập hoặc phê duyệt từng mục.
- Structured Learning First: học nội dung trước, tổng kết chương, sau đó mới mở ôn luyện của chương. Không bắt buộc đạt điểm hay hoàn thành mọi trò chơi để sang chương.
- Minimal UI: bốn mục điều hướng chính; không thêm tab riêng cho AI, trò chơi, báo cáo, trình quản lý tài liệu hay phím tắt. Gom các thao tác liên quan, ưu tiên điều khiển trực tiếp và panel theo ngữ cảnh.
- Optional AI: chỉ Qwen3 0.6B hoặc 1.7B, tải tùy chọn trong Cài đặt, không đóng gói model; không chạy AI chỉ để học.
- Không tài khoản, cloud sync, API key, dịch vụ AI online, quảng cáo, telemetry dữ liệu cá nhân, server cục bộ thường trực hoặc dịch vụ nền chạy khi app đã thoát.
- Không sử dụng AI để sinh HTML/JS, game engine, bố cục UI hay code có thể thực thi; AI chỉ cung cấp dữ liệu cấu trúc cho template cố định.

## 1.2. Mô hình nội dung nhìn từ UI

```text
Thư viện
  Thư mục (một cấp; thư mục hệ thống Chưa phân loại)
    Chủ đề (có một hoặc nhiều tài liệu nguồn)
      Chương
        Bài học
          Slide 1 ... n
        Tổng kết chương (Slide hoặc chuỗi Slide tổng kết)
        Flashcard / Q&A / Mini Game liên kết với kiến thức đã học
      Tổng ôn chủ đề (chỉ lấy nội dung đủ điều kiện)
```

Tài liệu ngắn có thể chỉ có một chương và một bài. Không chia hoặc sinh thêm nội dung chỉ để đủ số lượng. Tổng kết chương không tính là một bài độc lập trong chỉ số số bài hoàn thành. Tổng ôn là chế độ tạo phiên từ dữ liệu sẵn có, không nhân bản ngân hàng kiến thức. Nguồn, bài, Slide, thẻ, câu hỏi và dữ liệu game có ID ổn định, tham chiếu phiên bản và liên kết nội dung gốc; trình bày dữ liệu theo quyền và trạng thái, không lộ ID kỹ thuật mặc định.

## 1.3. Chính sách chuẩn bị kiến thức

| Điều kiện | Kết quả hiển thị |
|---|---|
| Markdown/JSON có cấu trúc hoặc nội dung trích xuất đủ rõ | Tự động dựng lộ trình và các hình thức ôn hợp lệ bằng quy tắc; cho học ngay |
| PDF/DOCX/TXT chưa có cấu trúc rõ, AI đã được bật và model sẵn sàng | Tự phân tích khi cần, kiểm tra dữ liệu và tham chiếu; tự đưa phần hợp lệ vào học |
| Không có AI hoặc AI tắt | Dùng trích xuất và quy tắc khả dụng; không hứa tổng hợp ngữ nghĩa tương đương AI; phần chưa đủ dữ liệu để tạo bài/ôn luyện được ghi rõ |
| OCR không đủ tin cậy, nội dung mâu thuẫn, thiếu hoặc dữ liệu sai schema | Giữ phần lỗi ở trạng thái cần kiểm tra; không tự bịa nội dung để hoàn thành |
| Một phần đã hợp lệ | Cho đọc/học phần hợp lệ; không mở ôn luyện chương chưa đủ điều kiện |
| Tổng hợp lại nội dung đã tồn tại | Tạo đề xuất thay đổi có thể đối chiếu; bảo vệ nội dung người dùng đã sửa và tiến độ; không tự ghi đè |

Phần được tự tạo và qua kiểm tra tự động có thể mang nhãn "AI tổng hợp · Chưa kiểm tra thủ công" trong thông tin nguồn. Đây không phải bảo đảm chính xác tuyệt đối và không phải yêu cầu duyệt trước khi học. Chỉnh sửa nâng cao chỉ là tùy chọn. Với nguồn không AI, giữ nguyên căn cứ tài liệu và đánh dấu nội dung chưa xác định được. Không gọi AI trong quá trình chấm bài hoặc đọc nội dung đã chuẩn bị.

## 1.4. Các trạng thái độc lập

Không trộn trạng thái tác vụ với khả năng học và tiến độ:

| Lớp | Trạng thái |
|---|---|
| Tác vụ nhập/phân tích | Chờ, đọc, OCR, phân tích, xác minh, lưu, thành công, một phần, lỗi, đang hủy, đã hủy, gián đoạn |
| Sẵn sàng nội dung | Chưa có bài học, Sẵn sàng học, Có phần cần kiểm tra, Chưa khả dụng |
| Tiến độ đọc | Chưa học, Đang học, Đã hoàn thành, Cần học phần cập nhật |
| Ôn luyện | Chưa mở khóa, Không có dữ liệu phù hợp, Chưa luyện, Đang luyện, Đã hoàn thành phiên, Đã ôn đủ |
| Model | Chưa tải, đang tải, đang xác minh, đã cài, đang chọn, đang nạp/chạy, lỗi, không tương thích |

Tác vụ mới không làm mất khả năng học của nội dung hợp lệ đã có. Nhãn/biểu tượng trạng thái phải có chữ giải thích, không phụ thuộc màu. Mọi số liệu hiển thị lấy từ dữ liệu thực tế, không dùng số mẫu trong ứng dụng.

---

# 2. Kiến trúc điều hướng và cửa sổ

## 2.1. Bốn mục điều hướng duy nhất

| Mục | Vị trí | Hành vi |
|---|---|---|
| Tổng quan | Sidebar, dòng đầu | Học tiếp, ôn đến hạn, chủ đề gần đây, tiến độ |
| Thư viện | Sidebar, dòng hai | Nhập, phân loại, tìm, đọc nguồn, quản lý và chỉnh sửa |
| Học tập | Sidebar, dòng ba | Lộ trình chương, đọc bài, ôn luyện, kết quả |
| Cài đặt | Sidebar, sát đáy | Mở cửa sổ Cài đặt riêng; chỉ một instance |

Tìm kiếm toàn ứng dụng nằm trên ba mục chính, bên dưới logo/tên app; không là tab riêng. Khi vào phiên học, Sidebar chính được thay bằng mục lục phiên; không có hai sidebar điều hướng trái cùng lúc. Mở Cài đặt giữ nguyên màn hình/phiên bên dưới. Đóng Cài đặt trả focus về nơi mở. Phím ⌘1/2/3 chuyển tab, ⌘, mở Cài đặt. Trạng thái chọn trong Sidebar có nền active, icon và nhãn; khi thu gọn giữ icon và tooltip.

## 2.2. Wireframe khung cửa sổ chính

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│ ● ● ●     [Tên ứng dụng] │ [Ẩn/hiện sidebar]  Tên tab     [Hành động theo tab] │
├─────────────────────────┼───────────────────────────────────────────────────┤
│ Logo  Knowledge         │ Header nội dung / breadcrumb                      │
│ [Tìm kiếm             ⌘K]│                                                   │
│                         │ Vùng nội dung chính cuộn dọc độc lập              │
│ [Tổng quan]             │                                                   │
│ [Thư viện]              │                                            ┌────┐ │
│ [Học tập]               │                                   tùy chọn │Panel│ │
│                         │                                            └────┘ │
│                         │                                                   │
│ ─────────────────────── │                           [Tiến độ tác vụ nếu có] │
│ [Cài đặt             ⚙] │                                                   │
└─────────────────────────┴───────────────────────────────────────────────────┘
```

Title bar và traffic lights native macOS; không vẽ lại nút đóng/thu nhỏ/toàn màn hình trong HTML. Header ứng dụng cao 56; vùng tiêu đề native nằm ngoài hoặc được tính trong title bar tích hợp, không đếm chồng. Sidebar rộng 220 khi mở, 60 khi thu gọn; item cao 36, cách 8, lề 12. Nội dung có padding 32/24/16 theo chiều rộng hiệu dụng. Tìm kiếm và cài đặt luôn truy cập được bằng phím tắt. Nút nhập ở Tổng quan/Thư viện hoặc empty state Học tập.

## 2.3. Kích thước cửa sổ và điều hướng

| Vùng | Mặc định / giới hạn |
|---|---|
| Cửa sổ chính | 1280×800; tối thiểu đề xuất 760×520; giới hạn theo visible frame màn hình |
| Cửa sổ Cài đặt | 860×680; tối thiểu 640×480; sidebar 190; dưới 800 chiều rộng hiệu dụng chuyển điều hướng ngang |
| Header phiên | 56; footer phiên 64; thanh tiến độ 4–6 |
| Mục lục học | 260–300, có thể ẩn; nội dung học tối đa 1120 |
| Panel nguồn | 360–520; chuyển thành màn hình nội dung riêng khi hẹp |
| Modal | Mặc định 420; chi tiết 480–600; tối đa chiều rộng cửa sổ trừ 32; chiều cao tối đa tương tự |

Mở rộng/thu gọn không làm mất bộ lọc, scroll, vị trí học hoặc phiên hiện tại. Lưu frame hợp lệ của cửa sổ nếu bật ghi nhớ; khi đổi màn hình/độ phân giải, đưa về vùng nhìn thấy. Chỉ một cửa sổ chính tương tác học tại một thời điểm. Điều hướng khỏi phiên tự lưu và tạm dừng; không hỏi xác nhận nếu lưu an toàn. Nếu thao tác đang ghi thất bại, giữ trạng thái và cung cấp nút xử lý.

---

# 3. Design System

## 3.1. Phong cách

Modern Minimal Learning: tham khảo sự gọn gàng của ChatGPT, sắc ấm của Claude và hành vi native macOS, không sao chép giao diện thương hiệu. Nền nhẹ, typography rõ, accent đất nung, đường viền mỏng, nhiều khoảng trắng, không gradient lớn, nền động, ảnh trang trí, hiệu ứng kính nặng hoặc card không cần thiết.

## 3.2. Design tokens màu

| Token CSS | Light | Dark | Sử dụng |
|---|---|---|---|
| `--bg` | `#FAF9F6` | `#212121` | Nền nội dung |
| `--sidebar` | `#EFEEE9` | `#191919` | Sidebar/outline |
| `--surface` | `#FFFFFF` | `#2B2B2B` | Card/nhóm/modal |
| `--text` | `#292925` | `#ECECE7` | Văn bản chính |
| `--muted` | `#6E6C65` | `#B3B3AD` | Metadata, chú thích |
| `--accent` | `#A6533D` | `#E3A58D` | CTA, active, tiến độ |
| `--on-accent` | `#FFFFFF` | `#33241F` | Chữ trên CTA |
| `--border` | `#E4E2DC` | `#3B3B3B` | Đường phân cách |
| `--active` | `#EADDD3` | `#3D302A` | Chọn, nav active |
| `--warm` | `#F3EAE2` | `#342A26` | Ôn tập, ví dụ |
| `--track` | `#E8E5DE` | `#444444` | Track progress, nền phụ |
| `--success` | `#287A50` | `#80C7A0` | Thành công/đúng |
| `--warning` | `#926018` | `#E6BB72` | Cần chú ý |
| `--error` | `#B93838` | `#F09A9A` | Lỗi/sai |
| `--info` | `#3665A8` | `#9CB8EF` | Thông tin |

Theme mặc định System, theo thay đổi macOS khi app đang mở. Chỉ dùng màu trạng thái cho ý nghĩa tương ứng, không tô màu khác nhau tùy tiện theo dạng bài. Viền trang trí có thể nhẹ, nhưng viền nhận diện input, focus, control và trạng thái phải đạt tương phản theo tiêu chí khả năng tiếp cận; nếu token không đạt, tạo biến viền chức năng phù hợp. Nền chọn dùng thêm chữ, icon hoặc viền. Nút destructive dùng màu đỏ thích hợp và chữ tương phản kiểm chứng theo theme; không mặc định chữ trắng trên đỏ nhạt của Dark Mode.

### Token trạng thái dùng chung (bổ sung cố định)

| Token | Light | Dark | Áp dụng |
|---|---|---|---|
| `--hover` | `#F3F1EC` | `#343434` | Hover dòng/ghost |
| `--pressed` | `#E8E5DE` | `#404040` | Pressed secondary |
| `--accent-hover` | `#914631` | `#EDB49E` | Primary hover |
| `--accent-pressed` | `#813E2B` | `#D6947A` | Primary pressed |
| `--focus` | `#A6533D` | `#E3A58D` | Ring 2px offset 2 |
| `--control-border` | `#85837B` | `#858580` | Viền control cần nhận biết |
| `--disabled-bg` | `#EFEEE9` | `#343434` | Control disabled |
| `--disabled-text` | `#77746D` | `#92928C` | Nhãn disabled |
| `--overlay` | `rgba(0,0,0,.32)` | `rgba(0,0,0,.48)` | Scrim modal |
| `--success-soft` | `#E3F0E6` | `#243D30` | Đúng/hoàn thành |
| `--error-soft` | `#F6E5E2` | `#462C2C` | Sai/lỗi |
| `--warning-soft` | `#F4E9D7` | `#443722` | Cảnh báo |
| `--info-soft` | `#E5EDF8` | `#28364D` | Thông tin |
| `--on-error` | `#FFFFFF` | `#332020` | Chữ trên nút xóa |

Không đổi palette theo từng tab. Selected dùng `--active`, label accent + dấu/check/viền; focus ring hiện cả khi selected; invalid/error dùng error + mô tả; loading giữ kích thước, spinner 16 + nhãn. Disabled không kích hoạt, không dùng opacity toàn nhóm làm chữ không đọc được. Giá trị màu mới là token bổ sung cho trạng thái đã có; kiểm tra contrast trên renderer thật trước nghiệm thu.

## 3.3. Typography, khoảng cách, kích thước

Font system stack: `-apple-system, BlinkMacSystemFont, "Helvetica Neue", sans-serif`; văn bản code `ui-monospace, SFMono-Regular, Menlo, monospace`. Tiếng Việt đầy đủ dấu. Không tải font web.

| Thành phần | Size / weight / line-height mục tiêu |
|---|---|
| Tiêu đề trang | 28 / 600 / 1.25 |
| Tiêu đề Cài đặt | 24 / 600 / 1.3 |
| Tiêu đề nhóm | 18 / 600 / 1.35 (Cài đặt 16–18) |
| Tiêu đề card | 15–16 / 600 / 1.4 |
| Body, input, label | 14 / 400–500 / 1.5 |
| Caption | 12 / 400 / 1.4 |
| Tiêu đề Slide | 28–36 / 600 / 1.25 |
| Văn bản học | 16–20 / 400 / 1.55 |
| Câu hỏi | 22–28 / 600 / 1.4 |
| Flashcard | 22–32 / 500–600 / 1.4 |
| Phương án trả lời | 16–18 / 400–500 / 1.45 |
| Chú thích nguồn | 12–14 / 400 / 1.4 |

Spacing scale: 4, 8, 12, 16, 24, 32, 48; dùng gap 8–12 trong dòng, 16 giữa card, 24–32 giữa nhóm. Nút thường/input cao 36; nút học ít nhất 40; toggle 40×24, hit area đủ lớn; dòng cài đặt tối thiểu 48; hàng thư viện tối thiểu 56–64; icon Lucide 16/18/20/24; card padding 16–20; button radius 8, card 12, dialog 16, border 1. Nút và nội dung được phép tăng chiều cao khi wrap, không giới hạn cứng theo kích thước chữ.

## 3.4. Chuyển động

| Hành vi | Hiệu ứng | Thời lượng (ms) |
|---|---|---:|
| Hover nút/dòng | nền/viền | 100 |
| Hover card | nền/viền nhẹ | 140 |
| Press | scale 0.98 hoặc nền | 80 |
| Chuyển tab/phiên/thẻ | fade | 120 |
| Slide | fade | 140 |
| Sidebar/mục lục/panel nguồn | resize + fade | 200 |
| Dropdown | fade + translate 4 | 120 |
| Toggle | dịch nút + đổi màu | 140 |
| Mở rộng panel/chương | expand + fade | 180 |
| Mở khóa ôn luyện | trạng thái + fade | 160 |
| Lật Flashcard | rotateY hoặc fade | 220 |
| Chọn phương án | nền/viền | 100 |
| Phản hồi đúng/sai | dấu/icon + fade | 120 |
| Giải thích | expand/fade | 160 |
| Ghép cặp | dấu kiểm/viền | 140 |
| Reorder | translate | 150 |
| Điền từ | fade | 100 |
| Progress | width transition | 240 |
| Dialog mở/hoàn thành | fade + scale .98→1 | 180 |
| Dialog đóng | fade | 120 |
| Toast | fade + translate 8 | 160 |
| Tooltip | fade | 100 |
| Theme | color transition | 150 |

Easing chuẩn `cubic-bezier(.2,.8,.2,1)`, thao tác nhanh ease-out, thoát ease-in. CSS-only ưu tiên transform/opacity; không làm nghẽn thao tác, không vòng lặp trang trí, không pháo hoa/rung mạnh. Reduce Motion của macOS hoặc chế độ tiết kiệm tài nguyên ưu tiên cao hơn tùy chọn riêng; chuyển động không cần thiết về 0ms. Flashcard chỉ cho đọc mặt đang hiện; tiến độ thật không phụ thuộc animation.

---

# 4. Component và quy tắc tương tác chung

## 4.1. Mẫu thành phần

| Component | Dùng ở | Hành vi/biến thể |
|---|---|---|
| Primary button | Hành động chính từng màn hình | Accent; một CTA nổi bật cho từng ngữ cảnh |
| Secondary/ghost | Điều hướng, thao tác phụ | Viền hoặc không viền; không tranh sự chú ý |
| Destructive | Xóa dữ liệu xác nhận | Chỉ tô mạnh khi cần cảnh báo |
| Icon button | Sidebar, ellipsis, đóng | Tooltip/accessible name; không chỉ biểu tượng khó hiểu |
| Input/Textarea | Tìm, chỉnh sửa, xác nhận | Label, placeholder minh họa, lỗi ngay bên dưới |
| Select/segmented | Filter, theme, tùy chọn | Một lựa chọn, menu chọn có dấu active |
| Toggle/checkbox | Bật/tắt, chọn mục | Nhãn và trạng thái rõ; checkbox chọn nhiều |
| Radio | Lựa chọn độc quyền | Bàn phím mũi tên; không chọn mặc định tùy tiện cho Q&A |
| Slider | Âm lượng/cỡ chữ liên tục | Hiện giá trị, bàn phím, lưu khi kết thúc kéo |
| Action row | Cài đặt, dữ liệu, model | Tên trái, giá trị/hành động phải, wrap khi hẹp |
| Expandable section | Cài đặt nâng cao, thông tin | Chevron, mở ngay tại dòng; một phần mở mỗi nhóm |
| Data row/table | Thư viện, kết quả | Chọn, sort, ellipsis, empty/error; không điều hướng khi nhấn checkbox |
| Learning card | Slide/thẻ/câu hỏi/game | Nội dung co giãn và cuộn; template cố định |
| Progress | Học/tác vụ | Có số hoặc nhãn; chỉ % nếu có mẫu số đo được |
| Status indicator | Sẵn sàng, lỗi, khóa | Chữ + icon; badge tiết chế |
| Context menu | Thư viện, phiên, model | Nhóm theo ngữ cảnh, destructive cuối; Escape đóng |
| Panel | Mục lục, xem nguồn, chi tiết | Mở bên cạnh hoặc nội tuyến theo ngữ cảnh; không che CTA |
| Modal dialog | Xác nhận/rủi ro/nhập thông tin | Header, body, footer; focus trap và trả focus |
| Native file picker | Nhập/xuất/backup/restore | Open/Save panel macOS; cancel không thay đổi dữ liệu |
| Toast / inline alert | Kết quả và lỗi | Nonblocking; lỗi cần xử lý không tự mất |
| Empty state | Không dữ liệu/không kết quả | Mô tả đúng nguyên nhân + một CTA phù hợp |

Trạng thái component: default, hover, focus-visible, pressed, selected, disabled, loading, invalid, error, success; không sử dụng loading giả. Disabled có lý do dễ đọc; với khóa học dùng dòng có thể mở giải thích thay vì nút disabled không có cách hiểu. Khi đang gửi/ghi, khóa kích hoạt lặp; trạng thái lưu chỉ thành công sau khi dữ liệu được xác nhận.

### Kích thước chuẩn của primitive (logic px, tỷ lệ 100%)

| Primitive | Kích thước mặc định | Co giãn và cấu tạo |
|---|---|---|
| Primary/secondary/destructive | h36, min-w80, padding 12 ngang, gap8, r8 | Nút học h40; icon16; wrap tăng h, không cắt nhãn |
| Icon button | 36×36 | Icon18, tooltip, vùng click đủ 36; không vẽ icon bằng emoji |
| Input/select | h36, min-w120, padding 12, r8 | search flex; select min120 max240; label phía trên form, trái ở settings |
| Textarea | min-h88 | padding12, resize dọc, lỗi dưới trường |
| Checkbox/radio | 18×18, hit row min32 | label 14, gap8, focus visible |
| Toggle | 40×24, thumb18 | hit area min36; trạng thái đọc được |
| Slider | track4, thumb16, hit h32 | giá trị phải, min/max accessible, keyboard |
| Segmented | h36, padding 3, item min64 | ở hẹp wrap hoặc Select cùng giá trị, không 2 control trùng |
| Menu | w224, min200 max260 | row32 min, padding4, separator8; destructive cuối |
| Table/list | header36, row64 min | padding12 ngang, gap8; hai dòng metadata khi hẹp |
| Card | r12, padding20 (recent16) | viền1; không shadow nặng |
| Progress | h4 phiên, h6 tác vụ, h8 dung lượng | track + fill; nhãn đo thật, indeterminate nếu chưa biết |
| Dialog | r16, padding24, header48, footer56 min | body gap16, max-h viewport−32; header/body/footer không chồng |
| Toast | w320 max viewport−32, min-h56 | padding12, gap8; max2 |
| Tooltip | padding 6×8, r6, max-w240 | h tự nhiên, text12 |

Typography mặc định: card title 16/600; Slide title 32/600, body18/400, question26/600, flashcard28/500, answer16/400, source12/400; dùng line-height §3.3. Giá trị min/max ở §3.3 là giới hạn co giãn/zoom, không phải quyền chọn style tùy ý cho từng screen.

## 4.2. Panel, menu và dialog

- Panel bên phải không mở chồng nhiều panel; nguồn ưu tiên thay thế panel phụ khác; khi đóng, trả về panel trước nếu còn phù hợp. Panel mục lục trái là một ngoại lệ bố cục; nếu thiếu vùng đọc, tạm ẩn mục lục khi mở nguồn.
- Context menu neo vào nút mở; giữ trong viewport, lật hướng khi cần; keyboard lên/xuống, Enter, Escape; đóng khi click ngoài. Không đặt thao tác nguy hiểm làm mặc định.
- Dialog: một modal tùy chỉnh tại một thời điểm; modal nền mờ nhẹ, không cần blur; chiều rộng 420–600 hoặc theo danh mục. Header tiêu đề/close, body cuộn, footer cố định. Hủy bên trái CTA trong nhóm nút phải. Focus mặc định an toàn (Hủy với thao tác rủi ro), Escape hủy nếu chưa đến bước commit. Khi đang commit không hứa hủy tức thời; hiển thị đang hoàn tất và khóa thao tác xung đột.
- Dialog xác nhận dùng chung có tiêu đề, mô tả, danh sách ảnh hưởng tùy chọn, trường xác nhận tùy chọn, nút Hủy và xác nhận. Không tạo popup cho mỗi lỗi nhỏ.
- Khi hủy trình chỉnh sửa có thay đổi chưa lưu: Tiếp tục sửa / Bỏ thay đổi chưa lưu / Lưu bản nháp và thoát (nếu hỗ trợ bản nháp). Nếu nháp đã lưu thành công thì không hỏi lại chỉ vì chưa xuất bản.

## 4.3. Tooltip, Toast, trạng thái tác vụ

Tooltip sau 500ms, fade 100; giải thích icon và phím tắt, không chứa thông tin bắt buộc duy nhất. Toast xếp góc dưới phải vùng nội dung, không che nút học; tối đa 2 đồng thời. Thành công 3s, info 4s, warning 6s, lỗi quan trọng giữ đến khi đóng/xử lý; dừng đếm khi hover/focus. Toast có X, action phù hợp nếu cần. Không toast từng lần kéo slider hay chấm từng câu; dùng phản hồi tại chỗ. Không dùng Toast thay cho lỗi mất dữ liệu, dialog xác nhận hoặc tiến độ tải.

Panel tác vụ dùng chung cho import; tác vụ model/backup có tiến độ chính tại Cài đặt và có thể truy cập từ trạng thái tác vụ toàn ứng dụng khi đang chạy. Đóng/thu gọn panel không hủy tác vụ. Tác vụ có danh tính, trạng thái, tiến độ thực, nút xem lỗi, mở kết quả, thử lại và hủy an toàn; không có thông báo thành công khi chưa xác minh/ghi xong.

---
# 5. Smart Import, tìm kiếm và tác vụ chung

## 5.1. Smart Import — UI dùng chung

Điểm mở: nút + Nhập tài liệu (Tổng quan, Thư viện), empty state Học tập, + Thêm tài liệu trong chi tiết chủ đề, ⌘O, File > Nhập tài liệu, kéo thả file vào vùng hợp lệ. Mở file picker native nhiều file; hỗ trợ PDF, DOCX, MD/Markdown, JSON theo schema ứng dụng, TXT. DOC cũ không hỗ trợ trực tiếp; hướng dẫn chuyển thành DOCX/PDF. Thư mục kéo thả không tự quét đệ quy. Không tự nhập chỉ vì kéo file qua cửa sổ.

```text
┌────────────── Nhập tài liệu ──────────────────── × ┐
│ 3 tài liệu đã chọn              [+ Thêm tài liệu]  │
│ 📄 Prompt.pdf                 2,4 MB          [×] │
│ 📄 Notes.md                   24 KB           [×] │
│ 📄 Example.docx               80 KB           [×] │
│ Đích nhập: [Tự tạo chủ đề từ tài liệu       ⌄]     │
│ Thư mục:   [Chưa phân loại                  ⌄]     │
│ Xử lý: Tự động · AI cục bộ nếu đã cho phép         │
│          [AI Offline] (chỉ khi cần thay đổi)       │
│                              [Hủy] [Nhập tài liệu] │
└───────────────────────────────────────────────────┘
```

Popup 560 rộng, padding 16–24, danh sách cuộn, footer cố định. Từ danh sách chung, mặc định tạo chủ đề theo từng tài liệu, tự đặt tên từ tên/nội dung nguồn; khi nhập vào chi tiết chủ đề, mặc định gắn vào chủ đề đó; cho người dùng đổi đích sang chủ đề đã có hoặc tạo một chủ đề cho cả nhóm nếu chủ động muốn. Không hỏi cấu hình từng bài, loại game, độ khó, template hoặc số lượng nội dung. Thư mục mặc định là thư mục đang lọc nếu hợp lệ, còn lại Chưa phân loại. Tên mới tránh trùng bằng hậu tố xác định, không ghi đè.

| ID | Nút/điều khiển | Hành vi |
|---|---|---|
| IMP-01 | Thêm tài liệu | Mở picker bổ sung, giữ danh sách đã chọn |
| IMP-02 | X cạnh file | Bỏ file khỏi danh sách chưa nhập, không xóa file ngoài |
| IMP-03 | Đích nhập | Tự tạo chủ đề / chủ đề hiện có / một chủ đề mới cho nhóm; chọn một lần nếu cần |
| IMP-04 | Thư mục | Chọn thư mục hợp lệ khi tạo chủ đề |
| IMP-05 | AI Offline | Mở Cài đặt AI, giữ nguyên danh sách và đích nhập |
| IMP-06 | Nhập tài liệu | Xác minh truy cập, đưa job vào hàng đợi, đóng popup |
| IMP-07 | Hủy/X/Esc | Bỏ lựa chọn chưa nhập; không tạo dữ liệu |
| IMP-08 | Kéo thả | Hiện overlay viền đứt, khi drop mở cùng popup |

Không có AI: dùng xử lý tiêu chuẩn; không bật popup ép tải model. Có AI và đã cho phép: tự chọn sử dụng khi cần, nội dung có cấu trúc ưu tiên phương thức không AI. Nếu xử lý bằng quy tắc không thể tạo nội dung ôn chất lượng, báo thiếu thay vì bịa. Có thể mở Cài đặt từ thông báo và quay về đúng đích nhập; không tự thực hiện lại job thành công. Cảnh báo mềm đối với file lớn (mốc đề xuất 100 MB); không đặt giới hạn cứng tùy ý, kiểm tra dung lượng/khả năng xử lý thực.

## 5.2. Popup và ngoại lệ khi nhập

| UI | Nội dung | Nút và quy tắc |
|---|---|---|
| Trùng file (520) | Tên file, chủ đề đã tồn tại; trùng bằng hash nội dung, không chỉ tên | Bỏ qua (mặc định), Nhập bản riêng, Áp dụng cho các file trùng còn lại, Hủy phần còn lại; không ghi đè nội dung |
| PDF có mật khẩu (420) | Tên file, ô mật khẩu, hiện/ẩn, lỗi mật khẩu | Mở tài liệu, Thử lại, Bỏ qua; không lưu mật khẩu/log |
| File không hợp lệ | Hiện ngay trên hàng file/tác vụ | Xem chi tiết, Bỏ qua/loại, Thử lại nếu có thể; file còn lại tiếp tục |
| Thiếu dung lượng | Dung lượng cần và khả dụng thực | Mở Cài đặt > Dữ liệu, Thử lại, Hủy tác vụ |
| Thiếu AI | Giải thích tính năng cần model nếu không thể xử lý tương đương | Dùng phương thức không AI nếu phù hợp, Mở AI Offline, Để sau; giữ dữ liệu hợp lệ |
| OCR/nguồn không đủ rõ | Danh sách phần chưa đọc được hoặc cần kiểm tra | Mở phần cần kiểm tra, Học phần hợp lệ, Để sau |
| Xác nhận dừng tác vụ (420) | Phạm vi file/job, phần kết quả đã lưu | Tiếp tục, Hủy tác vụ; không xóa phần đã lưu hợp lệ |
| Thoát ứng dụng đang chạy job (420) | Tác vụ chưa hoàn thành | Ở lại, Dừng an toàn và thoát; đánh dấu gián đoạn để khôi phục |

Các lỗi cần nêu: file rỗng, không đọc được, mất quyền, file hỏng, định dạng không hỗ trợ, JSON sai schema, PDF scan cần OCR local, OCR thấp, bảng phức tạp, thiếu tài nguyên/AI lỗi. Không coi tài liệu được copy vào vùng tạm là đã nhập thành công. Lưu bản nguồn trong ứng dụng để offline; giữ file ngoài nguyên trạng; chỉ tham chiếu nguồn đã lưu hoặc nguồn thiếu có cảnh báo.

## 5.3. Panel tiến độ nhập và phân tích

Vị trí: vùng tác vụ dưới phải của cửa sổ chính, rộng đề xuất 360–420; bản thu gọn một dòng có số tác vụ đang chạy/lỗi. Không che nút học chính; ở Compact nằm trong vùng nội dung hoặc panel riêng có thể đóng.

```text
┌── Đang chuẩn bị kiến thức · 1/3 ─── [Thu gọn] ─┐
│ Prompt.pdf     Đang phân tích                  │
│ [██████░░░░░░] 60% (chỉ khi đo được)     [Hủy] │
│ Notes.md       Sẵn sàng học             [Mở]  │
│ Example.docx   Cần kiểm tra một phần [Chi tiết]│
│                            [Hủy phần còn lại] │
└───────────────────────────────────────────────┘
```

| Trạng thái | Hiển thị/hành động |
|---|---|
| Chờ | Nhãn chờ; hủy trước khi bắt đầu |
| Đọc/OCR/Phân tích/Xác minh/Lưu | Tên giai đoạn, tiến độ theo dữ liệu đo được; indeterminate nếu không biết tổng |
| Thành công | Mở chủ đề/Học ngay; tự thu gọn khi tất cả thành công |
| Một phần | Mở phần hợp lệ hoặc phần cần kiểm tra; giữ thông tin đến khi người dùng xử lý/đóng |
| Lỗi | Xem lý do, Thử lại, Bỏ qua; không báo thành công |
| Đang hủy | Khóa nút hủy lặp; dừng ở điểm an toàn |
| Đã hủy/Gián đoạn | Giữ phần đã commit; tiếp tục/thử lại nếu thích hợp |

Tác vụ nhập theo hàng đợi, mặc định tuần tự; không làm khóa UI, thay tab/minimize/đóng Cài đặt vẫn chạy nếu tiến trình app còn sống. Không chạy nền sau khi thoát. Khi crash, khôi phục trạng thái job theo điểm ghi an toàn; không tự nhân đôi chủ đề. Không sử dụng % giả dựa vào thời gian. Nhập/AI ưu tiên thấp hơn phiên học; nếu thiếu tài nguyên, trì hoãn tác vụ và ghi rõ trạng thái.

## 5.4. Global Search

Popup rộng 600, giữa cửa sổ chính, mở qua Sidebar hoặc ⌘K. Ô nhập trên cùng, nút X xóa từ khóa và X/Esc đóng. Bên dưới nhóm Chủ đề / Bài học / Tài liệu / Nội dung ôn (chỉ metadata cần thiết trước khi mở khóa). Kết quả có tên, breadcrumb, loại, đoạn khớp an toàn; highlight từ khóa; không hiển thị đáp án của câu/thẻ đang khóa. Khi ô trống: tối đa vài mục gần đây; không dùng nội dung mẫu. Tìm không phân biệt hoa/thường và dấu tiếng Việt (đ→d), FTS hoặc index tương đương; debounce 150ms, tối đa 20 kết quả đầu, tải tiếp khi cần. Không hiển thị kết quả truy vấn cũ nếu người dùng đã nhập từ khóa khác. Kết quả đã xóa không được mở.

```text
┌──────────────────── Tìm kiếm ─────────────────── ×┐
│ [⌕ Tìm trong kiến thức...                    ×]  │
│ CHỦ ĐỀ                                             │
│ AI & Prompt                 Công nghệ          › │
│ BÀI HỌC                                            │
│ Context là gì?              Chương 1           › │
│ TÀI LIỆU                                           │
│ Prompt Engineering.pdf      AI & Prompt        › │
│ ↑↓ Điều hướng   Enter Mở   Esc Đóng                │
└───────────────────────────────────────────────────┘
```

↑↓ chọn, Enter mở, Esc đóng, click ngoài đóng. Mở chủ đề vào Thư viện; mở bài vào đúng bài đọc nếu người dùng chọn hành động học; mở nguồn vào Source Viewer; ôn luyện phải qua cùng bộ điều kiện mở khóa như tab Học tập. Không có kết quả: thông báo và nút xóa từ khóa. Lỗi tìm kiếm khác trạng thái không kết quả; cho thử lại. Tìm kiếm nội bộ tab Thư viện và Source Viewer sử dụng ⌘F, không trùng ngữ cảnh với ⌘K.

---

# 6. Tab Tổng quan

## 6.1. Vai trò và bố cục

Mục tiêu: trả lời nhanh ba câu hỏi: học tiếp ở đâu, cần ôn gì, tiến độ đến đâu. Không thêm chart phức tạp, banner, AI upsell, danh sách dài hoặc lịch ngày riêng. Kế thừa Sidebar và Header chung.

```text
┌────────────────────────────── Tổng quan ─────────── [+ Nhập tài liệu] ┐
│ Không gian học tập                                                   │
│ Tiếp tục học và củng cố kiến thức.                                    │
│                                                                     │
│ Học tập hôm nay                                                      │
│ ┌─────────────────────────────┐  ┌────────────────────────────────┐ │
│ │ HỌC TIẾP                    │  │ ÔN TẬP HÔM NAY                  │ │
│ │ AI & Prompt                 │  │ 24 thẻ đến hạn                 │ │
│ │ Chương 1 · Bài 3 · Slide 2/5│  │ 3 chủ đề đã học                │ │
│ │ [Tiến độ chủ đề]            │  │                                │ │
│ │ [Học tiếp →]                │  │ [Bắt đầu ôn tập]               │ │
│ └─────────────────────────────┘  └────────────────────────────────┘ │
│ Chủ đề gần đây                                          [Xem thư viện]│
│ ┌────────────────┐ ┌────────────────┐ ┌────────────────┐           │
│ │ AI & Prompt    │ │ Thiết kế UI/UX  │ │ Lập trình Rust  │           │
│ │ Chương đang học│ │ Chương đang học │ │ Chương đang học │           │
│ │ 2/9 bài        │ │ 7/10 bài       │ │ 5/8 bài         │           │
│ └────────────────┘ └────────────────┘ └────────────────┘           │
│ Tiến độ tổng thể                                                     │
│ [Số chủ đề]                      [Số bài hoàn thành / tổng]  [%]      │
└─────────────────────────────────────────────────────────────────────┘
```

| Vùng | Vị trí và kích thước |
|---|---|
| Header | 56; tên tab trái, nhập tài liệu phải |
| Heading | H1 28, subtitle 14; cách header 24–32 |
| Học tập hôm nay | 2 card tỷ lệ 60/40, gap 16; chiều cao mục tiêu 152–180, tự tăng theo nội dung |
| Chủ đề gần đây | Tối đa 3 card, tiêu đề nhóm 18, card padding 16, gap 16 |
| Tiến độ tổng thể | Strip compact, 2 cụm (chủ đề + bài hoàn thành/%); không lặp số thẻ ôn |

## 6.2. Nút và tương tác

| ID | Nút | Hành vi |
|---|---|---|
| DSH-01 | + Nhập tài liệu | Smart Import chung |
| DSH-02 | Học tiếp | Mở đúng phiên/slide/giai đoạn đang dở được đề xuất |
| DSH-03 | Bắt đầu học | Mở bài đầu hợp lệ nếu chưa học |
| DSH-04 | Bắt đầu ôn tập | Mở hàng đợi Flashcard đến hạn toàn thư viện |
| DSH-05 | Tiếp tục ôn tập | Khôi phục hàng đợi đang dở, không tạo trùng |
| DSH-06 | Card chủ đề gần đây | Mở chi tiết chủ đề Thư viện; toàn card là một vùng click |
| DSH-07 | Xem thư viện | Chuyển danh sách Thư viện |
| DSH-08 | Học thẻ mới/Ôn thêm | Chỉ khi không có thẻ đến hạn và có dữ liệu phù hợp |
| DSH-09 | Thử lại | Chỉ khi đọc dữ liệu thất bại |

Không thêm menu ba chấm cho card gần đây. Không lặp chủ đề ở Sidebar. Nút Học tiếp phải trực tiếp vào phiên; không bắt người dùng chọn lại hình thức hay chapter. Nếu chưa có phiên, đề xuất bài chưa hoàn thành của chủ đề gần nhất; nếu chưa có chủ đề đã chọn, chọn chủ đề học được gần nhất; nếu nhiều chủ đề và chưa có lịch sử, mở UI-017 để chọn chủ đề. Nếu toàn bộ đã đọc, đề xuất ôn chưa hoàn thành hoặc ôn lại. Nếu mục resume bị xóa, tìm mục hợp lệ kế tiếp; nếu không còn, về lộ trình/empty state. Phiên FSRS toàn thư viện quản lý ở card ôn riêng để không tạo hai nút cùng một phiên.

## 6.3. Ôn tập và số liệu

Đếm số thẻ riêng biệt đến hạn `due_at <= now`, gồm quá hạn, chỉ những thẻ đủ điều kiện kiến thức (chương đã đọc xong hoặc phần cũ vẫn đủ điều kiện theo chính sách phiên bản), không bị đình chỉ vì lỗi. Thẻ mới chưa có lịch là nhóm khác. Card ghi rõ phạm vi toàn thư viện và số chủ đề. Nếu phiên đang dở, hiển thị Tiếp tục ôn tập và số còn lại trong hàng đợi; không tự áp dụng lại lượt đã chấm. Không ghi đã ôn nếu chỉ mở thẻ.

Tiến độ tổng thể: số chủ đề đang hoạt động hợp lệ và số bài hoàn thành/tổng bài hợp lệ; loại nháp chưa sử dụng, mục xóa; bài đang cần học lại không tính hoàn thành phiên bản hiện hành; không cộng điểm game/Q&A vào số bài. Nếu không có mẫu số hiển thị Chưa có bài học (—), không báo 100%. Cập nhật khi ghi dữ liệu, trở lại cửa sổ/đổi ngày, hoặc đến mốc due tiếp theo; không polling thường trực. Card gần đây là tối đa 3 chủ đề riêng biệt có last_access học/xem; nếu chưa có lịch sử dùng tiêu đề Chủ đề mới, sắp theo ngày tạo.

## 6.4. Trạng thái giao diện

| Trạng thái | Nội dung và CTA |
|---|---|
| Lần đầu/thư viện trống | Empty state ở giữa vùng nội dung, tiêu đề Bắt đầu kiến thức đầu tiên; Nhập tài liệu, không card dữ liệu giả |
| Có tài liệu nhưng chưa có bài | Mở Thư viện/xem tác vụ hoặc phần cần kiểm tra |
| Đang nhập | Panel tác vụ nonblocking, tiếp tục dùng dữ liệu cũ |
| Có phần sẵn sàng | Học phần hợp lệ ngay, thông báo phần còn lại ở tác vụ |
| Chưa từng học | Bắt đầu học, đề xuất chủ đề hợp lệ |
| Tất cả bài đã đọc | Ôn luyện hoặc Tổng ôn; không đề xuất bài không tồn tại |
| Không có Flashcard | Hiện chưa có thẻ, không nút ôn rỗng |
| Có thẻ nhưng không đến hạn | Đã hết thẻ đến hạn; đề xuất thẻ mới/ôn thêm nếu đủ điều kiện |
| Đã ôn hôm nay | Chỉ ghi khi có lượt đánh giá thực; không đồng nhất với không có thẻ đến hạn |
| Lỗi đọc dữ liệu | Thông báo lỗi + Thử lại; không giả dạng thư viện trống |

Responsive: ≥1200 chiều rộng hiệu dụng: 2 card học, 3 recent; 1000–1199: sidebar thu gọn tự động, 2/3 card nếu đủ; 760–999: card học một cột, recent 1–2 cột, strip wrap; nếu zoom làm chiều rộng hiệu dụng thấp hơn, tiếp tục reflow 1 cột. Toàn nội dung cuộn dọc, không cắt footer và CTA.

---

# 7. Tab Thư viện

## 7.1. Vai trò

Thư viện quản lý kiến thức và nguồn; ưu tiên danh sách sẵn sàng học, không bắt người dùng làm công việc biên tập trước khi học. Tất cả nội dung học được ứng dụng tự tạo và phân bổ. Chỉnh sửa nâng cao chỉ mở khi chủ động cần quản lý/sửa lỗi. Không sử dụng Thư viện làm nơi chấm điểm hoặc chơi game chính thức.

## 7.2. Màn hình danh sách chủ đề

```text
┌───────────────────────────── Thư viện ───────────── [+ Nhập tài liệu] ┐
│ Thư viện kiến thức                                        [+ Tạo mới]│
│ [⌕ Tìm chủ đề/tài liệu… ×] [Tất cả thư mục ⌄] [Trạng thái ⌄] [Sắp xếp⌄]│
│ 6 chủ đề · 9 tài liệu                                [Quản lý thư mục]│
│ ┌────┬───────────────────────┬───────────┬─────────┬───────────┬────┐ │
│ │ □  │ Chủ đề                │ Thư mục   │ Tiến độ │ Trạng thái│    │ │
│ ├────┼───────────────────────┼───────────┼─────────┼───────────┼────┤ │
│ │ □  │ AI & Prompt           │ Công nghệ │ 2/9 bài │ Sẵn sàng  │ ⋯  │ │
│ │    │ 2 tài liệu · 3 chương │           │ ███░░░  │ học       │    │ │
│ │ □  │ Thiết kế UI/UX        │ Thiết kế  │ 7/10    │ Sẵn sàng  │ ⋯  │ │
│ │ □  │ Tài liệu mới          │ Chưa phân │ —       │ Đang xử lý│ ⋯  │ │
│ └────┴───────────────────────┴───────────┴─────────┴───────────┴────┘ │
└─────────────────────────────────────────────────────────────────────┘
```

Header 56, H1 28, filter row 36, count bar 32–36, list header 36–40, row tối thiểu 56–64. Bảng dùng 1 khung viền, không card nhiều lớp; checkbox 40px cột hit area, chủ đề flex tối thiểu 240, thư mục 120–150, tiến độ 110–140, trạng thái 120–150, menu 36–44; trên cửa sổ hẹp kết hợp metadata thành hai dòng và filter vào dropdown, không ép bảng cuộn ngang toàn trang. Không Sidebar thư mục thứ hai.

| ID | Nút/điều khiển | Hành vi |
|---|---|---|
| LIB-01 | + Nhập tài liệu | Smart Import |
| LIB-02 | + Tạo mới | Menu: Chủ đề mới / Thư mục mới |
| LIB-03 | Tìm kiếm | Tìm tên chủ đề, file nguồn; accent-insensitive, debounce 150ms |
| LIB-04 | X từ khóa | Xóa search, giữ filter khác |
| LIB-05 | Lọc thư mục | Tất cả / Chưa phân loại / thư mục người dùng |
| LIB-06 | Lọc trạng thái | Tất cả / Sẵn sàng học / Cần kiểm tra / Chưa có bài học / Đang xử lý |
| LIB-07 | Sắp xếp | Gần đây nhất, Mới tạo nhất, A–Z, Z–A, Tiến độ thấp/cao |
| LIB-08 | Xóa bộ lọc | Reset từ khóa, thư mục, trạng thái; giữ lựa chọn sort hiện tại |
| LIB-09 | Quản lý thư mục | Mở panel quản lý |
| LIB-10 | Dòng chủ đề | Mở chi tiết, không khởi tạo phiên tự động |
| LIB-11 | Checkbox hàng/header | Chọn riêng hoặc tất cả kết quả đang hiển thị; không chọn mục ngoài phạm vi lọc |
| LIB-12 | Ellipsis | Menu ngữ cảnh chủ đề |
| LIB-13 | Tải thêm/cuộn | Khi danh sách dài, lấy thêm hoặc virtualize; giữ vị trí |

"Gần đây nhất" = lần truy cập gần nhất (đọc/xem/học), nếu chưa truy cập dùng ngày tạo; sort ổn định theo ID khi bằng nhau. Tên sort theo locale tiếng Việt, không phân biệt hoa/thường; tìm kiếm không dấu nhưng tên gốc giữ nguyên. Một chủ đề có thể thỏa nhiều filter (đang xử lý và vẫn sẵn sàng). Nhãn chính ưu tiên đang xử lý > cần kiểm tra > chưa có bài > sẵn sàng, có chú thích nếu vẫn học được. Tiến độ tách khỏi readiness/job. Không mất filter/sort/scroll khi quay lại từ chi tiết.

## 7.3. Tạo chủ đề, thư mục và quản lý thư mục

Dialog Tạo mới 420–480, dùng chung hai loại, mở từ menu đã chọn:

```text
┌── Tạo chủ đề ─────────────────────────── × ┐
│ Tên chủ đề * [___________________________] │
│ Mô tả (không bắt buộc) [_________________] │
│ Thư mục [Chưa phân loại                 ⌄] │
│                              [Hủy] [Tạo]  │
└──────────────────────────────────────────┘
```

Tên bắt buộc, trim khoảng trắng, tối đa đề xuất 100 ký tự; mô tả tối đa 1000. Thư mục một cấp, tên duy nhất toàn thư viện; chủ đề duy nhất trong cùng thư mục (so sánh Unicode NFC, trim, không phân biệt hoa thường; không loại dấu để tránh đồng nhất sai tên). Tên trùng báo lỗi inline và gợi ý hậu tố, không ghi đè. Tạo thư mục chỉ có tên. Tạo chủ đề thủ công không bắt buộc thêm nguồn ngay; mở chi tiết rỗng với CTA Nhập tài liệu. Hủy/X/Esc không thay đổi dữ liệu.

Panel Quản lý thư mục rộng 340–400 hoặc dialog 480 khi hẹp: danh sách tên + số chủ đề, + Thêm thư mục, pencil Đổi tên, trash Xóa, X/Đóng. Thư mục Chưa phân loại cố định, không đổi tên hoặc xóa. Xóa thư mục chỉ di chuyển chủ đề về Chưa phân loại, không xóa chủ đề; nếu có trùng tên, hiển thị tên đích được tự thêm hậu tố hoặc cho đổi trước khi xác nhận; commit cùng giao dịch. Đổi tên kiểm tra trùng, thay đổi metadata không ảnh hưởng học.

## 7.4. Menu chủ đề và thao tác nhiều mục

| Menu chủ đề | Hành vi |
|---|---|
| Mở | Mở trang chi tiết |
| Bắt đầu học / Học tiếp | Vào phần đọc hoặc phiên đủ điều kiện; disabled/giải thích nếu chưa có bài hợp lệ |
| Chỉnh sửa thông tin | Dialog tên, mô tả, Lưu/Hủy |
| Di chuyển | Dialog thư mục đích, báo trùng, Di chuyển/Hủy |
| Nhân bản | Dialog tên mới + thư mục, tạo bản kiến thức riêng, không sao chép tiến độ/FSRS/lịch sử |
| Xuất kiến thức | Chọn file JSON native; không phải backup đầy đủ |
| Xóa | Dialog ảnh hưởng dữ liệu |

Khi có checkbox được chọn, thanh thao tác thay vùng count: `Đã chọn n | Di chuyển | Xuất | Xóa | Bỏ chọn`. Checkbox header có trạng thái indeterminate. Bỏ chọn khi thay filter/search để tránh thao tác ngoài phạm vi; sort giữ lựa chọn theo ID trong tập đang hiển thị. Các mục đang ghi/chỉnh sửa/xử lý xung đột không được xóa/di chuyển, hiển thị lý do. Bulk xử lý xác nhận theo số mục, cảnh báo trùng tên đích, thông báo thành công/lỗi từng mục nếu không thể hoàn thành tất cả; không tuyên bố toàn bộ thành công khi chỉ một phần. Không tự hủy job để thực hiện bulk. Xuất một hoặc nhiều chủ đề đều dùng một gói JSON duy nhất có `schema_version`, `topics[]` và metadata nguồn/tham chiếu; một chủ đề là mảng một phần tử. Không tạo hàng loạt file riêng; không ghi đè file hiện có nếu chưa xác nhận native.

## 7.5. Trang chi tiết chủ đề — bố cục mặc định

```text
┌──────────────── Thư viện / Công nghệ / AI & Prompt ──────────────────┐
│ [← Thư viện]                                                         │
│ AI & Prompt                           [Học tiếp →]           [⋯]     │
│ Mô tả ngắn · 2 nguồn · 3 chương · 2/9 bài · Sẵn sàng học             │
│ ── Tiến độ đọc ──────────────────────────────────────────────────── │
│ [Nội dung] [Slide] [Flashcard] [Q&A] [Mini Game]                       │
│                                                                     │
│ Tài liệu nguồn                                  [+ Thêm tài liệu]    │
│ Prompt.pdf         24 trang · Đã chuẩn bị      [Xem nguồn] [⋯]       │
│ Notes.md           Đã chuẩn bị                 [Xem nguồn] [⋯]       │
│                                                                     │
│ Lộ trình kiến thức                          [Chỉnh sửa nâng cao]     │
│ ▾ Chương 1. Nền tảng                       2/3 bài                  │
│    ✓ Bài 1  Prompt là gì?                 4 Slide                  │
│    ✓ Bài 2  Các thành phần                6 Slide                  │
│    ◉ Bài 3  Nguyên tắc cơ bản             5 Slide       [Học tiếp] │
│    Tổng kết chương                        Chưa hoàn thành           │
│ ▸ Chương 2. Kỹ thuật                                                │
│ ▸ Chương 3. Ứng dụng                                                │
│ [Phần cần kiểm tra · n mục] (chỉ hiện khi có lỗi/đánh dấu)             │
└─────────────────────────────────────────────────────────────────────┘
```

Breadcrumb về thư viện/ thư mục, giữ trạng thái danh sách trước. Tiêu đề 28, metadata 12–14, mô tả tối đa vài dòng rồi mở rộng; CTA chính Bắt đầu học/Học tiếp/Ôn lại/Hoàn thiện kiến thức tùy trạng thái, không hiện nút học rỗng. Header dưới có thanh tiến độ đọc, số chương/bài/nguồn; tab phụ 5 mục là điều hướng trong chủ đề, không tăng menu chính. Mặc định Nội dung; giữ tab khi trở lại cùng chủ đề. Tab phụ có thể cuộn ngang ở Compact, không mất tên hoặc focus.

Nội dung: danh sách nguồn, lộ trình chương có thể mở rộng, phần cần kiểm tra khi có. Slide/Flashcard/Q&A/Mini Game: mặc định thống kê và danh sách xem trước/quản lý; CTA học chỉ mở qua gate Học tập. Không chấm điểm khi xem trước trong Thư viện. Khi chưa học chương, có thể xem metadata và quản lý dữ liệu theo nhu cầu chỉnh sửa nâng cao, nhưng chế độ ôn chính thức và hiển thị đáp án trong luồng học vẫn bị khóa. Không dùng trình xem trước như đường tắt tạo lượt học/đánh giá. Chỉnh sửa nâng cao có nhãn rõ là biên tập, không phải luyện tập. Mọi thao tác tạo/sửa thủ công chỉ tùy chọn.

**Khóa bố cục:** năm tab con là một thanh điều hướng duy nhất dưới metadata; không thêm bốn card chức năng song song hoặc sidebar thứ hai. Nội dung mặc định gồm nguồn trước, lộ trình sau, phần cần kiểm tra ở cuối. Các nút sửa/tạo/xóa cấp bài và dữ liệu ôn chỉ hiện khi bật Chỉnh sửa nâng cao; quay về chế độ thường giữ tab/scroll và không mất bản nháp. Trạng thái khi học chưa mở khóa chỉ cho xem metadata thông thường; thao tác biên tập là ngữ cảnh riêng.

## 7.6. Nút chi tiết chủ đề và nội dung

| ID | Nút | Hành vi |
|---|---|---|
| TOP-01 | Quay lại/breadcrumb | Khôi phục filter, sort, scroll; click thư mục mở danh sách lọc |
| TOP-02 | Học tiếp/Bắt đầu/Ôn lại | Vào Học tập, kiểm tra readiness/gate |
| TOP-03 | ⋯ | Menu chủ đề (mở, sửa, di chuyển, nhân bản, tổng hợp lại, xuất, xóa) |
| TOP-04 | Tab Nội dung/Slide/Flashcard/Q&A/Mini Game | Đổi nội dung xem, không sinh dữ liệu mới |
| TOP-05 | + Thêm tài liệu | Smart Import đích là chủ đề hiện tại |
| TOP-06 | Xem nguồn | Source Viewer |
| TOP-07 | ⋯ nguồn | Mở ngoài, tổng hợp lại, xuất bản gốc, gỡ liên kết |
| TOP-08 | Chevron chương | Mở/thu gọn danh sách bài |
| TOP-09 | Dòng bài / Xem | Mở nội dung đọc preview hoặc chi tiết bài; không tính hoàn thành |
| TOP-10 | Học bài | Mở phiên đọc tương ứng |
| TOP-11 | Chỉnh sửa nâng cao | Mở công cụ quản lý chương/bài và các mẫu nội dung |
| TOP-12 | Phần cần kiểm tra | Mở panel chỉ khi có lỗi, nháp hoặc đánh dấu |

## 7.7. Source Viewer dùng chung Thư viện và Học tập

Panel bên phải 360–520, resizable trong khoảng khả dụng, chia dọc với vùng đọc; nếu hẹp mở màn hình nguồn riêng có nút Quay lại. Header tên tài liệu, nguồn/tham chiếu, X đóng. Thanh công cụ PDF: Trang trước, ô số trang, tổng trang, Trang sau, zoom −/+, %/vừa chiều rộng, tìm trong nguồn, mở ngoài. Body cuộn trang hiện tại; render lazy PDF, không nạp mọi trang. MD/DOCX/TXT/JSON dùng preview trích xuất theo đoạn/mục/đường dẫn dữ liệu, hỗ trợ tìm từ và điều hướng kết quả; không giả lập số trang Word. Hình ảnh bảng và đoạn code giữ tỷ lệ, cuộn ngang cục bộ. Highlight chỉ khi mapping đáng tin cậy. Nếu nhiều nguồn, dropdown chọn nguồn/điểm tham chiếu; mở đúng trang/đoạn. Tìm trong nguồn dùng ⌘F, ô xóa, trước/sau kết quả; PDF scan không có text layer thì tìm qua OCR đã có hoặc thông báo không hỗ trợ, không tự đoán.

```text
┌──── Nội dung đang xem ──────┬───── Prompt.pdf ─────────── [×] ┐
│ Bài/Slide/Flashcard          │ [‹] [7] / 24 [›] [-]100%[+]   │
│ Nội dung có tham chiếu       │ [Vừa chiều rộng] [Tìm] [Mở ngoài]│
│ [Nguồn: Trang 7]             │ ┌──────────────────────────┐   │
│                             │ │ Văn bản nguồn / highlight│   │
│                             │ └──────────────────────────┘   │
└─────────────────────────────┴───────────────────────────────┘
```

Nếu thiếu file nguồn: giữ nội dung học hợp lệ, báo không thể đối chiếu, cho mở Thư viện/tìm lại nguồn. Mở ngoài dùng bản lưu trong app ở ứng dụng mặc định; không tin thay đổi file ngoài, nếu cần cập nhật phải nhập/đối chiếu. Xuất bản gốc dùng Save picker. Gỡ nguồn chỉ gỡ liên kết với chủ đề, giữ bản sao nếu còn tham chiếu từ bài/phiên/chủ đề khác; chỉ dọn khi không còn tham chiếu cần giữ. Không xóa file gốc ngoài app.

## 7.8. Chỉnh sửa nâng cao — chương và bài học

Mở từ TOP-11, dùng chung layout editor; không ép người dùng vào editor sau nhập. Chương: thêm, đổi tên/mô tả, sắp xếp, xóa; bài: thêm, chỉnh sửa, xem trước, di chuyển trong lộ trình, nhân bản, xóa. Mọi thao tác có ảnh hưởng gate/tiến độ phải thông báo số mục bị ảnh hưởng; reorder thuần túy không reset tiến độ. Khi di chuyển bài giữa chương, cập nhật phạm vi ôn và liên kết, kiểm tra lại điều kiện chương. Tổng kết được dựng từ nội dung chương; nếu sửa tay vẫn qua kiểm tra căn cứ.

```text
┌── [← Quay lại] Chỉnh sửa bài · Chương 1 ─── [Lưu nháp] [Lưu áp dụng] ┐
│ Tiêu đề [______________________________]                              │
│ ┌───── Nội dung / Markdown ───────────┬──── [Xem trước] [Nguồn] ────┐ │
│ │ [B I H List Code Table Undo Redo]   │ Template cố định            │ │
│ │ Văn bản, định nghĩa, ví dụ          │ hoặc Source Viewer          │ │
│ │ bảng, code, liên kết nguồn         │                             │ │
│ │ [+ Tham chiếu nguồn]               │                             │ │
│ └────────────────────────────────────┴─────────────────────────────┘ │
│ Từ khóa / ghi chú (tùy chọn)       [So sánh phiên bản]                 │
└─────────────────────────────────────────────────────────────────────┘
```

Editor toàn vùng nội dung, hai cột ~50/50 khi đủ chỗ, Compact chuyển tab soạn/xem trước/nguồn, footer/header hành động cố định. Tiêu đề, nội dung Markdown có cấu trúc, ví dụ, từ khóa, ghi chú, tham chiếu nguồn. Toolbar: Bold/Italic/Heading/List/Code/Table, Undo/Redo; thêm nguồn mở selector tài liệu + vị trí. Không chạy script từ Markdown/HTML. Preview dùng renderer thật. Lưu nháp giữ thay đổi riêng không thay thế bản đang học; Lưu áp dụng kiểm tra trường bắt buộc/schema/nguồn và hiển thị ảnh hưởng nếu thay đổi ngữ nghĩa; nếu lỗi giữ editor. So sánh phiên bản: cũ/mới, nguồn, trường thay đổi, số liên kết phụ thuộc. Quay lại/Esc/chuyển tab nếu chưa lưu có dialog dùng chung. ⌘S lưu nháp trong editor có bản nháp; không tự xuất bản thay đổi chưa kiểm tra. Kéo thả reorder có nút lên/xuống và thao tác bàn phím; không làm mất focus.

Nguồn sự thật: nội dung bài học cấu trúc là kiến thức chuẩn; Slide là cách trình bày liên kết với bài. Thay đổi template không đổi nội dung chuẩn. Chỉnh ý nghĩa từ Slide phải cập nhật trường kiến thức tương ứng và đánh dấu các mục dẫn xuất bị ảnh hưởng, không giữ hai đáp án mâu thuẫn độc lập. Sửa chính tả/format giữ tiến độ; thay đổi ngữ nghĩa dùng quy tắc tại mục 8.15.

## 7.9. Tab Slide

Mặc định: bộ lọc chương/bài, tổng số Slide, nút Học bài nếu đủ dữ liệu, danh sách thumbnail (tên, loại, thứ tự) với xem trước lớn. Chế độ chỉnh sửa mới hiện nút Thêm Slide, Chỉnh sửa nội dung, Đổi template, Kéo/Lên/Xuống, Nhân bản, Xóa. Không freeform canvas kiểu PowerPoint. Panel template 480–560, lưới 2–3 cột 8 thumbnail, tên/mô tả, template đang chọn có viền/nhãn, Hủy/Áp dụng. Thay template giữ dữ liệu gốc, trường không tương thích được giữ để chỉnh lại hoặc chọn template khác, không âm thầm xóa. Khi nội dung dài, chia theo ngữ nghĩa ở giai đoạn chuẩn bị, không tự tạo lại chỉ vì zoom. Xóa Slide hiển thị tác động bài/tiến độ, không tự xóa nguồn. 8 template chi tiết ở mục 8.6.

## 7.10. Tab Flashcard

Mặc định: bộ lọc chương/bài và loại (Tất cả/Hỏi đáp/Thuật ngữ/Điền khuyết), tìm kiếm, số thẻ, trạng thái khả dụng, CTA Ôn Flashcard (qua gate). Danh sách có câu/mặt trước, metadata bài, loại, trạng thái; đáp án chỉ hiện khi Xem trước/biên tập. Chỉnh sửa nâng cao: checkbox, thêm, sửa, nhân bản, xóa; không đặt lại lịch từ xem trước.

Dialog editor rộng 480–560: Chương/bài liên kết; loại thẻ; mặt trước; mặt sau; nguồn; preview hai mặt; Hủy / Lưu nháp hoặc Lưu áp dụng. Cloze có câu và vị trí trống/đáp án rõ. Bắt buộc câu/mặt sau hợp lệ. Không cho thẻ trùng nội dung mơ hồ tự tạo. Sửa chính tả giữ lịch; thay đổi ý nghĩa phải cảnh báo thẻ cần học lại, lịch cũ được lưu lịch sử và đặt lại lịch hiện hành theo mục 8.15. Xóa thẻ loại khỏi lịch tương lai, kết quả cũ không bị sửa âm thầm. Preview lật thẻ không có nút FSRS chính thức.

## 7.11. Tab Q&A

Mặc định: bộ lọc chương/bài, loại câu, tìm kiếm, tổng câu hợp lệ, nút Bắt đầu Q&A qua gate; danh sách câu, loại, nguồn, trạng thái, xem trước. Chỉnh sửa nâng cao: thêm, sửa, nhân bản, xóa, chọn nhiều nếu cần. Editor rộng 520–600 hoặc full content nếu câu dài:

| Loại | Trường và điều khiển |
|---|---|
| Trắc nghiệm | Câu hỏi, tối thiểu 2 phương án, mặc định ưu tiên 4 nếu có dữ liệu; radio đúng duy nhất; + Thêm, Xóa, Lên/Xuống, lời giải, nguồn |
| Đúng/Sai | Nhận định, radio đáp án đúng/sai, giải thích, nguồn |
| Tự luận | Câu hỏi, đáp án tham khảo, tiêu chí tự đối chiếu, nguồn |
| Điền từ | Câu chứa ô trống, danh sách đáp án hợp lệ từng ô, biến thể chấp nhận, quy tắc phân biệt chữ hoa/dấu nếu cần, nguồn |

Hủy/Lưu nháp/Lưu áp dụng, preview không ghi điểm. Kiểm tra câu, đáp án, phương án không trùng/không mơ hồ, lời giải có căn cứ. Xóa phương án đang đúng phải yêu cầu chọn đúng mới trước khi lưu. Q&A liên kết game tìm đáp án/điền khuyết; sửa/xóa phải báo các phụ thuộc. Không tự gọi AI trong editor để chấm thử.

## 7.12. Tab Mini Game

Tối đa 4 dòng/card gọn (Ghép cặp, Sắp xếp, Tìm đáp án, Hoàn thiện kiến thức), hiện số bộ/cặp/câu dùng được, phạm vi chương và lý do nếu thiếu dữ liệu. Nút Xem dữ liệu/Chơi khi đủ điều kiện. Không có editor tự thiết kế game, không mã game sinh động. Dữ liệu tái sử dụng kiến thức/Flashcard/Q&A nếu hợp lệ, không tạo ngân hàng độc lập trùng nội dung.

Panel quản lý dữ liệu 520–600 hoặc full content: lọc chương/bài, danh sách bộ, xem trước, thêm/sửa/gỡ liên kết, nguồn. Ghép cặp: thuật ngữ và định nghĩa phân biệt được, ít nhất 2 cặp cho vòng; Sắp xếp: danh sách thứ tự có căn cứ, ít nhất 2 bước; Tìm đáp án: liên kết câu trắc nghiệm hợp lệ, một đáp án đúng; Hoàn thiện: câu có ô trống và nhóm từ lựa chọn rõ ràng, mapping ô/đáp án, quy tắc dùng lại từ. Sửa mục liên kết: chọn Sửa kiến thức gốc hoặc Tạo dữ liệu độc lập có tham chiếu (không mặc định nhân bản). Gỡ khỏi game không xóa kiến thức gốc. Không lưu bộ không đủ dữ liệu vào danh sách playable. Preview không tính điểm chính thức.

## 7.13. Tổng hợp lại và phần cần kiểm tra

Menu Tổng hợp lại mở vùng xác nhận 480–520 hoặc panel nâng cao: nguồn/phạm vi chương, các loại nội dung bị ảnh hưởng, mặc định tất cả phần liên quan; cho thu hẹp phạm vi nếu chủ động. Phương thức tự động theo cấu hình AI, không yêu cầu chọn template. Nút Hủy / Bắt đầu; chạy ở panel tác vụ. Kết quả nhập mới hợp lệ tự sẵn sàng; chỉ regeneration thay bản đang học hoặc phần lỗi/có nghi vấn mới đưa vào danh sách đề xuất/nháp.

```text
┌── Phần cần kiểm tra ─────────────────────── × ┐
│ 3 mục cần kiểm tra · 1 đề xuất cập nhật       │
│ [Tất cả ⌄] [Lý do ⌄]                         │
│ □ Bài 2 · Trích xuất bảng chưa đầy đủ [Mở]     │
│ □ Q&A · Đáp án mâu thuẫn nguồn         [Mở]     │
│ □ Flashcard · Được đánh dấu khi học    [Mở]     │
│   Đề xuất cập nhật chương 1           [So sánh]│
│ [Để sau]                [Áp dụng mục hợp lệ]  │
└───────────────────────────────────────────────┘
```

Panel 480–560; lọc loại/lý do, checkbox nếu có nhiều đề xuất, Mở editor đúng mục, Xem nguồn, So sánh cũ/mới, Lưu nháp, Áp dụng mục hợp lệ, Bỏ đề xuất, Để sau/X. Áp dụng không cho vượt kiểm tra dữ liệu; mục không hợp lệ giữ ở panel. Không bắt người dùng duyệt toàn bộ nội dung AI mới. Báo sai từ Học tập mở đúng mục tại đây; xác định loại lỗi, sửa hoặc khôi phục mục nếu xác nhận đúng; không tự sửa AI ngay. Mục lỗi hiển thị riêng, nội dung tốt vẫn học bình thường.

## 7.14. Popup quản lý, xóa và export

| Popup | Nội dung, nút và phạm vi |
|---|---|
| Đổi tên/thông tin | 420–480; tên/mô tả, Hủy/Lưu, lỗi trùng inline |
| Di chuyển | 420; thư mục đích, danh sách tên xung đột/hậu tố, Hủy/Di chuyển |
| Nhân bản | 420–480; tên/thư mục mới, thông báo không copy tiến độ, Hủy/Tạo bản sao |
| Xóa thư mục | 420; số chủ đề chuyển về Chưa phân loại, Hủy/Xóa thư mục |
| Xóa chủ đề | 420–480; số chương/bài/thẻ/câu/game/lịch ôn bị xóa, Hủy/Xóa |
| Xóa chương/bài | 420–480; liệt kê Slide, liên kết ôn bị ảnh hưởng, Hủy/Xóa; giữ mục không liên quan |
| Xóa Slide/thẻ/câu/game | 420; mô tả phụ thuộc; Hủy/Xóa hoặc Gỡ khỏi game |
| Gỡ tài liệu | 420; nêu phạm vi liên kết và giữ nguồn nếu còn dùng, Hủy/Gỡ |
| Thay đổi ngữ nghĩa | 480; ảnh hưởng phiên/tiến độ/FSRS, Hủy/Xem lại/Lưu áp dụng |
| Chưa lưu | 420; Tiếp tục sửa/Bỏ thay đổi/Lưu nháp và thoát |
| Export | Save picker native; tên gợi ý, xác nhận overwrite native; tiến độ inline, Hủy/Thử lại nếu lỗi |

Xuất JSON kiến thức có schema version, ID/reference đủ tái tạo cấu trúc, chapter/lesson/slide/card/Q&A/game, metadata nguồn; không mặc định chứa binary nguồn, model, lịch sử, FSRS, settings. Khi import lại phải validate, giải quyết ID trùng, báo nếu nguồn binary không đi kèm. Backup đầy đủ thuộc Cài đặt. Không bổ sung thùng rác riêng ở phiên bản này; xóa được xác nhận và hiển thị chính xác phạm vi. Không tự xóa nguồn dùng chung; giữ lịch sử phiên còn tham chiếu nếu cần đối chiếu, hoặc xóa khi người dùng xóa toàn bộ chủ đề/dữ liệu theo phạm vi đã xác nhận.

## 7.15. Trạng thái Thư viện

| Tình huống | Hiển thị |
|---|---|
| Trống | Tiêu đề ngắn, Nhập tài liệu, Tạo chủ đề (phụ) |
| Không có kết quả | Xóa bộ lọc/Tìm lại, không CTA nhập gây hiểu nhầm |
| Thư mục rỗng | Nhập vào thư mục/Tạo chủ đề |
| Chủ đề chưa nguồn/bài | Thêm tài liệu; nếu có nguồn lỗi, xem tác vụ/phần cần kiểm tra |
| Đang chuẩn bị | Tiến độ job riêng, không khóa nội dung cũ |
| Một phần sẵn sàng | CTA Học phần hợp lệ, nhãn còn phần cần kiểm tra |
| Không có thẻ/câu/game phù hợp | Giải thích, không tạo phiên rỗng |
| Nguồn thiếu | Giữ kiến thức; xem lại nguồn/nhập lại nếu cần |
| Lỗi đọc DB | Thử lại; không hiển thị như không có kiến thức |
| Đang chỉnh sửa và có tác vụ xung đột | Giữ editor, không ghi đè; cho lưu nháp/đợi tác vụ an toàn |

---
# 8. Tab Học tập

## 8.1. Vai trò và luồng học bắt buộc

Mở chủ đề mới → giới thiệu chương → đọc từng bài/Slide → hoàn thành các bài → đọc tổng kết chương → xác nhận hoàn thành nội dung → tự mở Flashcard/Q&A/Mini Game đủ dữ liệu → kết quả → chương tiếp theo. Gợi ý thứ tự Flashcard → Q&A → Mini Game, không buộc thứ tự sau khi mở khóa. Người dùng có thể đọc chương/bài bất kỳ; không khóa chương tiếp theo bằng điểm hoặc số game đã chơi. Không được học chính thức Q&A/game từ kiến thức chưa được học.

## 8.2. Giao diện chính Học tập

```text
┌───────────────────────────── Học tập ────────────────────────────────┐
│ Không gian học tập                                                   │
│ Học từng bước, ghi nhớ và củng cố kiến thức.                         │
│ Chủ đề đang học: AI & Prompt                        [Đổi chủ đề ⌄]  │
│ ┌───────────────────────────────────┐ ┌────────────────────────────┐│
│ │ TIẾP TỤC HỌC                     │ │ ÔN TẬP ĐẾN HẠN             ││
│ │ Chương 1 · Nền tảng              │ │ 24 thẻ · Toàn thư viện    ││
│ │ Bài 3 · Slide 2/5                │ │ Kiến thức đã học          ││
│ │ [Học tiếp →]                     │ │ [Ôn tập ngay]             ││
│ └───────────────────────────────────┘ └────────────────────────────┘│
│ Lộ trình học tập                                   2/9 bài hoàn thành│
│ 01 Chương 1. Kiến thức nền tảng      2/3 bài · Đang học         ›    │
│ 02 Chương 2. Kỹ thuật Prompt         3 bài · Chưa học           ›    │
│ 03 Chương 3. Ứng dụng thực tế        3 bài · Chưa học           ›    │
│ [Tổng ôn kiến thức đã học]             [Xem tiến độ]                  │
└─────────────────────────────────────────────────────────────────────┘
```

H1 28, chủ đề row 56–66, card học tiếp/ôn 65/35 gap16 cao ~168 (tự tăng), lộ trình mỗi dòng ~64–72, padding theo màn hình. Không bố trí bốn card Slide/Flashcard/Q&A/Mini Game ngang hàng ở đầu. Tổng ôn chỉ hiện khả dụng nếu có chương đủ điều kiện; nếu chưa, hướng dẫn học.

| ID | Nút | Hành vi |
|---|---|---|
| LRN-01 | Đổi chủ đề | Panel chọn chủ đề 560, search tên/thư mục, X xóa từ khóa, dòng chọn, X/Esc đóng |
| LRN-02 | Bắt đầu học | Mở chương/bài đầu chưa học |
| LRN-03 | Học tiếp | Khôi phục chính xác giai đoạn đọc/ôn của chủ đề |
| LRN-04 | Ôn tập ngay | FSRS đến hạn toàn thư viện |
| LRN-05 | Dòng chương | Mở chi tiết chương/mục lục; ưu tiên bài dở nếu có |
| LRN-06 | Tổng ôn | Chọn ôn luyện trên tập chương đã học |
| LRN-07 | Thu gọn sidebar | Layout chung |
| LRN-08 | Tìm kiếm | Global Search |
| LRN-09 | Nhập tài liệu | Chỉ khi chưa có kiến thức hoặc empty state phù hợp |
| LRN-10 | Xem tiến độ | Panel chi tiết đọc/ôn/kết quả |

Panel chọn chủ đề hiển thị tên, thư mục, số chương đã đọc/tổng, tiến độ; chỉ hiện chủ đề có nội dung đọc khả dụng (hoặc bộ ôn độc lập được gắn nhãn riêng). Chọn tự đóng, lưu phiên cũ và không hỏi lại. Mặc định chủ đề gần nhất còn hợp lệ; nếu bị xóa chọn chủ đề học được gần nhất. Không có kết quả: xóa search, không tự tạo chủ đề.

## 8.3. Khung phiên học

```text
┌── [← Học tập] ── Chương 1 / Bài 3 ── [Tập trung] [Mục lục] [Full] [⋯] ┐
│ ┌─ Mục lục 260–300 ──────┬─────────────────────────────────────────┐ │
│ │ AI & Prompt             │ Thanh tiến độ phiên                     │ │
│ │ 2/9 bài hoàn thành      │                                         │ │
│ │ ▾ Chương 1. Nền tảng    │ ┌───── Learning Canvas ──────────────┐  │ │
│ │   ✓ Bài 1               │ │ BÀI 3 · SLIDE 2/5                  │  │ │
│ │   ✓ Bài 2               │ │ Tiêu đề và nội dung bài học         │  │ │
│ │   ◉ Bài 3               │ │ Giải thích, bảng, ví dụ, nguồn       │  │ │
│ │   ○ Tổng kết            │ │                                     │  │ │
│ │   🔒 Flashcard          │ └─────────────────────────────────────┘  │ │
│ │   🔒 Q&A                │                                         │ │
│ │   🔒 Mini Game          │ [Trước]       [2 / 5]        [Tiếp theo]│ │
│ │ ▸ Chương 2              │ [Đã lưu tiến độ]           [Xem nguồn]│ │
│ │ ▸ Chương 3              │                                         │ │
│ └─────────────────────────┴─────────────────────────────────────────┘ │
└───────────────────────────────────────────────────────────────────────┘
```

Mục lục trái thay Sidebar chính; header 56, footer 64 cố định, canvas cuộn độc lập, thanh tiến độ phản ánh giai đoạn đang học (Slide đã xem/câu đã xử lý/thẻ/vòng), không lẫn tiến độ toàn chủ đề. Tên chương/bài dài wrap hoặc truncate có tooltip. Tập trung ẩn mục lục và điều khiển phụ nhưng vẫn giữ điều hướng, lưu và thoát; Full Screen là native macOS, độc lập với Tập trung.

| ID | Nút | Hành vi |
|---|---|---|
| SES-01 | ← Học tập | Tự lưu và tạm dừng, về màn hình chủ đề |
| SES-02 | Mục lục | Ẩn/hiện outline |
| SES-03 | Tập trung | Ẩn thành phần phụ, khôi phục bố cục khi thoát |
| SES-04 | Full Screen | Native |
| SES-05 | ⋯ | Xem nguồn, cỡ chữ, báo sai, bắt đầu lại, kết thúc; chỉ mục phù hợp |
| SES-06 | Chevron chương | Mở/thu gọn; không reset vị trí học |
| SES-07 | Dòng bài | Mở bài bất kỳ, lưu phiên cũ |
| SES-08 | Tổng kết | Mở khi các bài bắt buộc hoàn thành |
| SES-09 | Flashcard/Q&A/Game | Kiểm tra gate; nếu khóa mở giải thích và Học tiếp |
| SES-10 | Xem nguồn | Source Viewer, giữ trạng thái hiện tại |
| SES-11 | Báo nội dung sai | Dialog đánh dấu |
| SES-12 | Kết thúc | Xác nhận nếu chưa hoàn thành |
| SES-13 | Thử lưu lại | Khi ghi dữ liệu thất bại |

## 8.4. Bài học dạng Slide — màn hình và nút

Slide là bài giảng đủ giải thích, không phải bản tóm tắt từ khóa. Có khái niệm, diễn giải, ví dụ, bảng, quy trình, hình minh họa từ nguồn nếu phù hợp. Không tự bổ sung kiến thức ngoài nguồn để lấp template. Ưu tiên 16:9 ở cửa sổ rộng, không ép tỷ lệ khi chữ lớn hoặc nội dung dài. Canvas tối đa 1120, padding 24–32, chữ theo mục 3.3. Code monospace có sao chép, bảng rộng cuộn riêng, hình ảnh đúng tỷ lệ có mô tả. Slide dài được chia theo ý nghĩa khi chuẩn bị dữ liệu, không sinh lại khi resize.

| ID | Nút | Hành vi |
|---|---|---|
| SLD-01 | Trước | Slide trước, disabled ở đầu bài |
| SLD-02 | Tiếp theo | Slide kế tiếp |
| SLD-03 | Số Slide | Mở panel danh sách/thumbnail 340–400 |
| SLD-04 | Thumbnail | Mở trực tiếp Slide, giữ tiến độ đã xem |
| SLD-05 | Hoàn thành bài | Chỉ ghi khi tất cả Slide bắt buộc đã xem; nếu thiếu, hiện nhãn và nút đến Slide chưa xem |
| SLD-06 | Bài tiếp theo | Mở bài kế; cuối chương đề xuất tổng kết |
| SLD-07 | Tổng kết chương | Đọc tổng kết sau khi tất cả bài bắt buộc hoàn thành |
| SLD-08 | Tăng/giảm chữ | Tỷ lệ nội dung học, áp dụng ngay |
| SLD-09 | Cỡ chữ mặc định | Về 100% nội dung học |
| SLD-10 | Sao chép | Sao chép văn bản/code; không đánh dấu hoàn thành |
| SLD-11 | Xem nguồn | Source Viewer |
| SLD-12 | Báo sai | Dialog báo sai |

Panel Slide: lưới 2–3 thumbnail/cột, số thứ tự, tên, Đã xem/Đang xem/Chưa xem, viền active; X/ESC đóng, scroll/lazy thumbnail, click mở và đóng panel. Không giữ dãy thumbnail cố định làm hẹp canvas. Footer giữ Trước, chỉ số Slide, Tiếp theo; ở Slide cuối thay nút chính bằng Hoàn thành bài. Sau hoàn thành có Bài tiếp theo/Học lại/Quay về lộ trình; không tự chuyển khi người dùng chưa chọn.

## 8.5. Điều kiện hoàn thành, mở khóa và cập nhật

| Mức | Điều kiện |
|---|---|
| Slide đã xem | Render thành công, người dùng đã tiếp cận nội dung; điều hướng/xác nhận sau khi xem, nếu có cuộn bắt buộc đã đến phần cuối; không ghi chỉ vì xuất hiện thumbnail |
| Bài hoàn thành | Tất cả Slide bắt buộc đã xem + nhấn Hoàn thành bài |
| Tổng kết hoàn thành | Đã đọc và xác nhận hoàn thành tổng kết |
| Chương đã đọc xong | Tất cả bài bắt buộc hợp lệ của chương hiện hành + tổng kết; nếu còn phần bắt buộc lỗi/chưa xử lý thì chưa đủ điều kiện |
| Ôn luyện khả dụng | Chương đã đọc xong + nội dung ôn hợp lệ và liên kết đúng kiến thức |
| Đã hoàn thành một hình thức ôn | Hoàn thành ít nhất một phiên đầy đủ hợp lệ của hình thức đó, không cần đạt điểm |
| Chương đã ôn đủ | Đã hoàn thành mỗi hình thức khả dụng ít nhất một phiên; nếu không có hình thức nào thì hiển thị Không có nội dung ôn, không tự ghi đã ôn |
| Chủ đề đã học xong | Tất cả chương hợp lệ đã hoàn thành phần đọc hiện hành; chỉ số ôn riêng |

Không đo thời gian nhìn/đếm ngược bắt buộc. Trạng thái đọc là tiếp cận và xác nhận, không chứng minh hiểu biết. Gate áp dụng mọi điểm vào: Tổng quan, Thư viện, Học tập, tìm kiếm, menu, shortcut. Chương 2 hoàn thành không mở chương 1. Khi cập nhật nội dung, phần ôn của phiên bản cũ đã học và không bị thay đổi vẫn có thể ôn nếu tham chiếu kiến thức xác định được; mục mới/thay đổi chưa học khóa cho đến khi đọc phần cập nhật và tổng kết tương ứng. Nếu không xác định được quan hệ, giữ khóa an toàn. Không cho ôn dữ liệu mới của chương chưa bao giờ hoàn thành. Nhãn Chưa mở khóa khác Không có dữ liệu phù hợp.

Dialog khóa 440: tiêu đề "Học xong chương để mở Q&A" (hoặc Flashcard/Game), danh sách bài/tổng kết đã/chưa hoàn thành, nút Đóng / Tiếp tục học (mở nội dung thiếu đầu tiên). Nếu chưa có dữ liệu ôn thì không dùng dialog khóa, chỉ thông báo không khả dụng.

## 8.6. 19 template nội dung cố định

### 8.6.1. Tám template Slide

| ID | Template | Bố cục / dữ liệu |
|---|---|---|
| S-T01 | Tổng quan | Eyebrow chương/bài, tiêu đề, mô tả ngắn, khối mục tiêu học, phạm vi |
| S-T02 | Khái niệm | Tiêu đề, định nghĩa nổi bật, diễn giải, ví dụ (nếu có căn cứ), nguồn |
| S-T03 | Danh sách | Tiêu đề, intro, các mục có số/bullet + tiêu đề/giải thích; tự wrap |
| S-T04 | So sánh | Hai hoặc nhiều cột theo khái niệm; hàng tiêu chí hoặc khối song song; ở hẹp xếp dọc có nhãn |
| S-T05 | Quy trình | Các bước đánh số/arrow, mỗi bước mô tả; ở hẹp chuyển dọc; không tự bịa thứ tự |
| S-T06 | Bảng biểu | Tiêu đề, bảng header và row, chú thích/nguồn; chia hoặc cuộn bảng khi dài |
| S-T07 | Ví dụ | Khối tình huống/yêu cầu, cách áp dụng, kết quả hoặc phân tích; không tạo ví dụ giả như trích dẫn |
| S-T08 | Tổng kết | Ý trọng tâm, liên kết về bài, nhắc ứng dụng, không thêm kiến thức mới |

Mọi template có cùng header/typography/spacing; tiêu đề ở trên trái, nội dung dưới, khối ví dụ warm, nguồn cuối khối hoặc nút Xem nguồn. Nếu có trường không phù hợp, bỏ khối tùy chọn thay vì để placeholder. Render an toàn dữ liệu Markdown/JSON, không thực thi code mẫu.

```text
[TỔNG QUAN]       [KHÁI NIỆM]        [DANH SÁCH]       [SO SÁNH]
Tiêu đề          Định nghĩa         01. Ý + giải thích A     | B
Mục tiêu         Diễn giải          02. Ý + giải thích Tiêu chí ...
Phạm vi          Ví dụ / nguồn      03. ...            Kết luận

[QUY TRÌNH]      [BẢNG BIỂU]         [VÍ DỤ]           [TỔNG KẾT]
1 → 2 → 3        | Cột | Cột |       Tình huống        ✓ Ý trọng tâm
Mô tả từng bước  | ... | ... |       Cách áp dụng      ✓ Ý trọng tâm
Nguồn            Chú thích           Kết quả/nguồn      Nhắc ứng dụng
```

### 8.6.2. Ba template Flashcard

| ID | Template | Mặt trước | Mặt sau |
|---|---|---|---|
| F-T01 | Hỏi đáp | Câu hỏi rõ ràng | Đáp án + giải thích ngắn nếu có |
| F-T02 | Thuật ngữ | Thuật ngữ | Định nghĩa, phân biệt nếu cần |
| F-T03 | Điền khuyết | Câu chứa ô trống | Đáp án và câu đầy đủ |

### 8.6.3. Bốn template Q&A

| ID | Template | Điều khiển/chấm |
|---|---|---|
| Q-T01 | Trắc nghiệm | Radio/tile chọn đúng một, xác nhận, chấm khách quan |
| Q-T02 | Đúng/Sai | Hai phương án, xác nhận, chấm khách quan |
| Q-T03 | Tự luận | Textarea, đối chiếu đáp án/rubric, tự đánh giá |
| Q-T04 | Điền từ | Input từng ô, xác nhận, so khớp với biến thể hợp lệ |

### 8.6.4. Bốn template Mini Game

| ID | Template | Cơ chế |
|---|---|---|
| G-T01 | Ghép cặp | Hai cột thuật ngữ/định nghĩa, chọn hai thẻ |
| G-T02 | Sắp xếp | Danh sách bước xáo trộn, kéo thả/lên xuống, kiểm tra |
| G-T03 | Tìm đáp án | Câu hỏi, các tile lựa chọn, phản hồi ngay |
| G-T04 | Hoàn thiện kiến thức | Câu/ô trống, nhóm từ, chọn/điền, kiểm tra |

Chỉ 19 template (8+3+4+4). Template editor trong Thư viện không xuất hiện trong phiên học. UI tự chọn mẫu dựa trên dữ liệu đã kiểm tra; người dùng không bắt buộc chọn.

### 8.6.5. Hợp đồng renderer 19 template

Tất cả dùng chung Learning Canvas: nền surface, r12, border1, padding32 ở vùng rộng /24 ở vừa /16 ở hẹp; max-w1120, min-w0; header eyebrow 12/600, title cách eyebrow12, body cách title16, gap block16, source dưới cùng cách16. Mỗi Slide giữ ID và thứ tự, ưu tiên 16:9 nếu đủ chiều cao; không cố định aspect ratio nếu chữ dài. Không thêm ảnh trang trí. Trường optional thiếu thì ẩn cả khối, trường required lỗi thì không đưa mục vào học; lỗi xuất hiện trong Cần kiểm tra. Mọi mục giữ `id`, version, chapter/lesson link và căn cứ nguồn; nguồn thiếu có lý do, không tự bịa.

| Template | Trường bắt buộc về mặt UI | Trường tùy chọn / bố cục cụ thể |
|---|---|---|
| S-T01 | title, objectives[] | intro/scope; mục tiêu trong khối warm, danh sách dọc |
| S-T02 | title, definition, explanation | example; definition ngay dưới title, giải thích body, ví dụ warm |
| S-T03 | title, items[] mỗi mục có text | intro, heading từng mục; số hoặc bullet 32×32, gap12; mỗi mục wrap |
| S-T04 | title, labels[], criteria/blocks tương ứng (≥2 nhóm) | takeaway; cột bằng nhau, gap16; dưới canvas 640 xếp dọc với nhãn tiêu chí |
| S-T05 | title, ordered_steps[] (≥2 bước có thứ tự nguồn) | intro, note; số bước 32, arrow giữa cột, dưới canvas 640 chuyển dọc |
| S-T06 | title, columns[], rows[] đúng số cột | caption; header nền active, cell padding8×12, table scroll ngang cục bộ nếu rộng |
| S-T07 | title, situation, application/explanation | result nếu có nguồn; hai khối situation surface / application warm, xếp dọc |
| S-T08 | title, key_points[] có link nội dung chương | application note; check/bullet + nội dung, không thêm khái niệm mới |
| F-T01 | question, answer | explanation/source; thẻ max-w720, min-h240, padding32, canh giữa câu ngắn |
| F-T02 | term, definition | distinction/example; cùng khung, không hiện đáp án trước lật |
| F-T03 | cloze text, blank mapping, answer | explanation; ô trống có nhãn, mặt sau câu đầy đủ |
| Q-T01 | question, options[] ≥2, exactly-one correct ID | explanation; đáp án một cột, min-h48, label A…; >4 thì dùng chữ kế tiếp và keyboard focus |
| Q-T02 | statement, boolean correct | explanation; 2 nút Đúng/Sai, wrap nếu hẹp |
| Q-T03 | question, reference answer, self-assessment criteria | textarea min-h120; Đối chiếu rồi 3 mức tự đánh giá; không chấm AI |
| Q-T04 | text/blank IDs, accepted answers mỗi ô | explanation/normalization rules; mỗi ô input h40, lỗi/đáp án dưới câu |
| G-T01 | distinct pairs (≥2) | 2 cột thuật ngữ/định nghĩa, 2–6 cặp, card min-h48, gap8; chọn một bên rồi bên kia |
| G-T02 | source-defined ordered steps ≥2 | list dọc, row min48, grip trái, ↑↓ phải; check/đặt lại dưới |
| G-T03 | question, options≥2, correct ID | grid 2 cột, min-h64, gap12; canvas <640 chuyển 1 cột |
| G-T04 | sentence, blanks, word bank, valid mapping | câu trên, ô trống min-h44, chip từ bên dưới wrap; kiểm tra/xóa lựa chọn dưới |

Flashcard rating 4 cột hoặc 2×2, câu hỏi/đáp án dài canh trái và cuộn trong canvas; không giảm font để vừa. Q&A max-w800; game max-w880; tất cả có footer chung, không tách thành engine/UI độc lập. Không hiển thị đáp án bằng aria/tooltip trước lật/chấm. Template chọn tự động ở lúc chuẩn bị, người học không chọn template. Dữ liệu trong các wireframe chỉ là fixture.

## 8.7. Màn hình ôn luyện sau chương

```text
┌─────────────────────────────────────────────────────────┐
│                  ✓ Đã học xong chương 1                │
│                  3/3 bài · Kiến thức nền tảng           │
│ [Flashcard] 12 thẻ · Chưa luyện          [Bắt đầu]       │
│ [Q&A]       10 câu · Chưa luyện          [Bắt đầu]       │
│ [Mini Game] 3 game phù hợp               [Chọn game]     │
│ [Học lại nội dung]       [Xem kết quả]                  │
│                             [Sang chương tiếp theo →]   │
└─────────────────────────────────────────────────────────┘
```

Dòng cao 64–80, dùng icon 20–24, mô tả số lượng/trạng thái. Một CTA chính được accent theo thứ tự đề xuất, các nút khác secondary. Dòng không có dữ liệu hiển thị lý do ngắn hoặc ẩn lựa chọn game cụ thể; không tính vào số hình thức cần ôn. Bắt đầu/Tiếp tục/Ôn lại dựa trên phiên, không tạo mới nếu đang dở. Học lại không reset tiến độ. Sang chương tiếp theo luôn khả dụng nếu có chương, không yêu cầu điểm; cuối chủ đề thay bằng Tổng ôn/Quay về Học tập.

## 8.8. Flashcard và FSRS

```text
┌─ Flashcard · Chương 1 ─────────────────── [Tiến độ 8/24] ┐
│                       [Thanh tiến độ]                    │
│ ┌─────────────────────────────────────────────────────┐ │
│ │                    MẶT TRƯỚC                       │ │
│ │                     Prompt là gì?                   │ │
│ │                     Nhấn để lật                     │ │
│ └─────────────────────────────────────────────────────┘ │
│                     [Hiện đáp án]                       │
│ [Hoàn tác] [Bỏ qua]              [Xem nguồn] [Tạm dừng] │
└─────────────────────────────────────────────────────────┘
Sau khi lật: mặt sau + [Quên] [Khó] [Tốt] [Dễ], mỗi nút có khoảng ôn dự kiến nếu bật.
```

Card trung tâm tối đa khoảng 760–880, padding 24–32, chiều cao min 200–240 và tăng/scroll theo nội dung. Nút rating ≥40, hàng 4 nút hoặc 2×2 hẹp; màu trạng thái có chữ và icon. Không có nút rating trước khi hiện đáp án. Chỉ một thẻ hoạt động.

| ID | Nút | Hành vi |
|---|---|---|
| FC-01 | Hiện đáp án/nhấn thẻ/Space | Lật mặt sau |
| FC-02 | Xem câu hỏi | Về mặt trước |
| FC-03 | Quên (1) | Again |
| FC-04 | Khó (2) | Hard |
| FC-05 | Tốt (3) | Good |
| FC-06 | Dễ (4) | Easy |
| FC-07 | Bỏ qua | Đưa cuối hàng đợi một lần; lần sau để phiên khác; không ghi FSRS |
| FC-08 | Hoàn tác | Lượt gần nhất nếu không xung đột; khôi phục thẻ, lịch, queue, lịch sử của lượt bị hoàn tác |
| FC-09 | Tiến độ | Panel 360, số thẻ riêng biệt đã đánh giá/chưa đánh giá, lượt đánh giá lại, bỏ qua, phạm vi, chế độ |
| FC-10 | Xem nguồn | Nếu trước tự hồi tưởng, đánh dấu có trợ giúp; không ghi rating độc lập |
| FC-11 | Báo sai | Đánh dấu thẻ, loại khỏi lượt chấm nếu lỗi kiến thức |
| FC-12 | Tạm dừng | Lưu phiên và về màn hình trước |
| FC-13 | Kết thúc | Kết quả hoặc dialog nếu chưa đủ |

FSRS dùng lịch thực của từng thẻ; hiển thị khoảng ôn tính được, không hardcode khoảng ngày. Phiên ôn chương ưu tiên thẻ đến hạn rồi thẻ mới, tối đa mặc định 20 thẻ mới; ôn hôm nay chỉ thẻ đến hạn (không gồm mới). Không giới hạn cứng số thẻ đến hạn trong ngày; có thể chia phiên để học ngắn. Again có thể tái xuất hiện trong phiên nếu scheduler yêu cầu; không nhân đôi số thẻ riêng biệt. Ôn thêm tự chọn mặc định không thay đổi FSRS. Lượt có trợ giúp không tính rating độc lập; UI nêu rõ và giữ lịch cũ. Khi resume, kiểm tra gate/phiên bản/thẻ đã bị đình chỉ, không chấm lại lượt đã commit. Hết queue: hiện kết quả, số thẻ đã đánh giá riêng biệt, số lượt, nhóm Quên/Khó/Tốt/Dễ (theo lượt hoặc rating cuối, ghi rõ), bỏ qua, trợ giúp; Tiếp tục ôn nếu còn due, Xem thẻ cần luyện, Quay về. Hoàn tác sau lượt cuối nếu còn hợp lệ phải được hỗ trợ tại màn kết quả trước khi chuyển phiên.

## 8.9. Q&A

```text
┌─ Q&A · Chương 1 ─────────────────────── [Câu 3 / 10] ┐
│                         [Tiến độ]                     │
│ TRẮC NGHIỆM                                           │
│ Context trong Prompt có vai trò gì?                  │
│ ( ) A. Tăng dung lượng RAM                            │
│ (●) B. Cung cấp thông tin ngữ cảnh                   │
│ ( ) C. ...                                           │
│ ( ) D. ...                                           │
│ [Câu trước] [Bỏ qua]              [Kiểm tra đáp án]   │
│ Sau gửi: ✓/✗ + đáp án đã chọn + đáp án đúng + giải thích│
│ [Xem nguồn]                         [Câu tiếp theo]  │
└──────────────────────────────────────────────────────┘
```

Vùng câu hỏi 680–900, câu 22–28, phương án 16–18, tile min40–48, wrap dài. Radio đúng/sai tương tự; tự luận textarea nhiều dòng; điền từ input từng ô, Enter kiểm tra chỉ khi đúng focus/ngữ cảnh, không gửi tự luận khi đang xuống dòng. Một phiên mặc định tối đa 10 câu, tự chọn loại/độ khó phù hợp và phân bổ theo kiến thức để hạn chế hỏi lặp. Giữ thứ tự câu và phương án đã tạo. Không đồng hồ bắt buộc. Không chấm điểm tự luận bằng AI ở V1.

| ID | Nút | Hành vi |
|---|---|---|
| QA-01 | Phương án A–D (hoặc số lượng thực tế) | Chọn một; nếu >4 dùng focus/chuột cho các phương án còn lại |
| QA-02 | Đúng/Sai | Chọn nhận định |
| QA-03 | Input/Textarea | Nhập, tự lưu bản chưa gửi |
| QA-04 | Kiểm tra đáp án | Chỉ khi đủ trường hợp lệ; chấm và khóa kết quả lượt đầu |
| QA-05 | Đối chiếu đáp án | Hiện đáp án/rubric tự luận |
| QA-06 | Đúng/Một phần/Chưa đúng | Tự đánh giá, lưu riêng; không tính điểm khách quan |
| QA-07 | Câu tiếp theo | Mở câu sau/chưa xử lý |
| QA-08 | Câu trước | Xem lại; câu đã chấm chỉ đọc |
| QA-09 | Bỏ qua | Đánh dấu chưa xử lý, có thể quay lại trước khi kết thúc |
| QA-10 | Số câu | Panel điều hướng 320, lưới câu có trạng thái đúng/sai/tự đánh giá/bỏ qua/chưa làm/đang làm |
| QA-11 | Xem nguồn | Sau gửi bình thường; trước gửi đánh dấu trợ giúp |
| QA-12 | Báo sai | Loại câu lỗi khỏi mẫu số khách quan nếu cần; giữ lịch sử có nhãn |
| QA-13 | Kết thúc | Kết quả; nếu còn câu chưa xử lý, dialog kết thúc sớm |
| QA-14 | Làm lại câu sai | Phiên luyện riêng, không ghi đè lần đầu |

Panel giải thích inline dưới câu hỏi: trạng thái đúng/sai, đáp án người dùng, đáp án chuẩn, lời giải, nguồn. Nếu không có giải thích nhưng đáp án hợp lệ, hiển thị đáp án/nguồn và không gọi AI để bịa lời giải. Câu điền từ chuẩn hóa Unicode NFC, khoảng trắng, hoa/thường theo dữ liệu; không mặc định bỏ dấu tiếng Việt; chỉ chấp nhận biến thể đã chuẩn bị. Nhiều ô phải đủ và đúng theo schema. Không sửa kết quả sau chấm; luyện lại ghi lượt riêng. Q&A không trực tiếp thay đổi FSRS. Kết quả khách quan và tự đánh giá tách riêng.

## 8.10. Mini Game — chọn trò chơi và điều khiển chung

Panel chọn game sau chương: lưới 2 cột khi rộng, 1 cột khi hẹp, preview SVG đơn giản, tên, mô tả, số bộ khả dụng, Bắt đầu/Tiếp tục. Chỉ hiển thị game đủ dữ liệu; không yêu cầu cấu hình trước. Số vòng tự chọn tối đa đề xuất 5, chỉ kiến thức đủ điều kiện. Không game engine, hệ thống tiền/nhân vật/phần thưởng/xếp hạng, thời gian bắt buộc; không cộng điểm theo tốc độ. Âm thanh tắt mặc định theo Cài đặt. Chung: Tạm dừng, Kết thúc, Chơi lại (lượt mới), Xem nguồn/trợ giúp nếu phù hợp, Vòng tiếp theo, Quay về ôn luyện. Lưu trạng thái vòng và kết quả theo từng thao tác có ý nghĩa.

### 8.10.1. Ghép cặp — G-T01

```text
Ghép cặp · Vòng 1/5              2/4 cặp · 1 lần sai
THUẬT NGỮ                       ĐỊNH NGHĨA
[✓ Prompt]                      [Thông tin ngữ cảnh]
[ Context ]                     [✓ Chỉ dẫn cho AI]
[ Output  ]                     [Kết quả đầu ra]
[ ...     ]                     [ ... ]
[Hiện cặp đúng]   [Tạm dừng]                 [Vòng tiếp theo]
```

2–6 cặp/vòng theo dữ liệu/độ dài; hai cột, dùng click/keyboard, không bắt kéo dây. Chọn thẻ trái → chọn phải; đúng khóa hai thẻ và dấu kiểm; sai viền + nhãn, không mất điểm đã đúng; chọn lại định nghĩa. Hiện cặp đúng đánh dấu trợ giúp, không tính đúng độc lập. Nút vòng tiếp theo sau khi xử lý hết cặp; có thể bỏ qua với trạng thái chưa xử lý. Chơi lại tạo lượt mới, không xóa lịch sử. Không sử dụng cặp nhiều đáp án không phân biệt được.

### 8.10.2. Sắp xếp quy trình — G-T02

```text
Sắp xếp quy trình · Vòng 2/5
[☷] 1. Kiểm tra kết quả        [↑][↓]
[☷] 2. Xác định mục tiêu       [↑][↓]
[☷] 3. Thực hiện nhiệm vụ      [↑][↓]
[Đặt lại] [Hiện đáp án]               [Kiểm tra]
```

Chỉ trình tự có thứ tự xác định, không ép các bước có thể đảo. Kéo thả/↑↓ nút/keyboard, disabled ở đầu/cuối; Kiểm tra cả chuỗi, phản hồi đúng/sai, lần đầu ghi độc lập, Thử lại cho sửa, Hiện đáp án ghi trợ giúp, Đặt lại về thứ tự ban đầu của vòng nhưng không xóa kết quả lần thử đầu, Vòng tiếp theo. Khi đúng khóa sửa vòng hoặc cho đọc lại; không tự xáo trộn khi resize.

### 8.10.3. Tìm đáp án — G-T03

```text
Tìm đáp án · Vòng 2/5              Đúng lần đầu: 1
Thành phần nào cung cấp ngữ cảnh cho AI?
[Instruction]     [Context]
[Output]          [Temperature]
Phản hồi trực tiếp + giải thích (sau chọn)
[Bỏ qua] [Xem giải thích]            [Câu tiếp theo]
```

Tile 2×2 nếu 4 lựa chọn và đủ rộng; ở hẹp 1 cột; số lượng theo dữ liệu hợp lệ. Nhấn phương án chấm ngay (khác Q&A), khóa lượt đầu; không chuyển tự động trước khi đọc phản hồi. Bỏ qua, xem giải thích, câu tiếp theo. Không đếm tốc độ.

### 8.10.4. Hoàn thiện kiến thức — G-T04

```text
Hoàn thiện kiến thức · Vòng 3/5
Kết quả đầu ra của mô hình được gọi là [_____].
[Prompt] [Context] [Output]
[Xóa lựa chọn] [Hiện đáp án]          [Kiểm tra]
```

Ô trống có focus/nhãn; chọn từ/click ô/kéo thả, hỗ trợ bàn phím, không dùng lặp từ nếu schema không cho. Xóa lựa chọn của ô hoặc nhóm đang chọn; Kiểm tra khi đủ ô; phản hồi đúng/sai, Thử lại, Hiện đáp án ghi trợ giúp, Vòng tiếp theo. Không tự xóa kết quả lần thử đầu. Khi resize giữ số mục, chỉ thay bố cục; số cặp/bước/ô mới có thể điều chỉnh ở vòng sau nếu cần.

Hoàn thành phiên game = xử lý hết vòng theo thiết kế (đã nộp/đã giải hoặc dùng trợ giúp hợp lệ), phiên bỏ qua các mục chưa xử lý ghi rõ chưa hoàn thành đầy đủ; không yêu cầu đúng tất cả hay chơi cả bốn game. Một phiên đầy đủ của game phù hợp đủ ghi nhận hình thức Mini Game đã hoàn thành.

## 8.11. Tiến độ, kết quả và tổng ôn

| Chỉ số | Công thức/hiển thị |
|---|---|
| Đọc | Bài hoàn thành phiên bản hiện hành / tổng bài hợp lệ; mẫu số 0 → — |
| Chương | Chương đã đọc xong / tổng chương hợp lệ |
| Ôn luyện | Cặp (chương, hình thức) có phiên hoàn thành / cặp khả dụng thuộc chương đã học; không tính game thiếu dữ liệu |
| Q&A khách quan | Đúng độc lập lần đầu / số câu khách quan đã chấm lần đầu không trợ giúp, ghi rõ số bỏ qua/trợ giúp/tự luận |
| Tự luận | Đúng/Một phần/Chưa đúng do tự đánh giá, không trộn điểm khách quan |
| Mini Game | Mục đúng độc lập lần đầu / mục đã thử độc lập, ghi số thử lại và trợ giúp; Ghép cặp tính cặp, Sắp xếp tính chuỗi, Tìm đáp án tính câu, Hoàn thiện tính câu/vòng |
| Flashcard | Thẻ riêng biệt đã đánh giá, lượt đánh giá, mức rating, thẻ đến hạn; không coi rating là điểm thi |
| Thời gian học | Thời gian phiên hoạt động, loại pause/minimize/sleep; không dùng làm điều kiện hoàn thành |

Không tổng hợp điểm tùy ý thành mức độ thành thạo. Nếu không có mẫu số, hiển thị Chưa có dữ liệu/—. Dữ liệu lỗi hoặc bị loại có thống kê riêng. Ví dụ 8 đúng, 1 sai, 1 bỏ qua: 8/9 câu đã chấm, ~89%, 1 chưa trả lời.

```text
┌──────────────────── Kết quả chương 1 ─────────────────────┐
│ ✓ Đã hoàn thành nội dung chương                             │
│ Bài học            3/3                                      │
│ Flashcard          12 thẻ đã đánh giá                       │
│ Q&A                8/10 câu đúng độc lập                     │
│ Mini Game          Chưa luyện                                │
│ [Tiếp tục Mini Game]                                         │
│ [Học lại] [Xem chi tiết] [Sang chương tiếp theo]              │
└──────────────────────────────────────────────────────────────┘
```

Dùng chung màn kết quả phiên và chương (biến thể dữ liệu): Slide: Slide đã xem/thời gian/bài hoàn thành, Bài tiếp theo/Ôn lại. Flashcard: thẻ/rating/skip/assist, Tiếp tục ôn/Xem thẻ cần nhớ. Q&A: đúng/sai/chưa làm/tự đánh giá/trợ giúp, Làm lại câu sai/Bắt đầu phiên mới. Game: vòng/mục đúng lần đầu/thử lại/trợ giúp, Chơi lại/Chọn game khác. Kết quả chương: đã đọc xong/đang ôn/đã ôn đủ, trạng thái từng hình thức. Kết quả chủ đề: tổng số chương/bài và tiến độ ôn riêng, không mở tab báo cáo mới. Nút chung Quay về Học tập, Xem chi tiết; ẩn hành động không có dữ liệu. Panel kết quả 560–720: bộ lọc theo loại kết quả, danh sách mục, Xem lại ở chế độ đọc, Làm lại phần sai tạo phiên mới, X/Đóng. Không sửa kết quả lịch sử khi xem lại.

Tổng ôn: danh sách chương với Được ôn/Chưa học xong, số lượng đủ điều kiện; ba dòng Flashcard, Q&A tổng hợp, Mini Game tổng hợp. Phạm vi tự động từ chương đã đọc, không bắt buộc chọn chương hoặc số câu. Khi tất cả đã đọc, phạm vi toàn chủ đề; khi chưa có chương nào, Bắt đầu học. Các tùy chọn phiên nâng cao chỉ thu hẹp phạm vi đủ điều kiện.

## 8.12. Popup và panel của phiên học

| UI | Rộng | Nội dung/nút |
|---|---:|---|
| Chọn chủ đề | 560 | Search, dòng chủ đề, X/Esc |
| Mục lục chương | 260–300 | Chevron chương, dòng bài, tổng kết, các hình thức ôn, ẩn/hiện |
| Danh sách Slide | 340–400 | Thumbnail, trạng thái, X |
| Tiến độ Flashcard | 360 | Thẻ/lượt/bỏ qua, Tạm dừng/Kết thúc/X |
| Điều hướng Q&A | 320 | Lưới câu, legend, X |
| Giải thích Q&A/game | Inline | Kết quả, đáp án, lời giải, nguồn, tiếp theo |
| Chọn Mini Game | Nội dung/560–720 | Game khả dụng, Bắt đầu/Tiếp tục, Quay lại |
| Chi tiết tiến độ/kết quả | 560–720 | Bộ lọc, Xem lại, luyện sai, đóng |
| Xem nguồn | 360–520 | Dùng Source Viewer ở 7.7 |
| Chưa đủ điều kiện | 440 | Danh sách bài/tổng kết thiếu, Đóng/Tiếp tục học |
| Kết thúc phiên | 420 | Tiếp tục học / Lưu và học tiếp sau / Kết thúc phiên (kết quả một phần) |
| Bắt đầu lại | 420 | Hủy/Bắt đầu lại; lịch sử và tiến độ cũ giữ, FSRS lấy queue hiện hành |
| Báo sai | 480–520 | Loại lỗi, ghi chú tùy chọn, Bỏ qua mục trong phiên, Hủy/Lưu đánh dấu |
| Nội dung cập nhật | 420–480 | Phạm vi thay đổi, Học phần cập nhật/Tiếp tục phần hợp lệ/Về Học tập |
| Tùy chọn luyện nâng cao | 480 | Phạm vi đủ điều kiện, số lượng, loại hợp lệ; Hủy/Mặc định/Bắt đầu phiên mới |
| Lỗi lưu | 420 | Thử lưu lại/Ở lại; nếu chọn thoát có cảnh báo mất phần chưa lưu |
| Không còn câu/thẻ hợp lệ | Inline hoặc 420 nếu điều hướng bị chặn | Về ôn luyện, Xem phần cần xử lý, học mới/ôn thêm nếu thích hợp |
| Chủ đề bị xóa | 420 hoặc inline | Về Học tập, không mở phiên không tồn tại |
| Nguồn thiếu | Inline | Đóng hoặc tìm lại nguồn ở Thư viện |

Tùy chọn phiên chỉ có trong menu phụ; không popup trước phiên mặc định. Flashcard: phạm vi/chế độ/số thẻ, Q&A: phạm vi/số câu/loại, game: phạm vi/số vòng; Slide: cỡ chữ/tập trung (điều khiển trực tiếp). Nếu đã có phiên dở, mặc định Tiếp tục; chọn phiên mới phải kết thúc/lưu phiên cũ theo chính sách, không thay đổi dữ liệu đang dở.

Báo sai: lựa chọn Kiến thức sai / Đáp án không hợp lý / Khó hiểu / Tham chiếu sai / Lỗi hiển thị; mặc định không tự chọn lý do sai; ghi chú, checkbox bỏ qua. Báo sai kiến thức/đáp án đình chỉ lượt chấm và FSRS mới, ghi lịch sử cũ có nhãn; lỗi hiển thị không tự đình chỉ kiến thức. Nút Chỉnh sửa ngay nếu cần chuyển Thư viện sau khi lưu phiên. Không gửi Internet, không gọi AI sửa ngay.

## 8.13. Tự động lưu và phục hồi phiên

| Phạm vi | Dữ liệu lưu |
|---|---|
| Chủ đề | Chủ đề đang chọn, vị trí đọc gần nhất, giai đoạn |
| Slide | ID chương/bài/slide, phiên bản, set Slide đã xem, vị trí cuộn, trạng thái hoàn thành |
| Flashcard | Queue ổn định, thẻ hiện tại/mặt, lịch sử rating đã commit, trạng thái scheduler, skip/relearn/assist |
| Q&A | Thứ tự câu/đáp án, input chưa gửi, trạng thái chấm, tự đánh giá, skip/assist, kết quả |
| Ghép cặp | Bộ cặp, thứ tự, cặp đã ghép, lựa chọn, lần sai, trợ giúp |
| Sắp xếp | Thứ tự ban đầu và hiện tại, kết quả lần đầu, lượt thử, trợ giúp |
| Tìm đáp án | Câu, thứ tự phương án, lựa chọn đã chấm, lượt, kết quả |
| Hoàn thiện | Mapping ô/từ đã điền, thứ tự lựa chọn, kiểm tra/assist |
| UI | Outline, tập trung, cỡ chữ, panel; không lẫn với dữ liệu học |

Mỗi chủ đề lưu vị trí đọc gần nhất và phiên dở theo chương/hình thức (game giữ loại đang chơi; tổng ôn có phạm vi riêng); phiên ôn đến hạn toàn thư viện riêng. Chỉ một phiên tương tác tại thời điểm; khi scope/mode đã có phiên dở thì khôi phục thay tạo trùng. Đánh giá FSRS/Q&A/game và cursor commit đồng nhất, khóa double-click/key-repeat, chỉ chuyển khi ghi thành công. Input/scroll lưu khi thay đổi có ý nghĩa (debounce phù hợp và flush khi rời); crash chỉ bảo đảm đến lần commit thành công gần nhất, không tuyên bố khôi phục phần chưa ghi.

Chuyển tab/chủ đề/đóng cửa sổ: lưu và tạm dừng; minimize/sleep: tạm dừng thời gian hoạt động; trở lại giữ vị trí. Thoát app có tác vụ chạy xử lý theo dialog chung. Kết thúc sớm ghi kết quả một phần, không coi hoàn thành đủ. Bắt đầu lại không reset chủ đề/FSRS; luyện thêm không ghi lịch FSRS. Lỗi lưu giữ input hiện tại, không toast đã lưu; thử lại, không cho gửi lặp.

## 8.14. Trạng thái ngoại lệ

| Trạng thái | Phản hồi |
|---|---|
| Thư viện trống | Nhập tài liệu |
| Đang chuẩn bị | Xem tiến độ, không mở phiên rỗng |
| Có phần hợp lệ | Đọc phần hợp lệ, không ghi hoàn thành chương thiếu nội dung |
| Chưa mở khóa | Học tiếp + lý do |
| Không có thẻ/câu/game | Chọn hình thức khác, không tạo giả |
| Không còn due | Học thẻ mới hoặc ôn thêm nếu khả dụng |
| Phiên đã lưu | Học tiếp đúng vị trí |
| Đã đọc xong | Mở ôn luyện hoặc sang chương |
| Không còn chương | Tổng ôn/Quay về |
| Không có model/mạng | Nội dung chuẩn bị sẵn vẫn học bình thường |
| Nguồn thiếu | Nội dung hợp lệ vẫn đọc, không đối chiếu giả |
| DB/lưu lỗi | Thử lại, giữ dữ liệu; không masquerade empty |
| JSON chỉ có câu/thẻ | Bộ ôn độc lập có nhãn rõ, chỉ khi người dùng chủ động nhập bộ đã chuẩn hóa; không giả lập chương đã đọc |

Bộ ôn độc lập là ngoại lệ hẹp được chấp nhận cho dữ liệu ôn đã cấu trúc, không phải đường tắt bỏ qua gate của chủ đề thông thường; tách khỏi tiến độ đọc/chương và hiển thị rõ phạm vi khi đưa vào ôn toàn thư viện.

## 8.15. Phiên bản kiến thức, phụ thuộc và bảo vệ lịch sử

| Thay đổi | Quy tắc |
|---|---|
| Đổi tên, typo, format, reorder | Giữ ID/tiến độ/lịch nếu ngữ nghĩa không đổi |
| Đổi template | Không làm đổi kiến thức chuẩn hoặc lịch |
| Ví dụ bổ sung không đổi ngữ nghĩa bắt buộc | Giữ tiến độ, hiển thị nội dung mới |
| Sửa nghĩa/đáp án quan trọng | Đánh dấu phần đọc cần học lại; đình chỉ nội dung ôn bị ảnh hưởng; cập nhật tham chiếu |
| Thêm bài bắt buộc | Chương hiện hành chưa đủ phần đọc; phần cũ đã học không đổi được ôn nếu xác định được |
| Thêm câu/thẻ dựa trên kiến thức đã học | Có thể ôn nếu căn cứ và phiên bản hợp lệ; thẻ mới chưa có lịch |
| Thẻ đổi ý nghĩa | Lịch cũ lưu lịch sử, reset lịch thẻ phiên bản mới khi người dùng áp dụng sửa đổi; chỉ đưa vào lịch sau khi đủ điều kiện đọc |
| Xóa thẻ/câu/game | Loại khỏi hàng đợi mới; giữ kết quả lịch sử còn liên quan, đánh dấu mục đã xóa |
| Xóa chủ đề/chương | Điều chỉnh phạm vi và lộ trình, xử lý lịch sử theo dialog xóa đã xác nhận |

Giữ snapshot nội dung/phiên bản dùng trong lượt đã chấm. Không đổi câu giữa lúc đang trả lời; trước khi commit xác minh phiên bản còn hợp lệ, nếu thay đổi quan trọng thì đánh dấu lượt không chấm hoặc yêu cầu tiếp tục phần hợp lệ, không tính điểm sai do dữ liệu đã đổi. Khi resume xác minh queue; không tự thay câu khác mà không thông báo. Nếu tất cả mục không còn khả dụng, đóng phiên với lý do và giữ kết quả đã commit. Nếu không thể xác định một thay đổi có ảnh hưởng ngữ nghĩa hay không, dùng phương án bảo thủ: cần kiểm tra/đánh dấu ảnh hưởng, không tự coi đã học xong.

---
# 9. Tab Cài đặt

## 9.1. Unified Minimal Settings

Cài đặt mở cửa sổ riêng, một instance; mặc định nhóm Chung, có thể nhớ nhóm cuối cùng trong phiên app. Từ thông báo cần AI mở thẳng AI Offline; đóng trả focus về tác vụ cũ. Chỉ 3 nhóm: Chung, AI Offline, Dữ liệu. Bố cục danh sách một cột; tên trái, giá trị/điều khiển phải; một khung mỗi nhóm; chỉ mở một phần chi tiết nội tuyến tại một thời điểm trong mỗi trang (tiến độ tác vụ luôn nhìn được, không bị ẩn theo accordion). Không có Setup Wizard, nút Lưu tất cả, tab phụ hoặc icon trang trí riêng từng dòng.

```text
┌────────────────────────────────────────────────────────────────┐
│ ● ● ●                  Cài đặt                                │
├───────────────────┬────────────────────────────────────────────┤
│ Chung             │ Chung                                      │
│ AI Offline        │ Cá nhân hóa trải nghiệm sử dụng            │
│ Dữ liệu           │                                            │
│                   │ GIAO DIỆN VÀ HIỂN THỊ                       │
│                   │ Giao diện               Sáng/Tối/Hệ thống  │
│                   │ Ngôn ngữ                Tiếng Việt      ⌄  │
│                   │ Kích thước giao diện    100%            ⌄  │
│                   │ Kích thước nội dung học 100%            ⌄  │
│                   │                                            │
│                   │ TRẢI NGHIỆM SỬ DỤNG                         │
│                   │ Âm thanh                Tắt             ›  │
│                   │ Thông báo               Tắt             ›  │
│                   │ Phím tắt                 Quản lý         ›  │
│                   │ Tùy chọn nâng cao                        ›  │
│                   │ ────────────────────────────────────────── │
│                   │ ✓ Đã lưu cài đặt                           │
└───────────────────┴────────────────────────────────────────────┘
```

Kích thước 860×680, tối thiểu 640×480, sidebar 190, content padding 24–32, nhóm cách 24, dòng min48, button/input 36, toggle 40×24, footer lưu 40–46. Cuộn thân nội dung, header/footer không che điều khiển. Dưới 800 chiều rộng hiệu dụng, ba nhóm chuyển thành điều hướng ngang trên cùng, content padding16; nếu text dài, label và control xếp dọc. Sáu mẫu chính: Toggle, Select (gồm segmented), Slider, Action Row, Expandable Section, Dialog; dùng các primitive chung như input/progress. Hai mẫu popup tùy chỉnh chính của Cài đặt: dialog xác nhận và dialog ghi nhận phím; các lựa chọn file/quyền dùng native.

## 9.2. Chung — giao diện và hiển thị

| ID | Dòng | Control | Mặc định | Hành vi |
|---|---|---|---|---|
| GEN-01 | Giao diện | Segmented Sáng/Tối/Hệ thống | Hệ thống | Áp dụng ngay mọi cửa sổ, theo đổi theme macOS |
| GEN-02 | Ngôn ngữ | Select Việt/English | Tiếng Việt | Đổi nhãn UI/menu/tooltip; không dịch lại tài liệu |
| GEN-03 | Kích thước giao diện | Select 90/100/110/125/150% | 100% | Menu, panel, control, chrome ứng dụng |
| GEN-04 | Kích thước nội dung học | Select 100–200%, bước 10% | 100% | Slide, Flashcard, Q&A, Mini Game; không nhân chồng tỷ lệ UI |
| GEN-05 | Hoàn nguyên | Action inline chỉ khi vừa đổi | — | Khôi phục giá trị trước; không popup đếm ngược |

Preview cỡ chữ chỉ hiện khi người dùng đổi tỷ lệ, mô phỏng header và nội dung đọc, không chiếm diện tích mặc định. Hai tỷ lệ độc lập: UI 125% + nội dung 150% → nội dung 150%, không phải 187,5%. Reflow theo chiều rộng hiệu dụng, không cắt chữ/nút, không đổi dữ liệu hoặc trạng thái học. ⌘+/−/0 ở ngữ cảnh học đổi cỡ nội dung; ngoài học đổi tỷ lệ UI theo danh sách; ⌘0 trong Cài đặt ngoài vùng nhập đặt UI về 100%. Native View menu luôn có đường khôi phục UI 100% ngay cả khi webview bị tràn; không dùng popup 15 giây. Đặt lại chung nằm ở Dữ liệu, không lặp nút reset ở mọi nhóm.

## 9.3. Chung — trải nghiệm sử dụng (accordion)

Ba dòng Âm thanh, Thông báo, Phím tắt, có giá trị tóm tắt bên phải và chevron. Click dòng mở chi tiết ngay bên dưới; khi mở dòng khác tự thu gọn dòng cũ, không mất giá trị đã lưu. Tùy chọn nâng cao là dòng cùng mẫu. Không mở thêm cửa sổ riêng cho từng chức năng.

### 9.3.1. Âm thanh

```text
Âm thanh                                           Bật   ▾
  [✓] Bật âm thanh ứng dụng
  Âm lượng                   [────●────────] 40% [Nghe thử]
  Phát âm khi
    [✓] Trả lời đúng          [✓] Trả lời sai
    [ ] Lật Flashcard         [ ] Tương tác Mini Game
    [✓] Hoàn thành phiên      [ ] Hoàn tất tác vụ
```

| ID | Tùy chọn/nút | Mặc định |
|---|---|---|
| SND-01 | Bật/tắt âm thanh app | Tắt |
| SND-02 | Âm lượng 0–100%, bước 5 | 40% |
| SND-03 | Trả lời đúng | Bật khi master on |
| SND-04 | Trả lời sai | Bật khi master on |
| SND-05 | Lật thẻ | Tắt |
| SND-06 | Tương tác game | Tắt |
| SND-07 | Hoàn thành phiên | Bật khi master on |
| SND-08 | Hoàn tất tác vụ | Tắt |
| SND-09 | Nghe thử | Phát âm mẫu sự kiện được chọn, không ghi điểm/tiến độ |

Master off: dừng âm đang phát, disable slider/nghe thử/sự kiện nhưng giữ cấu hình con; bật lại phục hồi. Âm mẫu 100–500ms, nhẹ, local, giấy phép phù hợp. Chỉ một âm phản hồi tại một thời điểm, tránh chồng âm đúng/game/hoàn thành, ưu tiên sự kiện chính. Không nhạc nền, giọng đọc AI, vòng lặp audio, tải âm ngoài. Không thay âm lượng hệ thống. Nếu thiếu thiết bị đầu ra, không phát, học vẫn dùng được. Thông báo âm thanh do macOS điều khiển riêng, không hứa tắt âm hệ thống bằng master app.

### 9.3.2. Thông báo

```text
Thông báo                                         Tắt   ▾
  [ ] Thông báo macOS                             [trạng thái quyền]
  [ ] Nhắc ôn tập hằng ngày
      Giờ nhắc [20:00] (chỉ hiện khi bật)
  [✓] Thông báo hoàn tất tác vụ
  [✓] Không làm phiền khi đang học
  Cảnh báo lỗi quan trọng vẫn xuất hiện trong ứng dụng.
```

| ID | Control | Mặc định | Hành vi |
|---|---|---|---|
| NTF-01 | Bật thông báo macOS | Tắt | Lần đầu chủ động bật gọi dialog native cấp quyền; không hỏi khi startup |
| NTF-02 | Nhắc ôn mỗi ngày | Tắt | Chỉ khi master on, có thẻ đến hạn đủ điều kiện |
| NTF-03 | Giờ nhắc | 20:00 | HH:mm theo local time, validate 00:00–23:59; giữ giá trị trước nếu lỗi |
| NTF-04 | Hoàn tất tác vụ | Bật khi master on | Gom nhập tài liệu/model/backup, không ba công tắc riêng |
| NTF-05 | Không làm phiền khi học | Bật | Trì hoãn thông báo không quan trọng tới khi rời phiên |
| NTF-06 | Mở Cài đặt hệ thống | Conditional | Khi quyền bị từ chối/thu hồi; kiểm tra lại khi app active |

Phân biệt master người dùng muốn bật và quyền macOS thực tế (chưa hỏi/được cấp/từ chối/thu hồi); chỉ báo hoạt động khi cả hai hợp lệ. Master off không xóa tùy chọn con, không làm mất cảnh báo lỗi trong ứng dụng. Khi quyền bị từ chối, inline "Thông báo chưa được cấp quyền" + Mở Cài đặt hệ thống; không lặp dialog quyền. Tối đa một nhắc ôn mỗi ngày local; tính lại due trước khi gửi, không nhắc khi không có thẻ hợp lệ; đổi ngày/múi giờ/giờ nhắc tính lại an toàn và chống trùng. Nếu đang học trì hoãn, khi học xong chỉ gửi nếu còn due và chưa gửi ngày đó. Không có agent nền thường trực; phiên bản đầu chỉ bảo đảm kiểm tra khi app chạy/mở lại, không cam kết đúng giờ sau khi quit. macOS Focus/DND luôn được tôn trọng. Nhấn notification: ôn đến hạn → Học tập, import → đúng chủ đề, model → AI Offline, backup → Dữ liệu; nếu đối tượng đã xóa hoặc không còn hợp lệ mở trạng thái thay thế an toàn. Lỗi quan trọng vẫn hiển thị inline/Toast/dialog cần thiết bất kể master.

### 9.3.3. Phím tắt

```text
Phím tắt                                          Quản lý ▾
  [⌕ Tìm tên thao tác hoặc tổ hợp phím…                ×]
  ĐIỀU HƯỚNG
  Tổng quan                             [⌘ 1]   [Sửa]
  Thư viện                              [⌘ 2]   [Sửa]
  Tìm kiếm                              [⌘ K]   [Sửa]
  Cài đặt                               [⌘ ,]   [Cố định]
  HỌC TẬP
  Lật Flashcard                         [Space] [Sửa]
  ...
  [Đặt lại tất cả phím tắt]
```

Một danh sách tìm kiếm (không tab nhóm), tiêu đề nhóm nhỏ Điều hướng/Quản lý/Học tập/Hiển thị/Hệ thống; toàn bộ lệnh ở mục 10.2. Search accent-insensitive theo tên/tổ hợp phím, nút X xóa, không kết quả có lý do. Mỗi dòng hiển thị phím hiện hành, nút sửa hoặc nhãn cố định; danh sách cuộn trong content. KEY-01 Tìm, KEY-02 X, KEY-03 Sửa, KEY-04 Mặc định, KEY-05 Hủy, KEY-06 Lưu phím, KEY-07 Đặt lại tất cả (dialog xác nhận). Không sửa phím hệ thống/nhập văn bản/khả năng tiếp cận thiết yếu; giữ ⌘, và đường khôi phục zoom native. Phím riêng app được tùy chỉnh khi không xung đột trong ngữ cảnh chồng lấn; cùng tổ hợp ở ngữ cảnh tách biệt có thể hợp lệ.

```text
┌─ Thay đổi phím tắt ─────────────────────────── × ┐
│ Thao tác: Tìm kiếm toàn ứng dụng                │
│             [⌘ O]                              │
│      Nhấn tổ hợp phím mới                       │
│ ⚠ Đã dùng cho Nhập tài liệu                     │
│ [Mặc định]                  [Hủy] [Lưu phím tắt]│
└─────────────────────────────────────────────────┘
```

Dialog 420–480, vùng capture có focus, không tự kích hoạt lệnh khi capture. Hủy/X/Esc giữ phím cũ; Mặc định điền tổ hợp chuẩn, kiểm tra xung đột trước khi lưu; Lưu disabled khi invalid/trùng/cố định. Không tự ghi đè lệnh khác; không mở popup xung đột thứ hai. Nếu phím mặc định đang được lệnh tùy chỉnh khác chiếm, báo inline, cho đổi lệnh đó hoặc đặt lại tất cả có xác nhận. Không cho modifier đơn lẻ, phím không nhận diện hoặc phím reserved mà hệ thống kiểm soát; ghi rõ không thể nhận tổ hợp OS chặn. Khi lưu cập nhật command registry, native menu, tooltip, help và persistence cùng trạng thái. Không có global hotkey chạy khi app không active.

## 9.4. Chung — tùy chọn nâng cao

| ID | Dòng | Giá trị | Mặc định |
|---|---|---|---|
| ADV-01 | Chế độ hiệu năng | Tự động/Tiết kiệm/Tiêu chuẩn | Tự động |
| ADV-02 | Giảm chuyển động | Theo hệ thống/Bật | Theo hệ thống |
| ADV-03 | Sidebar | Tự động/Mở rộng/Thu gọn | Tự động |
| ADV-04 | Nhớ vị trí và kích thước cửa sổ | Toggle | Bật |
| ADV-05 | Ưu tiên khôi phục phiên gần nhất | Toggle | Bật |
| ADV-06 | Tập trung khi vào bài | Toggle | Tắt |
| ADV-07 | Hiện lịch ôn tiếp theo trên Flashcard | Toggle | Bật |

Tự động ưu tiên học; Tiết kiệm giảm animation/cache và xử lý đồng thời; Tiêu chuẩn dùng hiệu ứng nhẹ, vẫn bảo vệ RAM. Không giảm kiến thức hoặc điểm khi đổi hiệu năng. Reduce Motion hệ thống không bị override để bật lại animation. Sidebar preference giữ lâu dài nhưng có thể tạm thu gọn khi không đủ chỗ; khi rộng trả preference. Tắt ưu tiên resume không xóa phiên đã lưu, chỉ không tự đề xuất tiếp tục theo mặc định. Không cho tắt autosave/gate/FSRS. Số thẻ mới, số Q&A, vòng game chỉ có tùy chọn phiên ở Học tập, không đặt trùng ở đây; mặc định 20/10/5 và tự chọn theo dữ liệu. Thông tin thiết bị (chip/RAM/macOS) nếu cần để đề xuất AI nằm trong chi tiết AI, không tạo thêm trang.

## 9.5. AI Offline — bố cục và nguồn tải

```text
┌─ AI Offline ───────────────────────────────────────────────┐
│ Phân tích và chuẩn bị kiến thức trên máy Mac.              │
│ SỬ DỤNG AI                                                 │
│ Tự động phân tích bằng AI                  [○ Tắt]         │
│ Model đang sử dụng                         Chưa có model  │
│ QUẢN LÝ MODEL                                              │
│ Qwen3 0.6B · 484 MB · Nhẹ                 [Tải xuống]     │
│ Qwen3 1.7B · 1,28 GB · Nâng cao           [Tải xuống]     │
│ [Nguồn tải và giấy phép ›]          [Mở thư mục model]    │
│ Tài liệu không gửi tới nhà cung cấp model.                │
└───────────────────────────────────────────────────────────┘
```

Hai model dùng một row component; phần chi tiết/tải mở ngay dưới row. Model metadata tóm tắt tên, dung lượng, mô tả nhẹ/nâng cao (không bảo đảm chất lượng thực tế). Không dropdown model trùng với nút Sử dụng ở row. Dòng trạng thái AI tách master enable, model được chọn và model đang nạp/chạy. Khi chưa có model hợp lệ, master disabled với lý do; không tự tải, không buộc người dùng cài AI để học.

### Danh mục model (dữ liệu triển khai cần xác minh trước release)

Chỉ Qwen3 0.6B và 1.7B, định dạng GGUF Q4_K_M, runtime llama.cpp tích hợp trong app. Không Ollama, Homebrew, Python, Terminal, đăng nhập hay API Key. Model gốc của Qwen (giấy phép model gốc Apache-2.0); bản GGUF đề xuất từ Bartowski trên Hugging Face là bản chuyển đổi bên thứ ba, không gọi là bản chính thức Qwen. Thông tin giấy phép của cả runtime, model và bản chuyển đổi phải được kiểm tra và đưa vào Help/Giới thiệu trước phân phối.

| Trường | Qwen3 0.6B | Qwen3 1.7B |
|---|---|---|
| Model gốc | [Qwen/Qwen3-0.6B](https://huggingface.co/Qwen/Qwen3-0.6B) | [Qwen/Qwen3-1.7B](https://huggingface.co/Qwen/Qwen3-1.7B) |
| Kho chuyển đổi | [bartowski/Qwen_Qwen3-0.6B-GGUF](https://huggingface.co/bartowski/Qwen_Qwen3-0.6B-GGUF) | [bartowski/Qwen_Qwen3-1.7B-GGUF](https://huggingface.co/bartowski/Qwen_Qwen3-1.7B-GGUF) |
| File | `Qwen_Qwen3-0.6B-Q4_K_M.gguf` | `Qwen_Qwen3-1.7B-Q4_K_M.gguf` |
| Dung lượng ghi nhận từ V2.0 | 484.220.320 bytes (~484 MB) | 1.282.439.584 bytes (~1,28 GB) |
| Revision ghi nhận từ V2.0 | `7bcae0bc7b0606f1e948f8cdb31b98a2c10635db` | `822702a8257cf1b05a27d73f775d8606cf2e33a4` |
| SHA-256 ghi nhận từ V2.0 | `9acfc1e001311f34b4252001b626f2e466d592a42065f66571bff3790d4e1b14` | `72c5c3cb38fa32d5256e2fe30d03e7a64c6c79e668ad84057e3bd66e250b24fb` |

URL tải cố định theo manifest: `https://huggingface.co/{repository}/resolve/{revision}/{filename}`. Không dùng `main` làm định danh file phát hành. Hai URL ứng viên:

- [Qwen3 0.6B Q4_K_M — pinned candidate](https://huggingface.co/bartowski/Qwen_Qwen3-0.6B-GGUF/resolve/7bcae0bc7b0606f1e948f8cdb31b98a2c10635db/Qwen_Qwen3-0.6B-Q4_K_M.gguf)
- [Qwen3 1.7B Q4_K_M — pinned candidate](https://huggingface.co/bartowski/Qwen_Qwen3-1.7B-GGUF/resolve/822702a8257cf1b05a27d73f775d8606cf2e33a4/Qwen_Qwen3-1.7B-Q4_K_M.gguf)

**Release gate:** các revision, kích thước và checksum ở bảng được chép từ đặc tả Cài đặt V2.0 đã chốt; lần kiểm tra lại hai đường dẫn revision trong quá trình cập nhật V2.0 không truy cập được. Chưa xác minh độc lập nội dung file hoặc tải/chạy thử. Không coi URL ứng viên là manifest đã được phê duyệt triển khai. Trước release phải xác minh repository, revision tồn tại, file name, byte size, SHA-256 đáng tin cậy từ kho đúng revision, giấy phép và thực nghiệm nạp model; nếu khác, cập nhật manifest đã xác minh (không tự hạ tiêu chuẩn xác minh hoặc tải file không kiểm chứng). Không lấy RAM từ kích thước file.

## 9.6. AI Offline — nút và vòng đời

| ID | Nút | Hành vi |
|---|---|---|
| AI-01 | Bật/tắt AI | Cho phép tự động dùng local model khi cần; nếu đang chạy áp dụng quy tắc dừng |
| AI-02 | Tải xuống | Mở phần xác nhận inline tại row |
| AI-03 | Bắt đầu tải | Kiểm tra mạng/dung lượng, tải file cố định |
| AI-04 | Tạm dừng | Giữ file tải dở, dừng I/O an toàn |
| AI-05 | Tiếp tục | Resume nếu server và phiên bản file cho phép |
| AI-06 | Hủy tải | Dialog xác nhận xóa phần tải dở |
| AI-07 | Thử lại/Tải lại | Resume phần hợp lệ hoặc tải mới khi được xác nhận |
| AI-08 | Sử dụng | Chọn model đã cài và tương thích; trực tiếp nếu không có job |
| AI-09 | ⋯ | Menu quản lý row |
| AI-10 | Chi tiết | Expand inline metadata, revision/checksum/copy/license |
| AI-11 | Kiểm tra model | Kiểm tra format và nạp/suy luận nhỏ bằng dữ liệu mẫu, không dùng tài liệu cá nhân |
| AI-12 | Xóa model | Dialog, chỉ nếu không đang nạp/chạy/được job dùng |
| AI-13 | Xem tác vụ | Mở panel tiến độ phân tích đang chạy |
| AI-14 | Nguồn và giấy phép | Mở thông tin local; link ngoài chủ động cần mạng |
| AI-15 | Mở thư mục model | Finder |
| AI-16 | Quay lại xử lý tài liệu | Khi mở từ import cần AI, giữ hàng đợi/đích cũ |

Sau tải model đầu tiên hợp lệ, tự chọn model đó nhưng master AI vẫn tắt cho tới khi người dùng cho phép một lần. Sau bật, import tự quyết định có cần AI; tài liệu cấu trúc ưu tiên quy tắc. Nếu xóa model đang chọn, bỏ selection và tắt AI; không tự tải/chọn thay thế. Có thể lưu cả hai nhưng chỉ một model trong RAM, chỉ một tác vụ AI đồng thời. Đổi model khi đang chạy không khả dụng, Xem tác vụ; tắt AI lúc đang chạy mở xác nhận Hoàn thành tác vụ hiện tại rồi tắt / Hủy an toàn rồi tắt / Quay lại. Không khởi chạy model chỉ để mở Settings hoặc học; nạp khi xử lý/kiểm tra, giải phóng sau tác vụ. Kiểm tra thiếu RAM trước và trong nạp, dừng an toàn nếu không đủ; không áp đặt ngưỡng RAM cứng chưa benchmark. Khuyến nghị 4GB ưu tiên không AI, 8GB thử 0.6B, 16GB thử 1.7B chỉ là điểm xuất phát, không bảo đảm chạy được.

### Xác nhận và tải model tại dòng

```text
Qwen3 1.7B · Q4_K_M                       [▾]
  Nguồn: Hugging Face · Bartowski
  Dung lượng file: 1,28 GB
  Dung lượng trống: [giá trị thực]
  Cần Internet để tải, sau đó hoạt động offline.
                                  [Hủy] [Bắt đầu tải]

Khi tải:
Qwen3 1.7B                     Đang tải · 48% (mẫu)
  [████████░░░░░░░░░░] [byte đã tải / tổng]
  [Tạm dừng] [Hủy tải]
Khi đủ byte: Đang xác minh… (không báo sẵn sàng trước kiểm tra).
```

Kiểm tra dung lượng cho file + vùng tạm/commit và tài nguyên thực; tải HTTPS từ manifest cố định, không URL tùy ý. File tải dở riêng, không đưa vào danh sách model sử dụng. Resume HTTP Range chỉ khi file identity/revision và range hợp lệ; nếu không, thông báo cần tải lại. Kiểm tra byte size, SHA-256, GGUF, khả năng tương thích, nạp/suy luận thử an toàn, sau đó chuyển vào thư mục model và ghi manifest trạng thái. Không dùng checksum tải từ nguồn không đáng tin cùng file để tự tuyên bố an toàn. Một download model tại một thời điểm; row khác cho Chờ/không khả dụng với lý do, không hứa tải đồng thời. Đóng Cài đặt không hủy download khi app còn chạy. Quit lưu checkpoint và dừng; mở lại cho Tiếp tục. Không tự chạy nền khi đã thoát. Lỗi checksum không dùng file, nút Tải lại/Xóa; nếu file hợp lệ nhưng nạp thất bại do RAM, giữ file với trạng thái Chưa tương thích/chưa xác minh runtime để thử lại trên điều kiện phù hợp.

| Trạng thái | Row/điều khiển |
|---|---|
| Chưa tải | Tải xuống |
| Đang xác nhận | Hủy/Bắt đầu |
| Chờ | Hủy/giải thích |
| Đang tải | Tiến độ thực, Tạm dừng/Hủy |
| Tạm dừng | Tiếp tục/Hủy |
| Mất mạng | Thử lại/Hủy, giữ phần hợp lệ |
| Đang xác minh | Nhãn giai đoạn, không Sử dụng; hủy chỉ nếu an toàn |
| Đã cài | Sử dụng/⋯ |
| Đang chọn | Nhãn Đang chọn; master có thể tắt; ⋯ |
| Đang nạp/chạy | Đang chạy/Xem tác vụ; không xóa/đổi |
| Hỏng file | Tải lại/Xóa |
| Không tương thích | Chi tiết lỗi, thử lại hoặc xóa |

Menu ellipsis: Chi tiết, Kiểm tra model, Mở Finder, Xóa cuối; chi tiết gồm repository, nhà phát hành gốc/nhà chuyển đổi, filename, revision, checksum/copy, dung lượng, runtime version, license, trạng thái kiểm tra, thiết bị và khuyến nghị (nếu có). Kết quả kiểm tra kỹ thuật không bảo đảm chất lượng tổng hợp kiến thức. Nguồn và giấy phép chỉ link ra ngoài khi nhấn, không gọi mạng để hiển thị thông tin đã lưu.

Cấu hình kỹ thuật ẩn: llama.cpp, context đề xuất 2048–4096 token tự điều chỉnh, thinking off khi tổng hợp, CPU threads/GPU/Metal/batch/temperature tự cấu hình theo thiết bị và chất lượng; không hiển thị control chuyên sâu. Mục tiêu schema/constrained output, chunking, tham chiếu nguồn, retry giới hạn ở backend; không buộc user thiết lập. Khi AI thất bại, giữ phần hợp lệ và báo phần cần kiểm tra, không âm thầm đổi sang AI online.

## 9.7. Dữ liệu — bố cục

```text
┌─ Dữ liệu ──────────────────────────────────────────────┐
│ LƯU TRỮ                                                │
│ Dung lượng đã sử dụng                1,74 GB (mẫu)  ▾  │
│ [██████████▓▓▓▓▒▒░]                                     │
│ Thư mục dữ liệu                      [Mở Finder]       │
│ Bộ nhớ đệm · 32 MB                   [Dọn dẹp]         │
│ SAO LƯU VÀ KHÔI PHỤC                                    │
│ Sao lưu dữ liệu · Lần gần nhất...     [Sao lưu ngay]   │
│ Khôi phục                            [Chọn file]      │
│ Sao lưu tự động                       Tắt          ›  │
│ QUẢN LÝ ỨNG DỤNG                                       │
│ Đặt lại cài đặt                                     › │
│ Xóa toàn bộ kiến thức                               › │
└───────────────────────────────────────────────────────┘
```

| ID | Control | Hành vi |
|---|---|---|
| DAT-01 | Dung lượng | Expand chi tiết nguồn/DB/model/cache/file tạm; thanh tỷ lệ và số thực |
| DAT-02 | Làm mới | Tính lại khi chủ động yêu cầu, sau tác vụ, không scan liên tục |
| DAT-03 | Mở Finder | Vị trí lưu dữ liệu |
| DAT-04 | Dọn dẹp | Xóa cache có thể tạo lại, trực tiếp; bỏ qua phần đang dùng |
| DAT-05 | Quản lý model | Link tới AI Offline từ chi tiết dung lượng |
| DAT-06 | Sao lưu ngay | Native Save panel, tùy chọn gồm model |
| DAT-07 | Chọn file | Native Open panel, kiểm tra và xác nhận restore |
| DAT-08 | Sao lưu tự động | Expand điều kiện/lịch |
| DAT-09 | Chọn thư mục | Native folder picker, validate quyền ghi |
| DAT-10 | Tần suất | Hằng ngày/Hằng tuần |
| DAT-11 | Số bản giữ lại | 3/5/10 |
| DAT-12 | Đặt lại cài đặt | Dialog |
| DAT-13 | Xóa kiến thức | Dialog xác nhận văn bản |

Dung lượng dùng số byte thực, MB/GB theo quy ước thập phân nhất quán; thanh gồm các nhóm đủ tổng, có label/value không phụ thuộc màu. Không cộng trùng nguồn dùng chung; cache, file tải dở và backup trong thư mục app (nếu có) phân biệt rõ, backup ngoài app không mặc định tính vào dung lượng app. Không xóa model qua Dọn cache. Dọn cache an toàn trực tiếp, toast số byte thực đã giải phóng, nếu đang dùng bỏ qua.

### Vị trí dữ liệu

```text
~/Library/Application Support/<Bundle ID>/
  database/   SQLite, dữ liệu kiến thức/tiến độ
  sources/    bản nguồn trong ứng dụng
  models/     GGUF đã xác minh
  downloads/  file model tải dở
  settings/   cài đặt, cấu hình
~/Library/Caches/<Bundle ID>/
  preview, cache PDF và dữ liệu tái tạo được
```

Dùng đường dẫn macOS thực tế do runtime xác định (sandbox container nếu phân phối sandboxed). Không tự chuyển DB khi đang chạy, không mặc định lưu vào cloud. File ngoài app không bị sửa/xóa. Nếu người dùng chủ động chọn thư mục backup đồng bộ bên ngoài, UI không tuyên bố ứng dụng kiểm soát việc đồng bộ của thư mục đó.

## 9.8. Sao lưu và khôi phục

| Dữ liệu | Sao lưu đầy đủ |
|---|---|
| Chủ đề, chương, bài, Slide, thẻ, Q&A, game, tham chiếu | Có |
| Bản nguồn trong ứng dụng, nháp, đánh dấu, đề xuất đang lưu | Có |
| Lịch sử, tiến độ, FSRS, phiên đang dở | Có |
| Cài đặt và phím tắt | Có |
| Model | Không mặc định; tùy chọn thêm |
| Cache/file tải dở | Không |

Sao lưu thủ công: Save panel native tên gợi ý chứa thời điểm, vị trí, tùy chọn Bao gồm model AI (có thể dùng accessory view native hoặc dòng tùy chọn inline trước picker nếu framework không hỗ trợ). Hủy picker không tạo file; không ghi đè nếu chưa xác nhận. Dùng snapshot nhất quán DB và nguồn tại cùng mốc, manifest format version, file list/size/hash, kiểm tra tính toàn vẹn; không copy thô SQLite đang ghi. Không coi backup là export JSON. Tiến độ inline tại row: chuẩn bị/đóng gói/xác minh/lưu, hủy trước commit, lỗi Thử lại/Chọn nơi khác, chỉ cập nhật lần sao lưu gần nhất khi thành công. File tạm không mang tên bản hoàn thành. Backup lưu cùng ổ không chống hỏng ổ; cho chọn ổ ngoài.

Sao lưu tự động mặc định tắt, bật mới hiện tần suất (mặc định hằng tuần), giữ 3 bản (3/5/10), thư mục người dùng chọn, không model. Chỉ activate sau khi quyền ghi hợp lệ; nếu đến hạn khi app quit, thực hiện lần mở lại đủ điều kiện. Không chạy agent nền; không sao lưu đồng thời với restore/delete. Chỉ xóa bản tự động do app tạo trong đúng thư mục đã chọn, sau khi có bản mới được kiểm tra thành công; không xóa file người dùng hoặc bản manual. Nếu ổ ngoài rời/mất quyền, giữ lịch tạm dừng và cảnh báo inline, Chọn thư mục/Thử lại. Đổi thư mục không tự xóa bản ở nơi cũ.

Restore: chọn gói → kiểm tra format/schema version, hash, file paths, size và archive an toàn (chống path traversal/giải nén bất thường), quyền ghi/dung lượng đủ cho staging và bản an toàn → preview metadata thời điểm tạo, số chủ đề/chương/bài/thẻ, phiên bản, bao gồm model hay không → xác nhận thay thế → dừng tác vụ ghi và lưu phiên → snapshot an toàn dữ liệu hiện tại → restore vào vùng tạm → kiểm tra → swap nhất quán → mở lại cửa sổ/app nếu cần. Nếu lỗi trước swap giữ dữ liệu cũ; lỗi trong swap có recovery journal/rollback. Không hỗ trợ merge hai backup. Không cho restore nếu không tạo được bản an toàn; không xóa bản an toàn trước khi kiểm tra dữ liệu mới. Model không có trong backup: giữ model local hợp lệ hiện có nhưng master/selection phải được đối chiếu; không tự tải. Quyền macOS/đường dẫn ngoài không coi là đã phục hồi chỉ vì có settings; revalidate. Backup không được mô tả là mã hóa nếu chưa triển khai mã hóa.

## 9.9. Popup Cài đặt — mẫu duy nhất, biến thể nội dung

```text
┌──────────── Khôi phục bản sao lưu? ─────────────── × ┐
│ Bản sao: ngày tạo, phiên bản, số chủ đề/chương/bài    │
│ Dữ liệu hiện tại sẽ bị thay thế.                    │
│ Ứng dụng sẽ tạo bản sao an toàn trước khi thực hiện.│
│                                  [Hủy] [Khôi phục] │
└─────────────────────────────────────────────────────┘
```

| Biến thể dialog | Nội dung / nút |
|---|---|
| Xóa model | Model/dung lượng, giữ kiến thức và tiến độ; Hủy/Xóa model |
| Hủy tải | Xóa file tải dở cụ thể; Tiếp tục tải/Hủy tải |
| Tắt AI đang chạy | Hoàn thành rồi tắt/Hủy an toàn rồi tắt/Quay lại |
| Đặt lại phím tắt | Mất tùy chỉnh phím, Hủy/Đặt lại |
| Khôi phục | Preview bản sao và phạm vi thay thế, Hủy/Khôi phục |
| Đặt lại cài đặt | Nêu master AI, thông báo, backup schedule sẽ tắt, kiến thức/model giữ; Hủy/Đặt lại |
| Xóa toàn bộ kiến thức | Danh sách phạm vi, gợi ý sao lưu, input đúng "XÓA" (English: "DELETE"), Hủy/Xóa dữ liệu; disabled khi chưa đúng |
| Thoát có tác vụ/lỗi lưu | Giữ app/Thử lưu/Dừng an toàn hoặc thoát có cảnh báo phù hợp |

Dialog 420–520, focus Hủy cho thao tác nguy hiểm, nội dung cuộn, footer cố định. X/Esc hủy trước commit. Xóa toàn bộ không tự xóa backup/model/file nguồn bên ngoài; không thực thi khi có job ghi xung đột, yêu cầu dừng an toàn trước. Đặt lại không thu hồi quyền hệ thống, không reset kiến thức, nhưng reset cài đặt/tùy chỉnh phím, lịch tự động và master AI/notification; model vẫn còn file. Không cho đặt lại hoặc xóa vượt phạm vi.

| Dữ liệu | Reset settings | Xóa kiến thức | Xóa model |
|---|---|---|---|
| Cấu hình UI/phím tắt | Về mặc định | Giữ | Giữ |
| Chủ đề/chương/bài/thẻ/câu/game | Giữ | Xóa | Giữ |
| Tiến độ, lịch FSRS, phiên, lịch sử | Giữ | Xóa | Giữ |
| Tài liệu nguồn trong app | Giữ | Xóa | Giữ |
| File gốc ngoài app | Giữ | Giữ | Giữ |
| Model local | Giữ | Giữ | Model được chọn để xóa |
| Backup đã tạo | Giữ | Giữ | Giữ |

## 9.10. Auto-save và ngoại lệ Cài đặt

| Loại thay đổi | Ghi |
|---|---|
| Theme/toggle/select | Áp dụng + ghi sau lựa chọn hợp lệ |
| Slider | Preview tức thời, commit kết thúc kéo/phím |
| Giờ nhắc | Commit hợp lệ khi xác nhận/rời trường; lỗi inline |
| Shortcut | Sau validate trong dialog |
| Thư mục backup | Sau validate quyền và tồn tại |
| Model selection | Sau tương thích, không job xung đột |
| Xóa/restore/reset | Giao dịch/điểm commit an toàn |

Footer: Đang lưu → Đã lưu (chỉ sau commit) hoặc Chưa lưu/Thử lại; không toast mọi thay đổi. Nếu ghi cài đặt lỗi, ưu tiên rollback giá trị đã lưu; nếu cần giữ preview chưa ghi, nêu rõ và không áp dụng âm thầm vào phiên mới. Đồng bộ cửa sổ chính/Cài đặt/menu từ một state nguồn, không lưu cài đặt khác nhau ở các màn hình. Thoát Cài đặt không hủy download/backup đang chạy; tác vụ có trạng thái toàn app.

| Ngoại lệ | Xử lý UI |
|---|---|
| Phím tắt trùng/reserved | Lỗi inline, Lưu disabled |
| Giờ nhắc invalid | Hiện lỗi, giữ giá trị cũ |
| Permission từ chối/thu hồi | Mở System Settings, không spam request |
| Thiếu thiết bị âm | Không phát, học bình thường |
| Không có model | AI disabled, không ảnh hưởng học |
| Mạng mất/HTTP Range không hợp lệ | Giữ phần hợp lệ, Tiếp tục/Thử lại hoặc tải mới có xác nhận |
| Dung lượng/thiếu RAM | Báo cần thực tế, không tải/nạp nếu không an toàn |
| Hash/format lỗi | Không cài, Tải lại/Xóa |
| Model đang chạy | Disable xóa/đổi, Xem tác vụ |
| Backup path mất quyền/ổ ngoài tháo | Tạm dừng lịch, Chọn thư mục/Thử lại |
| Backup lỗi | Không ghi đè backup cũ, giữ trạng thái lỗi |
| Backup hỏng/quá mới | Không restore, Chọn file khác |
| Restore lỗi/gián đoạn | Recovery/rollback, nêu dữ liệu đang dùng |
| Cache đang dùng | Bỏ qua, dọn sau |
| Lỗi lưu settings | Thử lại, không báo đã lưu |

## 9.11. Bảng mặc định duy nhất toàn ứng dụng

| Cấu hình | Mặc định |
|---|---|
| Theme/ngôn ngữ | System/Tiếng Việt |
| UI scale/reading scale | 100%/100% |
| Sidebar | Tự động, ghi nhớ preference |
| Ghi nhớ cửa sổ | Bật |
| Phím tắt | Bộ mặc định mục 10 |
| Âm thanh/âm lượng | Tắt/40% khi bật |
| Sự kiện âm | Đúng, sai, hoàn thành bật khi master on; lật/game/tác vụ tắt |
| Thông báo macOS/nhắc học | Tắt/Tắt |
| Giờ nhắc | 20:00 khi bật |
| Thông báo hoàn tất tác vụ/không làm phiền | Bật khi master on/Bật |
| Toast/lỗi quan trọng | Luôn hoạt động phù hợp |
| Hiệu năng/giảm chuyển động | Tự động/Theo macOS |
| Autosave | Luôn bật, không cho tắt |
| Ưu tiên resume/tập trung | Bật/Tắt |
| Hiện lịch FSRS | Bật |
| Phiên học | Tối đa mặc định 20 thẻ mới, 10 câu, 5 vòng, tự chọn theo dữ liệu |
| Model cài sẵn/AI | Không/Tắt |
| Backup tự động/tần suất/retention | Tắt/Hằng tuần/3 bản |
| Telemetry/cloud/AI online | Không |

---

# 10. Tích hợp macOS và phím tắt

## 10.1. Native menu bar

Chỉ 6 menu app (ngoài menu Apple của hệ thống); tên có thể localize theo ngôn ngữ UI. Không có menu AI/Learning riêng, không mô phỏng bằng HTML. Không status-bar icon thường trực ở khu vực đồng hồ trong V1. Khi đổi shortcut, menu phản ánh giá trị hiện tại; disable lệnh không đúng ngữ cảnh.

| Menu | Lệnh |
|---|---|
| Knowledge | Giới thiệu, Cài đặt…, Ẩn ứng dụng, Ẩn khác/Hiện tất cả nếu native hỗ trợ, Thoát |
| File | Tạo chủ đề, Nhập tài liệu…, Lưu, Xuất kiến thức…, Sao lưu…, Khôi phục… |
| Edit | Hoàn tác, Làm lại, Cắt, Sao chép, Dán, Chọn tất cả; Tìm theo ngữ cảnh nếu phù hợp |
| View | Tổng quan, Thư viện, Học tập, Hiện/ẩn Sidebar/mục lục, Theme, Tăng/giảm kích thước, Khôi phục kích thước theo ngữ cảnh, Khôi phục UI 100%, Tập trung (khi học), Full Screen |
| Window | Thu nhỏ, Đóng, cửa sổ chính, Cài đặt, danh sách cửa sổ native |
| Help | Hướng dẫn offline, danh sách phím tắt (mở đúng accordion), giấy phép |

Giới thiệu dùng native About hoặc dialog gọn: tên app, icon, version/build thực, copyright/license, Đóng. Help offline không yêu cầu mạng; link nhà cung cấp model chỉ khi chủ động click. Không thêm updater online bắt buộc vào phạm vi UI này.

## 10.2. Bộ phím tắt đầy đủ

| Phím | Lệnh | Ngữ cảnh / sửa được |
|---|---|---|
| ⌘1 / ⌘2 / ⌘3 | Tổng quan / Thư viện / Học tập | App, có thể sửa |
| ⌘, | Cài đặt | App/native, cố định |
| ⌘K | Global Search | App, sửa |
| ⌘O | Import | App, sửa nếu không xung đột native |
| ⌘N | Tạo chủ đề | Thư viện, sửa |
| ⌘F | Tìm | Thư viện/nguồn/editor theo focus, giữ chuẩn |
| ⌘S | Lưu | Editor, giữ chuẩn |
| ⌘B | Ẩn/hiện sidebar/outline | App ngoài editor nhập rich text, sửa |
| ⌘A | Chọn tất cả | Focus input/table, giữ chuẩn |
| ⌘Z / ⌘⇧Z | Undo/Redo | Input/editor; Flashcard undo gần nhất nếu focus phù hợp, giữ chuẩn |
| ⌘C / ⌘X / ⌘V | Copy/Cut/Paste | Theo focus, giữ chuẩn |
| ← / → | Slide trước/sau | Slide, sửa nếu không cản a11y |
| Space | Lật thẻ | Flashcard khi vùng học focus, sửa nếu không xung đột |
| 1 / 2 / 3 / 4 | Again/Hard/Good/Easy | Flashcard mặt sau, sửa |
| A–D | Chọn đáp án | Q&A trắc nghiệm khi không nhập text, sửa |
| Enter | Kích hoạt control hoặc kiểm tra/tiếp theo theo ngữ cảnh | Giữ chuẩn, không gửi lặp |
| Tab / Shift Tab | Focus tiếp/trước | Cố định a11y |
| ↑ / ↓ | Điều hướng danh sách, reorder theo control | Cố định a11y |
| Esc | Đóng popup/panel/thoát tập trung theo thứ tự | Cố định |
| ⌘+ / ⌘− / ⌘0 | Zoom học khi ở phiên, UI ngoài phiên | Giữ đường khôi phục native; chấp nhận phím + theo layout bàn phím |
| ⌃⌘F | Full Screen | Native, cố định |
| ⌘M / ⌘W / ⌘H / ⌘Q | Thu nhỏ/đóng/ẩn/thoát | Native, cố định |

Thứ tự ưu tiên: OS/native reserved → modal/capture → nhập văn bản → control focus → lệnh chế độ → lệnh toàn app. Khi đang nhập text, không hijack phím đơn, mũi tên, Enter xuống dòng hoặc copy/paste. Escape đóng lớp trên cùng (menu trước dialog/panel, rồi tập trung); không bỏ dữ liệu chưa lưu âm thầm. Chỉ bắt keydown một lần cho rating/chấm, không key repeat. Shortcuts không bỏ qua gate, không thực thi khi app không active. Cùng một command registry dùng Sidebar, menu, tooltip, hướng dẫn và danh sách Cài đặt.

---

# 11. Responsive, khả năng tiếp cận và hiệu năng

## 11.1. Breakpoints thống nhất

Chiều rộng hiệu dụng = chiều rộng vùng cửa sổ khả dụng / tỷ lệ UI, tính theo đơn vị logic. Không nhân scale nội dung học với UI scale; bố cục canvas dựa thêm độ rộng chữ thực. Ở min window nhưng zoom lớn, reflow tiếp xuống một cột thay vì khóa vì dưới 760 logic. Window min là đề xuất, không vượt vùng màn hình thật.

| Thành phần | Large ≥1200 | Medium 1000–1199 | Compact <1000 |
|---|---|---|---|
| Sidebar chính | Mở 220 hoặc preference | Thu gọn 60 nếu cần | 60/ẩn theo chỗ |
| Content padding | 32 | 24 | 16 |
| Tổng quan | 2 card/3 recent theo ngưỡng C | Theo ngưỡng C | Theo ngưỡng C |
| Thư viện | Cột đầy đủ | Metadata gộp nếu thiếu | Hàng 2 dòng, filter dropdown |
| Editor | Hai cột | Hai cột nếu C≥900 | Tab soạn/xem/nguồn |
| Outline học | 260–300 mở | Thu gọn nếu cần | Ẩn mặc định, mở overlay/trang riêng |
| Slide | 16:9 ưu tiên | Co giãn | Cuộn nội dung |
| Flashcard rating | 4 ngang | 4 nếu đủ | 2×2 hoặc wrap |
| Q&A | Một cột | Một cột | Wrap đáp án |
| Mini Game | Hai cột nếu thích hợp | Linh hoạt | Một cột / nhóm phù hợp, không đổi dữ liệu vòng |
| Source viewer | Split right | Split theo §11.1 | Trang/panel riêng |
| Modal | Center | Center | Giới hạn viewport, body scroll |

Cài đặt dùng breakpoint riêng 800 hiệu dụng. Không shrink font để vừa. Nút chính/thoát/lưu luôn tiếp cận được khi zoom hoặc window nhỏ. Resize giữa vòng học không đổi câu hỏi, queue, điểm, template hay ID Slide. Native window frame phục hồi trong visible screen; khi người dùng đóng mở Cài đặt không resize cửa sổ chính.

### Ngưỡng bố cục xác định (thay cho “nếu đủ chỗ”)

Dùng `W = chiều rộng cửa sổ / UI scale`, `C = W − chiều rộng sidebar thực − 2×padding`; với phiên học trừ mục lục đang mở thay sidebar. Nếu panel nguồn mở, trừ thêm panel và gap16. Điều kiện dựa trên container logic thực tế, không dùng kích thước màn hình vật lý.

| Vùng | Điều kiện cố định |
|---|---|
| Sidebar chính | W≥1200 mở 220 mặc định; W<1200 thu 60 mặc định; W<640 ẩn, nút header mở overlay điều hướng. Lựa chọn mở của người dùng chỉ được áp dụng nếu C≥640, nếu không thu tạm thời; lưu preference riêng. |
| Card Tổng quan/Học tập | C≥720: 60/40 hoặc 65/35, gap16; C<720: một cột; recent C≥780: 3, 520–779: 2, <520: 1. |
| Bảng Thư viện | C≥940: cột 40 / flex(min240) / 140 / 120 / 140 / 40; dưới 940 gộp metadata 2 dòng, checkbox/menu giữ; C<700 filter vào một menu có các field hiện có, search riêng. |
| Editor | C≥900: hai cột 1:1 gap16, min mỗi cột360; C<900: selector Soạn/Xem trước/Nguồn, giữ state. |
| Mục lục | W≥1000 mở 260 mặc định; W<1000 ẩn mặc định. Khi mở nếu vùng đọc <600, dùng overlay/trang mục lục, đóng trả về vị trí cũ. |
| Source Viewer | width mặc định420, min360 max520. Chỉ split nếu phần đọc còn ≥560; tạm ẩn mục lục trước, nếu vẫn thiếu thì dùng cùng viewer full content. |
| Rating | canvas ≥600: 4 cột; 360–599: 2×2; <360: một cột. |
| Cài đặt | W≥800: sidebar190, padding24; W<800: 3 mục ngang, padding16; vùng nội dung <480: control xuống dưới label; không thêm tab. |
| Dialog | width=min(width mặc định, viewport−32); max-height=viewport−32; body cuộn; footer wrap theo thứ tự Hủy → xác nhận. |

Kích thước chuẩn: dashboard study card min-h168; recent min-h112; progress strip min-h72; Học tập subject row min-h66, study card min-h168, chapter row min-h72; Library row min-h64; panel outline260; footer Cài đặt44. Header 56 và footer học64 là min-height; được tăng khi wrap. Các bảng khoảng giá trị trước đó mô tả giới hạn; bảng này chốt mặc định và breakpoint. Không làm thay đổi kiến thức khi resize.

## 11.2. Accessibility và an toàn thao tác

Mục tiêu WCAG 2.2 AA phù hợp ứng dụng desktop/webview: chữ thường ≥4.5:1, chữ lớn và non-text UI cần nhận biết ≥3:1 theo tiêu chí tương ứng; kiểm tra cả theme, focus, trạng thái error/disabled/selected. Không khẳng định đạt trước đo thực tế. VoiceOver đọc label, giá trị, trạng thái, role, tiến độ, khóa, đúng/sai; chỉ mặt Flashcard đang hiện trong accessibility tree. Dialog focus trap, Focus ban đầu an toàn, trả focus khi đóng. Panel expand/close cập nhật trạng thái accessibility. Sau chuyển Slide/câu/thẻ focus tới heading hoặc control chính phù hợp, live region cho phản hồi ngắn, không đọc liên tục progress từng byte. Keyboard hỗ trợ mọi nút, list, dropdown, game reorder và matching; có thay thế kéo thả bằng chọn/nút. Không yêu cầu tốc độ phản ứng, không phụ thuộc màu/âm thanh/animation. Tăng nội dung học đến 200%; UI scale đến 150% và kiểm tra reflow/zoom accessibility ở 200% theo khả năng webview; không mất chức năng. Hỗ trợ Reduce Motion; không flash/flicker.

## 11.3. Kiến trúc UI và mục tiêu hiệu năng

Rust + Tauri 2 + Svelte + TypeScript + CSS, SQLite/FTS5 local, WebKit hệ thống. Sử dụng native Apple Vision OCR qua bridge, parser PDF/DOCX/Markdown/JSON phù hợp dự án; implementation backend sẽ đặc tả riêng. Template render HTML/CSS cố định, icon SVG local, không CDN/font online. Mini game dùng DOM/CSS Grid, Canvas 2D chỉ khi có lợi, không Unity/3D engine. Tải dữ liệu theo trang/mục đang xem, lazy PDF page/thumb, không render tất cả bài/thẻ. Không nạp model startup hoặc idle; worker tác vụ xử lý ngoài luồng UI, queue tuần tự, một model trong RAM. Không polling liên tục; cập nhật theo event, khi resume và mốc due/schedule cần thiết. Cài đặt khởi tạo khi mở; thống kê dung lượng theo nhu cầu; audio nạp khi dùng. Ưu tiên phiên học trước import AI. Không sử dụng mã sinh bởi AI như giao diện thực thi.

| Chỉ tiêu đề xuất | Mục tiêu, chưa benchmark |
|---|---|
| Máy không AI | Hướng tới Mac có RAM 4GB nếu OS/runtime tương thích |
| Máy dùng AI | Thử từ 8GB, theo model/tài nguyên thực; không bảo đảm |
| App size | Hướng tới dưới 30 MB (không tính dữ liệu/model), kiểm tra lại build runtime |
| RAM app khi học | Mục tiêu 100–200 MB tổng Rust + WebKit, đo riêng khi PDF/AI |
| Cold start | Mục tiêu dưới 2 giây, đo trên thiết bị mục tiêu |
| Phản hồi UI | Mục tiêu ≤100ms thao tác cơ bản |
| Animation | Mục tiêu 60fps trên thiết bị phù hợp |
| Model/Internet bắt buộc để học | 0 |

Hỗ trợ Intel và Apple Silicon, DMG tương ứng; phiên bản macOS tối thiểu cần xác minh theo Tauri/WebKit/OCR/llama.cpp và thử trên máy thật. Chưa chốt ngưỡng cứng cho mọi cấu hình. Đo app gồm tất cả process con liên quan; benchmark riêng idle, dashboard, library lớn, từng mode, PDF, import, AI, backup đồng thời; không đặt mục tiêu RAM thành tuyên bố đã đạt.

---
# 12. Danh mục UI và popup

Danh mục này dùng làm checklist bàn giao cho thiết kế và lập trình. Các mục dùng chung chỉ triển khai một component, không nhân bản layout, state hoặc logic nghiệp vụ theo tab.

## 12.1. Danh mục màn hình và panel

| ID màn hình/panel | Vị trí | Đặc tả tham chiếu |
|---|---|---|
| UI-001 | Main shell, Sidebar, Header | 2, 3, 4 |
| UI-002 | Global Search | 5.4 |
| UI-003 | Smart Import + drop overlay | 5.1–5.2 |
| UI-004 | Panel tác vụ toàn ứng dụng | 4.3, 5.3 |
| UI-005 | Tổng quan: học tiếp, due, recent, progress | 6.1–6.4 |
| UI-006 | Thư viện: danh sách chủ đề, filter, sort, bulk | 7.2–7.4 |
| UI-007 | Quản lý thư mục | 7.3 |
| UI-008 | Chi tiết chủ đề — Nội dung | 7.5–7.6 |
| UI-009 | Source Viewer | 7.7 |
| UI-010 | Editor chương/bài | 7.8 |
| UI-011 | Chi tiết chủ đề — Slide, thumbnail/preview | 7.9 |
| UI-012 | Chi tiết chủ đề — Flashcard, list/preview | 7.10 |
| UI-013 | Chi tiết chủ đề — Q&A, list/preview | 7.11 |
| UI-014 | Chi tiết chủ đề — Mini Game, list/preview | 7.12 |
| UI-015 | Phần cần kiểm tra/so sánh đề xuất | 7.13 |
| UI-016 | Học tập — home/lộ trình | 8.2 |
| UI-017 | Chọn chủ đề học | 8.2 |
| UI-018 | Khung phiên học, mục lục | 8.3 |
| UI-019 | Slide reader (8 template) | 8.4, 8.6 |
| UI-020 | Panel điều hướng Slide | 8.4 |
| UI-021 | Tổng kết chương | 8.4–8.6 |
| UI-022 | Ôn luyện sau chương | 8.7 |
| UI-023 | Flashcard (3 template) | 8.8 |
| UI-024 | Panel tiến độ Flashcard | 8.8 |
| UI-025 | Q&A (4 template) + inline giải thích | 8.9 |
| UI-026 | Panel điều hướng Q&A | 8.9 |
| UI-027 | Chọn game | 8.10 |
| UI-028 | Ghép cặp | 8.10.1 |
| UI-029 | Sắp xếp | 8.10.2 |
| UI-030 | Tìm đáp án | 8.10.3 |
| UI-031 | Hoàn thiện kiến thức | 8.10.4 |
| UI-032 | Kết quả phiên (4 biến thể) | 8.11 |
| UI-033 | Kết quả chương/chủ đề và chi tiết tiến độ | 8.11 |
| UI-034 | Tổng ôn chủ đề | 8.11 |
| UI-035 | Cài đặt — cửa sổ và điều hướng | 9.1 |
| UI-036 | Chung — hiển thị/preview scale | 9.2 |
| UI-037 | Chung — accordion âm thanh | 9.3.1 |
| UI-038 | Chung — accordion thông báo | 9.3.2 |
| UI-039 | Chung — accordion phím tắt | 9.3.3 |
| UI-040 | Chung — accordion nâng cao | 9.4 |
| UI-041 | AI Offline — 2 model/chi tiết/tải | 9.5–9.6 |
| UI-042 | Dữ liệu — dung lượng và cache | 9.7 |
| UI-043 | Dữ liệu — backup/restore/auto backup | 9.8 |
| UI-044 | Dữ liệu — reset/xóa | 9.9 |
| UI-045 | Native menu bar, About, Help offline | 10 |
| UI-046 | Empty/loading/error/toast/tooltip | 4, 5, 6.4, 7.15, 8.14, 9.10 |

## 12.2. Danh mục popup/overlay và mẫu sử dụng

| ID | Trigger | Loại/kích thước logic | Nút chính và thoát |
|---|---|---|---|
| POP-01 | ⌘K/Search | Popup 600 | Mở kết quả/ X/Esc |
| POP-02 | Nhập tài liệu/drop | Popup 560 + native Open | Nhập/Hủy |
| POP-03 | File trùng | Dialog 520 | Bỏ qua/Nhập bản riêng/Hủy |
| POP-04 | PDF mật khẩu | Dialog 420 | Mở/Thử lại/Bỏ qua |
| POP-05 | Job hủy/quit | Dialog 420 | Dừng an toàn/Ở lại |
| POP-06 | Tạo chủ đề/thư mục | Form dialog 420–480 | Tạo/Hủy |
| POP-07 | Menu ⋯ chủ đề/nguồn | Context menu, rộng 200–260 | Lệnh theo ngữ cảnh/Esc |
| POP-08 | Sửa metadata | Form dialog 420–480 | Lưu/Hủy |
| POP-09 | Di chuyển chủ đề | Form dialog 420 | Di chuyển/Hủy |
| POP-10 | Nhân bản | Form dialog 420–480 | Tạo bản sao/Hủy |
| POP-11 | Xóa thư mục/chủ đề/chương/bài/mục | Confirm 420–480 | Xóa/Hủy |
| POP-12 | Gỡ nguồn/game | Confirm 420 | Gỡ/Hủy |
| POP-13 | Đổi template | Panel/dialog 480–560 | Áp dụng/Hủy |
| POP-14 | Chỉnh sửa Flashcard | Form 480–560 | Lưu nháp/Áp dụng/Hủy |
| POP-15 | Chỉnh sửa Q&A | Form 520–600 | Lưu nháp/Áp dụng/Hủy |
| POP-16 | Chỉnh sửa dữ liệu game | Panel/form 520–600 | Lưu/Gỡ/Hủy |
| POP-17 | Tham chiếu nguồn | Selector nội tuyến/panel 360–520 | Chọn nguồn và vị trí/Đóng |
| POP-18 | Tổng hợp lại | Confirm/panel 480–520 | Bắt đầu/Hủy |
| POP-19 | Thay đổi ngữ nghĩa | Confirm 480 | Lưu áp dụng/Xem lại/Hủy |
| POP-20 | Editor chưa lưu | Confirm 420 | Lưu nháp và thoát/Bỏ/Ở lại |
| POP-21 | Xuất kiến thức/bản gốc | Native Save | Lưu/Hủy |
| POP-22 | Đổi chủ đề học | Panel 560 | Chọn/Đóng |
| POP-23 | Ôn luyện bị khóa | Confirm/info 440 | Tiếp tục học/Đóng |
| POP-24 | Kết thúc phiên | Dialog 420 | Lưu học sau/Kết thúc/Tiếp tục |
| POP-25 | Bắt đầu lại phiên | Confirm 420 | Bắt đầu lại/Hủy |
| POP-26 | Báo sai | Form 480–520 | Lưu đánh dấu/Hủy |
| POP-27 | Nội dung cập nhật | Dialog 420–480 | Học phần cập nhật/Tiếp tục hợp lệ/Về |
| POP-28 | Tùy chọn luyện tập | Form 480 | Bắt đầu mới/Mặc định/Hủy |
| POP-29 | Không còn nội dung phiên/đã xóa | Inline hoặc dialog 420 | Về lộ trình/Đóng |
| POP-30 | Lỗi lưu/rủi ro thoát | Dialog 420 | Thử lưu/Ở lại/Thoát có cảnh báo |
| POP-31 | Chỉnh shortcut | Capture dialog 420–480 | Lưu/Mặc định/Hủy |
| POP-32 | Đặt lại shortcuts | Confirm 420 | Đặt lại/Hủy |
| POP-33 | Quyền thông báo | Native | Theo macOS; lỗi inline |
| POP-34 | Tải model | Inline expand/row progress | Bắt đầu/Tạm dừng/Hủy/Tiếp tục |
| POP-35 | Hủy tải model | Confirm 420 | Hủy tải/Tiếp tục |
| POP-36 | Tắt AI đang chạy | Confirm 420–480 | Hoàn thành rồi tắt/Hủy an toàn rồi tắt/Quay lại |
| POP-37 | Xóa model | Confirm 420 | Xóa/Hủy |
| POP-38 | Backup thủ công | Native Save + option model | Lưu/Hủy |
| POP-39 | Chọn thư mục backup | Native Folder | Chọn/Hủy |
| POP-40 | Chọn gói restore | Native Open | Chọn/Hủy |
| POP-41 | Restore | Confirm 480–520 | Khôi phục/Hủy |
| POP-42 | Reset settings | Confirm 420 | Đặt lại/Hủy |
| POP-43 | Xóa toàn bộ kiến thức | Confirm + input 480–520 | Xóa/Hủy |
| POP-44 | About/license | Native About hoặc dialog gọn | Đóng |

Không biến mọi mục trong danh mục thành cửa sổ riêng: menu, inline, native picker và panel là các kiểu trình bày khác nhau. Mọi popup xác nhận tái sử dụng component; các dialog form dùng chung layout/validation. Các trạng thái lỗi thông thường hiện inline. Cài đặt chỉ dùng hai mẫu dialog tùy chỉnh chính; bảng danh mục liệt kê biến thể nội dung để kiểm thử, không phải số component riêng biệt.

## 12.3. Luồng liên kết giữa các tab

| Điểm xuất phát | Đích | Quy tắc đồng bộ |
|---|---|---|
| Tổng quan > Học tiếp | Học tập > phiên | Mở đúng vị trí/chương/giai đoạn; không mở lại từ đầu |
| Tổng quan > Ôn hôm nay | Flashcard toàn thư viện | Cùng queue/gate với Học tập, không đếm trùng |
| Tổng quan > Recent | Thư viện > chi tiết | Không tạo phiên, giữ nội dung |
| Thư viện > Nhập xong | Chủ đề/phiên đọc | Tự sẵn sàng phần hợp lệ; luôn bắt đầu đọc chương mới |
| Thư viện > Học tiếp | Học tập | Cùng gate, trạng thái phiên |
| Thư viện > Chỉnh sửa | Học tập/Tổng quan | Cập nhật tiến độ theo version, không xóa lịch sử âm thầm |
| Học tập > Báo sai | Thư viện > Cần kiểm tra | Lưu cục bộ, đình chỉ mục sai, học mục hợp lệ |
| Học tập > Kết quả | Tổng quan/Thư viện | Đọc/ôn riêng, chỉ cập nhật sau commit |
| Smart Import > AI Offline | Cài đặt | Giữ danh sách/đích, quay lại không nhân đôi job |
| Cài đặt > Theme/size/shortcut | Toàn app | Một state cấu hình, áp dụng nhất quán |
| Cài đặt > Restore/reset/delete | Toàn app | Dừng/xác minh phiên và refresh dữ liệu theo phạm vi |
| Notification/Search/Menu | Các tab | Không bỏ qua gate hoặc mở ID không còn tồn tại |

## 12.4. Bản đồ bố cục và điều khiển bổ sung

Bảng này là bản vẽ tuyến tính của các UI chưa có wireframe riêng hoặc cần khóa thứ tự. Ký hiệu `|` = cùng hàng, `→` = thứ tự từ trên xuống, `[ ]` = điều khiển, `⋯` = menu. Kế thừa §2–4 và breakpoint §11; không tạo màn hình mới từ một dòng bảng. Các UI đã có wireframe giữ nguyên bố cục đó. Mã UI là định danh component/route; biến thể chỉ là state. Mọi nhãn và số mẫu không được hardcode trong dữ liệu thực.

| UI | Bố cục bắt buộc, từ trên xuống | Kích thước mặc định / đích |
|---|---|---|
| 001 | Native titlebar → sidebar logo/search/3 nav, settings đáy; header trái toggle/title phải CTA; content scroll | 1280×800; 220/60; §2 |
| 002 | Title/X → search/X → nhóm kết quả → footer phím | 600; chọn item theo §5.4 |
| 003 | Title/X → file count/add → file rows/remove → destination/folder → xử lý → Hủy/Nhập | 560; UI-004 |
| 004 | Header trạng thái/thu gọn → từng job/phase/progress/action → hủy phần còn lại | 400; mở kết quả UI-008, không hủy khi đóng |
| 005 | Header/Nhập → H1/subtitle → 2 card học hôm nay → recent 3 → strip | §6, 168/112/72 |
| 006 | Header/Nhập → H1/Tạo → search/filter/sort → count/bulk → list | §7.2, row64 |
| 007 | Title/X → danh sách tên/số chủ đề/pencil/trash → Thêm thư mục/Đóng | panel360; POP-06/08/11 |
| 008 | Breadcrumb → title/CTA/⋯ → metadata/progress → 5 tab → sources/add → chapter outline → advanced/review | §7.5, gap24 |
| 009 | Title/source chooser/X → page/zoom/find/open external → document scroll/highlight | 420, §7.7 |
| 010 | Back/title/Lưu nháp/Áp dụng → title field → editor trái/preview-source phải → keyword/note/compare | §7.8; 50/50 |
| 011 | Filter chương/bài → thumbnail trái → preview phải → nút học; advanced toolbar Thêm/Sửa/Đổi template/Reorder/Nhân bản/Xóa | thumb180, canvas flex; POP-13 |
| 012 | Search/filter chương/bài/loại → count/CTA ôn → list mặt trước/metadata/preview/⋯ → advanced actions | row64; POP-14 |
| 013 | Search/filter chương/bài/loại → count/CTA QA → list câu/loại/nguồn/preview/⋯ | row64; POP-15 |
| 014 | Scope → 4 dòng loại game/count/Xem dữ liệu/Chơi khi khả dụng → data list khi mở | row64; POP-16; không mở game chính thức ở preview |
| 015 | Title/X → count/filter → list lỗi/đề xuất → compare/source/editor → Để sau/Áp dụng hợp lệ | 520; không duyệt hàng loạt nội dung đã hợp lệ |
| 016 | H1/subtitle → subject row/Đổi → 2 card học/ôn → chapter list → tổng ôn/tiến độ | §8.2 |
| 017 | Title/X → search → topic rows (title/folder/progress/check) | 560; chọn về UI-016 |
| 018 | Header Back/breadcrumb/focus/outline/full/⋯ → outline trái + progress/canvas → footer | §8.3; không sidebar chính thứ hai |
| 019 | Eyebrow/title → body theo S-T01…08 → ví dụ/nguồn → prev/index/next | §8.6.5 |
| 020 | Title/X → thumbnail grid số/tên/status → scroll | 360, 3 cột nếu mỗi ô≥100, nếu không 2/1; chọn về UI-019 |
| 021 | Dùng UI-019 template Tổng kết → Hoàn thành nội dung | mở UI-022 nếu đủ gate |
| 022 | Check/title “Đã học xong…” → 3 dòng khả dụng/count/status/CTA → Học lại/Sang chương | row min72; không ép đủ cả ba |
| 023 | Progress/count → card mặt trước/sau → Hiện đáp án hoặc 4 rating → Bỏ qua/Hoàn tác/nguồn | §8.8; F-T01…03 |
| 024 | Title/X → 3 số đếm → phạm vi/mode/skip → Tạm dừng/Kết thúc | 360 |
| 025 | Count/type → question → đáp án/input → Kiểm tra → giải thích inline → Next/skip | Q-T01…04; §8.9 |
| 026 | Title/X → grid số câu + icon trạng thái → legend | 320; 5 cột, 3 nếu hẹp |
| 027 | Title/back → grid 2×2 game khả dụng (thumbnail SVG nhẹ/name/count/CTA) | 2 cột C≥640, còn lại 1; UI-028…031 |
| 028 | Title/count → 2 cột cặp → feedback/miss → vòng tiếp theo | G-T01; §8.10.1 |
| 029 | Title/instruction → steps draggable + ↑↓ → feedback → Đặt lại/Kiểm tra | G-T02; §8.10.2 |
| 030 | Count/question → grid đáp án → feedback → Tiếp theo | G-T03; §8.10.3 |
| 031 | Title → câu/ô trống → word bank → Xóa/Kiểm tra → feedback | G-T04; §8.10.4 |
| 032 | Check/title/scope → 3 metric blocks (tùy mode) → CTA chính → CTA phụ → Quay về | max-w720; partial không dùng heading “Hoàn thành” |
| 033 | Title → reading/chapter progress → practice progress → result rows/filter/detail → CTA | 640 panel khi mở chi tiết |
| 034 | Title/phạm vi → chapter rows đủ/khóa → 3 dòng ôn khả dụng | cùng content, không report riêng |
| 035 | Sidebar 3 nhóm → title/subtitle → grouped rows → footer lưu | 860×680 |
| 036 | Giao diện/Ngôn ngữ/UI scale/Reading scale → preview tạm khi đổi | row48, Select/segmented |
| 037 | Âm thanh master → volume/Nghe thử → event checkbox | accordion |
| 038 | Permission/master → reminder/time khi bật → task/quiet | accordion; native permission |
| 039 | Search → shortcut rows/name/key/edit → reset all | accordion; POP-31/32 |
| 040 | Performance/motion/sidebar → window/resume/focus/interval | accordion; không thông số AI |
| 041 | Master AI/model selected → 2 model rows → inline confirm/progress/details → source/folder | một component theo state; POP-34–37 |
| 042 | Total/expand → bar/detail → Finder → cache cleanup | row48; không popup dọn cache |
| 043 | Backup/last → restore → auto expand/frequency/folder/retention | row48; native picker; POP-41 |
| 044 | Reset → Xóa toàn bộ kiến thức | 2 action rows; POP-42/43 |
| 045 | Native menu 6 nhóm; About và Help nội dung offline | §10; không menu mới |
| 046 | Empty: title/description/CTA; error: message/retry; loading: progress; toast/tooltip | state dùng chung, không route |

**Định danh điều khiển:** giữ ID đã có (DSH, LIB, TOP, IMP, LRN, SES, SLD, FC, QA, AI, GEN, KEY, SND, NTF, ADV, DAT...). Nút chưa có ID dùng `UI-NNN.<action>` hoặc `POP-NN.<action>` theo tên thao tác ổn định, lowercase kebab-case; ví dụ `UI-007.add-folder`, `UI-009.page-next`, `UI-020.select-slide`, `POP-11.confirm`. Với mục lặp dùng cùng action ID và `entityId` làm khóa, không index. Không trùng ID giữa màn hình; test selector phải ổn định theo ngữ cảnh. Dùng `cancel`, `close`, `confirm`, `retry`, `search`, `clear-search`, `save-draft`, `apply` nhất quán. Các action trong bảng và nội dung từng mục là allowlist; không tự thêm control không có đích. Tên tiếng Việt là nhãn hiển thị, không dùng làm key.

## 12.5. Hợp đồng bố cục popup/overlay

Dùng một khung form/confirm chung (§4.2), một khung capture phím, native picker, context menu, inline hoặc panel như bảng §12.2. Cột dưới bổ sung body theo thứ tự; footer giữ đúng nút ở §12.2. Form focus trường đầu; confirm có rủi ro focus Hủy; search focus input; panel trả focus nút mở. Field lỗi đặt ngay dưới field, confirm bị disable khi dữ liệu không hợp lệ hoặc đang ghi. Không hiện popup rỗng hoặc popup lỗi chồng popup.

| POP | Body / điều kiện xác nhận (wireframe tuyến tính) |
|---|---|
| 01 | Search input → grouped results → keyboard hints; chọn kết quả hợp lệ; không đáp án khóa |
| 02 | File count/add → list/remove → đích → folder nếu tạo mới → phương thức tự động; ≥1 file hợp lệ |
| 03 | Tên file + chủ đề cũ → lựa chọn Bỏ qua/Nhập bản riêng → checkbox áp dụng phần còn lại; mặc định bỏ qua |
| 04 | Tên PDF → password/hiện ẩn → lỗi sai mật khẩu; không lưu/log |
| 05 | Tên job/phần đã lưu → ảnh hưởng dừng/thoát; cancel giữ job |
| 06 | Tên → mô tả và folder chỉ với chủ đề; trim/unique; lỗi inline |
| 07 | Menu neo nút; nhóm mở/học/sửa/quản lý/xóa hoặc lệnh nguồn; mục disabled có lý do |
| 08 | Tên hiện tại → mô tả nếu topic; unique, giữ bản cũ đến commit |
| 09 | Chủ đề/n mục → folder đích → preview xung đột/hậu tố; không overwrite |
| 10 | Tên mới → folder → nhắc không copy tiến độ; unique |
| 11 | Tên/loại/n mục → số phụ thuộc bị xóa hoặc chuyển → cảnh báo; không xóa file ngoài |
| 12 | Tên nguồn/game → phạm vi liên kết → giữ mục gốc nếu còn tham chiếu |
| 13 | 8 thumbnail / tên / mô tả → template chọn → cảnh báo trường không tương thích; không mất dữ liệu |
| 14 | Chương/bài → loại → mặt trước/sau hoặc cloze → nguồn → preview; bắt buộc đủ hai mặt |
| 15 | Chương/bài → loại → question → fields theo QA template → giải thích/nguồn → preview; một đáp án đúng khi MCQ |
| 16 | Chương/bài → game type cố định → danh sách cặp/bước/câu/blank → preview → liên kết nguồn; không đủ dữ liệu không playable |
| 17 | Nguồn dropdown → page/paragraph → preview/highlight → chọn tham chiếu; không bịa vị trí |
| 18 | Nguồn/phạm vi → loại nội dung liên quan → xử lý tự động → mô tả đề xuất thay thế; không cấu hình template |
| 19 | Diff cũ/mới → ảnh hưởng bài/phiên/FSRS → Xem lại; giữ lịch sử |
| 20 | Mục chưa lưu → giải thích mất phần chưa lưu; lưu nháp lỗi giữ editor |
| 21 | Native Save → tên/đích/overwrite hệ thống; xuất một gói JSON hoặc bản gốc |
| 22 | Search → topic rows/progress → chọn; không tự khởi chạy phiên khi chỉ đổi chủ đề |
| 23 | Lý do khóa → bài/tổng kết thiếu + check → Tiếp tục học mở mục thiếu đầu tiên |
| 24 | Số đã xử lý → lưu học sau/kết thúc sớm; kết thúc sớm không tính hoàn thành đủ |
| 25 | Phạm vi phiên → kết quả cũ được giữ → bắt đầu lại; FSRS queue hiện hành |
| 26 | Lý do radio → ghi chú optional → bỏ qua checkbox → lưu; lý do bắt buộc |
| 27 | Phạm vi thay đổi → phần cũ còn hợp lệ/phần phải học lại → tiếp tục hợp lệ hoặc đọc cập nhật |
| 28 | Phạm vi đủ điều kiện → số lượng → loại/mode phù hợp → mặc định; không đổi phiên đang dở |
| 29 | Lý do hết dữ liệu/mục đã xóa → về lộ trình/ôn luyện; ưu tiên inline nếu đang ở home |
| 30 | Lỗi thật → phần chưa lưu → Thử lưu/Ở lại/Thoát có cảnh báo; an toàn mặc định |
| 31 | Tên lệnh → vùng capture → conflict/reserved inline → mặc định/lưu; không popup xung đột thứ hai |
| 32 | Phạm vi tất cả shortcut tùy chỉnh → reset; không đổi quyền OS |
| 33 | Native permission; nếu denied: inline “Mở Cài đặt hệ thống” |
| 34 | Inline tên/size/source/free disk → Bắt đầu → bytes/progress → verify; không báo ready sớm |
| 35 | Tên model → xóa file tải dở → Hủy tải/Tiếp tục; không xóa model đã cài khác |
| 36 | Job đang chạy → hoàn thành rồi tắt/hủy an toàn rồi tắt; quay lại giữ AI |
| 37 | Tên model/bytes giải phóng → kiến thức giữ nguyên; disable khi chạy |
| 38 | Native Save + checkbox bao gồm model mặc định off → progress ở dòng |
| 39 | Native Folder → validate quyền ghi; cancel không bật auto backup |
| 40 | Native Open → validate manifest/version/hash → POP-41 nếu hợp lệ |
| 41 | Ngày backup/nội dung/count → phạm vi thay thế → dung lượng an toàn → khôi phục; lỗi giữ bản cũ |
| 42 | Phạm vi settings/shortcut/AI/notification/backup schedule → reset; kiến thức/model giữ |
| 43 | Phạm vi số chủ đề/bài/nguồn/lịch ôn → cảnh báo vĩnh viễn → input XÓA (DELETE với UI tiếng Anh); exact match → xóa |
| 44 | Tên/phiên bản thực tế → giấy phép/runtime/model → đóng; không có trang giới thiệu riêng |

Kích thước chuẩn theo loại: confirm420, form480, Q&A/game560, restore520, search600, import560, topic selector560, unlock440, template520, báo sai520, reference source420. Khoảng rộng cũ là giới hạn resize; ưu tiên giá trị chuẩn này. Native Open/Save/permission dùng kích thước OS. Các action body và footer là cùng một bố cục, không tạo 44 component dialog.

## 12.6. Quy tắc ưu tiên và dữ liệu phiên cho UI

| Tình huống | Quy tắc chọn đúng trạng thái/CTA |
|---|---|
| Đọc DB lỗi | Error + Thử lại ưu tiên hơn empty state; không dùng count 0 giả |
| Chủ đề có job mới + dữ liệu cũ hợp lệ | Nhãn job đang xử lý, CTA Học tiếp/Bắt đầu phần hợp lệ; lỗi mới nằm trong panel tác vụ |
| Chủ đề chỉ có nguồn chưa hợp lệ | Hoàn thiện kiến thức/Xem tác vụ; không tạo phiên rỗng |
| Chủ đề chưa học | Bắt đầu bài đọc đầu hợp lệ; không đưa 4 lựa chọn mode trước đọc |
| Có phiên dở | Resume đúng mode/chapter/ID/cursor; không tạo phiên khác; global due queue ở card ôn riêng |
| Đọc xong chương, ôn chưa đủ | Đề xuất tiếp tục phiên dở, sau đó Flashcard→Q&A→Game khả dụng; CTA Sang chương tiếp theo luôn có nếu còn chương |
| Tất cả đã đọc | Ôn luyện còn thiếu nếu có, nếu không Tổng ôn/Ôn lại; không báo “thành thạo” |
| Không dữ liệu ôn | Không khả dụng, không dùng dialog khóa; không đếm đã ôn |
| Chưa đọc đủ chương | Mục ôn có lock+giải thích; POP-23 nếu chủ động nhấn, không lộ đáp án qua search |
| Nội dung phiên bị xóa/đổi | Revalidate trước lượt mới; giữ lịch sử, khóa đúng phần bị ảnh hưởng, nếu không còn mục về lộ trình |
| Đang ghi/ghi lỗi | Vô hiệu hóa submit lặp; không đổi điểm trước commit; retry giữ input; lỗi mất dữ liệu ưu tiên hơn Toast |
| Bộ ôn JSON độc lập | Chủ đề có nhãn Bộ ôn độc lập ngay trong danh sách/chọn chủ đề; detail dùng các tab ôn có sẵn, không giả lập chương/bài; chỉ mở luyện dữ liệu đã nhập rõ loại, không đưa vào số bài/chương hay FSRS đến hạn chính thức trước lượt học thẻ đầu; không route mới |

Kết thúc phiên đầy đủ: toàn bộ item trong snapshot hợp lệ được xử lý. Skip cuối phiên ghi “chưa xử lý”; không tính đủ nếu còn item chưa trả lời/đánh giá, ngoại trừ item bị vô hiệu hóa được loại khỏi mẫu số có ghi lý do. Nếu không còn item hợp lệ thì không tính hoàn thành. Flashcard phân biệt unique card và số lượt; game completion tính vòng đã xử lý (không cần đúng hết); Q&A tự luận tự đánh giá không vào tỷ lệ chấm khách quan. Trợ giúp tách độc lập, không tính như câu đúng không trợ giúp. Các tiêu chí này không thêm màn hình.

## 12.7. Fixture kiểm tra hình ảnh và đối chiếu nghiệm thu

Fixture chuẩn chỉ trong test: AI & Prompt 3 chương×3 bài, 2 bài hoàn thành, đang Bài 3 Slide 2/5; Thiết kế UI/UX 7/10; Rust 5/8; chủ đề khác đủ tạo 6 chủ đề/9 nguồn nếu test danh sách; tổng số bài/đã hoàn thành lấy từ fixture thực, không nhập số tổng tay. Due fixture 24 thẻ đủ điều kiện từ 3 chủ đề khác nhau; 0 thẻ của chương mới chưa đọc. Model 0.6B/1.7B hiển thị kích thước theo manifest đã xác minh, không dùng 280MB ví dụ làm dữ liệu thật. Kiểm thử riêng fixture thư viện trống, phần nguồn lỗi, chương đã tổng kết, game thiếu dữ liệu, phiên gián đoạn, cả hai model chưa tải và download interrupted.

Chụp từng UI-001…046 và biến thể POP-01…44 ở theme sáng/tối (native popup bằng screenshot thực), main 1280×800 / 1024×700 / 760×520, settings 860×680 / 640×480; thêm UI 150%, reading 200%, tên tiếng Việt dài. Chụp tất cả 19 template, trạng thái khóa/mở, mặt trước/sau/rating, QA 4 dạng trước/sau, game 4 dạng trước/sau, kết quả đầy đủ/một phần; không tạo chức năng mới để chụp. Đối chiếu hierarchy, thứ tự, vị trí, tỷ lệ, token, label, CTA, scroll, focus và dữ liệu thật; pixel-perfect native giữa các phiên bản macOS không phải yêu cầu, nội dung custom phải theo token và wireframe. Không dùng ảnh thay giao diện tương tác.

| Phạm vi UI / POP | Checklist bắt buộc ở §13.1 |
|---|---|
| UI-001,046; POP-30 | DS-01…08; AC-01…04; MAC-01…02 |
| UI-002…004; POP-01…05 | IMP-01…09; DS-05…07 |
| UI-005 | DSH-01…06 |
| UI-006…015; POP-06…21 | LIB-01…12; IMP-03…07; LRN-15…16 |
| UI-016…022; POP-22…23 | LRN-01…07,13…15 |
| UI-023…026; POP-24…28 | LRN-08…10,12…16 |
| UI-027…034; POP-29 | LRN-06…07,10…16 |
| UI-035…040; POP-31…33 | SET-01…07,17; AC-01…04 |
| UI-041; POP-34…37 | SET-08…11,17; OFF-01…02 |
| UI-042…044; POP-38…43 | SET-12…17 |
| UI-045; POP-44 | MAC-01…02; SET-03…04 |
| 19 template | LIB-08; LRN-07…11; AC-02…04 |

Mỗi ID kiểm thử tạo record `case_id, ui_id, action_id, viewport, theme, fixture, expected, actual, evidence, pass/fail`; checklist giữ nguyên và không phải giao diện người dùng. Chất lượng nội dung tự động: trên fixture có danh sách ý bắt buộc và đáp án đối chiếu được, 100% ý bắt buộc xuất hiện trong bài đọc hoặc được đánh dấu chưa xử lý, 100% câu/thẻ/game đưa vào học có trường bắt buộc hợp lệ và liên kết kiến thức, 0 câu hỏi kiến thức chưa học trong queue, 0 đáp án không căn cứ được phát hiện trong bộ fixture đã kiểm tra. Không diễn giải tiêu chí fixture là bảo đảm mọi tài liệu/AI chính xác. Phần không chắc chắn đi vào Cần kiểm tra, không thêm luồng duyệt bắt buộc.

---

# 13. Nghiệm thu và giới hạn xác nhận

## 13.1. Checklist nghiệm thu UI/UX

Mỗi dòng được đánh dấu chỉ sau khi kiểm thử thật. Trong mã test, dùng tiền tố `TEST-` trước ID checklist để phân biệt với ID điều khiển (ví dụ `TEST-IMP-01`). Tiêu chí có số liệu hoặc kiểm tra dữ liệu cần ghi kết quả đo/thiết bị, không đánh dấu chỉ vì đã vẽ UI.

### A. Điều hướng, Design System và component

- [ ] DS-01: Chỉ có 4 mục chính; Cài đặt mở một cửa sổ riêng.
- [ ] DS-02: Sidebar 220/60, header 56, padding/typography/token đúng, giữ trạng thái khi chuyển tab.
- [ ] DS-03: Light/Dark/System áp dụng đồng nhất, thay đổi macOS đúng.
- [ ] DS-04: Control default/hover/focus/disabled/loading/error/selected/success đúng, không tạo UI trùng lặp.
- [ ] DS-05: Dialog focus trap, Escape/Cancel và trả focus đúng; không chồng modal.
- [ ] DS-06: Toast/tooltip thời lượng đúng, không che CTA hoặc mất lỗi quan trọng.
- [ ] DS-07: Progress thật, indeterminate khi không có tổng; không báo thành công trước commit.
- [ ] DS-08: Animation không chặn thao tác, Reduce Motion hoạt động; không hiệu ứng idle.

### B. Import, Search, automation

- [ ] IMP-01: Import PDF/DOCX/MD/JSON/TXT qua picker/drop, không yêu cầu cấu hình từng bài.
- [ ] IMP-02: Tự tạo cấu trúc chương/bài/Slide và ôn phù hợp; không sinh thiếu căn cứ để đủ số.
- [ ] IMP-03: Nội dung hợp lệ tự đưa vào học; không bắt duyệt từng mục AI; phần lỗi mới cần kiểm tra.
- [ ] IMP-04: Không AI vẫn xử lý dữ liệu hợp lệ bằng quy tắc; báo giới hạn rõ.
- [ ] IMP-05: Duplicate theo nội dung, mật khẩu, file rỗng/hỏng, OCR thấp, JSON invalid, thiếu dung lượng xử lý đúng.
- [ ] IMP-06: Hủy/gián đoạn/retry không nhân đôi dữ liệu, không xóa kết quả đã commit.
- [ ] IMP-07: Import từ chủ đề hiện có giữ đúng đích; nguồn ngoài không bị xóa.
- [ ] IMP-08: Search không dấu/hoa thường, debounce, kết quả cập nhật, không mở mục xóa hoặc làm lộ đáp án qua luồng học khóa.
- [ ] IMP-09: Job không khóa UI khi học, panel thu gọn không hủy job.

### C. Tổng quan

- [ ] DSH-01: Học tiếp đúng vị trí, fallback đúng khi phiên/mục bị xóa.
- [ ] DSH-02: Card due đúng thẻ đủ điều kiện và quá hạn; thẻ mới tách riêng.
- [ ] DSH-03: Resume queue không nhân đôi lượt FSRS, CTA không dẫn phiên rỗng.
- [ ] DSH-04: Tối đa 3 recent, không lặp sidebar, đúng thứ tự và trạng thái mới.
- [ ] DSH-05: Tiến độ bài/chủ đề đúng, không tính draft/xóa hoặc lấy điểm game làm bài hoàn thành.
- [ ] DSH-06: Empty/no-due/no-cards/read-error phân biệt rõ; cập nhật theo event và mốc thời gian.

### D. Thư viện

- [ ] LIB-01: Search/filter/sort/scroll giữ khi quay lại, không cột che nút.
- [ ] LIB-02: Tạo/đổi tên/di chuyển/nhân bản giải quyết trùng tên; thư mục hệ thống không xóa.
- [ ] LIB-03: Xóa thư mục chỉ di chuyển chủ đề; bulk đúng phạm vi checkbox và báo lỗi từng mục.
- [ ] LIB-04: 5 tab con đúng vai trò; lộ trình chapter/lesson/slide thống nhất Học tập.
- [ ] LIB-05: Preview không tạo lượt học/đánh giá; chỉnh sửa nâng cao không bắt buộc.
- [ ] LIB-06: Source Viewer PDF trang/zoom/tìm/highlight chính xác; DOCX/MD/TXT không giả số trang; thiếu nguồn báo rõ.
- [ ] LIB-07: Editor, save draft/áp dụng/compare/source/reorder hoạt động; validation đúng.
- [ ] LIB-08: 8 template Slide, 3 thẻ, 4 câu, 4 game quản lý đúng trường; không mất trường khi đổi template.
- [ ] LIB-09: Regenerate không ghi đè phiên bản đang học; chỉ nháp phần cần kiểm tra/thay thế.
- [ ] LIB-10: Sửa/xóa xử lý phụ thuộc, lịch sử, FSRS và nguồn dùng chung đúng phạm vi.
- [ ] LIB-11: Export JSON có schema/reference, phân biệt backup; không overwrite không xác nhận.
- [ ] LIB-12: Empty/filter-empty/processing/partial/error hiển thị đúng.

### E. Học tập

- [ ] LRN-01: Chủ đề mới mở bài đọc, không chọn 4 chế độ ngang hàng trước học.
- [ ] LRN-02: Hoàn thành bài chỉ khi đọc đủ Slide bắt buộc và xác nhận.
- [ ] LRN-03: Tổng kết bắt buộc trước mở ôn; khóa có lý do và đường Học tiếp.
- [ ] LRN-04: Gate không bị vượt bằng shortcut/search/notification/điểm vào khác.
- [ ] LRN-05: Không khóa chương tiếp theo bằng điểm hoặc việc chưa chơi game.
- [ ] LRN-06: Tổng ôn chỉ dùng kiến thức đủ điều kiện; thiếu dữ liệu không tạo game/câu giả.
- [ ] LRN-07: Đủ 19 template, không cắt nội dung, nguồn hiển thị đúng, nội dung có giải thích.
- [ ] LRN-08: Flashcard chỉ đánh giá sau lật, bỏ qua không đổi lịch, trợ giúp không ghi rating độc lập.
- [ ] LRN-09: FSRS tính đúng lịch trên dữ liệu kiểm chứng; Again/relearn, undo và resume không ghi trùng.
- [ ] LRN-10: Q&A chấm khách quan đúng, tự luận tách riêng, nhập tiếng Việt, bỏ qua/giải thích/điều hướng đúng.
- [ ] LRN-11: Ghép cặp, sắp xếp, tìm đáp án, hoàn thiện đủ thao tác, hỗ trợ bàn phím, thử lại/trợ giúp không sửa lượt đầu.
- [ ] LRN-12: Kết quả phiên/chương/chủ đề đúng mẫu số, không có dữ liệu hiển thị —.
- [ ] LRN-13: Pause/quit/crash/resume khôi phục lần commit gần nhất, không mất/nhân đôi điểm đã lưu.
- [ ] LRN-14: Resize/theme/font không đổi thứ tự câu, vòng, vị trí hoặc trạng thái học.
- [ ] LRN-15: Update kiến thức khóa phần bị ảnh hưởng, giữ lịch sử và phần cũ đủ điều kiện.
- [ ] LRN-16: Báo sai lưu local, đúng loại lỗi, không gọi AI sửa trong phiên.

### F. Cài đặt

- [ ] SET-01: Chỉ 3 nhóm, 6 mẫu giao diện chính, accordion gọn, không wizard.
- [ ] SET-02: Hai tỷ lệ UI/reading độc lập, có hoàn nguyên an toàn và native recovery.
- [ ] SET-03: Localize UI/menu, không dịch tài liệu tự động.
- [ ] SET-04: Shortcut capture, xung đột, reset, reserved và đồng bộ menu hoạt động; không hijack nhập chữ.
- [ ] SET-05: Master âm thanh dừng âm đang phát, âm lượng/mẫu/sự kiện đúng; không thay volume OS.
- [ ] SET-06: Quyền notification native đúng, master/preference/permission tách, không nhắc trùng hoặc nhắc khi không due.
- [ ] SET-07: App không cam kết nhắc đúng giờ khi quit; mở lại tính lại lịch an toàn.
- [ ] SET-08: Chỉ hai model cố định, không bundled, nguồn/revision/hash đã xác minh trước release.
- [ ] SET-09: Download/resume/cancel/retry/verify đúng byte/hash, không dùng file hỏng.
- [ ] SET-10: Đã cài/đang chọn/đang chạy phân biệt; một model trong RAM; không xóa model đang chạy.
- [ ] SET-11: Tắt/xóa model không mất kiến thức; resume import giữ đúng hàng đợi.
- [ ] SET-12: Thống kê dung lượng chính xác, cache cleanup không mất dữ liệu.
- [ ] SET-13: Backup snapshot nhất quán, bao gồm nguồn/tiến độ/FSRS/nháp/settings; file lỗi không ghi đè bản cũ.
- [ ] SET-14: Restore kiểm tra manifest/hash/path/version, staging và rollback khi lỗi; không thay thế dữ liệu trước xác nhận.
- [ ] SET-15: Retention chỉ xóa backup tự động do app quản lý sau bản mới hợp lệ.
- [ ] SET-16: Reset settings/xóa dữ liệu/xóa model đúng phạm vi; xác nhận văn bản đối với xóa toàn bộ.
- [ ] SET-17: Auto-save settings/rollback lỗi, đóng cửa sổ không hủy job đang chạy.

### G. macOS, Accessibility, hiệu năng, offline

- [ ] MAC-01: Native titlebar/menu/file picker/notifications/About hoạt động trên thiết bị mục tiêu.
- [ ] MAC-02: Đóng/mở cửa sổ, màn hình ngoài, restore frame và focus đúng.
- [ ] AC-01: Đo contrast ở cả hai theme, focus/selected/error nhận biết được.
- [ ] AC-02: VoiceOver đọc đúng, keyboard đi qua mọi chức năng, chỉ đọc mặt thẻ đang hiện.
- [ ] AC-03: UI 90–150%, nội dung 100–200%, reflow khi min window, không mất nút.
- [ ] AC-04: Reduce Motion, không phụ thuộc màu/âm thanh/kéo thả.
- [ ] PERF-01: Đo cold start, app size, RAM toàn process, latency, FPS; ghi thiết bị và phương pháp.
- [ ] PERF-02: Test Intel/Apple Silicon, cấu hình 4GB không AI nếu tương thích, 8GB/16GB AI thử thực tế.
- [ ] PERF-03: Dataset 0/100/1000 tài liệu, nhiều chương/câu; không nạp toàn bộ PDF hoặc model startup.
- [ ] OFF-01: Ngắt mạng hoàn toàn, học/FSRS/chấm/backup local vẫn dùng được.
- [ ] OFF-02: Kiểm tra không gửi tài liệu hoặc dữ liệu cá nhân ra ngoài; chỉ network khi chủ động tải model/mở link.

## 13.2. Kịch bản nghiệm thu xuyên tab

| Kịch bản | Kết quả bắt buộc |
|---|---|
| Cài mới, không model, nhập Markdown có cấu trúc | Vào học ngay phần hợp lệ, không wizard, không ép AI |
| Nhập PDF scan OCR thấp | Báo phần cần kiểm tra, giữ nội dung đọc được, không tạo câu giả |
| Tải model từ import rồi quay lại | Giữ đích nhập, không tạo job trùng; bật AI một lần |
| Mở Q&A chương chưa học từ Search/Thư viện | Không tạo phiên, giải thích gate và dẫn bài còn thiếu |
| Đọc Slide cuối khi còn Slide chưa xem | Không hoàn thành bài; điều hướng phần chưa xem |
| Học xong chương và tổng kết | Mở ôn phù hợp tự động, không bắt cấu hình |
| Không luyện game, học chương sau | Học được, ghi trạng thái ôn riêng |
| Ôn thẻ due trong Tổng quan, thoát sau rating | Resume không ghi trùng và không tính sai số due |
| Báo sai thẻ khi học | Mục cần kiểm tra xuất hiện trong Thư viện, không chấm/lịch mới cho thẻ sai |
| Sửa nghĩa đáp án trong Thư viện | Giữ lịch sử; mục mới bị khóa cho tới khi học phần ảnh hưởng |
| Đang nhập AI và mở phiên học | UI vẫn phản hồi; ưu tiên tài nguyên học |
| UI 150%, reading 200%, min window | Reflow, nút lưu/thoát/điều hướng không mất; native recovery |
| Mất mạng khi download | Có thể tiếp tục nếu revision/range phù hợp; không báo model sẵn sàng |
| Mất nguồn hoặc quyền file | Nội dung hợp lệ vẫn học; viewer báo lỗi đúng |
| Backup có file lỗi hoặc restore bị dừng | Không mất dữ liệu hiện tại, phục hồi an toàn |
| Reset Cài đặt rồi mở Học tập | Theme/default đổi; bài, tiến độ, model giữ nguyên |

## 13.3. Các quyết định hợp nhất và điểm cần xác nhận khi triển khai

Các lựa chọn đã chốt về cấu trúc, thẩm mỹ và luồng học được giữ nguyên. Để tài liệu nhất quán, các chi tiết chưa được quy định đầy đủ trong các bản rời được hợp nhất như sau (đây là quy ước triển khai, không phải tính năng đã kiểm thử):

1. Dùng một tên thư mục hệ thống duy nhất là **Chưa phân loại** (thay cho tên Thư viện chung từng xuất hiện ở bản cũ); dùng cùng mặc định từ Smart Import.
2. Nhập từ danh sách chung mặc định tự tạo chủ đề theo tài liệu; nhập từ chi tiết chủ đề mặc định gắn vào chủ đề đang mở. Cho đổi đích một lần nếu muốn, không thêm cấu hình bài học.
3. Áp dụng Automation First thay thế các đoạn cũ yêu cầu duyệt toàn bộ kết quả AI trước học. Phần hợp lệ tự sẵn sàng; nháp dành cho lỗi/nghi vấn hoặc đề xuất thay thế phiên bản đã có.
4. Gate chương theo Học tập V2.0 thay thế mô hình chọn bốn chế độ trước học; tổng kết bắt buộc, không ép điểm hay ép chơi hết trước khi chuyển chương. Giữ ngoại lệ bộ ôn độc lập JSON có nhãn rõ.
5. Dùng mẫu số 0 → Chưa có dữ liệu/— thay vì phần trăm gây hiểu nhầm; phân biệt đọc, ôn, rating và kết quả khách quan.
6. Khi cập nhật chương, giữ quyền ôn phần cũ không thay đổi nếu mapping phiên bản xác định được; khóa phần mới/bị ảnh hưởng. Quy tắc reset FSRS khi đổi ngữ nghĩa và bảo vệ lịch sử được làm rõ tại mục 8.15.
7. Mọi preview ở Thư viện là quản lý/đối chiếu, không chấm; các điểm vào học chính thức kiểm tra gate thống nhất. Khi cần biên tập đáp án, đó là thao tác quản lý chủ động, không phải lượt ôn.
8. Tùy chỉnh số lượng ôn chỉ ở Học tập; không đặt trùng trong Cài đặt. Kích thước và âm thanh/notification áp dụng một nguồn state. Cửa sổ Cài đặt giữ 3 nhóm, một accordion mỗi nhóm; tiến độ tác vụ vẫn nhìn được.
9. Các kích thước chưa nêu trong bản rời (ví dụ hàng Thư viện, một số panel/editor) được chuẩn hóa theo hệ thống spacing và cửa sổ đã chốt; cần validate qua prototype ở min window và nội dung dài.
10. Danh mục model/revision/checksum lấy từ đặc tả đã chốt, lần đối chiếu hai đường dẫn revision ở V2.0 không truy cập được. Đây là dữ liệu ứng viên, phải xác minh lại trước phát hành. Chưa tải và chạy thử model.
11. Chính sách backup/restore làm rõ snapshot, manifest, staging, rollback, phạm vi model giữ lại khi backup không chứa model; chưa kiểm chứng implementation. Không bổ sung đồng bộ cloud hoặc mã hóa backup ngoài phạm vi đã thống nhất.
12. Các mốc RAM, dung lượng, hiệu năng, kích thước min, khả năng VoiceOver/contrast, thông báo native, shortcut capture và macOS tối thiểu là tiêu chí thiết kế cần kiểm thử. Chưa có prototype hoặc benchmark xác nhận kết quả.

Các quy ước V2.0 mới chỉ nhằm loại bỏ mơ hồ trong triển khai: chốt token trạng thái, kích thước mặc định/breakpoint theo container, một gói JSON cho cả xuất đơn và nhiều chủ đề, ID action còn thiếu, trạng thái bộ ôn độc lập, tiêu chí kết thúc phiên và ma trận nghiệm thu. Không mở rộng phạm vi 46 UI/44 biến thể/19 template. Bản đặc tả giữ bố cục 5 tab con trong chi tiết Thư viện như Master V1.0; công cụ biên tập chỉ xuất hiện trong Chỉnh sửa nâng cao. Các minh họa gốc là concept, không có ảnh render/prototype đầy đủ để so pixel trực tiếp; wireframe và token trong file là căn cứ triển khai, cần đối chiếu screenshot sau khi build. macOS tối thiểu, runtime và tương thích Intel/Apple Silicon phải được xác nhận bằng build/test, không suy đoán phiên bản OS. Nếu không xác minh được manifest model, chặn tải model trong bản phát hành và báo rõ trạng thái, vẫn cho học offline; không tự đổi sang model khác. Không có tính năng “chấm điểm tài liệu” trong app.

## 13.4. Tiêu chuẩn bàn giao cuối

| Hạng mục | Chuẩn |
|---|---|
| Menu chính | 4: Tổng quan, Thư viện, Học tập, Cài đặt |
| Nhóm Cài đặt | 3: Chung, AI Offline, Dữ liệu |
| Template học | 19: 8 Slide, 3 Flashcard, 4 Q&A, 4 Mini Game |
| Model hỗ trợ | 2: Qwen3 0.6B và Qwen3 1.7B, tùy tải |
| Thiết lập bắt buộc | 0 |
| AI/Internet bắt buộc để học nội dung đã chuẩn bị | 0 |
| Nguyên tắc | Automation First, Structured Learning First, Offline First, Unified Minimal UI |
| Kết quả | Đặc tả UI/UX hợp nhất; chưa phải sản phẩm đã nghiệm thu |

**Kết luận:** V2.0 là tài liệu chuẩn UI/UX thay thế V1.0 và các bản thiết kế rời để làm cơ sở xây dựng prototype, backend và cơ sở dữ liệu. Không mở rộng phạm vi thành sản phẩm khác. Mục tiêu hoàn thiện đặc tả là đầy đủ, nhất quán, dễ triển khai; chất lượng thực tế được xác nhận bằng checklist và kiểm thử trên macOS, không gán điểm tuyệt đối khi chưa có bằng chứng.
