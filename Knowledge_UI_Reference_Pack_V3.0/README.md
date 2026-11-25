# Knowledge — UI Reference Pack V3.0

Bộ tham chiếu đã chỉnh sửa từ Reference Pack V2.0. Phạm vi sản phẩm không thay đổi: Master UI/UX Specification V2.0 vẫn là đặc tả duy nhất. **46 UI ID + 44 POP ID + 19 template ID**; 420 bản ghi theo theme/trạng thái; 388 SVG và 388 PNG duy nhất. 32 bản ghi SVG dùng alias thay vì lưu ảnh trùng. Không tạo route mới.

## Cách dùng cho AI Agent

1. Đọc toàn bộ `Knowledge_UI_UX_Master_Spec_V2.0.md` trước; dùng §12.1–12.5 để lập danh mục UI/POP, action ID và tiêu chí nghiệm thu. Dùng `design-tokens.json` như bảng tra token có cấu trúc (Master Spec có ưu tiên cao nhất).
2. Tra `manifest.json` theo bộ khóa `(id,state,theme)`; lấy SVG để đọc vị trí, kích thước, văn bản; PNG để đối chiếu hình ảnh. `alias_of` là cùng một component/ảnh, không phải thiếu màn hình. `scroll_capture=true` là ảnh toàn vùng nội dung cuộn hoặc bản cao hơn viewport, không phải kích thước cửa sổ bắt buộc. `native_schematic=true` là sơ đồ native, không triển khai bằng HTML.
3. Giữ 4 mục điều hướng, 3 nhóm Settings, 19 template. Mọi biến thể là trạng thái hoặc component dùng lại. Không sao chép nút mô phỏng, dữ liệu mẫu, ký hiệu minh họa hay traffic lights vẽ giả. Dùng SF Pro/system font và icon Lucide/native thật trong ứng dụng; bản PNG render dùng font fallback của máy xuất, không đóng gói font.
4. Luồng học: chủ đề → chương → bài → Slide → tổng kết → mở ôn luyện; chưa đủ điều kiện thì chỉ xem metadata trong thư viện hoặc biên tập riêng; không ghi điểm trong preview. Chỉ hiển thị hình thức hợp lệ. Interval FSRS trong ảnh có chữ “mẫu”; lấy dự đoán lịch thực của từng thẻ, không hardcode. Ảnh trạng thái là fixture độc lập, không suy ra lịch sử thống nhất giữa mọi ảnh.
5. Không dùng SVG/PNG làm giao diện tương tác. Không thêm tính năng, không bỏ action có trong đặc tả chỉ vì ảnh rút gọn. Dùng native menu, picker, permission của macOS. Kiểm tra từng ID và hành vi, screenshot ở breakpoint, trạng thái khóa, lỗi, dữ liệu và khả năng tiếp cận. Không tự nhận 10/10 nếu chưa nghiệm thu.
6. Nguồn tải model trong spec chưa được xác minh và chạy thử lại ở lần cập nhật này. Tuân theo release gate trong spec: chặn tải nếu manifest model chưa được xác minh, không tự chọn model khác. Không chặn học offline.

## Các thư mục

- `01-common`: shell, tìm kiếm, tác vụ, menu, trạng thái dùng chung.
- `02-dashboard`: Tổng quan.
- `03-library`: Thư viện, chủ đề, editor, nguồn, review.
- `04-learning`: bài đọc, Flashcard, Q&A, game, kết quả.
- `05-settings`: Chung, AI Offline, Dữ liệu.
- `06-popups`: các biến thể popup/overlay.
- `07-templates`: 8 Slide + 3 Flashcard + 4 Q&A + 4 Mini Game.
- `08-states`: biến thể bổ sung, không phải màn hình mới.

Mở `index.html` offline để xem gallery. `INDEX.tsv` là bảng tra nhanh. `VALIDATION.txt` ghi kiểm tra kỹ thuật và giới hạn. `CHANGELOG.md` nêu các chỉnh sửa.

## Giới hạn

Đây là bộ ảnh tĩnh được tái dựng từ đặc tả và minh họa trước, không phải screenshot nguyên gốc trong chat hoặc phần mềm đang chạy. Đã kiểm tra cấu trúc, toàn bộ cặp file, mã tham chiếu và các lỗi trọng tâm bằng kiểm tra văn bản SVG; đã xem montage các ảnh sửa chính ở Light Mode. Không phải kiểm tra pixel-perfect, kiểm thử tất cả bố cục mọi kích thước, hoặc xác minh chức năng tương tác thực tế. Khi ảnh và spec khác nhau, ưu tiên spec. Chưa chứng nhận chất lượng phần mềm 10/10.
