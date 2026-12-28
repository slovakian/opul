# Opul

Opul is a BitTorrent client for people who want to drop a magnet, start watching, or save the files and get on with their day. Paste a link, stream a film on your Mac, send it to a TV, or download a whole album, book, or archive. The same engine powers a native Mac app, a terminal dashboard, a command line, and a single MCP tool for agents.

It is written in [Blood](https://blood-lang.org). The Mac app draws with Metal. The engine, player, and TV caster live in one small program.

## What you can do

- **Stream while it downloads.** Opul fetches the start and end of a video first, then fills in the rest. Open the result in IINA, VLC, or mpv.
- **Cast to a TV.** Find Chromecast, Google TV, and Samsung Cast TVs on your network and play a torrent or a local file. Compatible MP4, FLAC, and MP3 files go straight to the TV. With `ffmpeg` installed, Opul can remux MKV and 10-bit HEVC and pull out WebVTT subtitles.
- **Download more than video.** Opul looks at the files in a torrent and treats video, audio, books, comics, and archives differently. A film can open in a player. An album can start at track one. A book can open in Books or Preview. Comics and disk images show up in Finder.
- **Use the interface you like.** The Mac app, the `bt` dashboard, the CLI, and MCP all talk to the same background engine.
- **Keep the machine quiet when you are idle.** Control happens over a private Unix socket that only your account can open. BitTorrent, local streaming, and TV casting open network ports when a transfer or playback needs them, then close them when you stop.

## Requirements

**macOS (Apple silicon)**

- macOS 13 or later
- [Blood](https://blood-lang.org) `v0.0.23` or newer
- Xcode Command Line Tools
- `ffmpeg` and `ffprobe` if you want MKV/HEVC casting and subtitle extraction (optional)

**Linux**

- Blood `v0.0.23` or newer
- `clang` or `cc`
- OpenSSL development headers (`libssl-dev` or `openssl-devel`)
- `ffmpeg` and `ffprobe` for the same casting extras (optional)

The Mac app runs on macOS. Linux builds cover the engine, CLI, TUI, daemon, and MCP server.

## Install

### macOS

```bash
git clone https://github.com/slovakian/opul.git
cd opul
./macos/build-app.sh
```

That installs:

- `/Applications/Opul.app`
- `~/.local/bin/opul`
- `~/.local/bin/bt` and `~/.local/bin/torr` as aliases for `opul`

If `~/.local/bin` is not on your `PATH`, add it:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Open the app from Applications, or run `bt app`.

### Linux

```bash
git clone https://github.com/slovakian/opul.git
cd opul
./scripts/build-linux.sh
```

That installs `opul`, `bt`, and `torr` into `~/.local/bin`.

## First steps

Commands start the background engine for you.

```bash
bt                                             # Terminal dashboard
bt app                                         # Mac app
bt stream "magnet:?xt=urn:btih:..."            # Stream in IINA or VLC
bt stream "magnet:..." --cast "Living Room"    # Stream to a TV
bt add "magnet:?xt=urn:btih:..."               # Download
bt cast ~/Movies/movie.mkv --device "TV"       # Cast a local file
bt mcp                                         # MCP server for agents
```

A source can be a magnet link, a 40-character info hash, or a `.torrent` file.

## Mac app

The Mac app is a native window for downloads, your library, and TV playback.

- Paste a magnet, drop a `.torrent` or media file on the window, or pick a file from disk.
- Switch between **Downloads** and **Library**.
- Choose **This Mac**, a Cast TV, or AirPlay as the playback target.
- Open a finished item, reveal it in Finder, or move files to the Trash.
- Use the menu bar extra for a compact view of what is running.
- Turn on launch at login if you want Opul waiting when you sign in.

macOS may ask for local network access the first time Opul looks for TVs. Allow it so Cast discovery can see devices on your LAN.

## Terminal dashboard

Run `bt` with no arguments to open the dashboard. It shows live speed, peers, CPU, memory, free disk, and nearby TVs.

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

Quitting the dashboard leaves the engine running, so downloads keep going.

## Command line

`opul`, `bt`, and `torr` are the same program. Pass `--config FILE` before the command to use a different settings file.

### Everyday commands

```bash
bt list                          # Current transfers
bt status <id>                   # One transfer and its files
bt pause <id>
bt resume <id>
bt recheck <id>                  # Re-verify pieces on disk
bt remove <id>                   # Remove the transfer, keep files
bt remove <id> --delete-files    # Remove the transfer and delete files
bt catalog                       # Downloaded library
bt diagnose                      # Speed, peers, CPU, RAM, and disk
```

`<id>` is a transfer ID or an info-hash prefix. Add `--json` to `list`, `status`, `catalog`, `diagnose`, `cast devices`, and daemon commands when you want machine-readable output.

### Streaming

```bash
bt stream "magnet:?xt=urn:btih:..."
bt stream ./movie.torrent --player iina
bt stream "magnet:..." --no-open
bt stream "magnet:..." --cast "Living Room"
```

`stream` starts the torrent in sequential mode and waits until playback can begin. By default it opens your player. `--player` accepts `auto`, `iina`, `vlc`, `mpv`, or `browser`. `--no-open` leaves the player closed. `--cast` sends the stream to a TV instead.

### Downloads

```bash
bt add "magnet:?xt=urn:btih:..."
bt add ./album.torrent --paused
bt add "magnet:..." --private
```

`--paused` adds the torrent without starting it. `--private` turns off DHT and peer exchange for that torrent, which is what private trackers expect.

### Casting

```bash
bt cast devices
bt cast ~/Movies/movie.mkv --device "Living Room"
bt cast <torrent-id> --device "Living Room" --start 37:51 --sub 1
bt cast status
bt cast pause
bt cast resume
bt cast seek 3:00
bt cast volume 40
bt cast mute
bt cast unmute
bt cast sub 1
bt cast sub off
bt cast stop
```

`--device` takes a TV name or IP address. `--start` accepts seconds or a clock time such as `37:51`. `--file` picks a file index inside a multi-file torrent. `--sub` picks a subtitle track.

### Daemon

Most commands start the daemon if it is not already running. You can still manage it directly:

```bash
bt daemon                 # Start in the background
bt daemon --status        # See whether it is running
bt daemon --restart
bt daemon --stop
bt daemon --http          # Also serve the local web UI and HTTP API
```

The daemon listens on the private Unix socket. `--http` also starts the local HTTP API on `127.0.0.1:7878`.

## Files and library

Each torrent gets its own folder under the download directory. The default is `~/Downloads/torr`. Opul marks folders as incomplete or complete, and the catalog at `bt catalog` is how the app and CLI browse what you have.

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

A few examples:

```json
{ "action": "devices" }
```

```json
{
  "action": "cast",
  "file_path": "~/Movies/movie.mkv",
  "device": "Living Room"
}
```

```json
{
  "action": "cast_control",
  "command": "seek",
  "value": 180
}
```

`opul mcp` starts the daemon if needed, then speaks MCP on stdin and stdout.

## Configuration

Settings live in `~/.config/torr/config.toml`. You can also set `TORR_CONFIG` to another path.

```bash
bt config path
bt config show
bt config set download_dir "~/Movies/Opul"
bt config set default_player iina
bt config set download_limit_bps 5000000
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

`bt config show` prints the full set, including peer limits, stream buffers, and tracker options.

## Where things live

| Path | Role |
| --- | --- |
| `~/.local/bin/opul` | Engine, CLI, TUI, and MCP server |
| `/Applications/Opul.app` | Mac app |
| `~/.config/torr/config.toml` | Settings |
| `~/Downloads/torr` | Default library |
| `~/.local/state/torr/torr.sock` | Private control socket |
| `~/Downloads/torr/.torr-state/` | Daemon state and logs |

The socket is created with owner-only permissions, so your account is the one that can talk to the engine through it.

## Help

```bash
bt --help
bt --version
```
