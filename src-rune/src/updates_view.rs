//! Settings Updates section, consent notice, and user-controlled restart.
use crate::app_updates::{AppUpdatesSnapshot, InstallBlocker, Phase};
use crate::components::{button, dialog};
use crate::model::State;
use crate::theme::{BODY, CAPTION, NAME, Theme};
use rune::{El, col, row, text};

pub fn updates_section(body: El, state: &State, theme: &Theme) -> El {
    let snapshot = &state.updates_snapshot;
    let mut body = body.child(
        text("Opul never restarts on its own. Restart when you are ready.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(
        col()
            .key("updates-version")
            .gap(4.0)
            .child(
                text(format!(
                    "{} {}",
                    crate::app_updates::ReleaseChannel::detect(
                        "",
                        if snapshot.channel == "nightly" {
                            "Nightly"
                        } else {
                            "Opul Rune"
                        },
                        Some(snapshot.channel)
                    )
                    .app_name(),
                    snapshot.current_version
                ))
                .font(NAME)
                .color(theme.text),
            )
            .child(
                text(snapshot.channel)
                    .key("updates-channel")
                    .font(CAPTION)
                    .color(theme.muted),
            )
            .child(
                text(status_line(snapshot))
                    .key("updates-status")
                    .role("status")
                    .font(BODY)
                    .color(
                        if matches!(
                            snapshot.phase,
                            Phase::CheckFailed { .. } | Phase::DownloadFailed { .. }
                        ) {
                            theme.danger
                        } else {
                            theme.text
                        },
                    ),
            ),
    );
    if let Some(url) = &snapshot.release_notes_url {
        body = body.child(button(
            "updates-release-notes",
            "What's new",
            true,
            theme,
            {
                let url = url.clone();
                move |s: &mut State, _| s.open_release_notes(&url)
            },
        ));
    }
    body = body.child(update_action(snapshot, theme));
    if let Some(blocker) = snapshot.install_blocker {
        body = body.child(
            text(blocker_text(blocker))
                .key("updates-blocker")
                .font(CAPTION)
                .color(theme.muted),
        );
    }
    if let Some(error) = &state.update_error {
        body = body.child(
            text(error)
                .key("updates-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    body = body.child(choice(
        "updates-check-automatically",
        if snapshot.check_automatically {
            "Check for updates automatically: on"
        } else {
            "Check for updates automatically: off"
        },
        snapshot.check_automatically,
        theme,
        |s| {
            let snapshot = s.updates.snapshot();
            s.configure_updates(
                !snapshot.check_automatically,
                snapshot.install_automatically,
            );
        },
    ));
    let install_on = snapshot.check_automatically && snapshot.install_automatically;
    body.child(choice(
        "updates-install-automatically",
        if install_on {
            "Install updates automatically: on"
        } else {
            "Install updates automatically: off"
        },
        install_on,
        theme,
        |s| {
            let snapshot = s.updates.snapshot();
            if snapshot.check_automatically {
                s.configure_updates(true, !snapshot.install_automatically);
            }
        },
    ))
}

fn update_action(snapshot: &AppUpdatesSnapshot, theme: &Theme) -> El {
    match &snapshot.phase {
        Phase::Available { .. } | Phase::DownloadFailed { .. } => {
            let retry = matches!(snapshot.phase, Phase::DownloadFailed { .. });
            button(
                "updates-download",
                if retry { "Try Again" } else { "Download" },
                snapshot.install_blocker.is_none(),
                theme,
                |s: &mut State, _| s.download_update(),
            )
        }
        Phase::Ready { .. } => button(
            "updates-restart",
            "Restart",
            true,
            theme,
            |s: &mut State, tx| s.request_update_restart(tx),
        ),
        Phase::Downloading {
            downloaded, total, ..
        } => text(download_progress(*downloaded, *total))
            .key("updates-download-progress")
            .font(BODY)
            .color(theme.text),
        Phase::Checking => button(
            "updates-check",
            "Checking…",
            false,
            theme,
            |_: &mut State, _| {},
        ),
        _ => button(
            "updates-check",
            "Check for Updates",
            true,
            theme,
            |s: &mut State, _| s.check_for_updates(),
        ),
    }
}

pub fn notice(state: &State, theme: &Theme) -> Option<El> {
    let notice = state.update_notice.as_ref()?;
    let (title, action_key, action_label) = match notice {
        crate::model::UpdateNotice::Available(version) => (
            format!("Opul Rune {version} is available"),
            "update-notice-download",
            "Download",
        ),
        crate::model::UpdateNotice::Ready(version) => (
            format!("Opul Rune {version} is ready"),
            "update-notice-restart",
            "Restart",
        ),
        crate::model::UpdateNotice::Failed { version, message } => (
            format!("Couldn't download {version}: {message}"),
            "update-notice-retry",
            "Try again",
        ),
    };
    Some(
        col()
            .key("update-notice")
            .role("status")
            .label(&title)
            .absolute(16.0, 16.0)
            .padding(12.0)
            .gap(8.0)
            .fill(theme.surface)
            .border(1.0, theme.border)
            .radius(theme.look.radius())
            .child(text(&title).font(BODY).color(theme.text))
            .child(
                row()
                    .gap(8.0)
                    .child(button(
                        action_key,
                        action_label,
                        true,
                        theme,
                        |s: &mut State, tx| s.activate_update_notice(tx),
                    ))
                    .child(button(
                        "update-notice-dismiss",
                        if matches!(notice, crate::model::UpdateNotice::Ready(_)) {
                            "Later"
                        } else {
                            "Not now"
                        },
                        true,
                        theme,
                        |s: &mut State, _| s.dismiss_update_notice(),
                    )),
            ),
    )
}

pub fn restart_dialog(state: &State, theme: &Theme) -> Option<El> {
    if !state.update_restart_confirm {
        return None;
    }
    let count = state.active_download_count();
    let noun = if count == 1 { "download" } else { "downloads" };
    Some(dialog(
        "update-restart-dialog",
        "Restart Opul now?",
        &format!(
            "Restarting interrupts {count} active {noun}. You can also choose Later; the update finishes the next time you open Opul."
        ),
        theme,
        vec![
            text(format!(
                "Restarting interrupts {count} active {noun}. You can also choose Later; the update finishes the next time you open Opul."
            ))
            .font(BODY)
            .color(theme.text),
            row()
                .gap(8.0)
                .child(button(
                    "update-restart-later",
                    "Later",
                    true,
                    theme,
                    |s: &mut State, _| s.cancel_update_restart(),
                ))
                .child(button(
                    "update-restart-confirm",
                    "Restart",
                    true,
                    theme,
                    |s: &mut State, tx| s.confirm_update_restart(tx),
                )),
        ],
        |s: &mut State| s.cancel_update_restart(),
    ))
}

fn status_line(snapshot: &AppUpdatesSnapshot) -> String {
    match &snapshot.phase {
        Phase::Idle => "Not checked yet".into(),
        Phase::Checking => "Checking for updates…".into(),
        Phase::UpToDate => "You're up to date".into(),
        Phase::Available { version } => format!("Opul Rune {version} is available"),
        Phase::Downloading {
            version,
            downloaded,
            total,
            ..
        } => format!(
            "Downloading {version}…{}",
            download_progress(*downloaded, *total)
                .strip_prefix("Downloading")
                .unwrap_or("")
        ),
        Phase::Ready { version } => format!("Opul Rune {version} is ready. Restart to finish."),
        Phase::CheckFailed { message } | Phase::DownloadFailed { message, .. } => message.clone(),
    }
}

fn download_progress(downloaded: u64, total: Option<u64>) -> String {
    match total {
        Some(total) if total > 0 => {
            format!("{}%", downloaded.saturating_mul(100) / total)
        }
        _ => format!("{downloaded} bytes"),
    }
}

fn blocker_text(blocker: InstallBlocker) -> &'static str {
    match blocker {
        InstallBlocker::Development => "Development builds can't install updates.",
        InstallBlocker::Translocated | InstallBlocker::DiskImage => {
            "Move Opul to your Applications folder to install updates."
        }
    }
}

fn choice(
    key: &str,
    label: &str,
    selected: bool,
    theme: &Theme,
    action: impl Fn(&mut State) + 'static,
) -> El {
    button(key, label, true, theme, move |s, _| action(s))
        .focus_selected(selected)
        .fill(if selected {
            theme.control
        } else {
            theme.surface
        })
}
