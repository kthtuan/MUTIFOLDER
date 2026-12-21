# MUTIFOLDER

Trình quản lý thư mục nhiều tab, nhiều pane viết bằng Rust (giao diện [egui/eframe](https://github.com/emilk/egui)). Ý tưởng tương tự One Commander / Multi Commander nhưng là thiết kế riêng. Nền tảng chính: **Windows**; cũng chạy được trên Linux/macOS.

![Giao diện tối](docs/screenshot.png)

<details><summary>Pane phóng to (Ctrl+M)</summary>

![Pane phóng to](docs/screenshot-maximized.png)

</details>

<details><summary>Giao diện sáng</summary>

![Giao diện sáng](docs/screenshot-light.png)

</details>

## Tính năng hiện có

- **1–4 pane**, xếp ngang hoặc dọc; mỗi pane có **nhiều tab** thư mục. Nút ở góc phải thanh tab (hoặc Ctrl+M) **phóng to** một pane chiếm cả vùng, bấm lại để thu nhỏ về như cũ.
- **Cây thư mục** bên trái (ổ đĩa trên Windows, `/` trên Linux) và mục Truy cập nhanh (Home, Desktop, Documents, Downloads…).
- **Ghim thư mục**: chuột phải vào thư mục → Ghim, bấm nút ghim cạnh đường dẫn, hoặc Ctrl+D. Mục ghim hiện ở đầu thanh bên, chuột phải để đổi thứ tự / bỏ ghim / mở trong tab mới. Mục **Hay mở** tự liệt kê 5 thư mục bạn mở nhiều nhất.
- Danh sách file dạng bảng: tên, loại, kích thước, ngày sửa; sắp xếp theo cột (thư mục luôn đứng đầu, sắp kiểu tự nhiên `file2 < file10`).
- Đường dẫn dạng breadcrumb bấm được từng cấp; bấm vào khoảng trống (hoặc Ctrl+L) để gõ đường dẫn. Lịch sử Quay lại/Tiến tới.
- **Tìm file**: gõ vào ô "Lọc / tìm theo tên" để lọc ngay thư mục đang mở; nhấn **Enter** để tìm trong mọi thư mục con (chạy nền, không treo app, không phân biệt dấu: gõ `bao cao` tìm được `Báo cáo`). Cột "Nằm trong" cho biết file ở đâu; chuột phải → **Mở thư mục chứa**. Esc hoặc "Thoát tìm kiếm" để quay lại.
- **Giải nén**: chuột phải vào file nén → *Giải nén vào "…"* (ngay tại chỗ) hoặc *Giải nén sang pane kia*. Hỗ trợ sẵn .zip, .7z, .tar, .tar.gz; .rar, .iso, .tar.xz… giải được nếu máy có cài [7-Zip](https://www.7-zip.org). Luôn giải nén ra thư mục mới, không ghi đè file có sẵn; nếu trong file nén chỉ có một thư mục thì đặt thẳng thư mục đó ra (không bị lồng hai cấp).
- **Thay Explorer khi mở thư mục** (Windows): menu *Cài đặt* → *Mở thư mục bằng MUTIFOLDER thay cho Explorer*. Sau đó nhấp đúp thư mục trên Desktop, hay mở thư mục từ ứng dụng khác, sẽ mở thành tab mới trong cửa sổ MUTIFOLDER đang chạy. Chỉ áp dụng cho tài khoản Windows của bạn (không cần quyền admin); bỏ chọn để trả lại Explorer. Thư mục ảo như This PC, Thùng rác vẫn mở bằng Explorer. Bạn cũng có thể chạy `mutifolder.exe "D:\Thư mục"` để mở một thư mục cụ thể.
- Giao diện sáng/tối, icon màu theo loại file, tab kiểu trình duyệt; trên Windows dùng font Segoe UI.
- Chọn nhiều mục bằng Ctrl/Shift + click hoặc bàn phím.
- Thao tác file: đổi tên, tạo thư mục, sao chép/di chuyển sang pane kia, xoá vào **Thùng rác**. Sao chép/di chuyển chạy nền, không ghi đè mục đã tồn tại.
- Nhớ các pane, tab, bố cục giữa các lần mở app.

## Phím tắt

| Phím | Chức năng |
|---|---|
| Ctrl+T / Ctrl+W | Mở / đóng tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Chuyển tab |
| Tab | Chuyển pane |
| Ctrl+M | Phóng to / thu nhỏ pane đang chọn |
| F12 | Bảng chẩn đoán (RAM, font atlas, khung hình/giây) |
| ↑ ↓ PgUp PgDn Home End (+Shift) | Di chuyển con trỏ / chọn |
| Enter | Mở thư mục hoặc mở file bằng ứng dụng mặc định |
| Backspace, Alt+↑ | Lên thư mục cha |
| Alt+← / Alt+→ | Quay lại / Tiến tới |
| Ctrl+A | Chọn tất cả |
| Ctrl+R | Làm mới |
| Ctrl+L | Gõ đường dẫn |
| Ctrl+D | Ghim / bỏ ghim thư mục đang xem |
| Chuột giữa (thanh bên) | Mở thư mục trong tab mới |
| Ctrl+H | Ẩn/hiện file ẩn |
| F2 / F5 / F6 / F7 / Del | Đổi tên / Sao chép / Di chuyển / Thư mục mới / Xoá vào Thùng rác |

## Cài đặt trên Windows

**Cách nhanh:** vào mục [Releases](https://github.com/kthtuan/MUTIFOLDER/releases), tải `mutifolder-…-windows-x64.exe` (chạy luôn) hoặc bản `.zip`, rồi bấm đúp để mở. Không cần cài gì thêm.

> Windows SmartScreen có thể cảnh báo vì file chưa được ký số: bấm **More info → Run anyway**.

**Tự build:** cài Rust từ <https://rustup.rs> (cho phép cài Visual Studio Build Tools khi được hỏi), rồi:

```powershell
git clone https://github.com/kthtuan/MUTIFOLDER
cd MUTIFOLDER
cargo build --release
# file chạy: target\release\mutifolder.exe
```

**Phát hành bản mới:** tự động. Mỗi lần code mới vào `main`, nếu `version` trong `Cargo.toml` chưa có Release thì workflow `Release` tự build file `.exe` và tạo Release `vX.Y.Z`. Muốn ra bản mới chỉ cần tăng `version` (ví dụ `0.1.0` → `0.1.1`) rồi merge.

## Build

Cần Rust ổn định (edition 2024, Rust ≥ 1.85).

```bash
cargo run              # bản debug
cargo build --release  # file chạy: target/release/mutifolder(.exe)
cargo test
```

Trên Linux cần thêm thư viện hệ thống cho cửa sổ X11/Wayland (ví dụ Ubuntu: `libxkbcommon-x11-0`, `libgl1`).

## Cấu trúc mã

| File | Nội dung |
|---|---|
| `src/main.rs` | Khởi tạo cửa sổ |
| `src/app.rs` | Giao diện chính: toolbar, pane, tab, bảng file, hộp thoại, phím tắt |
| `src/archive.rs` | Giải nén zip/7z/tar(.gz), gọi 7-Zip cho rar…, chặn zip-slip |
| `src/instance.rs` | Chỉ chạy một cửa sổ, nhận thư mục từ lần mở sau |
| `src/shell.rs` | Đăng ký/huỷ làm trình mở thư mục mặc định (HKCU) |
| `src/search.rs` | Tìm theo tên trong thư mục con (luồng nền, bỏ dấu tiếng Việt) |
| `src/tab.rs` | Trạng thái một tab: đường dẫn, lịch sử, sắp xếp, lọc, vùng chọn |
| `src/tree.rs` | Cây thư mục nạp lười |
| `src/places.rs` | Thư mục đã ghim và thống kê thư mục hay mở |
| `src/theme.rs` | Bảng màu sáng/tối, font, khoảng cách |
| `src/widgets.rs` | Widget vẽ tay: icon, thanh tab, breadcrumb, nút phím |
| `src/ops.rs` | Sao chép / di chuyển / đổi tên / tạo / xoá |
| `src/fs_util.rs` | Đọc thư mục, ổ đĩa, định dạng kích thước và thời gian |

## Hạn chế đã biết

- Đọc thư mục chạy đồng bộ: thư mục rất lớn hoặc ổ mạng chậm có thể làm giao diện khựng.
- Chưa tự làm mới khi file thay đổi bên ngoài (dùng Ctrl+R).
- Giờ hiển thị theo UTC, chưa đổi sang múi giờ máy.
- Chưa có kéo-thả, xem trước file, icon theo loại file, thanh tiến độ khi chép file lớn.
- Crate `trash` (xoá vào Thùng rác) được tác giả đánh dấu là không còn bảo trì; cần theo dõi.

## Giấy phép

MIT — xem [LICENSE](LICENSE).
