# Opul updates

Opul updates itself with the Rune updater in `src-rune/src/app_updates.rs`. The interface renders update snapshots and asks for actions. It never writes library state.

## Checking

Each channel reads its own manifest. Stable reads `rune-latest.json` from the latest GitHub release, and Nightly reads `rune-nightly.json` from the rolling `nightly` release. The first scheduled check runs about a minute after launch, then every 24 hours, matching the video-tools cadence. Scheduled checks fail silently. Settings ▸ Updates and the app menu's Check for Updates… run a manual check, which reports its error. Checks are single-flight: a request made while one is running joins it, so no cooldown is needed. A missing manifest means Opul is up to date.

## Choices

`app-updates.json` in the channel's data folder stores two choices and two facts:

- **Check for updates automatically** is on by default.
- **Install updates automatically** is off by default and takes effect only while checks are on. Setup's _Update Opul automatically_ sets it.
- The time of the last successful check.
- The newest version a notification was claimed for.

With automatic installs off, a found version claims its notification atomically before the notice appears, so each version offers itself once across launches; a newer version offers itself again. Settings keeps the Download action.

## Installing

Download verifies the minisign signature against the packaged public key in `rune-update.json`, then replaces the `.app` bundle in place. The running process continues until Restart. Opul never restarts on its own: Restart (confirmed while downloads are active) waits for the core Stopped sequence, then relaunches. Development builds, translocated copies and apps on a read-only disk image can check but not install, and Settings says why. Release notes are a _What's new_ link to the GitHub release; there is no channel switching.

The packaged public key is currently the development placeholder. Signed archives are published only when `RUNE_SIGNING_PRIVATE_KEY` and `OPUL_RUNE_UPDATE_PUBKEY` are configured. Do not invent those secrets.

## Testing

Rune updater tests drive the scheduler, preference gating, notification claims, single-flight checks, failures and install blockers. `python3 Scripts/check-rune-updates.py` exercises a signed update between two throwaway bundles on an isolated feed. Isolated work uses `OPUL_RUNE_DATA_DIR`, `OPUL_RUNE_DOWNLOAD_DIR`, `OPUL_RUNE_UPDATE_FEED` and `OPUL_RUNE_UPDATE_PUBKEY`. Never point those at a real library or a real installed app.
