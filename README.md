# Opul

Opul is a BitTorrent client for people who want to drop a magnet, start watching, or save the files and get on with their day. Paste a link, stream a film on your Mac, send it to a TV, or download a whole album, book, or archive. The same headless engine powers a native Mac app, a terminal dashboard, a command line, and a single MCP tool for agents.

Under the hood, Opul's interface is built as swappable, self-contained **Looks** written in [Blood](https://blood-lang.org). Out of the box you get a calm, native macOS interface drawn with Metal—and whenever you want, you or your AI coding agent can conjure up entirely new interfaces (minimal decks, retro consoles, custom Metal shaders, live 3D scenes, or game-like worlds) and switch between them live without ever interrupting active downloads, streams, or TV playback.

## What you can do

- **Stream while it downloads.** Opul fetches the start and end of a video first, then fills in the rest. Open the result in IINA, VLC, or mpv.
- **Cast to a TV.** Find Chromecast, Google TV, Samsung Cast, and AirPlay 2 devices on your network and play a torrent or a local file. Compatible MP4, FLAC, and MP3 files go straight to the TV. With `ffmpeg` installed, Opul can remux MKV and 10-bit HEVC and pull out WebVTT subtitles.
- **Download more than video.** Opul looks at the files in a torrent and treats video, audio, books, comics, and archives differently. A film can open in a player. An album can start at track one. A book can open in Books or Preview. Comics and disk images show up in Finder.
- **Use the interface you like—or invent your own.** The Mac app (with swappable Looks), the `bt` terminal dashboard, the CLI, and MCP all talk to the same durable background engine.
- **Keep the machine quiet when you are idle.** Control happens over private owner-only Unix sockets. BitTorrent, local streaming, and TV casting open network ports when a transfer or playback needs them, then close them when you stop.

## Requirements

**macOS (Apple silicon)**

- macOS 13 or later
- [Blood](https://blood-lang.org) `v0.0.30` or newer
- Xcode Command Line Tools
- `ffmpeg` and `ffprobe` if you want MKV/HEVC casting and subtitle extraction (optional)

**Linux**

- Blood `v0.0.30` or newer
- `clang` or `cc`
- OpenSSL development headers (`libssl-dev` or `openssl-devel`)
- `ffmpeg` and `ffprobe` for the same casting extras (optional)

The Mac app and desktop Shell run on macOS. Linux builds cover the headless Core engine, CLI, TUI, daemon, Look scaffolding, and MCP server.

## Install

### macOS

```bash
git clone https://github.com/slovakian/opul.git
cd opul
./macos/build-app.sh
```

That builds and installs:

- `/Applications/Opul.app` (thin macOS Shell + bundled Core + built-in Default & Classic Mac Looks + offline Look SDK template)
- `~/.local/bin/opul` (aliases `~/.local/bin/bt` and `~/.local/bin/torr`)
- `~/.local/bin/opul-shell`

If `~/.local/bin` is not on your `PATH`, add it:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Open the app from Applications, or run `opul app` (or `bt app`).

### Linux

```bash
git clone https://github.com/slovakian/opul.git
cd opul
./scripts/build-linux.sh
```

That installs `opul`, `bt`, and `torr` into `~/.local/bin`.

## First steps

Commands start the background Core engine for you.

```bash
opul                                           # Terminal dashboard (or `bt`)
opul app                                       # Mac app
opul stream "magnet:?xt=urn:btih:..."          # Stream in IINA or VLC
opul stream "magnet:..." --cast "Living Room"  # Stream to a TV
opul add "magnet:?xt=urn:btih:..."             # Download
opul cast ~/Movies/movie.mkv --device "TV"     # Cast a local file
opul mcp                                       # MCP server for agents
```

A source can be a magnet link, a 40-character info hash, or a `.torrent` file.

## Mac app

The Mac app ships with the **Default Look**—a calm, native window for downloads, your library, and TV playback:

- Paste a magnet, drop a `.torrent` or media file on the window, or pick a file from disk.
- Switch between **Downloads** and **Library**.
- Choose **This Mac**, a Cast TV, or **AirPlay** as the playback target.
- Open a finished item, reveal it in Finder, or move files to the Trash.
- Press `⌘K` for quick commands (paste magnet, scan TVs, pause/resume all, switch Look).
- Use the resident menu bar extra for a compact view of what is running, TV playback controls, and Look switching/recovery.
- Turn on Launch at Login if you want Opul waiting when you sign in.

macOS may ask for local network access the first time Opul looks for TVs. Allow it so Cast discovery can see devices on your LAN.

## Custom Looks & Architecture

Opul is split into three clean Blood layers:

- **Core (`core/`)**: Durable headless BitTorrent, streaming, library, and Cast engine on `~/.local/state/torr/torr.sock`.
- **Shell (`shell/`)**: Thin macOS host (`Opul.app`) managing the Menu Bar, Media Keys, durable AirPlay 2, `magnet:`/`.torrent` routing, Look supervision, and automatic crash recovery.
- **Looks (`looks/`, `~/.config/opul/looks/`)**: Complete, self-contained Blood programs built on `opul_sdk` and `opul_desktop`. The built-in Default Look uses the exact same SDK as any custom Look—no privileged backdoors.

Create, build, and live-switch custom Looks right from the CLI:

```bash
opul look list                                       # See installed Looks
opul look new my-deck --name "My Deck"               # Scaffold a self-contained Look
opul look new my-space --template orbit              # Or start from the GPU-canvas Orbit example
opul look check my-deck && opul look build my-deck   # Type-check and compile
opul look use my-deck                                # Live-switch (downloads & TV playback keep running)
opul look reload                                     # Rebuild & reload after editing
opul look logs my-deck                               # Inspect runtime & build logs
opul look reset                                      # Always return safely to the Default Look
```

Or try the included interactive GPU-canvas example Look (`looks/examples/orbit/`, where live transfers orbit a glowing star and nearby TVs act as clickable Cast beacons):

```bash
opul look install looks/examples/orbit
opul look build orbit
opul look use orbit
```

If a custom Look fails to compile or crashes at runtime, Opul Shell automatically keeps Core running, captures crash logs, and recovers cleanly back to the built-in Default Look.

For full guides—especially if you are pointing an AI coding agent at Opul—see:

- **[docs/LOOKS.md](docs/LOOKS.md)** — Agent-first Look Authoring Guide (SDK reference, live workers, GPU canvases, 3D/game loops, headless Metal screenshot verification).
- **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)** — Core / Shell / Look boundaries, socket protocols, and invariants.
- **[AGENTS.md](AGENTS.md)** — Quick repository map for coding agents.

