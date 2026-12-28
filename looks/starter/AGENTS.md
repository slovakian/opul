# AGENTS.md — Building This Opul Look

This directory is a self-contained, compile-isolated Blood Look for Opul. Edit `main.blood` (or add sibling `.blood` modules) and iterate with the `opul look` CLI.

## Build, Verify, and Live-Switch Loop

```bash
opul look check <id>      # Type-check and run Look guardrails
opul look test <id>       # Run any unit tests in this Look
opul look build <id>      # Compile build/look
"$(opul look path <id>)/build/look" --headless-render /tmp/look-preview.png --frames 5
opul look use <id>        # Hot-swap live in Opul (Core transfers & TV casts keep running)
opul look reload          # Rebuild and hot-swap after edits
opul look logs <id>       # Inspect build/runtime logs
opul look reset           # Immediate recovery to the built-in Default Look
```

## macOS Window Chrome & Traffic Lights

`ui.app.WindowKind.Standard` opens with `NSWindowStyleMaskFullSizeContentView` and a transparent titlebar, so macOS composites the red/yellow/green traffic lights over the top-left of your UI. **`--headless-render` does not draw OS traffic lights**, so an unhandled top-left bar looks clean in headless PNGs and collides on live macOS.

Pick one explicit strategy via `vendor/opul_desktop/desktop.blood` for every `WindowKind.Standard` Look:

1. **Integrated transparent titlebar (default `WindowChrome.Overlay`)** — Query live safe-area insets in `.Draw` and reserve them on your top bar or top padding:
   ```blood
   // Pass `true` for Toolbar.Unified, `false` for Toolbar.None.
   st.chrome_insets = opul_desktop.window_chrome_insets("My Look", true)
   // Use `insets.traffic_left` (horizontal clearance) + `insets.titlebar_h` (top bar height),
   // OR `insets.traffic_bottom` (top padding to place content cleanly below the traffic lights).
   ```
   `window_chrome_insets` adapts automatically across macOS releases, collapses to `0` in native Full Screen, and returns realistic macOS safe defaults during `--headless-render`.
2. **Dedicated native macOS titlebar (`WindowChrome.StandardTitlebar`)** — Call right after the window opens; macOS renders its standard titlebar above your canvas so `(0, 0)` starts cleanly below the traffic lights with zero overlap:
   ```blood
   let _ = opul_desktop.set_window_chrome("My Look", opul_desktop.WindowChrome.StandardTitlebar)
   ```
3. **Custom / retro / game chrome (`WindowChrome.HiddenTrafficLights`)** — Keep edge-to-edge full-size content and hide the native traffic lights. Pair with `opul_desktop.window_close(title)`, `window_minimize(title)`, `window_zoom(title)`, and `start_window_drag(title)` (or `⌘W` / menu actions):
   ```blood
   let _ = opul_desktop.set_window_chrome("My Look", opul_desktop.WindowChrome.HiddenTrafficLights)
   ```

Before activating with `opul look use`, verify `opul look check` reports zero chrome warnings and inspect the `--headless-render` PNG for clean top-left clearance.

## SDK & Platform Reference

- **Core, Shell & Live Workers**: Read `vendor/opul_sdk/` (`live.blood`, `core.blood`, `shell.blood`, `fmt.blood`). Run socket IPC exclusively via `opul_sdk.live` background workers (`run_action_worker`, `run_live_poller`, `run_thumb_worker`), waking the UI with `opul_sdk.ipc.open_wake_pipe()`.
- **Window Helpers**: Read `vendor/opul_desktop/desktop.blood` (`window_chrome_insets`, `set_window_chrome`, `attach_file_drop`, `pick_file`, `read_clipboard`, `reveal_in_finder`, `trash_path`, `install_app_icon`, `load_app_icon_rgba`, `activate_window`, `reduce_motion`).
- **Required Shell Lifecycle**: Handle `ShellCommand.Shutdown` by exiting cleanly with `0`, `ShellCommand.Show` with `opul_desktop.activate_window()`, and `ShellCommand.OpenSource` by forwarding to `LiveJob.LaunchSource`. Store Look-specific settings in `env.look_data_dir` via `opul_sdk.shell.load_pref` / `save_pref`.
- **Blood Gotchas**:
  - Call `opul_sdk.shell.ShellEnv.from_env()` on the main thread before `scope { ... }` (`std.sys.Env` is non-shareable across `fork`).
  - Use `std.f32.cos` / `std.f32.sin` for trig.
  - Each `ui.canvas.Ctx` holds at most `128` triangles (`CTX_TRIS`); stack multiple transparent `v.canvas(...)` layers or upload RGBA8 textures via `lw.sh.upload_image` / `replace_image`.
  - Keep `id` distinct from built-in `default` (`look.toml`). Refresh vendored SDK copies with `opul look sync-sdk <id>`.
