# Opul Architecture

Opul is designed to feel like two things at once:

1. **Out of the box**, a calm, understated, native macOS app for BitTorrent downloads, instant streaming, TV casting, and managing a local media library.
2. **Under the hood**, an open creative canvas where users—or their AI coding agents—can write and hot-swap completely self-contained Blood **Looks** ranging from minimalist utilities to custom Metal shaders, live 3D environments, and game-like interfaces.

Every layer is written in [Blood](https://blood-lang.org) (with thin POSIX/AppKit FFI shims only where the OS requires them).

```text
+-----------------------------------------------------------------------------+
|  3. LOOKS  (Swappable Blood Experiences)                                    |
|                                                                             |
|  Built-in Default Look          User Custom Looks (~/.config/opul/looks/*)  |
|  (looks/default/)               (starter, orbit, 3D scenes, games, decks)   |
|  - Same look.toml manifest      - Self-contained Blood mini-workspaces      |
|  - Same opul_sdk + opul_desktop - Any Blood crates (ui, gpu, shader, audio) |
|  - Zero privileged backdoors    - Isolated process: crash never hurts Core  |
+----------------------+-------------------------------+----------------------+
                       |                               |
          Core IPC     | (Unix socket, 0600)           | Shell IPC (Unix socket, 0600)
          ~/.local/state/torr/torr.sock                | ~/.local/state/opul/shell.sock
                       v                               v
+--------------------------------------+  +-----------------------------------+
|  1. CORE  (core/ -> opul, bt, torr)  |  |  2. SHELL  (shell/ -> Opul.app)   |
|                                      |  |                                   |
|  - Headless BitTorrent engine        |  |  - Thin macOS Accessory host      |
|  - Sequential range & HLS streaming  |  |  - Zero pkg/ui or Metal code      |
|  - Library / catalog management      |  |  - Menu Bar extra + Look switcher |
|  - Chromecast & Samsung Cast engine  |  |  - Launch at Login (SMAppService) |
|  - mDNS / SSDP device discovery      |  |  - Media Keys & Now Playing       |
|  - Config, CLI, TUI, MCP server      |  |  - Durable AirPlay 2 (AVPlayer)   |
|  - Zero desktop UI dependencies      |  |  - magnet: / .torrent URL routing |
|                                      |  |  - Look discovery, build-on-use,  |
|  Lives independently of every Look.  |  |    supervision & crash recovery   |
+--------------------------------------+  +-----------------------------------+
```

## The Three Layers

### 1. Core (`core/`)
- **Entrypoint**: `torr.main` -> `~/.local/bin/opul` (aliases `bt`, `torr`) and `Opul.app/Contents/MacOS/opul-cli`.
- **Owns**: Persistent background transfers, peer/DHT/LSD/UPnP networking, sequential streaming, `ffmpeg`/`ffprobe` remuxing & subtitle extraction, Chromecast/Samsung Cast playback, catalog/library state, config persistence, TUI, CLI, `opul look` tooling, and the stdio MCP server.
- **Boundary**: Completely headless. Has zero dependency on AppKit, Metal, `pkg/ui`, or any Look.
- **Control plane**: Owner-only Unix domain socket at `~/.local/state/torr/torr.sock` (`0600`, zero open TCP ports while idle; optional `--http` exposes `127.0.0.1:7878`).

### 2. Shell (`shell/`)
- **Entrypoint**: `opul_shell.main` -> `Opul.app/Contents/MacOS/Opul` and `~/.local/bin/opul-shell`.
- **Owns**: Durable OS responsibilities that no Look should ever have to reinvent—and that must survive Look switches or crashes:
  - Resident macOS **Menu Bar** extra (live speed, active Cast/AirPlay controls, Look switcher, **Reset to Default Look**, **Reload Current Look**, **Reveal Looks Folder**).
  - System **Media Keys** (`MPRemoteCommandCenter`) & **Now Playing** (`MPNowPlayingInfoCenter`).
  - Durable **AirPlay 2** host (`AVPlayer` + `AVRoutePickerView`), so switching Looks while watching on an Apple TV never drops playback.
  - **`magnet:` and `.torrent` file/URL open routing** (forwarded to the active Look if running, or handled directly with Core if no window is open).
  - **Launch at Login** (`SMAppService`).
  - **Look supervision & recovery**: discovers built-in and custom Looks, builds stale custom Looks non-destructively before stopping the current Look, launches the active Look in its own process group, monitors exit status via `SIGCHLD`, writes crash diagnostics (`last-crash.json`), and automatically recovers back to the built-in `default` Look on failure.
- **Boundary**: Runs with `NSApplicationActivationPolicyAccessory` so it never creates a second Dock icon alongside the active Look's window. Has zero `pkg/ui` or Metal dependencies, keeping it small (~940 KB), instant-boot, and immune to GPU/rendering crashes.
- **Control plane**: Owner-only Unix domain socket at `~/.local/state/opul/shell.sock` (`0600`).

### 3. Looks (`looks/` and `~/.config/opul/looks/`)
- **Built-in Default Look** (`looks/default/`, entry `opul_look_default.main`): Provides Opul's calm, native macOS interface (Downloads, Library, TV casting, scrubber thumbnails, `⌘K` palette, Look switcher, crash recovery banner). Built strictly on `opul_sdk` + `opul_desktop`—on the exact same footing as any custom Look, with zero hardcoded privileges.
- **Built-in Classic Mac Look** (`looks/classic-mac/`, entry `opul_look_classic_mac.main`): Early retro Macintosh System 6/7 desktop Look with stippled canvas, striped title bars, pixel icons, and Control Panels—also built strictly on `opul_sdk` + `opul_desktop`.
- **Templates & Reference Examples**:
  - `looks/starter/` — Minimal ~250-line Look used by `opul look new`.
  - `looks/examples/orbit/` — Live GPU-canvas star system (`ui.canvas.Ctx`) where transfers orbit a central star as interactive planets and nearby TVs act as clickable Cast beacons.
- **Custom Looks** (`~/.config/opul/looks/<id>/`): Each custom Look is a complete, compile-isolated Blood mini-workspace with its own `look.toml`, `workspace.blood`, `package.blood`, vendored `vendor/opul_sdk` and `vendor/opul_desktop`, and offline `package.lock`.

## Shared Seam Packages

| Package | Path | Purpose | Dependencies |
| --- | --- | --- | --- |
| `opul_sdk` | `sdk/` | Typed `CoreClient`, `ShellClient`, `LookManifest` discovery/scaffolding, formatting helpers, and 3-thread non-blocking `opul_sdk.live` worker suite (actions, adaptive poller, latest-wins 240×135 RGBA8 thumbnail worker). | Pure Blood + tiny POSIX `unix_ipc.c`. Zero AppKit, zero Metal, zero `std.os.Libc` required in callers. |
| `opul_desktop` | `desktop/` | Optional window-local macOS AppKit conveniences: native file picker, instant clipboard read, drag-and-drop overlay, Finder reveal, Move to Trash, Reduce Motion, Dock/app icon loader. | Minimal Objective-C on macOS; no-op C stub on Linux. |

## Architectural Invariants

1. **Core Durability**: Opening, closing, editing, switching, or crashing any Look never stops active BitTorrent transfers, HTTP/HLS streams, Chromecast sessions, or Shell-hosted AirPlay 2 playback.
2. **Default Look Protection**: User Looks in `~/.config/opul/looks/` can never shadow or overwrite the built-in `default` ID. Built-in `default` is always bundled inside `Opul.app/Contents/Resources/looks/default/`.
3. **Non-Destructive Switching**: When switching to a custom Look whose sources are newer than its binary, Shell compiles it first; if compilation fails, the currently running Look stays undisturbed and the build log is recorded.
4. **Automatic Crash Recovery**: If a custom Look exits with a non-zero exit code or signal, Shell records stderr tail and exit details to `~/.local/state/opul/last-crash.json`, switches active Look back to `default`, and surfaces a dismissible recovery banner (plus `opul look logs <id>` and `opul look status`). A crash-loop guard prevents runaway respawn loops even if `default` itself is broken during development.
5. **Compile Isolation**: Because every user Look has its own `workspace.blood` and vendored SDK copies, a syntax or type error in one custom Look never affects building or running any other Look.

## Control Protocols

### Core Unix Socket (`~/.local/state/torr/torr.sock`)
HTTP/1.1 + JSON over owner-only Unix socket. Key endpoints (all wrapped in `opul_sdk.core.CoreClient`):
- `GET /api/v1/health`, `GET /api/v1/stats`, `GET /api/v1/diagnose`
- `GET /api/v1/torrents`, `POST /api/v1/torrents`, `GET /api/v1/torrents/:id`
- `POST /api/v1/torrents/:id/open|pause|resume|recheck`, `DELETE /api/v1/torrents/:id?delete_files=bool`
- `POST /api/v1/torrents/pause-all`, `POST /api/v1/torrents/resume-all`
- `GET /api/v1/catalog`, `POST /api/v1/catalog/pin`
- `GET /api/v1/cast/devices`, `GET /api/v1/cast/status`, `GET /api/v1/cast/last`, `GET /api/v1/cast/permissions`
- `POST /api/v1/cast/play`, `POST /api/v1/cast/resume`, `POST /api/v1/cast/control`
- `GET /api/v1/cast/thumb?t=<secs>` (raw 240×135 RGBA8 bytes)
- `GET /api/v1/config`, `PATCH /api/v1/config`, `POST /api/v1/shutdown`

### Shell Unix Socket (`~/.local/state/opul/shell.sock`)
HTTP/1.1 + JSON over owner-only Unix socket (all wrapped in `opul_sdk.shell.ShellClient`):
- `GET /shell/v1/status` — active Look, installed Looks, `last_crash`, synced playback target, durable AirPlay state, login-item & local-network status
- `POST /shell/v1/events/poll` — drain queued Shell -> Look commands (`show`, `shutdown`, `toggle_theme`, `open_settings`, `open_source`, `target_changed`)
- `POST /shell/v1/looks/switch` (`{"id": "..."}`), `POST /shell/v1/looks/reload`, `POST /shell/v1/looks/reset`
- `POST /shell/v1/target` — synchronize active playback target across Shell menu bar and Looks
- `POST /shell/v1/airplay/play|control|picker` — durable AirPlay 2 playback hosted in Shell
- `POST /shell/v1/crash/dismiss`
- `POST /shell/v1/app/show|login-item|open-local-network-settings|reveal-looks|relaunch|quit`

## On-Disk Layout

| Path | Role |
| --- | --- |
| `/Applications/Opul.app/Contents/MacOS/Opul` | Thin macOS Shell host |
| `/Applications/Opul.app/Contents/MacOS/opul-cli` | Bundled headless Core engine + CLI |
| `/Applications/Opul.app/Contents/Resources/looks/default/` | Built-in Default Look (`look.toml` + `build/look`) |
| `/Applications/Opul.app/Contents/Resources/looks/classic-mac/` | Built-in Classic Mac Look (`look.toml` + `build/look`) |
| `/Applications/Opul.app/Contents/Resources/look-template/` | Offline SDK + starter/orbit templates for `opul look new` |
| `~/.local/bin/opul` (`bt`, `torr`) | Headless Core engine + CLI + `opul look` |
| `~/.local/bin/opul-shell` | Standalone Shell binary |
| `~/.config/opul/looks/<id>/` | User-installed custom Looks |
| `~/.local/state/opul/shell.sock` | Shell Unix control socket (`0600`) |
| `~/.local/state/opul/active-look` | Persisted active Look ID |
| `~/.local/state/opul/last-crash.json` | Most recent Look crash/recovery report |
| `~/.local/state/opul/logs/<id>.log` | Per-Look runtime & build logs |
| `~/.local/state/opul/looks/<id>/` | Per-Look persistent preferences & custom state (`OPUL_LOOK_DATA_DIR`) |
| `~/.local/state/torr/torr.sock` | Core Unix control socket (`0600`) |
| `~/.config/torr/config.toml` | Core BitTorrent & streaming configuration |
