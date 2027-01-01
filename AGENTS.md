# AGENTS.md — Opul Codebase & Look Authoring Map

Opul is an all-[Blood](https://blood-lang.org) BitTorrent streamer, media library, and native TV caster with a strict 3-layer architecture (**Core**, **Shell**, **Looks**).

- **Want to build or customize a Look?** Read [docs/LOOKS.md](docs/LOOKS.md) first—you do **not** need to read any BitTorrent, streaming, or Cast engine internals.
- **Want to understand or modify the architecture?** Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Repository Map

| Directory | Package | Role |
| --- | --- | --- |
| `core/` | `torr` (`torr.main`) | Headless Core engine (BitTorrent, sequential streaming, remuxing, Chromecast/Samsung Cast, library/catalog, config, CLI, TUI, MCP, `opul look` CLI). Zero AppKit/Metal/UI dependencies. |
| `sdk/` | `opul_sdk` | Pure-Blood Look SDK: typed `CoreClient`, `ShellClient`, `LookManifest` discovery/scaffolding, formatting helpers, and 3-thread non-blocking `opul_sdk.live` worker suite. |
| `desktop/` | `opul_desktop` | Optional window-local macOS AppKit helpers (Window Chrome & traffic-light insets/customization, drag-and-drop, file picker, clipboard, Finder reveal, Trash, Reduce Motion, app icon) with Linux no-op stub. |
| `shell/` | `opul_shell` (`opul_shell.main`) | Thin macOS Accessory host (`Opul.app/Contents/MacOS/Opul`). Owns Menu Bar, Launch at Login, Media Keys, durable AirPlay 2, `magnet:`/`.torrent` routing, `shell.sock` RPC, and Look supervision + crash recovery. Zero `pkg/ui`/Metal code. |
| `looks/default/` | `opul_look_default` | Built-in Default Look (calm, native macOS UI). Built strictly on `opul_sdk` + `opul_desktop` with zero privileged APIs. |
| `looks/classic-mac/` | `opul_look_classic_mac` | Built-in Classic Mac Look (early retro Macintosh System 6/7 desktop, striped title bars, pixel icons, Control Panels). |
| `looks/starter/` | `opul_look_starter` | Minimal ~250-line Look template used by `opul look new`. |
| `looks/examples/orbit/` | `opul_look_orbit` | Creative GPU-canvas example Look (`ui.canvas.Ctx` star system of live transfers and TV beacons). |
| `macos/` | — | `build-app.sh` (builds Core + Shell + Default Look + Classic Mac Look + `Opul.app`), `Info.plist`, `AppIcon.png`, `look-template.lock`. |

## Common Commands

```bash
# Type-check all 8 workspace packages
blood check

# Run all workspace unit tests (Core, SDK, Shell, and Classic Mac layout tests)
blood test

# Build & install full macOS app + CLI + Look templates (/Applications/Opul.app & ~/.local/bin/opul)
./macos/build-app.sh

# Create, check, build, visually verify, and live-switch a custom Look
opul look new my-look --name "My Look"
opul look check my-look
opul look build my-look
"$(opul look path my-look)/build/look" --headless-render /tmp/my-look.png --frames 5
opul look use my-look
opul look reload
opul look reset
```

## Non-Negotiable Invariants

1. **Core stays headless and durable**: Never introduce AppKit, Metal, or UI dependencies into `core/` or `sdk/`. Look crashes or switches must never interrupt downloads, streams, Chromecast, or Shell-hosted AirPlay.
2. **Default Look stays on equal footing**: Never add hardcoded special cases or private APIs for `looks/default/`. Any capability the Default Look needs belongs in `opul_sdk` or `opul_desktop` so every custom Look has it too.
3. **Never overwrite built-in `default`**: User Looks live in `~/.config/opul/looks/<id>/` and must never shadow `default`.
4. **Keep Shell tiny and UI-free**: `shell/` must never depend on `pkg/ui` or Metal so Menu Bar controls and crash recovery stay dependable regardless of what a Look does.
5. **Handle macOS traffic lights in every `WindowKind.Standard` Look**: `WindowKind.Standard` uses `FullSizeContentView` (and `--headless-render` omits OS traffic lights). Always clear them with `opul_desktop.window_chrome_insets(...)` or pick `opul_desktop.set_window_chrome(..., .StandardTitlebar | .HiddenTrafficLights)`.
