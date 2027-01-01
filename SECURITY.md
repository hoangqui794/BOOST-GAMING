# Security Policy & Architecture

ZapBoost is an open-source desktop utility that interacts with Windows settings and Riot Games config files. Because security and Riot Vanguard safety are top priorities, the repository enforces strict **defense-in-depth** boundaries.

## Core Security Guarantees

1. **Scoped `unsafe` Rust (`#![deny(unsafe_code)]`)**
   - `unsafe` is denied crate-wide (`src-tauri/src/lib.rs`, `src-tauri/src/main.rs`), except isolated, audited Win32 FFI helpers: `SetProcessWorkingSetSize` and read-only `K32GetPerformanceInfo` in `src-tauri/src/ram.rs` (only non-protected PIDs filtered by `whitelist.rs`), and `SHQueryRecycleBinW` / `SHEmptyRecycleBinW` in `src-tauri/src/cleaner.rs` (explicit confirmation required), and `ShellExecuteW` in `src-tauri/src/elevation.rs` (restarts ZapBoost's own executable through the Windows UAC prompt; the only data it carries over is a value of the closed `AdminAction` enum), and the Event Tracing for Windows calls in `src-tauri/src/fps.rs` (opt-in; limited to the measured process and to frame-presented events), and two read-only system-wide queries: GPU performance counters in `src-tauri/src/gpu.rs` and `NtQuerySystemInformation` thread times in `src-tauri/src/threads.rs` (neither opens the game's process).
   - Windows service controls in `src-tauri/src/services.rs` accept strictly the 7-item `SafeServiceId` allow-list via `sc.exe` — impossible to pause or stop `vgc`, `WinDefend`, `Dhcp`, or core OS services.
2. **Strict Tauri 2 Least-Privilege Capabilities**
   - `withGlobalTauri: false` prevents exposing Tauri internals to `window`.
   - `src-tauri/capabilities/default.json` grants **zero** `shell`, `fs`, `http`, or wildcard permissions to the WebView frontend.
   - Strict CSP (`connect-src 'none'`, `object-src 'none'`, `frame-ancestors 'none'`, `freezePrototype: true`) blocks XSS payloads and unauthorized network exfiltration.
3. **Zero Arbitrary Command / Shell Execution**
   - The frontend **cannot** send shell commands, PowerShell scripts, raw registry paths, or arbitrary file paths to Rust.
   - All commands use **strongly typed Rust enums** (`DnsPreset`, `PowerPlanMode`, `GraphicsPreset`, `GameId`, `SafeServiceId`, `AdminAction`).
   - System executables are invoked via **fixed absolute paths** inside `C:\Windows\System32\` with parameterized `.arg(...)` arrays (never `cmd /C` or string interpolation).
4. **Immutable Anti-Cheat & Windows Process Blacklist**
   - `src-tauri/src/whitelist.rs` defines a compile-time `const` blacklist of protected processes (`vgc.exe`, `vgtray.exe`, `vgk.sys`, EasyAntiCheat, BattlEye and other anti-cheat software, `RiotClientServices.exe`, `VALORANT-Win64-Shipping.exe`, `League of Legends.exe`, critical Windows services).
   - No DLL injection, no DirectX/Vulkan hooks, no memory reading/writing, no unsigned kernel drivers.
5. **Path Traversal & Symlink Protection**
   - Config editing (`game.cfg` for LoL, `GameUserSettings.ini` for Valorant/TFT, and the graphics options in Valorant's `RiotUserSettings.ini`) only accepts allow-listed graphics keys and TFT's own FPS limit, validates numeric/boolean bounds, verifies the target game is **not running**, creates an atomic backup in `%LOCALAPPDATA%\ZapBoost\`, and writes via temp file + atomic replace.
   - Performance recording (`src-tauri/src/perf.rs`) reads only system-wide CPU/RAM and NVIDIA driver sensors (`System32\nvidia-smi.exe`, fixed read-only arguments). Optional FPS measuring listens to events that Windows itself emits; ZapBoost never reads or writes the game's memory. Results stay in the local SQLite database.
   - Temp cleaner checks strict canonical parent containment, skips symlinks/reparse points, and leaves temporary files younger than 24 hours alone.
6. **Parameterized SQLite Queries Only**
   - Every database query in `rollback.rs` uses bound parameters (`params![]`), eliminating SQL injection.
7. **Supply-Chain Hardening**
   - Commit `package-lock.json` and `Cargo.lock` for deterministic builds.
   - GitHub Actions runs `npm audit`, `cargo clippy` and `cargo test`, and builds every release. GitHub lists a SHA-256 digest for each release file.
   - The app is installed under Program Files. It can run as administrator, so its files must not be writable by other programs; the installer never executes files from the old per-user folder.
   - Release builds enable `overflow-checks = true`, `lto = true`, `panic = "abort"`, and `strip = true`.
   - Zero telemetry, zero `dangerouslySetInnerHTML`, zero `eval()`.
8. **Ed25519 Signed Auto-Updates (`tauri-plugin-updater`)**
   - Auto-update checks query only `https://github.com/hoangqui794/BOOST-GAMING/releases/latest/download/latest.json` from the Rust layer while WebView CSP remains `connect-src 'none'`.
   - Every downloaded update bundle must match the embedded Ed25519 public key before installation; the private key is stored strictly outside the repository and in GitHub Actions Secrets (`TAURI_SIGNING_PRIVATE_KEY`).

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities. Report privately via GitHub Security Advisories (Private Vulnerability Reporting) with:
- Affected version / commit SHA
- Clear reproduction steps or proof of concept
- Potential impact (privilege escalation, command injection, Vanguard safety, arbitrary file write)

## Limitations (Honest Threat Model)

No local software can guarantee 100% immunity if the host OS is already compromised by malware or an attacker with Administrator privileges. The installer is not Authenticode-signed, so Windows SmartScreen may warn about it. Download it only from the official GitHub Releases and compare its SHA-256 digest with the one GitHub shows, or build from source.
