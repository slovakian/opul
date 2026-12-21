//! First-launch Setup, consent, and Settings Tools composed from owned primitives.
use crate::components::{button, checkbox, dialog};
use crate::effects;
use crate::model::State;
use crate::row::{BarMotion, BarView};
use crate::theme::{BODY, CAPTION, NAME, Theme};
use crate::tools::{
    checked_ago, component_name, download_size, failure_hint, failure_summary, failure_title,
    relying_download_count, setup_fraction, state_name, step_label,
};
use opul_core::video_tools::{
    SetupStep, StepStatus, UpdateFlag, VideoToolsSnapshot, VideoToolsState,
};
use rune::{El, col, row, text};

pub fn setup_dialog(state: &State, theme: &Theme, reduced: bool) -> Option<El> {
    if !state.setup_open {
        return None;
    }
    let snapshot = state.video_tools.as_ref();
    let tools_state = snapshot.map(|snapshot| &snapshot.state);
    let phase_ready = matches!(tools_state, Some(VideoToolsState::Ready { .. }));
    let title = if phase_ready {
        "Video tools are ready"
    } else {
        "Set Up Video Tools"
    };
    let description = match tools_state {
        Some(VideoToolsState::SettingUp { .. }) => "Setup keeps going while you use Opul.",
        Some(VideoToolsState::Ready { .. }) => "Opul can now download from video pages.",
        Some(VideoToolsState::NotWorking { .. }) => {
            "Setup couldn't finish. Files and torrents still work."
        }
        _ => "Files and torrents work right away. Video tools add downloads from video pages.",
    };
    let mut body = col()
        .key("video-setup-dialog")
        .role("dialog")
        .label(title)
        .description(description)
        .w_full()
        .h_full()
        .padding(32.0)
        .gap(16.0)
        .center()
        .fill(theme.page)
        .modal(true, |s: &mut State| s.close_setup())
        .child(text(title).font(NAME).color(theme.text))
        .child(text(description).font(BODY).color(theme.muted));
    if let Some(snapshot) = snapshot {
        body = setup_body(body, state, snapshot, theme, reduced);
    } else {
        body = body.child(
            text("Loading video tools…")
                .key("video-setup-loading")
                .role("status")
                .font(CAPTION)
                .color(theme.muted),
        );
    }
    if let Some(error) = &state.tools_error {
        body = body.child(
            text(error)
                .key("video-setup-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    Some(
        col()
            .key("video-setup-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .child(body),
    )
}

fn setup_body(
    mut body: El,
    state: &State,
    snapshot: &VideoToolsSnapshot,
    theme: &Theme,
    reduced: bool,
) -> El {
    match &snapshot.state {
        VideoToolsState::SettingUp { steps } => {
            body = body.child(progress_steps("setup", steps, theme, false, reduced));
            body = body.child(button(
                "setup-continue",
                "Continue to Opul",
                true,
                theme,
                |s: &mut State, _| s.close_setup(),
            ));
        }
        VideoToolsState::Ready { .. } => {
            body = body.child(progress_steps(
                "setup",
                &[
                    SetupStep {
                        component: opul_core::video_tools::Component::Python,
                        status: StepStatus::Done,
                        downloaded_bytes: 0,
                        total_bytes: None,
                    },
                    SetupStep {
                        component: opul_core::video_tools::Component::YtDlp,
                        status: StepStatus::Done,
                        downloaded_bytes: 0,
                        total_bytes: None,
                    },
                ],
                theme,
                false,
                reduced,
            ));
            body = body.child(button(
                "setup-continue",
                "Continue to Opul",
                true,
                theme,
                |s: &mut State, _| s.close_setup(),
            ));
        }
        VideoToolsState::NotWorking { reason, details } => {
            body = body.child(
                text(failure_summary(*reason))
                    .key("setup-failure")
                    .role("alert")
                    .font(BODY)
                    .color(theme.danger),
            );
            body = body.child(text(details).font(CAPTION).color(theme.muted));
            body = offer_actions(body, snapshot, theme, true);
        }
        VideoToolsState::TurnedOff | VideoToolsState::NotSetUp => {
            body = body.child(
                text("Included: Direct files and Torrents")
                    .font(CAPTION)
                    .color(theme.muted),
            );
            body = body.child(
                text("With video tools: Videos and playlists, Audio from videos")
                    .font(CAPTION)
                    .color(theme.muted),
            );
            body = offer_actions(body, snapshot, theme, false);
        }
    }
    if !matches!(
        snapshot.state,
        VideoToolsState::TurnedOff
            | VideoToolsState::SettingUp { .. }
            | VideoToolsState::Ready { .. }
    ) {
        body = body.child(button(
            "setup-never",
            "Don't show this again",
            !state.tools_busy,
            theme,
            |s: &mut State, _| s.decline_setup(true),
        ));
    }
    body
}

fn offer_actions(mut body: El, snapshot: &VideoToolsSnapshot, theme: &Theme, retry: bool) -> El {
    if !retry {
        body = body.child(checkbox(
            "setup-keep-up-to-date",
            "Keep video tools up to date",
            snapshot.keep_up_to_date,
            true,
            theme,
            |s: &mut State, _| {
                if let Some(snapshot) = &s.video_tools {
                    s.execute_tools(
                        opul_core::video_tools::VideoToolsOperation::SetKeepUpToDate {
                            enabled: !snapshot.keep_up_to_date,
                        },
                    );
                }
            },
        ));
    }
    let label = if retry {
        "Try again".to_string()
    } else {
        format!(
            "Download video tools ({})",
            download_size(snapshot.published_size)
        )
    };
    body = body.child(button(
        "setup-download",
        &label,
        true,
        theme,
        move |s: &mut State, _| {
            s.execute_tools(if retry {
                opul_core::video_tools::VideoToolsOperation::Retry
            } else {
                opul_core::video_tools::VideoToolsOperation::SetUp
            });
        },
    ));
    body.child(button(
        "setup-not-now",
        "Not now",
        true,
        theme,
        |s: &mut State, _| s.close_setup(),
    ))
}

pub fn consent_dialog(state: &State, theme: &Theme) -> Option<El> {
    if !state.consent_open {
        return None;
    }
    let size = download_size(state.video_tools.as_ref().and_then(|s| s.published_size));
    let description = format!(
        "Download video tools ({size}). Your download will wait while they finish setting up."
    );
    let mut body = vec![checkbox(
        "consent-never",
        "Don't show this again",
        state.consent_turn_off,
        !state.tools_busy,
        theme,
        |s: &mut State, _| s.consent_turn_off = !s.consent_turn_off,
    )];
    if let Some(error) = &state.tools_error {
        body.push(
            text(error)
                .key("consent-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    body.push(
        row()
            .gap(8.0)
            .child(button(
                "consent-not-now",
                "Not now",
                !state.tools_busy,
                theme,
                |s: &mut State, _| s.decline_consent(),
            ))
            .child(button(
                "consent-download",
                "Download",
                !state.tools_busy && !state.consent_turn_off,
                theme,
                |s: &mut State, _| s.accept_consent(),
            )),
    );
    Some(dialog(
        "video-consent-dialog",
        "Video downloads need video tools",
        &description,
        theme,
        body,
        |s: &mut State| s.decline_consent(),
    ))
}

pub fn tools_section(state: &State, theme: &Theme, reduced: bool) -> El {
    let mut body = col().key("settings-tools-body").gap(12.0);
    body = body.child(
        text("Ships inside Opul. Torrents and direct files need nothing else.")
            .font(CAPTION)
            .color(theme.muted),
    );
    let ffmpeg = state
        .built_in_tools
        .as_ref()
        .and_then(|tools| tools.ffmpeg.as_deref())
        .unwrap_or("Unavailable");
    let ffprobe = state
        .built_in_tools
        .as_ref()
        .and_then(|tools| tools.ffprobe.as_deref())
        .unwrap_or("unavailable");
    body = body.child(
        text(format!("FFmpeg {ffmpeg} · ffprobe {ffprobe}"))
            .key("settings-built-in-tools")
            .font(BODY)
            .color(theme.text),
    );
    let Some(snapshot) = &state.video_tools else {
        return body.child(
            text("Loading tools…")
                .key("settings-tools-loading")
                .role("status")
                .font(CAPTION)
                .color(theme.muted),
        );
    };
    body = body.child(
        row()
            .gap(8.0)
            .child(text("Video tools").font(BODY).color(theme.text))
            .child(
                text(state_name(&snapshot.state))
                    .key("settings-tools-state")
                    .role("status")
                    .label(state_name(&snapshot.state))
                    .font(CAPTION)
                    .color(theme.muted),
            ),
    );
    if !matches!(
        snapshot.state,
        VideoToolsState::Ready { .. } | VideoToolsState::NotWorking { .. }
    ) {
        body = body.child(button(
            "settings-open-setup",
            "Set Up Video Tools…",
            true,
            theme,
            |s: &mut State, _| s.open_setup(),
        ));
    }
    body = match &snapshot.state {
        VideoToolsState::SettingUp { steps } => {
            let mut next = body.child(progress_steps("settings", steps, theme, true, reduced));
            next = next.child(button(
                "settings-cancel-setup",
                "Cancel setup",
                !state.tools_busy,
                theme,
                |s: &mut State, _| {
                    s.execute_tools(opul_core::video_tools::VideoToolsOperation::CancelSetup);
                },
            ));
            next
        }
        VideoToolsState::Ready {
            installed,
            last_checked,
            update_flag,
        } => {
            let versions = match last_checked {
                Some(checked) => format!(
                    "Python {} · runtime {} · yt-dlp {} · {}",
                    installed.python_version,
                    installed.runtime,
                    installed.yt_dlp,
                    checked_ago(*checked)
                ),
                None => format!(
                    "Python {} · runtime {} · yt-dlp {}",
                    installed.python_version, installed.runtime, installed.yt_dlp
                ),
            };
            let mut next = body.child(text(versions).font(CAPTION).color(theme.muted));
            next = next.child(
                text(update_label(update_flag))
                    .key("settings-tools-update")
                    .role("status")
                    .label(update_label(update_flag))
                    .font(CAPTION)
                    .color(theme.muted),
            );
            if let UpdateFlag::Updating { progress, .. } = update_flag {
                next = next.child(effects::horizontal_width(
                    "settings-update-progress",
                    &BarView {
                        value: Some(f32::from(*progress)),
                        motion: BarMotion::Sheen,
                        label: update_label(update_flag),
                    },
                    false,
                    reduced,
                    theme,
                    220.0,
                ));
            }
            let updating = matches!(update_flag, UpdateFlag::Updating { .. });
            next = next.child(button(
                "settings-check-updates",
                "Check for updates",
                !state.tools_busy && !updating,
                theme,
                |s: &mut State, _| {
                    s.execute_tools(opul_core::video_tools::VideoToolsOperation::CheckForUpdates);
                },
            ));
            if snapshot.update_available {
                next = next.child(button(
                    "settings-update-tools",
                    "Update",
                    !state.tools_busy,
                    theme,
                    |s: &mut State, _| {
                        s.execute_tools(opul_core::video_tools::VideoToolsOperation::Update);
                    },
                ));
            }
            next
        }
        VideoToolsState::NotWorking { reason, details } => {
            let mut next = body
                .child(
                    text(failure_title(*reason))
                        .key("settings-tools-failure")
                        .role("alert")
                        .font(BODY)
                        .color(theme.danger),
                )
                .child(button(
                    "settings-tools-details",
                    if state.tools_details_open {
                        "Hide details"
                    } else {
                        "Details"
                    },
                    true,
                    theme,
                    |s: &mut State, _| {
                        s.tools_details_open = !s.tools_details_open;
                        s.copied_tools_details = false;
                    },
                ));
            if state.tools_details_open {
                next = next
                    .child(text(failure_hint(*reason)).font(CAPTION).color(theme.muted))
                    .child(
                        text(details)
                            .key("settings-tools-details-text")
                            .font(CAPTION)
                            .color(theme.muted),
                    )
                    .child(button(
                        "settings-copy-tools-details",
                        if state.copied_tools_details {
                            "Copied"
                        } else {
                            "Copy details"
                        },
                        true,
                        theme,
                        |s: &mut State, _| s.copy_tools_details(),
                    ));
            }
            next.child(button(
                "settings-retry-tools",
                "Try again",
                !state.tools_busy,
                theme,
                |s: &mut State, _| {
                    s.execute_tools(opul_core::video_tools::VideoToolsOperation::Retry);
                },
            ))
        }
        VideoToolsState::TurnedOff => body
            .child(
                text("Video tools are turned off. Opul won't offer them.")
                    .font(CAPTION)
                    .color(theme.muted),
            )
            .child(download_button(snapshot, state, theme)),
        VideoToolsState::NotSetUp => body
            .child(button(
                "settings-dont-offer",
                "Don't offer again",
                !state.tools_busy,
                theme,
                |s: &mut State, _| {
                    s.execute_tools(opul_core::video_tools::VideoToolsOperation::TurnOff);
                },
            ))
            .child(download_button(snapshot, state, theme)),
    };
    body = body.child(checkbox(
        "settings-keep-up-to-date",
        "Keep up to date",
        snapshot.keep_up_to_date,
        !state.tools_busy,
        theme,
        |s: &mut State, _| {
            if let Some(snapshot) = &s.video_tools {
                s.execute_tools(
                    opul_core::video_tools::VideoToolsOperation::SetKeepUpToDate {
                        enabled: !snapshot.keep_up_to_date,
                    },
                );
            }
        },
    ));
    if snapshot.nightly_available {
        body = body.child(checkbox(
            "settings-nightly-tools",
            "Nightly yt-dlp",
            snapshot.use_nightly,
            !state.tools_busy,
            theme,
            |s: &mut State, _| {
                if let Some(snapshot) = &s.video_tools {
                    s.execute_tools(opul_core::video_tools::VideoToolsOperation::SetUseNightly {
                        enabled: !snapshot.use_nightly,
                    });
                }
            },
        ));
    }
    if matches!(
        snapshot.state,
        VideoToolsState::Ready { .. } | VideoToolsState::NotWorking { .. }
    ) {
        body = body.child(button(
            "settings-remove-tools",
            "Remove…",
            !state.tools_busy,
            theme,
            |s: &mut State, _| s.open_removal(),
        ));
    }
    if let Some(error) = &state.tools_error {
        body = body.child(
            text(error)
                .key("settings-tools-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    body.child(
        text("Powered by yt-dlp. Direct files and torrents stay usable in every tools state.")
            .font(CAPTION)
            .color(theme.muted),
    )
}

fn download_button(snapshot: &VideoToolsSnapshot, state: &State, theme: &Theme) -> El {
    button(
        "settings-download-tools",
        &format!("Download {}", download_size(snapshot.published_size)),
        !state.tools_busy,
        theme,
        |s: &mut State, _| {
            s.execute_tools(opul_core::video_tools::VideoToolsOperation::SetUp);
        },
    )
}

fn progress_steps(
    prefix: &str,
    steps: &[SetupStep],
    theme: &Theme,
    compact: bool,
    reduced: bool,
) -> El {
    let mut list = col().key(format!("{prefix}-steps")).gap(8.0);
    for step in steps {
        let name = component_name(step.component);
        let label = format!("{name}: {}", step_label(step.status));
        let value = if step.status == StepStatus::Done {
            Some(100.0)
        } else {
            step.total_bytes
                .filter(|total| *total > 0)
                .map(|total| (step.downloaded_bytes as f32 / total as f32) * 100.0)
        };
        list = list.child(
            col()
                .gap(4.0)
                .child(text(&label).font(CAPTION).color(theme.text))
                .child(effects::horizontal_width(
                    &format!("{prefix}-progress-{}", name.to_ascii_lowercase()),
                    &BarView {
                        value,
                        motion: if matches!(
                            step.status,
                            StepStatus::Downloading
                                | StepStatus::Verifying
                                | StepStatus::Installing
                        ) {
                            BarMotion::Sheen
                        } else {
                            BarMotion::Still
                        },
                        label: label.clone(),
                    },
                    false,
                    reduced,
                    theme,
                    if compact { 220.0 } else { 280.0 },
                )),
        );
    }
    let overall = setup_fraction(steps);
    list.child(
        text(format!("{}%", (overall * 100.0).floor() as i32))
            .key(format!("{prefix}-progress-label"))
            .role("status")
            .font(CAPTION)
            .color(theme.muted),
    )
}

pub fn removal_dialog(state: &State, theme: &Theme) -> Option<El> {
    if !state.removal_open {
        return None;
    }
    let count = relying_download_count(state);
    let progress = if count == 0 {
        String::new()
    } else if count == 1 {
        "1 video download is in progress. Removing the video tools stops them. ".into()
    } else {
        format!("{count} video downloads are in progress. Removing the video tools stops them. ")
    };
    let description = format!("{progress}Partial downloads and finished files are kept.");
    let mut body = vec![checkbox(
        "tools-remove-turn-off",
        "Don't offer video tools again",
        state.removal_turn_off,
        !state.tools_busy,
        theme,
        |s: &mut State, _| s.removal_turn_off = !s.removal_turn_off,
    )];
    if let Some(error) = &state.tools_error {
        body.push(
            text(error)
                .key("tools-remove-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
    }
    body.push(
        row()
            .gap(8.0)
            .child(button(
                "tools-remove-cancel",
                "Cancel",
                !state.tools_busy,
                theme,
                |s: &mut State, _| s.cancel_removal(),
            ))
            .child(button(
                "tools-remove-confirm",
                "Remove",
                !state.tools_busy,
                theme,
                |s: &mut State, _| s.confirm_removal(),
            )),
    );
    Some(dialog(
        "tools-remove-dialog",
        "Remove video tools?",
        &description,
        theme,
        body,
        |s: &mut State| s.cancel_removal(),
    ))
}

pub fn tools_update_notice(state: &State, theme: &Theme) -> Option<El> {
    let version = state.tools_update_notice.as_ref()?;
    let title = "Video tools update available";
    Some(
        col()
            .key("tools-update-notice")
            .role("status")
            .label(title)
            .absolute(16.0, 72.0)
            .padding(12.0)
            .gap(8.0)
            .fill(theme.surface)
            .border(1.0, theme.border)
            .radius(theme.look.radius())
            .child(text(title).font(BODY).color(theme.text))
            .child(
                text(format!("{version} is available."))
                    .font(CAPTION)
                    .color(theme.muted),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(button(
                        "tools-update-notice-update",
                        "Update",
                        !state.tools_busy,
                        theme,
                        |s: &mut State, _| s.activate_tools_update_notice(),
                    ))
                    .child(button(
                        "tools-update-notice-dismiss",
                        "Not now",
                        true,
                        theme,
                        |s: &mut State, _| s.dismiss_tools_update_notice(),
                    )),
            ),
    )
}

fn update_label(flag: &UpdateFlag) -> String {
    match flag {
        UpdateFlag::None => "Up to date".into(),
        UpdateFlag::Available { version } => format!("{version} is available."),
        UpdateFlag::Updating { version, progress } => {
            format!("Updating to {version}… {progress}%")
        }
        UpdateFlag::Failed { version } => format!("Couldn't update to {version}"),
        UpdateFlag::WaitingForRuntime { version } => {
            format!("{version} needs a newer runtime")
        }
    }
}
