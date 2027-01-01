# ZapBoost

ZapBoost is a free, open-source Windows app that gets your PC ready when you start a game and puts everything back when you quit. It works with any installed game and has extra graphics settings for Valorant, Teamfight Tactics and League of Legends.

It only changes Windows settings and the games' own config files. It does not inject code, hook graphics or read game memory.

**[Download the latest version](https://github.com/hoangqui794/BOOST-GAMING/releases/latest)**

![ZapBoost overview page with RAM and CPU usage](docs/overview.jpg)

*Screenshots show sample data. The app's interface is in Vietnamese; this guide gives the English meaning of each label.*

## Install

You need 64-bit Windows 10 or 11. Windows asks for administrator approval when you install or update, because ZapBoost goes into Program Files, where other programs cannot tamper with it.

1. Open the [latest release](https://github.com/hoangqui794/BOOST-GAMING/releases/latest).
2. Under **Assets**, download the file ending in `_x64-setup.exe`.
3. Run it, choose **Yes** when Windows asks for approval, and follow the steps.
4. Open **ZapBoost** from the desktop or the Start menu.

**If Windows shows "Windows protected your PC":** the installer is not signed with a paid code-signing certificate, so SmartScreen may warn about it. Make sure you downloaded it from this repository, then choose **More info → Run anyway**. If you would rather not, you can [build it yourself](#build-from-source).

To check your download, compare its SHA-256 hash with the one GitHub shows next to the file:

```powershell
Get-FileHash .\ZapBoost_*_x64-setup.exe
```

### First steps

1. On the first start, ZapBoost lists the games it finds from Riot, Steam, Epic Games and Windows.
2. Go to **Tối ưu hệ thống** (System) and turn on **Chạy cùng Windows** (Start with Windows), so ZapBoost is ready in the tray whenever you open a game.
3. Play. Boosting starts within a few seconds of the game opening and is undone when you quit.

Closing the window keeps ZapBoost running in the system tray. To quit, right-click the tray icon and choose **Thoát hoàn toàn** (Quit).

### Update

ZapBoost checks for updates when it starts. You can also click **Kiểm tra cập nhật** (Check for updates) at the bottom left. Updates are verified with a signature before they are installed, and Windows asks for your approval.

Version 0.7.0 and older lived in your user folder. Updating moves the app to Program Files and keeps your settings, shortcuts and start-with-Windows choice. If you approve the update with another person's administrator account, remove the old copy yourself under **Settings → Apps → Installed apps**.

ZapBoost was called **RiotBoost** up to version 0.5.5. Updating from RiotBoost replaces the old app and keeps your settings.

### Uninstall

1. In ZapBoost, open **An toàn & hoàn tác** (Safety & undo) and click **Hoàn tác tất cả** (Undo all). Changes such as DNS stay in Windows if you skip this.
2. Go to Windows **Settings → Apps → Installed apps**, find ZapBoost and choose **Uninstall**.

Settings and history stay in `%LOCALAPPDATA%\ZapBoost`. Delete that folder if you do not want them.

## Features

| Page | What it does |
|---|---|
| **Tổng quan** (Overview) | Shows RAM and CPU use, frees RAM, lists installed games and the background apps using the most memory |
| **Hiệu năng** (Performance) | Records GPU, CPU, temperature and RAM while you play and says what is holding FPS back, even when it is a single CPU thread. Can also measure average FPS and 1% low. Temperature and power need an NVIDIA card |
| **Mạng** (Network) | Measures ping, compares four public DNS servers with your provider's own, can keep the fastest one in use, and sets network priority and TCP options. VPN adapters keep their own DNS |
| **Đồ họa game** (Game graphics) | Applies four graphics levels to Riot games, raises a low FPS limit in Teamfight Tactics and assigns the dedicated GPU |
| **Tối ưu hệ thống** (System) | Controls automatic boosting, junk cleanup, startup apps, power plans and seven optional Windows services |
| **An toàn & hoàn tác** (Safety & undo) | Lists every active change and restores the original values |

When a game opens, ZapBoost can:

- switch to the High Performance power plan, turn on Game Mode and turn off transparency effects
- free memory held by background apps once, then leave it alone unless less than 1 GB is free
- pause unneeded Windows services, if you enable this and run ZapBoost as administrator

You can turn boosting off for individual games outside Riot's.

![Game graphics page with presets for Valorant and Teamfight Tactics](docs/graphics.jpg)

## Good to know

- **Results vary.** A PC with little free RAM or many background apps gains the most. A fast PC may see no difference.
- **Ping in a match rarely changes.** DNS mainly affects how quickly connections start, and most shooters do not use TCP during play.
- **Network priority starts after a restart.** Windows reads this setting only while starting.
- **Automatic RAM cleaning backs off.** If memory fills up again right away, ZapBoost waits longer before the next try, up to one hour.
- **Some actions need administrator rights:** DNS, network priority, TCP options and Windows services. Windows asks for permission, then ZapBoost restarts and finishes the job.
- **Cleanup cannot be undone.** Temporary files are deleted only if they are older than 24 hours, and the Recycle Bin is never selected for you.
- **FPS measuring is off by default.** It uses Event Tracing for Windows, which reports finished frames without touching the game. Measuring Riot's games is a separate switch, because Riot does not approve third-party tools. Games that use Vulkan or OpenGL cannot be measured.

## Privacy and safety

ZapBoost collects no telemetry. Settings and history stay on your PC. It connects to the internet only to check GitHub for updates and to measure ping and DNS servers. DNS tests look up a few popular names such as `google.com`.

Riot Vanguard and other anti-cheat software, Riot's games and core Windows processes are on a fixed list that ZapBoost never closes or modifies. ZapBoost is not affiliated with or endorsed by Riot Games.

See [SECURITY.md](SECURITY.md) for the security design and how to report a vulnerability.

## Build from source

You need [Node.js 24](https://nodejs.org), [Rust](https://rustup.rs) and the Microsoft C++ Build Tools:

```powershell
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Rustlang.Rustup -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Open a new terminal, then:

```powershell
git clone https://github.com/hoangqui794/BOOST-GAMING.git
cd BOOST-GAMING
npm ci
npm run tauri:dev
```

To create `zapboost.exe` in `src-tauri\target\release`:

```powershell
npx tauri build --no-bundle
```

To work on the interface only, run `npm run dev` and open `http://localhost:1420`. It uses sample data and changes nothing on your PC.

### Tests

```powershell
npm run typecheck
npm test
cd src-tauri
cargo test --locked
cargo clippy --all-targets -- -D warnings
```

On every push to `main`, GitHub Actions also tries two things for real, with the scripts in `.github/scripts`:

- the installer: a new install, then updates from v0.8.0, v0.7.0 and v0.5.5
- a DNS change while a WireGuard VPN is connected

### Project layout

```text
src/                     React and TypeScript interface
  pages/                 One file per page
  lib/ipc.ts             Typed calls to the Rust side, with sample data for the browser
src-tauri/
  src/lib.rs             App startup, tray icon and commands
  src/automation.rs      Watches for games and applies or undoes boosting
  src/games.rs           Finds installed games
  src/detector.rs        Finds running games and background apps
  src/perf.rs            Records hardware load per play session
  src/gpu.rs             Reads how busy each graphics card is, whatever its maker
  src/threads.rs         Finds how busy a game's busiest thread is
  src/fps.rs             Counts frames with Event Tracing for Windows
  src/graphics.rs        Graphics levels, FPS limit and GPU assignment
  src/dns.rs             DNS measurement and automatic DNS choice
  src/adapters.rs        Tells the PC's own network cards from VPN adapters
  src/network.rs         Ping, DNS settings, network priority and TCP options
  src/cleaner.rs         Junk scan and cleanup
  src/services.rs        Allow-listed Windows services
  src/elevation.rs       Restart as administrator
  src/rollback.rs        Original values, settings and history (SQLite)
  src/undo.rs            Puts original values back
  src/whitelist.rs       Processes that are never touched
  nsis/hooks.nsh         Upgrade from RiotBoost and from per-user installs
```

### Release a new version

1. Set the same version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json` and `src/lib/updater.ts`.
2. Commit, then push a matching tag:

   ```powershell
   git tag v0.7.1
   git push origin main v0.7.1
   ```

GitHub Actions tests, builds and signs the installer, then publishes the release. It needs the repository secret `TAURI_SIGNING_PRIVATE_KEY`, plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has a password. Never commit the key.

## License

[MIT](LICENSE)
