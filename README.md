# Minimal Browser (Tauri v2)

Một browser desktop cực tối giản dựng bằng [Tauri v2](https://v2.tauri.app):
một cửa sổ duy nhất, phía trên là thanh toolbar cao 56px gồm nút back / forward /
reload / home và **một thanh search duy nhất ở giữa**. Phần dưới là webview
native hiển thị trang web thật (không dùng iframe — trang nào cũng load được,
kể cả những trang chặn nhúng iframe).

```
┌──────────────────────────────────────────────────────────────┐
│ ←  →  ⟳  ⌂   [      Search or enter address______ ]          │  toolbar (ui/, local)
├──────────────────────────────────────────────────────────────┤
│                                                              │
│                    nội dung trang web                        │  content (native webview)
│                                                              │
└──────────────────────────────────────────────────────────────┘
```

## Cách hoạt động

- Cửa sổ Rust (`src-tauri/src/lib.rs`) chứa 2 child webview trong cùng 1 window
  (Tauri multiwebview, feature `unstable`): `toolbar` load giao diện local ở
  `ui/`, `content` mở trang web cần xem — lúc khởi động và mỗi lần bấm Home
  nó ở **start page riêng** (`ui/start.html`: chữ Minimal, một ô search Google
  ở giữa trang, vài liên kết nhanh), không dùng trang chủ của bên thứ ba.
- Toolbar gọi Rust qua 5 command: `navigate_to`, `go_back`, `go_forward`,
  `reload_page`, `go_home`. Chuẩn hoá địa chỉ do Rust làm: gõ `example.com`
  → `https://example.com`; gõ chữ thường → tìm kiếm Google; scheme lạ
  (`javascript:`, `file:`...) bị từ chối.
- Khi trang load xong, Rust bắn event `url-changed` về toolbar để thanh địa
  chỉ luôn hiển thị URL hiện tại (kể cả khi bấm link trong trang).
- Bảo mật: capability chỉ cấp cho webview `toolbar`
  (`src-tauri/capabilities/main.json`, scope theo `webviews`, không cấp theo
  window). Bridge `window.__TAURI__` vẫn được Tauri tiêm vào mọi webview kể cả
  trang remote, nhưng mọi lệnh gọi từ `content` đều bị từ chối 2 lớp:
  ACL manifest (`build.rs`, quyền `allow-*` chỉ cấp cho `toolbar`) và chốt
  kiểm tra nhãn người gọi trong từng command (`webview.label() == "toolbar"`,
  sai lệch → lỗi `forbidden`). Ngoài ra content webview bị chặn điều hướng
  tới app origin (`tauri.localhost`) và các scheme ngoài http/https/about —
  ngoại lệ duy nhất là chính start page local được phép load. Start page
  không dùng Tauri invoke (form gửi thẳng tới Google), nên content vẫn
  không gọi được lệnh nào.
- Phím tắt: `Ctrl/Cmd+L` để nhảy vào ô địa chỉ.

Ngoài phạm vi bản đầu: tabs, lịch sử, bookmark, settings, tải file.

## Chạy thử

### Điều kiện tiên quyết

- **Rust** (cargo/rustc): cài từ <https://rustup.rs>. Trên máy này cargo nằm ở
  `%USERPROFILE%\.cargo\bin` nhưng chưa có trong `PATH` của shell mới — nếu
  `cargo --version` báo lỗi, chạy lệnh sau trong PowerShell trước:

  ```powershell
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
  ```

- **Node.js ≥ 18** (để chạy Tauri CLI qua npm).
- **WebView2 Runtime** (Windows 10/11 thường có sẵn).
- **Microsoft C++ Build Tools** (linker cho Rust target MSVC): trên máy đã
  verify lúc phát triển, `cargo build` chạy được dù `link.exe` không nằm
  trong `PATH` (rustc tự tìm linker của Visual Studio). Nếu máy bạn lỗi ở
  khâu link, cài workload "Desktop development with C++" qua Visual Studio
  Installer rồi thử lại.

### Lệnh

```powershell
cd tauri-minimal-browser
npm install
npm run dev     # chạy app ở chế độ dev
npm run build   # đóng gói cài đặt (.msi / .exe trong src-tauri/target/release/bundle)
```

## Cấu trúc

```
ui/                  toolbar frontend (vanilla JS, không bundler)
  index.html
  src/main.js        invoke() tới Rust + nghe event url-changed
  src/style.css
src-tauri/
  src/lib.rs         tạo window + 2 webview, commands, chuẩn hoá URL, layout khi resize
  src/main.rs
  tauri.conf.json
  capabilities/main.json   chỉ cấp quyền cho webview "toolbar"
  icons/
package.json         script tauri dev/build (CLI cài qua npm)
```

Team/contract dùng để build: `.opencode/team/` ở thư mục gốc workspace.
