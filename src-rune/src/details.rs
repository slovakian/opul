//! Live Download details in the owned right-hand sheet, including torrent files,
//! trackers, ratio, and Start/Stop seeding.
use crate::backend::DownloadAction;
use crate::components::{button, form_field, popover, sheet};
use crate::effects::horizontal_width;
use crate::model::State;
use crate::row::{BarMotion, BarView, CompletionPhase, description, row_view};
use crate::theme::{BODY, CAPTION, NAME, Theme};
use opul_core::{MachineDownload, MachineFormat, MachineSource, MachineWorkspace};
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
        body(state, workspace, download, theme, reduced),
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
    reduced: bool,
) -> El {
    let folder = workspace
        .folders
        .iter()
        .find(|folder| folder.id == download.folder_id);
    let percent = (download.progress_millionths / 10_000).min(100);
    let looking = state.rows.looking_for_peers(download, state.clock);
    let status = description(download, looking);
    let view = row_view(download, looking);
    let bar = view.bar.unwrap_or_else(|| BarView {
        value: (download.total_size > 0).then_some(percent as f32),
        motion: BarMotion::Still,
        label: format!("{percent}%"),
    });
    let filling = state.rows.completion(&download.id).phase == CompletionPhase::Filling;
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
                    text(&status)
                        .key("details-status")
                        .role("status")
                        .label(&status)
                        .font(CAPTION)
                        .color(theme.muted),
                )
                .child(horizontal_width(
                    "details-progress",
                    &bar,
                    filling,
                    reduced,
                    theme,
                    SHEET_WIDTH - 40.0,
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
    if download.capabilities.can_update_video_tools {
        content = content.child(
            row()
                .padding(20.0)
                .gap(8.0)
                .center_y()
                .child(
                    text("An update may fix this")
                        .key("details-tools-update-advice")
                        .font(CAPTION)
                        .color(theme.muted),
                )
                .child(button(
                    "details-update-tools",
                    "Update",
                    !state.busy(),
                    theme,
                    |s: &mut State, _| {
                        s.execute_tools(opul_core::video_tools::VideoToolsOperation::Update);
                    },
                )),
        );
    }
    if let Some(error) = &state.error {
        content = content.child(
            text(error)
                .key("details-command-error")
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
    if download.source == MachineSource::Torrent {
        if download.download_rate == 0 {
            metadata = metadata.child(detail_row(
                "Download speed",
                &format!("{}/s", bytes(download.download_rate)),
                theme,
            ));
        }
        metadata = metadata.child(detail_row(
            "Uploaded",
            &bytes(download.bytes_uploaded),
            theme,
        ));
        metadata = metadata.child(detail_row(
            "Upload speed",
            &format!("{}/s", bytes(download.upload_rate)),
            theme,
        ));
        metadata = metadata.child(detail_row(
            "Share ratio",
            &format!("{:.2}", download.seed_ratio),
            theme,
        ));
        metadata = metadata.child(keyed_detail_row(
            "details-peers",
            "Peers / seeds",
            &format!("{} / {}", download.peers, download.seeds),
            theme,
        ));
    }
    content = content.child(metadata);
    let mut actions = col().padding(20.0).gap(8.0);
    for (allowed, action, label, key) in sheet_actions(download) {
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
    content = content.child(actions);
    if download.source == MachineSource::Torrent {
        content = content.child(torrent_controls(state, download, theme));
        content = content.child(torrent_files(state, download, theme));
        content = content.child(torrent_trackers(state, download, theme));
    }
    content
}

fn sheet_actions(
    download: &MachineDownload,
) -> [(bool, DownloadAction, &'static str, &'static str); 7] {
    [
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
            download.capabilities.can_stop_seeding,
            DownloadAction::StopSeeding,
            "Stop seeding",
            "details-stop-seeding",
        ),
        (
            download.capabilities.can_start_seeding,
            DownloadAction::StartSeeding,
            "Start seeding",
            "details-start-seeding",
        ),
        (
            download.capabilities.can_remove,
            DownloadAction::Remove,
            "Remove from list",
            "details-remove",
        ),
    ]
}

fn torrent_controls(state: &State, download: &MachineDownload, theme: &Theme) -> El {
    let editable = download.capabilities.can_stop_seeding
        || download.capabilities.can_start_seeding
        || download.capabilities.can_pause
        || download.capabilities.can_resume;
    let mut section = col().padding(20.0).gap(8.0).child(
        text("Stop seeding at ratio")
            .key("details-ratio-label")
            .font(CAPTION)
            .color(theme.muted),
    );
    section = section.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(form_field(
                "details-ratio-limit",
                "Stop seeding at ratio",
                &state.seed_ratio,
                "Unlimited",
                editable && !state.busy(),
                theme,
                |s: &mut State| &mut s.seed_ratio,
                |s: &mut State, _| s.save_seed_ratio(),
            ))
            .child(button(
                "details-ratio-save",
                "Save",
                editable && !state.busy(),
                theme,
                |s: &mut State, _| s.save_seed_ratio(),
            )),
    );
    section = section.child(
        text("Leave empty to keep seeding.")
            .key("details-ratio-help")
            .font(CAPTION)
            .color(theme.muted),
    );
    if let Some(error) = &state.seed_ratio_error {
        section = section.child(
            text(error)
                .key("details-ratio-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    section
}

fn torrent_files(state: &State, download: &MachineDownload, theme: &Theme) -> El {
    let mut section = col().padding(20.0).gap(8.0);
    if download.files.is_empty() {
        return section.child(
            text("File information is not available yet.")
                .key("details-files")
                .font(CAPTION)
                .color(theme.muted),
        );
    }
    if download.files.len() == 1 {
        let file = &download.files[0];
        return section
            .child(
                text(&file.path)
                    .key("details-file-0")
                    .label(&file.path)
                    .font(BODY)
                    .color(theme.text)
                    .truncate(),
            )
            .child(
                text(bytes(file.size))
                    .key("details-file-0-size")
                    .font(CAPTION)
                    .color(theme.muted),
            );
    }
    let open = state.details_files_open;
    section = section.child(
        button(
            "details-files",
            &format!("{} files", download.files.len()),
            true,
            theme,
            |s: &mut State, _| s.toggle_details_files(),
        )
        .expanded(open),
    );
    if open {
        for file in &download.files {
            section = section.child(
                row()
                    .w_full()
                    .justify_between()
                    .gap(12.0)
                    .child(
                        text(&file.path)
                            .key(format!("details-file-{}", file.index))
                            .label(&file.path)
                            .font(BODY)
                            .color(theme.text)
                            .truncate(),
                    )
                    .child(
                        text(bytes(file.size))
                            .key(format!("details-file-{}-size", file.index))
                            .font(CAPTION)
                            .color(theme.muted),
                    ),
            );
        }
    }
    section
}

fn torrent_trackers(state: &State, download: &MachineDownload, theme: &Theme) -> El {
    let mut section = col().padding(20.0).gap(8.0);
    if download.trackers.is_empty() {
        return section.child(
            text("No tracker information yet.")
                .key("details-trackers")
                .font(CAPTION)
                .color(theme.muted),
        );
    }
    if download.trackers.len() == 1 {
        return section.child(tracker_button(download, &download.trackers[0], 0, theme));
    }
    let open = state.details_trackers_open;
    section = section.child(
        button(
            "details-trackers",
            &format!("{} trackers", download.trackers.len()),
            true,
            theme,
            |s: &mut State, _| s.toggle_details_trackers(),
        )
        .expanded(open),
    );
    if open {
        for (index, tracker) in download.trackers.iter().enumerate() {
            section = section.child(tracker_button(download, tracker, index, theme));
        }
    }
    section
}

fn tracker_button(download: &MachineDownload, tracker: &str, index: usize, theme: &Theme) -> El {
    let id = download.id.clone();
    let url = tracker.to_string();
    button(
        &format!("details-tracker-{index}"),
        tracker,
        true,
        theme,
        move |s: &mut State, tx| s.open_tracker(&id, &url, tx),
    )
    .w_full()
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
            download.capabilities.can_stop_seeding,
            DownloadAction::StopSeeding,
            "Stop seeding",
            "details-menu-stop-seeding",
        ),
        (
            download.capabilities.can_start_seeding,
            DownloadAction::StartSeeding,
            "Start seeding",
            "details-menu-start-seeding",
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
    keyed_detail_row(
        &format!("details-{}", label.to_lowercase().replace(' ', "-")),
        label,
        value,
        theme,
    )
}

fn keyed_detail_row(key: &str, label: &str, value: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .justify_between()
        .gap(16.0)
        .child(text(label).font(CAPTION).color(theme.muted))
        .child(text(value).key(key).font(BODY).color(theme.text).truncate())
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
    crate::intake::format_name(format)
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
