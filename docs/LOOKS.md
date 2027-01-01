# Building Opul Looks

A **Look** is a complete, self-contained Blood program that defines both **how Opul looks** and **how Opul works**. It is not a theme file or rigid layout config—a Look can be a calm native macOS utility, a brutalist terminal deck, an audio-reactive shader canvas, a 3D media room, or a full interactive game world backed by Opul's real BitTorrent, streaming, library, and TV casting engine.

This guide is written so humans and AI coding agents can scaffold, edit, visually verify, and hot-swap a new Look in minutes—without ever touching Opul's BitTorrent, streaming, or Cast internals.

---

## 60-Second Quickstart

```bash
# 1. Scaffold a new self-contained Blood Look in ~/.config/opul/looks/neon-deck/
#    (also writes AGENTS.md inside the Look folder; run `opul look guide` anytime)
opul look new neon-deck --name "Neon Deck"
# Or start from the animated GPU-canvas Orbit template:
# opul look new my-space --name "My Space" --template orbit

# 2. Type-check and compile it
opul look check neon-deck
opul look build neon-deck

# 3. Visually verify it offscreen on macOS (renders a real Metal PNG without popping a window!)
"$(opul look path neon-deck)/build/look" --headless-render /tmp/neon-deck.png --frames 5

# 4. Activate it live in Opul (Core downloads & TV playback keep running uninterrupted)
opul look use neon-deck

# 5. After editing main.blood, rebuild and hot-swap in one command
opul look reload

# 6. Inspect runtime/build logs or immediately recover to the built-in Default Look
opul look logs neon-deck
opul look reset
```

