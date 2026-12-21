use crate::components::{button, input};
use crate::model::State;
use crate::theme::{BODY, CAPTION, Theme};
use opul_core::MachineSessionState;
use rune::{Cx, El, ScrollSpec, col, row, text};

pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let reduced = state.reduced_motion || cx.system_reduced_motion();
    cx.reduced_motion(reduced);
    let theme = Theme::new(state.appearance.dark(cx.env().system_dark), state.look);
    cx.foreground(theme.text);
    cx.focus_ring(2.0, 2.0, theme.focus);
    let busy = state.busy();
    let draft_enabled = !state.quitting
        && state.pending_idle()
        && state.snapshot.is_some()
        && state.startup_error.is_none();
    let narrow = cx
        .layout_with("app", |rect| rect[2] < 820.0)
        .unwrap_or(false);
    let mut content = col()
        .key("library")
        .grow(1.0)
        .min_w(0.0)
        .padding(if narrow { 16.0 } else { 32.0 })
        .gap(16.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .children(narrow.then(|| {
                    button(
                        "open-navigation",
                        "Library",
                        true,
                        &theme,
                        |s: &mut State, _| s.navigation_open = true,
                    )
                }))
                .children(state.workspace().map(|workspace| {
                    crate::appearance::workspace_artwork_keyed(
                        &format!("heading-artwork-{}", workspace.id),
                        workspace,
                        &theme,
                    )
                }))
                .child(
                    text(state.breadcrumb())
                        .key("breadcrumb")
                        .label(state.breadcrumb())
                        .font(rune::TextStyle::new(22.0, 500.0))
                        .color(theme.text)
                        .truncate(),
                )
                .child(
                    text(format!("{} Downloads", state.visible_count()))
                        .key("visible-count")
                        .font(CAPTION)
                        .color(theme.muted),
                ),
        )
        .child(crate::library_view::toolbar(state, &theme, narrow))
        .child(crate::dialogs::destination_control(state, &theme))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(input(&state.url, draft_enabled, &theme))
                .child(button(
                    "intake-options",
                    "Download options",
                    draft_enabled,
                    &theme,
                    |s: &mut State, _| {
                        s.library_menu = None;
                        s.overlay = Some(crate::model::Overlay::DownloadOptions);
                    },
                ))
                .child(button(
                    "submit-download",
                    "Download",
                    !busy && state.snapshot.is_some() && !state.url.text.trim().is_empty(),
                    &theme,
                    |s: &mut State, _| s.submit(),
                )),
        );
    if let crate::navigation::Location::Folder(workspace_id, _) = &state.location {
        let workspace_id = workspace_id.clone();
        content = content.child(button(
            "breadcrumb-workspace",
            "Workspace",
            true,
            &theme,
            move |s: &mut State, _| {
                s.navigate(crate::navigation::Location::Workspace(workspace_id.clone()))
            },
        ));
    }
    if state.loading() {
        content = content.child(
            text("Opening library…")
                .key("library-loading")
                .label("Loading downloads")
                .role("status")
                .font(BODY)
                .color(theme.muted),
        );
    }
    if let Some(error) = &state.startup_error {
        content = content
            .child(
                text("Couldn't open your library")
                    .key("startup-failure")
                    .role("alert")
                    .font(BODY)
                    .color(theme.danger),
            )
            .child(
                text(error)
                    .key("startup-error")
                    .font(CAPTION)
                    .color(theme.danger),
            )
            .child(button(
                "retry-startup",
                "Try again",
                !state.quitting,
                &theme,
                |s: &mut State, _| s.retry_startup(),
            ));
    }
    if let Some(error) = &state.error {
        content = content.child(
            text(error)
                .key("command-error")
                .role("alert")
                .font(BODY)
                .color(theme.danger),
        );
        if state.can_retry_command() {
            content = content.child(button(
                "retry-command",
                "Retry command",
                !state.quitting && state.pending_idle(),
                &theme,
                |s: &mut State, _| s.retry_command(),
            ));
        }
    }
    if let Some(error) = &state.destination_error {
        content = content
            .child(
                text(error)
                    .key("destination-error")
                    .role("alert")
                    .font(BODY)
                    .color(theme.danger),
            )
            .child(button(
                "retry-destination-preferences",
                "Retry destination preferences",
                !state.quitting,
                &theme,
                |s: &mut State, _| s.retry_destination_preferences(),
            ));
    }
    if let Some(snapshot) = &state.snapshot {
        content = content.child(
            text(match snapshot.session {
                MachineSessionState::Booting => "Opening library…",
                MachineSessionState::Reconciling => "Restoring downloads…",
                MachineSessionState::Running => "Ready",
                MachineSessionState::Quiescing => "Stopping downloads…",
                MachineSessionState::Stopped => "Downloads stopped",
                MachineSessionState::RecoveryRequired => "Your library needs attention",
                MachineSessionState::ReadOnly => "Library is read-only",
            })
            .key("session-status")
            .role("status")
            .font(CAPTION)
            .color(theme.muted),
        );
        if snapshot.session == MachineSessionState::RecoveryRequired
            || snapshot.session == MachineSessionState::ReadOnly
        {
            let notices = if snapshot.recovery_notices.is_empty() {
                format!("Engine status: {:?}", snapshot.session)
            } else {
                snapshot.recovery_notices.join(" ")
            };
            content = content.child(
                col()
                    .key("recovery-alert")
                    .gap(8.0)
                    .child(
                        text("Your library needs attention")
                            .key("recovery-title")
                            .role("alert")
                            .font(BODY)
                            .color(theme.danger),
                    )
                    .child(
                        text(notices)
                            .key("recovery-notice")
                            .font(CAPTION)
                            .color(theme.muted),
                    ),
            );
        } else {
            for notice in &snapshot.recovery_notices {
                content = content.child(text(notice).font(CAPTION).color(theme.muted));
            }
        }
        if snapshot.session == MachineSessionState::RecoveryRequired {
            content = content.child(button(
                "acknowledge-recovery",
                "Acknowledge recovery",
                !state.quitting && state.pending_idle(),
                &theme,
                |s: &mut State, _| s.recover(),
            ));
        }
    }
    if let Some(error) = &state.views.error {
        content = content
            .child(
                text(error)
                    .key("display-error")
                    .role("alert")
                    .font(CAPTION)
                    .color(theme.danger),
            )
            .child(button(
                "retry-display",
                "Retry display preferences",
                true,
                &theme,
                |s: &mut State, _| s.retry_views(),
            ));
    }
    let downloads = if let Some(snapshot) = &state.snapshot {
        crate::library_view::downloads(state, snapshot, &theme, busy, narrow, reduced, cx)
    } else {
        col().key("downloads").w_full()
    };
    content = content.child(
        col()
            .key("library-scroll")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(downloads),
    );
    content = content.child(
        row()
            .w_full()
            .gap(8.0)
            .child(button(
                "look",
                state.look.name(),
                true,
                &theme,
                |s: &mut State, _| s.cycle_look(),
            ))
            .child(button(
                "reduced-motion",
                if state.reduced_motion {
                    "Reduced motion: on"
                } else {
                    "Reduced motion: off"
                },
                true,
                &theme,
                |s: &mut State, _| s.toggle_reduced_motion(),
            )),
    );
    if !state.settings_open
        && let Some(error) = &state.settings.error
    {
        content = content
            .child(
                text(error)
                    .key("settings-load-error")
                    .role("alert")
                    .font(CAPTION)
                    .color(theme.danger),
            )
            .child(button(
                "retry-settings",
                "Retry settings",
                true,
                &theme,
                |s: &mut State, _| s.retry_settings(),
            ));
    }
    let mut app = row().key("app").w_full().h_full().fill(theme.page);
    if !narrow {
        app = app.child(crate::sidebar::sidebar(state, &theme));
    }
    app = app.child(content);
    if narrow && state.navigation_open {
        app = app.child(
            rune::col()
                .key("navigation-sheet")
                .role("dialog")
                .label("Library navigation")
                .absolute(0.0, 0.0)
                .w(260.0)
                .h_full()
                .fill(theme.surface)
                .focus_return("open-navigation")
                .modal(true, |s: &mut State| {
                    s.navigation_open = false;
                    s.overlay = None;
                })
                .child(button(
                    "close-navigation",
                    "Close navigation",
                    true,
                    &theme,
                    |s: &mut State, _| s.navigation_open = false,
                ))
                .child(crate::sidebar::sidebar(state, &theme).grow(1.0).min_h(0.0)),
        );
    }
    if (!narrow || state.navigation_open)
        && let Some(menu) = crate::sidebar::workspace_menu(state, &theme)
    {
        app = app.child(menu);
    }
    if (!narrow || state.navigation_open)
        && let Some(menu) = crate::sidebar::folder_menu(state, &theme)
    {
        app = app.child(menu);
    }
    if let Some(menu) = crate::library_view::library_menu(state, &theme, narrow) {
        app = app.child(menu);
    }
    for layer in crate::dialogs::overlays(state, &theme) {
        app = app.child(layer);
    }
    if let Some(dialog) =
        crate::settings_view::settings_dialog(state, &theme, cx.system_reduced_motion())
    {
        app = app.child(dialog);
    }
    if let Some(picker) = crate::picker::picker_overlay(state, &theme) {
        app = app.child(picker);
    }
    if let Some(notice) = crate::updates_view::notice(state, &theme) {
        app = app.child(notice);
    }
    if let Some(notice) = crate::tools_view::tools_update_notice(state, &theme) {
        app = app.child(notice);
    }
    if let Some(dialog) = crate::updates_view::restart_dialog(state, &theme) {
        app = app.child(dialog);
    }
    if let Some(dialog) = crate::tools_view::consent_dialog(state, &theme) {
        app = app.child(dialog);
    }
    if let Some(dialog) = crate::tools_view::setup_dialog(state, &theme, reduced) {
        app = app.child(dialog);
    }
    if let Some(dialog) = crate::tools_view::removal_dialog(state, &theme) {
        app = app.child(dialog);
    }
    let mut application = rune::el().key("application").w_full().h_full().child(app);
    if state.selected_download.is_some() && !reduced {
        application = application.blur(3.0);
    }
    let mut root = rune::el().key("root").w_full().h_full().child(application);
    if let Some((scrim, sheet)) = crate::details::overlay(state, &theme, reduced) {
        root = root.child(scrim).child(sheet);
    }
    root
}