## Terminal dashboard

Run `bt` or `opul` with no arguments to open the dashboard. It shows live speed, peers, CPU, memory, free disk, and nearby TVs.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `k` / `j` | Select a transfer |
| `a` | Add or stream a magnet or `.torrent` |
| `s` | Open the selected item in a player |
| `c` | Cast a local file, or the selected torrent if you leave the path empty |
| `p` | Pause or resume |
| `d` | Remove (`y` keeps files, `Y` deletes them) |
| `g` | Open the Mac app |
| `r` | Refresh transfers and scan for TVs |
| `q` | Quit the dashboard |

While something is playing on a TV:

| Key | Action |
| --- | --- |
| `Space` | Play or pause |
| `←` / `→` | Skip 30 seconds |
| `x` | Stop casting |

Quitting the dashboard leaves the Core engine running, so downloads keep going.

## Command line

`opul`, `bt`, and `torr` are the same program. Pass `--config FILE` before the command to use a different settings file.

### Everyday commands

```bash
opul list                          # Current transfers
opul status <id>                   # One transfer and its files
opul pause <id>
opul resume <id>
opul pause-all
opul resume-all
opul recheck <id>                  # Re-verify pieces on disk
opul remove <id>                   # Remove the transfer, keep files
opul remove <id> --delete-files    # Remove the transfer and delete files
opul catalog                       # Downloaded library
opul diagnose                      # Speed, peers, CPU, RAM, and disk
opul app --look <id>               # Launch app or switch Look live
```

`<id>` is a transfer ID or an info-hash prefix. Add `--json` to `list`, `status`, `catalog`, `diagnose`, `cast devices`, `look list`, `look status`, and daemon commands when you want machine-readable output.

### Streaming

```bash
opul stream "magnet:?xt=urn:btih:..."
opul stream ./movie.torrent --player iina
opul stream "magnet:..." --no-open
opul stream "magnet:..." --cast "Living Room"
```

`stream` starts the torrent in sequential mode and waits until playback can begin. By default it opens your player. `--player` accepts `auto`, `iina`, `vlc`, `mpv`, or `browser`. `--no-open` leaves the player closed. `--cast` sends the stream to a TV instead.