You can also install any Look folder from disk (including the repo's examples):

```bash
opul look install looks/examples/orbit
opul look build orbit
opul look use orbit
```

---

## Anatomy of a Custom Look

`opul look new my-look` creates a completely self-contained, compile-isolated Blood mini-workspace at `~/.config/opul/looks/my-look/`:

```text
~/.config/opul/looks/my-look/
├── AGENTS.md              # Agent authoring & macOS traffic-light guide (also via `opul look guide`)
├── look.toml              # Look metadata, entrypoint, and binary path
├── workspace.blood        # Mini-workspace isolating this Look from other Looks
├── package.blood          # Dependencies (opul_sdk, opul_desktop, ui, motion, or anything else!)
├── package.lock           # Pre-locked offline Blood UI dependency graph
├── main.blood             # Your Look's source code (split into as many .blood files as you like)
├── vendor/
│   ├── opul_sdk/          # Pure-Blood Core + Shell + Live Worker SDK (refresh via `opul look sync-sdk`)
│   └── opul_desktop/      # Optional macOS window conveniences (chrome/traffic lights, drop, picker, clipboard, Finder, icon)
└── build/
    └── look               # Compiled executable launched by Opul Shell
```

### `look.toml`

```toml
id = "my-look"
name = "My Look"
version = "0.1.0"
author = "You"
description = "Short one-line description shown in the Look switcher."
package = "opul_look_my_look"
entry = "opul_look_my_look.main"
binary = "build/look"
build_mode = "release"
```

- `id`: Lowercase `a-z`, `0-9`, `-`, `_` (`default` is reserved for the built-in Default Look).
- `entry`: Qualified Blood entry function (`<package>.main`).
- `build_mode`: `"release"` (compiles with `--opt 2`) or `"dev"` (faster incremental builds with `--dev`).

### Zero-FFI `package.blood`

Because `opul_sdk` uses `std.sys.Net` + its own tiny POSIX socket shim, **your Look does not need an `ffi:` block or `std.os.Libc`**. All you need in `package.blood` is:

```blood
Package {
    name: "opul_look_my_look"
    entry: "opul_look_my_look.main"
    deps: [
        Dep { name: "opul_sdk", source: .Path { path: "vendor/opul_sdk" }, allow_ffi: true }
        Dep { name: "opul_desktop", source: .Path { path: "vendor/opul_desktop" }, allow_ffi: true }
        Dep { name: "ui", source: .Blood, allow_ffi: true, allow_callbacks: ["blood_ui_live_relayout_cb"] }
        Dep { name: "ui.app", source: .Blood, allow_ffi: true }
        Dep { name: "ui.tokens", source: .Blood }
        Dep { name: "motion", source: .Blood }
    ]
}
```

And you are free to add any other Blood packages (`math`, `shader`, `materials`, `noise`, `audio`, `gpu`, `objc`, etc.)—or skip `ui` / `ui.app` completely if you want a custom Metal/AppKit/terminal engine.

---

## Talking to Opul Core (`opul_sdk.core` & `opul_sdk.live`)

Every Look gets first-class, strongly-typed access to everything Opul Core can observe and do.

### Recommended Pattern: Non-Blocking Live Workers (`opul_sdk.live`)

Never perform socket IPC directly on your render/UI thread. Instead, spawn the three SDK background workers inside `scope { ... }` and communicate through a `std.sync.Channel<LiveJob>`, a `Shared<Mutex<Vec<LiveEvent>>>`, and a POSIX wake pipe (`opul_sdk.ipc.open_wake_pipe()`):

```blood
provide { std.tasks.PoolTasks, opul_sdk.ipc.IpcBridge, opul_desktop.DesktopBridge } {
    let env = opul_sdk.shell.ShellEnv.from_env() // Resolve env on main thread!
    let home = opul_sdk.ipc.home_dir()
    if !env.resources_dir.is_empty() {
        let _ = opul_desktop.install_app_icon(env.resources_dir)
    }

    let (wake_r, wake_w) = opul_sdk.ipc.open_wake_pipe()
    let stop_flag = std.sync.Shared.new_atomic<bool>(false)
    let perm_denied = std.sync.Shared.new_atomic<bool>(false)
    let seek_gen = std.sync.Shared.new_atomic<u64>(0u64)
    let events = std.sync.Shared.new_mutex<Vec<opul_sdk.live.LiveEvent>>([])
    let thumb_req = std.sync.Shared.new_mutex<opul_sdk.live.ThumbReqState>(
        opul_sdk.live.ThumbReqState { seq: 0u64, bucket: 0u64, title: "" }
    )
    let job_ch = std.sync.Channel.unbounded<opul_sdk.live.LiveJob>()
    let job_tx = job_ch.sink()

    // Inside `scope { ... }`:
    //   fork { opul_sdk.live.run_action_worker(env_a, home_a, rx, events_a, seek_gen_a, wake_w) }
    //   fork { opul_sdk.live.run_live_poller(env_b, events_b, stop_b, perm_b, wake_w) }
    //   fork { opul_sdk.live.run_thumb_worker(core_sock, trx, treq, events_c, stop_c, wake_w) }
    //
    // In your frame/event loop:
    //   for ev in opul_sdk.live.drain_events(events) { ... }
    //   let _ = job_tx.try_send(opul_sdk.live.LiveJob.LaunchSource { ... })
}
```

See [looks/starter/main.blood](../looks/starter/main.blood) (~250 lines) and [looks/examples/orbit/main.blood](../looks/examples/orbit/main.blood) (~350 lines) for complete, copy-paste-ready working examples, or [looks/default/main.blood](../looks/default/main.blood) for a full-featured native macOS Look.

### `LiveEvent` Variants (Core + Shell -> Look)

| Event | Payload | When emitted |
| --- | --- | --- |
| `FastSync` | `online: bool`, `stats: EngineStats`, `transfers: Vec<Transfer>` | Whenever transfers or engine speed/peer stats change |
| `CastSync` | `snap: CastSnap`, `from_action: bool` | Active Chromecast / AirPlay playback state, time, subtitles, audio, chapters, next episode |
| `LastCastSync` | `last: LastCastSnap` | Resumable last Cast session (title, device, timestamp) |
| `LibrarySync` | `download_dir: str`, `items: Vec<LibraryItem>` | Completed/in-progress library items and pin state |
| `TvsSync` | `devices: Vec<CastDevice>`, `notify: bool` | Discovered Chromecast, Google TV, and Samsung Cast devices |
| `ShellSync` | `status: ShellStatus` | Active Look, installed Looks list, `last_crash`, playback target, durable AirPlay state, login item |
| `ShellCommands` | `commands: Vec<ShellCommand>` | Commands pushed by Shell (`Show`, `Shutdown`, `ToggleTheme`, `OpenSettings`, `OpenSource`, `TargetChanged`) |
| `ThumbReady` | `title: str`, `bucket: u64`, `rgba: Vec<u8>`, `unbuffered: bool` | 240×135 RGBA8 video scrubber frame ready for `lw.sh.replace_image` |
| `PermissionsSync` | `local_net_denied: bool`, `force: bool` | macOS Local Network permission check result |
| `LookSwitchResult` | `ok: bool`, `msg: str` | Feedback after `SwitchLook`, `ReloadLook`, or `ResetLook` |
| `ActionDone` | `msg: str`, `is_err: bool` | Human-readable result toast for any triggered job |
| `ReadyToRelaunch` | — | Core stopped cleanly after `StopDaemonForRelaunch` |

### `LiveJob` Variants (Look -> Core + Shell)

- **Startup & Sync**: `Startup`, `ScanTvs { notify }`, `SyncLibrary`, `SyncShell`, `CheckPermissions { ip }`
- **Transfers & Streaming**: `LaunchSource { source, target_ip, target_name, target_port, target_proto }`, `PlayTransfer { hash, content_kind, target_* }`, `PlayFile { path, content_kind, target_* }`, `PlayNextEpisode { ... }`, `TogglePause { hash, paused }`, `PauseAll`, `ResumeAll`, `Recheck { hash }`, `RemoveTransfer { hash, delete_files }`
- **Library**: `PinLibraryItem { dir, pinned }`, `OpenPath { path }`
- **Chromecast / Cast**: `ResumeLastCast`, `CastControl { action, val, seek_seq }` (`"pause"`, `"resume"`, `"seek"`, `"volume"`, `"mute"`, `"stop"`), `CastSubtitle { track_id }`, `CastAudio { ord, passthrough }`, `CastSubOffset { delta, reset }`, `CastSubScale { scale }`
- **Durable AirPlay 2 (hosted by Shell)**: `AirPlayPlay { url, start_secs }`, `AirPlayControl { cmd: AirPlayCmd, val }` (`AirPlayCmd.{Pause, Resume, Seek, Volume, Mute, Stop}`), `AirPlayPicker { x, y }`
- **Shell & Looks**: `SetShellTarget { target }`, `SwitchLook { id }`, `ReloadLook`, `ResetLook`, `DismissCrash`, `SetLoginItem { enable }`, `OpenLocalNetSettings`, `RevealLooksDir`, `StopDaemonForRelaunch`, `QuitApp`, `Shutdown`

### Direct `CoreClient` & Raw Escape Hatch

If your Look wants custom queries beyond the built-in poller (for instance per-file lists, live diagnostics, or reading/patching `config.toml`), construct `opul_sdk.core.CoreClient.new(env.core_sock)` on a worker thread:

- `core.health() -> Option<CoreHealth>`
- `core.fetch_fast_checked() -> FastFetchResult` (`Offline` | `PartialError` | `Ok { stats, transfers, sig }`) and `core.fetch_fast() -> (bool, EngineStats, Vec<Transfer>, str)`
- `core.get_transfer(id) -> Option<TransferDetail>` (includes `files: Vec<TorrentFile>` with per-file `stream_url`, `size`, `downloaded_bytes`, `mime`)
- `core.add_source(source, stream_mode, paused, private_flag, wait_ms) -> AddSourceResult`
- `core.open_transfer(id, file_index, player, launch) -> OpenResult`
- `core.pause(id)`, `core.resume(id)`, `core.pause_all()`, `core.resume_all()`, `core.recheck(id)`, `core.remove(id, delete_files)`
- `core.get_catalog()`, `core.set_pinned(dir, pinned)`
- `core.discover_devices()`, `core.cast_status()`, `core.last_cast()`, `core.cast_play(...)`, `core.cast_control(...)`, `core.cast_thumb_rgba(bucket_secs)`
- `core.get_config_json()`, `core.patch_config_json(patch_json)`, `core.diagnose_json()`
- **Raw escape hatch**: `opul_sdk.ipc.call(env.core_sock, method, path, body_opt)` or `opul_sdk.ipc.call_bytes(...)` talks directly to any endpoint on Core's Unix socket.

---

## Integrating with Shell & macOS (`opul_sdk.shell` & `opul_desktop`)

When Shell launches your Look, it injects these environment variables (parsed cleanly via `opul_sdk.shell.ShellEnv.from_env()`):

| Env Var | `ShellEnv` Field | Meaning |
| --- | --- | --- |
| `OPUL_MANAGED=1` | `env.managed` | `true` when hosted by Opul Shell; `false` when launched standalone |
| `OPUL_SHELL_SOCK` | `env.shell_sock` | Path to `shell.sock` |
| `OPUL_CORE_SOCK` | `env.core_sock` | Path to `torr.sock` |
| `OPUL_LOOK_ID` | `env.look_id` | Your Look's ID |
| `OPUL_LOOK_NAME` | `env.look_name` | Your Look's display name |
| `OPUL_LOOK_DIR` | `env.look_dir` | Your Look's installed directory |
| `OPUL_LOOK_DATA_DIR` | `env.look_data_dir` | Private persistent directory for your Look (`~/.local/state/opul/looks/<id>/`) |
| `OPUL_APP_RESOURCES` | `env.resources_dir` | `Opul.app/Contents/Resources` (for app icon loading) |

### Required Lifecycle Cooperation (3 Simple Rules)

1. **Handle `ShellCommand.Shutdown` cleanly**: When Shell switches Looks or quits, it queues `Shutdown`. Close your window / exit your loop cleanly with exit code `0` so live switching is instantaneous.
2. **Handle `ShellCommand.OpenSource` & `ShellCommand.Show`**: When the user clicks a `magnet:` link, opens a `.torrent`, or clicks the Dock/Menu Bar, Shell sends `OpenSource { source }` or `Show`. Forward `OpenSource` to `LiveJob.LaunchSource` (or your own custom flow!) and call `opul_desktop.activate_window()` on `Show`.
3. **Save your Look's own preferences in `env.look_data_dir`**: Use `opul_sdk.shell.load_pref(env.look_data_dir, key)` / `save_pref(env.look_data_dir, key, val)` (or write any JSON/binary files into `env.look_data_dir`) so your Look's settings stay neatly isolated per Look.

### Optional macOS Window Conveniences (`opul_desktop`)

- `opul_desktop.window_chrome_insets(window_title, unified_toolbar)` — live macOS titlebar & traffic-light safe-area insets (`titlebar_h`, `traffic_left`, `traffic_bottom`, `traffic_visible`, `fullscreen`). Collapses cleanly to `0` in Full Screen and returns realistic macOS safe defaults during `--headless-render`.
- `opul_desktop.set_window_chrome(window_title, mode)` — switches between `WindowChrome.Overlay` (default full-size content + transparent titlebar), `WindowChrome.StandardTitlebar` (dedicated native macOS titlebar above content — zero overlap), and `WindowChrome.HiddenTrafficLights` (full-size content with native traffic lights hidden for custom/retro/game chrome).
- `opul_desktop.window_close(title)`, `window_minimize(title)`, `window_zoom(title)`, `set_movable_by_background(title, enabled)`, and `start_window_drag(title)` — native macOS window actions for custom-chrome Looks.
- `opul_desktop.install_app_icon(env.resources_dir)` — gives your Look's Dock/Cmd+Tab entry the Opul app icon.
- `opul_desktop.load_app_icon_rgba(env.resources_dir, 96u64)` — RGBA8 pixels of the icon if you want to draw it inside your UI.
- `opul_desktop.attach_file_drop(window_title, wake_w)` / `file_drop_hovering()` / `poll_dropped_item()` / `detach_file_drop()` — native macOS drag-and-drop for `.torrent`, video, audio, and magnet drops.
- `opul_desktop.pick_file()` — native `NSOpenPanel`.
- `opul_desktop.read_clipboard()` — instant `NSPasteboard` read (great for `⌘V` magnet paste).
- `opul_desktop.reveal_in_finder(path, select_file)` and `opul_desktop.trash_path(path)`.
- `opul_desktop.reduce_motion()` — respects macOS Accessibility -> Reduce Motion.
- `opul_desktop.activate_window()` — brings your Look window to the front.

### macOS Window Chrome & Traffic Lights (Avoiding Top-Left Overlap)

`ui.app.WindowKind.Standard` opens with `NSWindowStyleMaskFullSizeContentView` and a transparent titlebar, so macOS composites the red/yellow/green traffic lights directly on top of the top-left corner of your content view. **Because `--headless-render` runs offscreen without an `NSWindow`, traffic lights do not appear in headless PNGs**—so top-left bars look clean offscreen and collide on live macOS unless handled explicitly.

Choose one of three strategies in every `WindowKind.Standard` Look (`opul look check` and `opul look build` warn automatically if none is used):

1. **Integrated transparent titlebar (`WindowChrome.Overlay`, default)** — Call `opul_desktop.window_chrome_insets(title, unified_toolbar)` in `.Draw` (passing `true` for `Toolbar.Unified`, `false` for `Toolbar.None`). Reserve `insets.traffic_left` horizontally inside a top bar of height `>= insets.titlebar_h` (like `looks/default/` and `looks/classic-mac/`), OR pad top content below `insets.traffic_bottom` (like `looks/starter/` and `looks/examples/orbit/`).
2. **Dedicated native macOS titlebar (`WindowChrome.StandardTitlebar`)** — Call `opul_desktop.set_window_chrome(title, opul_desktop.WindowChrome.StandardTitlebar)` right after the window opens. macOS places the traffic lights and titlebar above your canvas so `(0, 0)` is 100% yours with zero overlap possible.
3. **Custom / retro / game chrome (`WindowChrome.HiddenTrafficLights`)** — Call `opul_desktop.set_window_chrome(title, opul_desktop.WindowChrome.HiddenTrafficLights)` to hide the native buttons while keeping full-size edge-to-edge rendering, and wire `opul_desktop.window_close` / `window_minimize` / `window_zoom` / `start_window_drag` (or `⌘W` / menu items).

---

## Going Wild: Custom Canvases, Shaders, 3D Scenes & Games

Opul's Look architecture puts zero walls between you and Blood's GPU/UI stack. Here are the main ways to go beyond standard 2D controls:

### 1. Live Procedural Vector & 2D/2.5D GPU Canvases (`ui.canvas.Ctx`)
Call `v.canvas("id", ui.Size { w, h }, { mut ctx, t => ... })` inside any `ui.View` to emit crisp GPU triangles (filled circles, rings, arcs, polygons, strokes, lines, gradients, particles) at 60–120 FPS.

> **Important `pkg/ui` Limit (`CTX_TRIS = 128`)**: Each individual `ui.canvas.Ctx` holds up to **128 triangles**; additional triangles in the same canvas are clipped. For rich scenes, either:
> - **Stack multiple transparent `v.canvas(...)` layers** in a `v.stack(...)` (see how [looks/examples/orbit/main.blood](../looks/examples/orbit/main.blood) puts 48 diamond stars in `"starfield"` and the glowing star + orbiting transfer planets in `"space"`), **or**
> - Emit directly via `v.tris(...)` / dynamic RGBA textures.

### 2. Custom Metal Fragment Materials & Shaders
`pkg/ui` supports custom shader-backed `PaintRect` materials (`material` field), and Blood ships packages like `shader`, `materials`, `gpu`, `math`, and `noise` that you can add straight into your Look's `package.blood`.

### 3. Dynamic Framebuffers & Software/Compute 3D Worlds (`upload_image` / `replace_image`)
Every `ui.app` window shell lets you upload raw straight-alpha RGBA8 byte buffers (`lw.sh.upload_image(rgba, w, h)` -> `ImageId`) and update them in place every frame (`lw.sh.replace_image(img_id, rgba, w, h)`). That gives you an instant zero-boilerplate GPU-textured framebuffer for:
- Real-time raymarching, wireframe/shaded 3D software renderers, or voxel worlds
- Retro pixel-art media decks and CRT/oscilloscope visualizers
- Interactive physics/game canvases where transfers are physical objects you drag, throw, or dock onto TVs

### 4. Bring Your Own Rendering Loop
A Look is simply a compiled executable specified by `look.toml`. You are **not required** to use `pkg/ui` at all—if you build a direct Metal/AppKit/SDL/OpenGL/game-engine program in Blood that speaks to `OPUL_CORE_SOCK` and `OPUL_SHELL_SOCK`, Opul Shell supervises, switches, and recovers it identically to the Default Look.

---

## Blood Idioms & Gotchas for Look Authors

Keep these Blood `v0.0.30` specifics in mind so your Look compiles on the first try:

- **Math trig functions**: Use `std.f32.cos(a)` and `std.f32.sin(a)` (not `std.math.cos`).
- **Read borrows vs `move`**: Function parameters default to read borrows (`view`). If you store a parameter inside a returned struct or `Vec`, call `.clone()` (or declare `move param: T`). Don't write `move` at a call site unless the callee parameter is declared `move`.
- **`std.sys.Env` is non-shareable**: You cannot call `std.sys.Env.var(...)` inside a `fork { ... }` worker thread. Always call `opul_sdk.shell.ShellEnv.from_env()` on the main thread before `scope { ... }` and clone the struct into each worker.
- **Keep `main` responsive during animation**: When animating continuously (like `orbit`), register a periodic timer via `r.sh.every("anim", std.time.millis(33i64), Msg.Tick)`; when idle (like `default` or `starter`), leave frame wakeup event-driven via the wake pipe (`r.sh.fd(wake_r, Msg.WorkerReady)`) so CPU stays near 0%.

---

## Testing, Visual Verification & Crash Recovery

AI coding agents can close the loop completely without human intervention:

1. **Static type & borrow check**:
   ```bash
   opul look check <id>
   ```
2. **Unit tests inside your Look**:
   ```bash
   opul look test <id>
   ```
3. **Build binary**:
   ```bash
   opul look build <id>
   ```
4. **Headless Metal screenshot verification** (works on any `ui.app` Look without disturbing the user's screen):
   ```bash
   "$(opul look path <id>)/build/look" --headless-render /tmp/look-preview.png --frames 5
   ```
   Then inspect `/tmp/look-preview.png` directly to verify layout, contrast, typography, and canvas rendering before activating it.
5. **Live switch & inspect status/logs**:
   ```bash
   opul look use <id>
   opul look status --json
   opul look logs <id>
   ```
6. **Instant recovery (guaranteed safe exit)**:
   - CLI: `opul look reset`
   - Menu Bar: **Opul -> Looks -> Reset to Default Look**
   - Automatic: If a custom Look crashes or exits non-zero, Shell immediately records `last-crash.json` and launches the built-in `default` Look while keeping every active download, stream, and TV cast alive.
