# AGENTS.md — Yoomi Island AI & Widget Extension Guide

Yoomi Island is an **AI-native, background-adaptive Windows Dynamic Island workbench** built with **Tauri 2 (Rust) + React 19 + TypeScript**. Every desktop capability and widget module is designed to be controllable both interactively by the user and programmatically by local AI coding agents (Antigravity, Claude Desktop, Cursor, or CLI scripts) via MCP and localhost HTTP.

---

## 1. Architecture Overview

### Dual-Window Memory-Efficient Shell
1. **Resident `main` Island Window (`600 × 340` logical px)**:
   - Frameless, transparent, topmost overlay docked horizontally centered on `rcWork` (`y = rcWork.top`, leaving a `6px` breathing gap below bars like MyDockFinder; snaps `y = 0` as a `116 × 6` luminous strip during fullscreen apps/games).
   - Renders **only** `DynamicIsland.tsx`, `YoomiPet.tsx`, and lightweight widget `CompactView`s inside a single GPU-composited, even-integer-snapped `.di-capsule` container (`168 × 40` mini / `236 × 40` AI toast / `548 × 296` compact).
   - **Strict Bundle Rule**: Never eagerly import `WorkbenchApp`, `SettingsPanel`, or any widget `FullView` into `main`!
2. **On-Demand Destroyable `workbench` Window (`980 × 660` logical px)**:
   - Not declared in `tauri.conf.json` (0 MB startup RAM).
   - Created asynchronously via `open_workbench` (`src-tauri/src/workbench.rs`) using clean `WebviewUrl::App("index.html".into())` + `.initialization_script` (`window.__YOOMI_WORKBENCH_ROUTE__`) and opaque theme-matched `.background_color(...)`.
   - Lazy-loaded via `React.lazy(() => import('./components/workbench/WorkbenchApp'))` and **completely destroyed on close (`×`)** (`prevent_close` applies only to `"main"`), releasing its WebView2 process tree memory immediately.

### Live Background-Adaptive Chameleon Engine
- `src-tauri/src/desktop.rs` samples 3 tiny Win32 GDI pixel strips outside `HitRect` every ~400ms (with `0.42 / 0.58` EMA smoothing) and emits `"island:backdrop-color"`.
- `src/lib/chameleon.ts` (`computeChameleonPalette`) maps background `(r, g, b)` harmonically:
  - White / near-white (`L >= 0.72, S < 0.22`) -> **冰透蓝白** (translucent icy blue-white glass + vibrant azure eyes).
  - Green / forest / mint (`68° <= H <= 178°`) -> **森雾青蓝 / 清透青蓝** (translucent `0.70` cyan-blue glass + glowing aqua-cyan eyes).
  - Other hues -> harmonic cool cyan-blue (`204°`) blend.

### Local AI Control Bridge & Dual-Mode `yoomi-cli.exe`
- **Local HTTP Bridge (`src-tauri/src/ai_bridge.rs`)**:
  - Pure Rust `std::net::TcpListener` on `127.0.0.1:17821` (fallback `127.0.0.1:0`), 0% idle CPU.
  - Writes per-launch connection metadata + random 32-hex Bearer token to `%APPDATA%\xyz.umili.yoomi-island\bridge.json`.
  - Respects `settings.aiBridgeEnabled` (`403` when paused; `/api/v1/health` always reports status).
- **Standalone MCP Server & CLI (`src-tauri/src/bin/yoomi-cli.rs`)**:
  - `yoomi-cli.exe mcp`: Official MCP JSON-RPC 2.0 server over `stdio` (reads `bridge.json` dynamically on every call so restarting `yoomi-island.exe` never breaks an active AI session).
  - `yoomi-cli.exe <subcommand>`: Direct human/agent CLI (`status`, `schema`, `notify`, `open`, `island`, `theme`, `notes`).

---

## 2. Checklist for Adding a New Widget (`src/widgets/<id>/`)

Every new feature module (e.g. `pomodoro`, `clipboard`, `todos`, `media`) **must** follow these 4 steps so it integrates seamlessly into both windows AND the AI/MCP bridge:

1. **Create the Frontend Widget Module (`src/widgets/<id>/`)**:
   - `<Name>CompactView.tsx`: Fast, compact view (`548 × 296` island body). Call `onOpenWorkbench?.('<id>', itemId)` to hand off deep work to the standalone Workbench window.
   - `<Name>FullView.tsx`: Rich workbench view (`export default <Name>FullView` so it lazy-splits cleanly!).
   - `index.ts`: Export a `WidgetModule` (`src/types/widget.ts`) using `lazy(() => import('./<Name>FullView'))` for `FullView` and an optional `RailBadge` for the Workbench left navigation rail.
   - Style strictly with shared `--di-*` CSS custom properties (`src/styles/theme.css`) so Chameleon, Day, and Night modes work automatically.
2. **Register in `src/widgets/registry.ts`**:
   - Add your `WidgetModule` to `rawWidgets`. Both the Compact Island pill bar and the standalone Workbench navigation rail will pick it up automatically.
3. **Add Tauri Commands & Cross-Window Sync (`src-tauri/src/<id>.rs`)**:
   - Register `#[tauri::command]` handlers in `src-tauri/src/main.rs`.
   - Emit `app.emit("<id>:changed", ())` on mutations so `main` and `workbench` stay live-synced.
4. **Expose to AI Bridge, Schema & MCP (`ai_bridge.rs` + `bin/yoomi-cli.rs`)**:
   - Add `/api/v1/<id>` endpoints in `src-tauri/src/ai_bridge.rs` and document them in `GET /api/v1/schema` and `GET /api/v1/state` (`widgets` capability list).
   - Add `yoomi_<id>_*` MCP tools (with full JSON Schema input definitions) and CLI subcommands in `src-tauri/src/bin/yoomi-cli.rs`.

---

## 3. Windows Build & Verification Commands

> **Important (Windows PowerShell)**: Always invoke `npm.cmd` / `npx.cmd` (`npm.ps1` may be blocked by PowerShell execution policy), and ensure `%USERPROFILE%\.cargo\bin` is on `PATH`. Stop any running `yoomi-island.exe` before building release binaries so the executable is not locked.

```powershell
# 1. Type-check and build code-split frontend assets into dist/
npm.cmd run build
# Confirm dist/assets/ keeps WorkbenchApp-*.js and *FullView-*.js in separate lazy chunks!

# 2. Rust static check & unit tests
Set-Location src-tauri
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo check --all-targets
cargo test

# 3. Build both standalone release binaries (yoomi-island.exe + yoomi-cli.exe)
Stop-Process -Name yoomi-island -Force -ErrorAction SilentlyContinue
cargo build --release --features custom-protocol --bins
```