### Downloads

```bash
opul add "magnet:?xt=urn:btih:..."
opul add ./album.torrent --paused
opul add "magnet:..." --private
```

`--paused` adds the torrent without starting it. `--private` turns off DHT and peer exchange for that torrent, which is what private trackers expect.

### Casting

```bash
opul cast devices
opul cast ~/Movies/movie.mkv --device "Living Room"
opul cast <torrent-id> --device "Living Room" --start 37:51 --sub 1
opul cast status
opul cast pause
opul cast resume
opul cast seek 3:00
opul cast volume 40
opul cast mute
opul cast unmute
opul cast sub 1
opul cast sub off
opul cast stop
```

`--device` takes a TV name or IP address. `--start` accepts seconds or a clock time such as `37:51`. `--file` picks a file index inside a multi-file torrent. `--sub` picks a subtitle track.

### Daemon

Most commands start the daemon if it is not already running. You can still manage it directly:

```bash
opul daemon                 # Start in the background
opul daemon --status        # See whether it is running
opul daemon --restart
opul daemon --stop
opul daemon --http          # Also serve the local web UI and HTTP API
```

The daemon listens on the private Unix socket. `--http` also starts the local HTTP API on `127.0.0.1:7878`.

## Files and library

Each torrent gets its own folder under the download directory. The default is `~/Downloads/torr`. Opul marks folders as incomplete or complete, and the catalog at `opul catalog` is how the app and CLI browse what you have.

When a torrent finishes, opening it does the useful thing for that kind of content:

| Kind | Typical files | What Open does |
| --- | --- | --- |
| Video | MP4, MKV, WebM, MOV, and similar | Opens in your player |
| Audio | FLAC, MP3, AAC, M4A, Opus, WAV, and similar | Opens the album or track |
| Books | EPUB, PDF, MOBI, AZW3, DJVU | Opens in Books or Preview |
| Comics | CBZ, CBR, CB7, CBT | Reveals in Finder |
| Other | ZIP, ISO, DMG, and general files | Reveals in Finder |

## MCP for agents

Opul exposes one MCP tool named `opul`. Point your client at stdio:

```json
{
  "mcpServers": {
    "opul": {
      "command": "opul",
      "args": ["mcp"]
    }
  }
}
```

Every call takes an `action`. The actions are `add`, `stream`, `list`, `status`, `open`, `pause`, `resume`, `recheck`, `remove`, `library`, `devices`, `cast`, `cast_status`, `cast_control`, `diagnose`, and `config`.

## Configuration

Settings live in `~/.config/torr/config.toml`. You can also set `TORR_CONFIG` to another path.

```bash
opul config path
opul config show
opul config set download_dir "~/Movies/Opul"
opul config set default_player iina
opul config set download_limit_bps 5000000
```

Useful keys:

| Key | Default | What it does |
| --- | --- | --- |
| `download_dir` | `~/Downloads/torr` | Library folder |
| `listen_port` | `51413` | Incoming peer port. `0` picks a free port |
| `enable_dht` | `true` | Find peers without a tracker |
| `enable_lsd` | `true` | Find peers on the local network |
| `enable_upnp` | `true` | Ask the router to forward the listen port |
| `download_limit_bps` | unlimited | Download cap in bytes per second |
| `upload_limit_bps` | unlimited | Upload cap in bytes per second |
| `default_player` | `auto` | `auto`, `iina`, `vlc`, `mpv`, or `browser` |
| `watch_dir` | unset | Folder watched for `.torrent` and `.magnet` files |
| `catalog_max_gb` | unset | Keep the library under this size |

`opul config show` prints the full set, including peer limits, stream buffers, and tracker options.

## Where things live

| Path | Role |
| --- | --- |
| `~/.local/bin/opul` | Core engine, CLI, TUI, `opul look`, and MCP server |
| `~/.local/bin/opul-shell` | Standalone macOS Shell supervisor |
| `/Applications/Opul.app` | Mac app bundle (Shell + Core + Default Look + Look SDK template) |
| `~/.config/opul/looks/` | Custom user Looks |
| `~/.local/state/opul/` | Shell socket, active Look, crash reports, Look logs & per-Look data |
| `~/.config/torr/config.toml` | Core settings |
| `~/Downloads/torr` | Default library |
| `~/.local/state/torr/torr.sock` | Private Core control socket |

## Help

```bash
opul --help
opul look --help
opul --version
```
