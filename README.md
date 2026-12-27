# MinDrop — Chia sẻ tệp P2P không giới hạn dung lượng (Pure Rust Native Iced 0.14)

**MinDrop** là ứng dụng chia sẻ tệp P2P thuần Rust Native (**Iced 0.14 + wgpu + `mindrop-kit` độc lập theo ngôn ngữ Sequoia Tactile Craft** — không `.NET`, không `WebView2`), kết hợp tốc độ mạng LAN trực tiếp, khả năng xuyên NAT qua Internet với `iroh` QUIC, **Khay Kính nổi tự bám mép màn hình** (*Floating Edge Glass Shelf*), và **Cổng QR / Web Share 2 chiều** nhúng sẵn (`rust-embed`) cho iPhone & Android ngay trên trình duyệt.

## Kiến trúc Workspace

```text
MinDrop/
├── crates/
│   ├── mindrop-core/    # Lõi P2P Iroh QUIC, mDNS, BLAKE3 streaming 50GB+, SQLite, Axum WebShare, Quick Tunnel
│   ├── mindrop-kit/     # UI kit tự trị Sequoia Tactile Craft (Aegean Teal + Sky Slate, 8 font nhúng, MinLogo v2.0)
│   ├── mindrop-iced/    # Ứng dụng Desktop Pure Rust Iced 0.14 (System Tray, Single-Instance, EdgeShelf)
│   └── mindrop-setup/   # Bộ cài đặt Split-Hero MinSetup (Single-File LZMA2 SFX + BLAKE3 & SHA-256)
├── web-portal/          # Giao diện di động React 19 + Tailwind v4 (Sequoia Aegean Teal CSS) nhúng vào mindrop-core
├── scripts/
│   └── build-release.ps1
└── .github/workflows/
    ├── ci.yml
    └── release.yml
```

## Tính năng nổi bật

- **Zero-Copy Streaming cho tệp 10–50 GB+**: Truyền thẳng từng phân đoạn `4 MiB`, xác minh toàn vẹn **BLAKE3** theo thời gian thực, tạm dừng / tiếp tục qua `.mindrop.state` và đa luồng QUIC song song (`1–4` luồng).
- **Khay Kính nổi bám mép màn hình (Floating Edge Glass Shelf)**:
  - Tự bám mép trái/phải theo Windows Working Area & DPI, ẩn khỏi Taskbar (`skip_taskbar`), bo góc chuẩn Windows 11.
  - Tự động bung khi rê chuột, **kéo tệp sát mép màn hình (Drag-to-Edge 30 Hz không cần hook)**, hoặc bấm phím tắt toàn cục **`Alt + Shift + D`**.
  - Tích hợp sẵn **Inline Mini QR Pass**, bắn tệp 1 chạm tới thiết bị gần đây và bắn nhanh Clipboard.
- **Tích hợp Windows Native**:
  - **System Tray** chuẩn Win32 (đóng cửa sổ ẩn xuống khay hệ thống, tự phục hồi khi Explorer khởi động lại, menu ngữ cảnh tối màu Win11).
  - **Single-Instance Guard** đánh thức cửa sổ đang chạy khi mở lần hai, hỗ trợ **Khởi động cùng Windows** (`--minimized`).
- **QR / Web Share 2 chiều (LAN & 4G/5G HTTPS Quick Tunnel)**:
  - Tải về điện thoại (HTTP `206 Partial Content`, tên tệp tiếng Việt chuẩn RFC 5987 & nén **ZIP64 STORE** trực tuyến) và nhận tải lên chia mảnh CRC32 `4 MiB` từ trình duyệt di động.
  - Quản lý trực tiếp **card mạng LAN** (`set_interface_ip`), hiển thị tiến độ tải `cloudflared.exe` & khởi động đường hầm 4G/5G HTTPS theo thời gian thực, tự bật PIN 4 số và tự dọn tiến trình bằng Windows Job Object.
- **Định danh Ed25519, Thiết bị tin cậy & Text Drops**:
  - Gửi/nhận văn bản tức thì (PC ↔ PC và Điện thoại ↔ PC), danh sách lịch sử Text Drops và tùy chọn tự động chép Clipboard cho thiết bị tin cậy.
- **Sequoia Tactile Craft (`mindrop-kit`)**: Bảng màu cặp 2 tông **Aegean Teal (`#1E9E99` / `#168480`) + Sky Slate (`#5B89C2`)** với 3 chế độ **Sequoia Dark**, **Warm Porcelain**, **Solid Lite (0-Blur)**, đồng bộ `prefers-color-scheme` trên Web Portal và song ngữ **Tiếng Việt / English**.

## Hướng dẫn chạy & đóng gói

### 1. Build Web Portal & chạy chế độ phát triển
```powershell
pnpm build:portal
cargo run -p mindrop-iced
```

### 2. Chạy toàn bộ kiểm thử tự động
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 3. Đóng gói bản phát hành Windows (`MinDrop.exe` + `MinSetup` SFX)
```powershell
pnpm build:native
# hoặc:
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1
```

Đầu ra phát hành nằm trong `dist-native/` (được loại trừ trong `.gitignore`):
- `dist-native/win-x64/MinDrop.exe` — Bản portable đơn tệp thuần Rust.
- `dist-native/MinDrop_<version>_x64-setup.exe` — Bộ cài Split-Hero **MinSetup** (LZMA2 + BLAKE3 + SHA-256).
- `dist-native/SHA256SUMS.txt` và `dist-native/latest.json`.
