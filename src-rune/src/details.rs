//! Live Download details in the owned right-hand sheet. Torrent files, trackers
//! and ratio controls remain #112.
use crate::backend::DownloadAction;
use crate::components::{button, popover, progress, sheet};
use crate::model::State;
use crate::theme::{BODY, CAPTION, NAME, Theme};
use opul_core::{
    MachineDownload, MachineDownloadState, MachineFormat, MachineSource, MachineWorkspace,
};
use rune::{El, col, row, text};

const SHEET_WIDTH: f32 = 320.0;

pub fn overlay(state: &State, theme: &Theme, reduced: bool) -> Option<(El, El)> {
    let id = state.selected_download.as_ref()?;
    let (workspace, download) = state.download_workspace(id)?;
    let scrim = rune::el()
        .key("details-scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .backdrop_blur(if reduced { 0.0 } else { 8.0 })
        .fill(rune::Color::BLACK.alpha(if theme.dark { 0.24 } else { 0.08 }))
        .a11y_hidden();
    let mut panel = sheet(
        crate::components::OverlaySpec {
            key: "details-sheet",
            title: "Download details",
            description: "Inspect and manage the selected download.",
            close_key: "close-details",
            close_label: "Close details",
            focus_return: state.details_focus_return(),
            motion: !reduced,
        },
        theme,
        |s: &mut State| s.close_details(),
        body(state, workspace, download, theme),
    )
    .w(SHEET_WIDTH);
    if state.details_menu {
        panel = panel.child(actions_popover(state, download, theme));
    }
    Some((scrim, panel))
}

fn body(
    state: &State,
    workspace: &MachineWorkspace,
    download: &MachineDownload,
    theme: &Theme,
) -> El {
    let folder = workspace
        .folders
        .iter()
        .find(|folder| folder.id == download.folder_id);
    let percent = (download.progress_millionths / 10_000).min(100);
    let mut content = col()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .padding(20.0)
                .gap(16.0)
                .child(
                    text(&download.name)
                        .key("details-name")
                        .font(NAME)
                        .color(theme.text)
                        .wrap(),
                )
                .child(
                    text(status_label(download))
                        .key("details-status")
                        .role("status")
                        .font(CAPTION)
                        .color(theme.muted),
                )
                .child(progress(
                    "details-progress",
                    (download.total_size > 0)
                        .then_some(download.progress_millionths as f32 / 1_000_000.0),
                    theme,
                ))
                .child(
                    text(progress_caption(download, percent))
                        .key("details-progress-caption")
                        .font(CAPTION)
                        .color(theme.muted),
                ),
        );
    if let Some(error) = &download.error_message {
        content = content.child(
            text(error)
                .key("details-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger)
                .padding(20.0),
        );
    }
    let mut metadata = col().padding(20.0).gap(10.0);
    metadata = metadata.child(detail_row("Workspace", &workspace.name, theme));
    metadata = metadata.child(detail_row("Source", source_name(download.source), theme));
    if let Some(format) = download.format {
        metadata = metadata.child(detail_row("Format", format_name(format), theme));
    }
    metadata = metadata.child(detail_row(
        "Save location",
        folder.map_or("Unknown", |folder| folder.name.as_str()),
        theme,
    ));
    if download.download_rate > 0 {
        metadata = metadata.child(detail_row(
            "Download speed",
            &format!("{}/s", bytes(download.download_rate)),
            theme,
        ));
        metadata = metadata.child(detail_row(
            "Time remaining",
            &time_remaining(download.eta_seconds),
            theme,
        ));
    }
    content = content.child(metadata);
    let mut actions = col().padding(20.0).gap(8.0);
    for (allowed, action, label, key) in [
        (
            download.capabilities.can_pause,
            DownloadAction::Pause,
            "Pause",
            "details-pause",
        ),
        (
            download.capabilities.can_resume,
            DownloadAction::Resume,
            "Resume",
            "details-resume",
        ),
        (
            download.capabilities.can_cancel,
            DownloadAction::Cancel,
            "Cancel",
            "details-cancel",
        ),
        (
            download.capabilities.can_retry,
            DownloadAction::Retry,
            "Retry",
            "details-retry",
        ),
        (
            download.capabilities.can_remove,
            DownloadAction::Remove,
            "Remove from list",
            "details-remove",
        ),
    ] {
        if allowed {
            let id = download.id.clone();
            actions = actions.child(button(
                key,
                label,
                !state.busy(),
                theme,
                move |s: &mut State, _| s.control(id.clone(), action),
            ));
        }
    }
    if download.capabilities.can_reveal_output {
        let id = download.id.clone();
        actions = actions.child(button(
            "details-reveal",
            "Show in Finder",
            true,
            theme,
            move |s: &mut State, _| s.reveal_output(&id),
        ));
    }
    if !download.source_url.is_empty() {
        let id = download.id.clone();
        let copied = state.copied_source;
        actions = actions.child(button(
            "details-copy-source",
            if copied {
                "Copied to clipboard"
            } else {
                "Copy source"
            },
            true,
            theme,
            move |s: &mut State, tx| s.copy_source(&id, tx),
        ));
        actions = actions.child(
            text(&download.source_url)
                .key("details-source-url")
                .font(CAPTION)
                .color(theme.muted)
                .truncate(),
        );
    }
    actions = actions.child(button(
        "details-actions",
        "Download actions",
        true,
        theme,
        |s: &mut State, _| s.details_menu = true,
    ));
    content.child(actions)
}

fn actions_popover(state: &State, download: &MachineDownload, theme: &Theme) -> El {
    let mut items = Vec::new();
    for (allowed, action, label, key) in [
        (
            download.capabilities.can_pause,
            DownloadAction::Pause,
            "Pause",
            "details-menu-pause",
        ),
        (
            download.capabilities.can_resume,
            DownloadAction::Resume,
            "Resume",
            "details-menu-resume",
        ),
        (
            download.capabilities.can_cancel,
            DownloadAction::Cancel,
            "Cancel",
            "details-menu-cancel",
        ),
        (
            download.capabilities.can_retry,
            DownloadAction::Retry,
            "Retry",
            "details-menu-retry",
        ),
        (
            download.capabilities.can_remove,
            DownloadAction::Remove,
            "Remove from list",
            "details-menu-remove",
        ),
    ] {
        if allowed {
            let id = download.id.clone();
            items.push(
                button(key, label, !state.busy(), theme, move |s: &mut State, _| {
                    s.details_menu = false;
                    s.control(id.clone(), action);
                })
                .w_full(),
            );
        }
    }
    if items.is_empty() {
        items.push(
            text("No actions available")
                .font(CAPTION)
                .color(theme.muted)
                .padding(8.0),
        );
    }
    popover(
        "details-menu",
        "Download actions",
        "details-actions",
        theme,
        items,
        |s: &mut State| s.details_menu = false,
    )
}

fn detail_row(label: &str, value: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .justify_between()
        .gap(16.0)
        .child(text(label).font(CAPTION).color(theme.muted))
        .child(
            text(value)
                .key(format!(
                    "details-{}",
                    label.to_lowercase().replace(' ', "-")
                ))
                .font(BODY)
                .color(theme.text)
                .truncate(),
        )
}

fn status_label(download: &MachineDownload) -> String {
    if let Some(waiting) = &download.waiting_label {
        return waiting.clone();
    }
    match download.state {
        MachineDownloadState::WaitingForVideoTools => "Waiting for video tools".into(),
        MachineDownloadState::Queued => "Queued".into(),
        MachineDownloadState::Starting => "Starting".into(),
        MachineDownloadState::Fetching => "Downloading".into(),
        MachineDownloadState::Processing => "Processing".into(),
        MachineDownloadState::Verifying => "Verifying".into(),
        MachineDownloadState::Seeding => "Seeding".into(),
        MachineDownloadState::NotSeeding => "Not seeding".into(),
        MachineDownloadState::CheckingFiles => "Checking files".into(),
        MachineDownloadState::Pausing => "Pausing".into(),
        MachineDownloadState::Paused => "Paused".into(),
        MachineDownloadState::Finished => "Completed".into(),
        MachineDownloadState::Failed => "Failed".into(),
        MachineDownloadState::Cancelled => "Cancelled".into(),
    }
}

fn progress_caption(download: &MachineDownload, percent: u32) -> String {
    if download.total_size > 0 {
        format!(
            "{} of {} · {percent}%",
            bytes(download.bytes_downloaded),
            bytes(download.total_size)
        )
    } else {
        format!("{} of unknown size", bytes(download.bytes_downloaded))
    }
}

fn source_name(source: MachineSource) -> &'static str {
    match source {
        MachineSource::Direct => "Direct link",
        MachineSource::Guided => "Guided",
        MachineSource::Torrent => "Torrent",
        MachineSource::VideoPage => "Video",
    }
}

fn format_name(format: MachineFormat) -> &'static str {
    match format {
        MachineFormat::Best => "Best available",
        MachineFormat::BestMp4 => "Best MP4",
        MachineFormat::P1080 => "1080p",
        MachineFormat::P720 => "720p",
        MachineFormat::Original => "Original file",
        MachineFormat::AudioMp3 => "MP3 audio",
        MachineFormat::AudioM4a => "M4A audio",
    }
}

fn bytes(value: u64) -> String {
    if value == 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let unit = ((value as f64).log(1024.0).floor() as usize).min(4);
    let scaled = value as f64 / 1024f64.powi(unit as i32);
    if unit == 0 {
        format!("{value} B")
    } else {
        format!("{scaled:.1} {}", UNITS[unit])
    }
}

fn time_remaining(seconds: Option<u64>) -> String {
    let Some(seconds) = seconds else {
        return "Calculating…".into();
    };
    if seconds < 60 {
        format!("{seconds}s left")
    } else if seconds < 3600 {
        format!("{}m left", seconds.div_ceil(60))
    } else {
        format!(
            "{}h {}m left",
            seconds / 3600,
            (seconds % 3600).div_ceil(60)
        )
    }
}
