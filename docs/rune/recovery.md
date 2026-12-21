# Rune library recovery

Issue [#103](https://github.com/slovakian/opul/issues/103) builds on the production [direct-file shell](direct-download.md) and [library navigation](navigation.md). Soft Edge remains the default look.

The production view now shows explicit loading, empty-library, failed-startup, command-failure and recovery-acknowledgment states. Those states use the same worker, projection publisher and action handlers as a native run. Navigation-preference errors stay independent: a malformed `navigation-preferences.json` still opens the real library and keeps its own Retry control.

## States

Until the first snapshot arrives, the library shows **Opening library…** with the accessible name Loading downloads. Download submission stays disabled. After a successful open with no Downloads, the empty library reads **No downloads yet**. A filtered location that hides existing Downloads still reads **No Downloads in this view.**

If the worker cannot open the library, the same process shows **Couldn't open your library**, the core error, and **Try again**. The worker stays alive, so Retry reopens without restarting the app. A held `application-state.lock` produces the baseline "already in use" failure. Quitting before a successful open still settles the worker.

A command error keeps the URL draft, shows an alert, and offers **Retry command**. Invalid links keep focus on the draft. Recovery and folder/control failures keep their own Retry path. The draft field stays editable while recovery is fenced; Download remains disabled until the core is Running.

When the core reports `RecoveryRequired`, the view shows **Your library needs attention**, the recovery notices, and **Acknowledge recovery**. Transfers stay fenced: Resume is unavailable, a stale Running projection cannot replace the recovery snapshot, and a Resume sent while recovery is unacknowledged cannot restart the paused Download. Acknowledgment calls the existing `acknowledge_recovery` path, which reconciles only after the core accepts it. A later process restores the acknowledged library without asking again, and a deliberate pause remains held.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

The production Rune runtime tests dispatch pointer input against the real core. Deterministic fixtures cover:

- a held open, then the empty library
- a second process holding the state-directory lock, failed Retry, then a successful reopen
- an invalid URL that retains the draft, Retry command, and a corrected submit
- a paused Download, a corrupted `application-state.json`, recovery fencing, stale snapshot/Resume rejection, acknowledgment with a preserved draft, and a fresh process that resumes only after an explicit click
- malformed navigation preferences alongside unacknowledged recovery

Linux headless Rune tests are the coverage for this ticket. Native macOS packaging, accessibility automation and `--snap` captures need a Mac and a GPU adapter; this Linux host has neither. Those remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 20, including the four recovery journeys above.

macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here. The Tauri desktop crate was not executed on this Linux host.
