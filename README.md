# RiotBoost (Open-Source MVP)

Phần mềm desktop **Tauri 2 (Rust + React/TypeScript/Tailwind)** siêu nhẹ, mã nguồn mở, hỗ trợ **tối ưu hệ thống, tối ưu đồ họa, và boost mạng nội bộ Windows** cho **Valorant**, **Liên Minh Huyền Thoại (LoL)** và **Đấu Trường Chân Lý (TFT)** — an toàn với **Riot Vanguard** và thiết kế theo mô hình bảo mật nhiều lớp (**Defense-in-Depth**).

---

## Tính năng đã triển khai (v0.4.0)

- **Tổng quan & Phát hiện game Riot**: Theo dõi CPU/RAM thời gian thực, tự phát hiện `VALORANT-Win64-Shipping.exe` và `League of Legends.exe`, liệt kê app nền ngốn RAM/tăng tốc GPU (tự động loại trừ Vanguard & tiến trình hệ thống).
- **Boost Mạng nội bộ**: Đo Ping / Jitter / Packet Loss TCP tới 4 DNS phổ biến (Cloudflare, Google, Quad9, OpenDNS — không cần Admin), Flush DNS (`ipconfig /flushdns`), và đổi DNS theo danh sách enum cố định (`netsh.exe`, cần Admin).
- **Tối ưu Đồ họa Game**: Đọc thông tin GPU/Driver, **cảnh báo nếu màn hình chạy dưới tần số quét tối đa** (VD: 60Hz trên màn 144Hz), bật/tắt Game Mode & hiệu ứng trong suốt Windows, kiểm tra HAGS, và áp dụng preset đồ họa hợp lệ (`Competitive FPS` / `Balanced` / `Quality`) cho `GameUserSettings.ini` (Valorant) và `game.cfg` (LoL/TFT) khi game đã tắt kèm backup bản gốc.
- **Tối ưu Hệ thống**: Chuyển Power Plan (`High Performance`, `Balanced`, `Power Saver`), dọn `%TEMP%` an toàn (chặn symlink/junction), bảng **Dry-Run Preview** minh bạch 100% lệnh.
- **An toàn & Rollback**: Lưu snapshot vào SQLite cục bộ (`%LOCALAPPDATA%\RiotBoost\state.db`) bằng parameterized queries, khôi phục 1 chạm, ẩn xuống System Tray để giảm CPU/RAM tối đa khi đang chơi.

---

## Cấu trúc dự án & Bảo mật

```text
riotboost/
├── src/                        # React + TypeScript + Tailwind v4 UI
│   ├── components/Sidebar.tsx
│   ├── lib/ipc.ts              # Typed Tauri invoke wrappers (+ safe browser preview)
│   ├── lib/format.ts           # Pure helpers + unit tests (Vitest)
│   └── pages/                  # Overview, Network, Graphics, Optimizer, Security
├── src-tauri/                  # Rust Core (#![forbid(unsafe_code)])
│   ├── capabilities/default.json # Least-privilege: NO shell/fs/http/wildcard perms
│   ├── tauri.conf.json         # Strict CSP, freezePrototype, withGlobalTauri: false
│   └── src/
│       ├── whitelist.rs        # Compile-time immutable Vanguard & OS blacklist
│       ├── security.rs         # System32 allow-list, UUID/path checks, atomic write
│       ├── rollback.rs         # Parameterized SQLite snapshot store & audit logs
│       ├── detector.rs         # Process monitor (sysinfo)
│       ├── optimizer.rs        # PowerPlan, Game Mode, Transparency, safe %TEMP%
│       ├── graphics.rs         # GPU/Hz probe, HAGS, safe INI preset patcher
│       ├── network.rs          # TCP DNS benchmark, Flush DNS, enum DNS switch
│       └── lib.rs              # Tray icon, single-instance, typed IPC handlers
├── .github/workflows/ci.yml    # Typecheck, Vitest, Clippy, Rust tests, npm audit
└── SECURITY.md                 # Chính sách bảo mật & mô hình mối đe dọa
```

Xem chi tiết nguyên tắc chống hack tại [SECURITY.md](./SECURITY.md).

---

## Cài đặt môi trường & Chạy trên Windows

### 1. Chạy thử giao diện ngay (chỉ cần Node.js 20+)
```powershell
npm install
npm run dev
# Build & test frontend
npm run typecheck
npm test
npm run build
```

### 2. Build app desktop `.exe` (Tauri 2 + Rust)
Trên máy hiện chưa cài Rust / MSVC Build Tools thì cài bằng `winget`:
```powershell
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```
Sau khi mở lại terminal:
```powershell
npm run tauri:dev     # Chạy cửa sổ desktop dev
npm run tauri:build   # Đóng gói bản release (.exe / NSIS installer)
```

---

## Phát hành & Tự động cập nhật qua GitHub Releases

1. Tạo secret trên GitHub repo (`hoangqui794/BOOST-GAMING`) → **Settings → Secrets and variables → Actions**:
   - Tên secret: `TAURI_SIGNING_PRIVATE_KEY`
   - Giá trị: nội dung file khóa riêng nằm ngoài repo tại `C:\Users\truon\.tauri\riotboost.key` (**tuyệt đối không commit file này**).
2. Đẩy mã nguồn lên GitHub:
   ```powershell
   git init
   git add .
   git commit -m "chore: release RiotBoost v0.4.0"
   git branch -M main
   git remote add origin https://github.com/hoangqui794/BOOST-GAMING.git
   git push -u origin main
   ```
3. Mỗi lần phát hành bản mới (tăng `version` trong `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src/lib/updater.ts`), đẩy tag để GitHub Actions (`.github/workflows/release.yml`) tự build, ký Ed25519 và tạo `latest.json`:
   ```powershell
   git tag v0.4.0
   git push origin v0.4.0
   ```

---

## Giấy phép

MIT License — xem [LICENSE](./LICENSE).
