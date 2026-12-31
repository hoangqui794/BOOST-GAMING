# RiotBoost

Phần mềm desktop **Tauri 2 (Rust + React/TypeScript/Tailwind)** siêu nhẹ, mã nguồn mở, hỗ trợ **tối ưu hệ thống, tối ưu đồ họa, và boost mạng nội bộ Windows** cho **Valorant**, **Liên Minh Huyền Thoại (LoL)** và **Đấu Trường Chân Lý (TFT)** — an toàn với **Riot Vanguard** và thiết kế theo mô hình bảo mật nhiều lớp (**Defense-in-Depth**).

---

## Tính năng chính

- **Tổng quan**: RAM/CPU theo thời gian thực, dọn RAM, app nền ngốn RAM, và danh sách game trong máy (Riot, Steam, Epic, game Windows nhận diện).
- **Auto-Boost cho mọi game**: tự bật Power Plan High Performance và Game Mode, tắt hiệu ứng trong suốt khi mở game; tự hoàn tác khi thoát game hoặc thoát app. Có công tắc riêng cho từng game.
- **Hiệu năng trong trận**: ghi tải GPU (NVIDIA), CPU, nhiệt độ, RAM của mỗi lần chơi và cho biết cái gì đang giữ FPS lại. FPS do người chơi tự nhập; app không đọc vào game.
- **Mạng**: đo ping/jitter và tốc độ 4 DNS, đổi DNS, QoS DSCP 46, TCP độ trễ thấp.
- **Đồ họa game Riot**: 3 mức đồ họa cho Valorant, TFT, LoL; phát hiện và nâng giới hạn FPS thấp của TFT; gán GPU rời. File gốc luôn được sao lưu.
- **Tối ưu hệ thống**: dọn rác (file tạm chỉ xóa khi cũ hơn 24 giờ), xem app khởi động, tạm dừng 7 Windows Service trong danh sách cho phép, chạy cùng Windows.
- **Quyền Admin khi cần**: việc nào cần thì Windows hỏi quyền, app mở lại rồi tự làm tiếp.
- **An toàn & hoàn tác**: giá trị gốc lưu trong SQLite cục bộ, khôi phục bằng một nút.

---

## Cấu trúc dự án & Bảo mật

```text
riotboost/
├── src/                        # React + TypeScript + Tailwind v4 UI
│   ├── components/Sidebar.tsx
│   ├── lib/ipc.ts              # Typed Tauri invoke wrappers (+ safe browser preview)
│   ├── lib/format.ts           # Pure helpers + unit tests (Vitest)
│   └── pages/                  # Overview, Performance, Network, Graphics, Optimizer, Security
├── src-tauri/                  # Rust Core (#![deny(unsafe_code)], xem SECURITY.md)
│   ├── capabilities/default.json # Least-privilege: NO shell/fs/http/wildcard perms
│   ├── tauri.conf.json         # Strict CSP, freezePrototype, withGlobalTauri: false
│   └── src/
│       ├── whitelist.rs        # Compile-time immutable Vanguard & OS blacklist
│       ├── security.rs         # System32 allow-list, UUID/path checks, atomic write
│       ├── rollback.rs         # Parameterized SQLite snapshot store & audit logs
│       ├── detector.rs         # Process monitor (sysinfo)
│       ├── games.rs            # Installed-game scan (Riot, Steam, Epic, Windows)
│       ├── automation.rs       # Auto-Boost & Auto-RAM watcher
│       ├── perf.rs             # Per-session hardware recording
│       ├── elevation.rs        # Restart as administrator (UAC)
│       ├── autostart.rs        # Start with Windows
│       ├── cleaner.rs          # Junk scan & cleanup
│       ├── optimizer.rs        # PowerPlan, Game Mode, Transparency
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
