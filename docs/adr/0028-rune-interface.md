# ADR 0028: Rune is the Opul interface

Status: Accepted

Opul ships one macOS application: the Rune shell in `src-rune`, backed by the existing Rust application state machine. The Tauri commands, channels, events, React store, and web frontend are retired.

## Ownership

ADR 0024 still holds. The core owns Workspaces, Saved Folders, Downloads, capabilities, persistence, recovery, transfer intent, tool-dependent waiting, and shutdown. Rune owns presentation and temporary UI state. Blocking work stays off the Rune UI thread.

The shell calls the core directly and waits on the projection publisher. Command ordering, receipt/revision consistency, and stale-result rejection stay in force. The old JSON patch transport is not required.

## Desktop services

Native file and folder dialogs, menus, shortcuts, clipboard behavior, Finder reveal, application identity, and resource discovery belong to the Rune app. Updates use the Rune minisign feed. Compatibility with the retired Tauri update feed is not required.

Quit, last-window close, and update restart use the existing application shutdown sequence. Transfers and owned child-process groups stop before normal termination.

## Persistence

The Rune library lives in `~/Library/Application Support/Opul Rune`, or `Opul Rune Nightly` for Nightly. `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR` isolate development and smoke tests. Previous Tauri data under `Opul` / `Opul Nightly` is left intact. Importing that data is optional and is not a compatibility project.

## Considered options

Keeping Tauri beside Rune was rejected: a permanent dual application would split packaging, updates, and verification. Recreating the React IPC contract was rejected because the agreed seam is the running Rune interface plus core and filesystem outcomes.
