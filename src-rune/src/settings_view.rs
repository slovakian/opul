//! Settings dialog matching the current Appearance/Downloads/Torrents/Workspaces organization.
use crate::components::{button, field};
use crate::model::State;
use crate::preferences::{AggregateDestination, Startup};
use crate::settings::{Appearance, SettingsSection};
use crate::theme::{BODY, CAPTION, Look, NAME, Theme};
use rune::{El, ScrollSpec, col, row, text};

pub fn settings_dialog(state: &State, theme: &Theme, system_reduced_motion: bool) -> Option<El> {
    if !state.settings_open {
        return None;
    }
    let draft = state.settings_draft.as_ref()?;
    let mut sections = col()
        .key("settings-sections")
        .w(168.0)
        .gap(4.0)
        .padding(12.0);
    sections = sections.child(text("Settings").font(NAME).color(theme.text));
    for section in SettingsSection::all() {
        let selected = state.settings_section == section;
        sections = sections.child(
            button(
                section.key(),
                section.name(),
                true,
                theme,
                move |s: &mut State, _| s.settings_section = section,
            )
            .w_full()
            .fill(if selected {
                theme.control
            } else {
                theme.surface
            })
            .focus_selected(selected),
        );
    }
    let mut body = col()
        .key("settings-body")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .child(
            text(state.settings_section.name())
                .font(NAME)
                .color(theme.text),
        );
    body = match state.settings_section {
        SettingsSection::Appearance => {
            appearance_section(body, draft, theme, system_reduced_motion)
        }
        SettingsSection::Downloads => downloads_section(body, state, draft, theme),
        SettingsSection::Torrents => torrents_section(body, draft, theme),
        SettingsSection::Workspaces => workspaces_section(body, draft, theme),
        SettingsSection::Tools => body.child(
            text("Video-tool setup is completed by its own ticket.")
                .font(BODY)
                .color(theme.muted),
        ),
        SettingsSection::Updates => body.child(
            text("Signed app updates are completed by their own ticket.")
                .font(BODY)
                .color(theme.muted),
        ),
        SettingsSection::About => body
            .child(text("Opul").font(NAME).color(theme.text))
            .child(
                text("A quiet home for your downloads.")
                    .font(BODY)
                    .color(theme.muted),
            )
            .child(
                text(format!("Opul {}", env!("CARGO_PKG_VERSION")))
                    .font(CAPTION)
                    .color(theme.muted),
            ),
    };
    if let Some(error) = draft.error.as_ref().or(state.settings.error.as_ref()) {
        body = body.child(
            text(error)
                .key("settings-error")
                .role("alert")
                .font(CAPTION)
                .color(theme.danger),
        );
        body = body.child(button(
            "retry-settings",
            "Retry settings",
            !draft.saving,
            theme,
            |s: &mut State, _| {
                if s.settings_draft
                    .as_ref()
                    .is_some_and(|draft| draft.error.is_some())
                {
                    s.save_settings_draft();
                } else {
                    s.retry_settings();
                }
            },
        ));
    }
    let footer = if state.settings_section.immediate() {
        row().gap(8.0).child(button(
            "settings-done",
            "Done",
            true,
            theme,
            |s: &mut State, _| s.close_settings(),
        ))
    } else {
        row()
            .gap(8.0)
            .child(button(
                "settings-cancel",
                "Cancel",
                !draft.saving,
                theme,
                |s: &mut State, _| s.close_settings(),
            ))
            .child(button(
                "settings-save",
                if draft.saving {
                    "Saving…"
                } else {
                    "Save changes"
                },
                !draft.saving,
                theme,
                |s: &mut State, _| s.save_settings_draft(),
            ))
    };
    body = body.child(footer);
    Some(
        col()
            .key("settings-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .padding(16.0)
            .center()
            .child(
                row()
                    .key("settings-dialog")
                    .role("dialog")
                    .label("Settings")
                    .description("Customize Opul's appearance, downloads, and connections.")
                    .w_full()
                    .max_w(720.0)
                    .max_h(560.0)
                    .fill(theme.surface)
                    .radius(theme.look.radius())
                    .border(1.0, theme.border)
                    .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.18))
                    .modal(true, |s: &mut State| s.close_settings())
                    .child(sections)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .min_h(0.0)
                            .scroll(ScrollSpec {
                                stick_bottom: false,
                            })
                            .child(body),
                    ),
            ),
    )
}

fn appearance_section(
    mut body: El,
    draft: &crate::settings::SettingsDraft,
    theme: &Theme,
    system_reduced_motion: bool,
) -> El {
    body = body.child(
        text("Make yourself at home.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(text("Look").font(BODY).color(theme.text));
    body = body.child(
        row()
            .gap(8.0)
            .child(choice(
                "settings-look-soft-edge",
                "Soft Edge",
                draft.settings.look == Look::SoftEdge,
                theme,
                |s| set_draft_look(s, Look::SoftEdge),
            ))
            .child(choice(
                "settings-look-quiet-line",
                "Quiet Line",
                draft.settings.look == Look::QuietLine,
                theme,
                |s| set_draft_look(s, Look::QuietLine),
            ))
            .child(choice(
                "settings-look-inset-panel",
                "Inset Panel",
                draft.settings.look == Look::InsetPanel,
                theme,
                |s| set_draft_look(s, Look::InsetPanel),
            )),
    );
    body = body.child(text("Theme").font(BODY).color(theme.text));
    body = body.child(
        row()
            .gap(8.0)
            .child(choice(
                "settings-theme-system",
                "System",
                draft.settings.theme == Appearance::System,
                theme,
                |s| set_draft_theme(s, Appearance::System),
            ))
            .child(choice(
                "settings-theme-light",
                "Light",
                draft.settings.theme == Appearance::Light,
                theme,
                |s| set_draft_theme(s, Appearance::Light),
            ))
            .child(choice(
                "settings-theme-dark",
                "Dark",
                draft.settings.theme == Appearance::Dark,
                theme,
                |s| set_draft_theme(s, Appearance::Dark),
            )),
    );
    body = body.child(text("Download list style").font(BODY).color(theme.text));
    body = body.child(
        row()
            .gap(8.0)
            .child(choice(
                "settings-list-cards",
                "Cards",
                draft.settings.list_style == crate::library::ListStyle::Cards,
                theme,
                |s| set_draft_list_style(s, crate::library::ListStyle::Cards),
            ))
            .child(choice(
                "settings-list-minimal",
                "Minimal",
                draft.settings.list_style == crate::library::ListStyle::Minimal,
                theme,
                |s| set_draft_list_style(s, crate::library::ListStyle::Minimal),
            )),
    );
    body = body.child(
        text("Cards give each download its own outlined row. Minimal keeps rows flat until you hover or select them.")
            .font(CAPTION)
            .color(theme.muted),
    );
    let os_note = if system_reduced_motion {
        "The system currently requests reduced motion. Turning this off does not restore animation while that request remains."
    } else {
        "Effective reduced motion is this setting or the system request."
    };
    body = body.child(choice(
        "settings-reduce-motion",
        if draft.settings.reduced_motion {
            "Reduce motion: on"
        } else {
            "Reduce motion: off"
        },
        draft.settings.reduced_motion,
        theme,
        |s| {
            if let Some(draft) = &mut s.settings_draft {
                draft.settings.reduced_motion = !draft.settings.reduced_motion;
            }
        },
    ));
    body.child(text(os_note).font(CAPTION).color(theme.muted))
}

fn downloads_section(
    mut body: El,
    state: &State,
    draft: &crate::settings::SettingsDraft,
    theme: &Theme,
) -> El {
    body = body.child(
        text("Limits apply as soon as you save.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(
        text("Destination in aggregate views")
            .font(BODY)
            .color(theme.text),
    );
    let prompt = matches!(draft.destination, AggregateDestination::Prompt);
    body = body.child(
        row()
            .gap(8.0)
            .child(choice(
                "settings-destination-prompt",
                "Ask each time",
                prompt,
                theme,
                |s| {
                    if let Some(draft) = &mut s.settings_draft {
                        draft.destination = AggregateDestination::Prompt;
                        draft.destination_edited = true;
                    }
                },
            ))
            .child(choice(
                "settings-destination-workspace",
                "Use a default workspace",
                !prompt,
                theme,
                |s| {
                    let workspace_id = s
                        .snapshot
                        .as_ref()
                        .and_then(|snapshot| snapshot.workspaces.first())
                        .map(|workspace| workspace.id.clone());
                    if let (Some(draft), Some(workspace_id)) = (&mut s.settings_draft, workspace_id)
                    {
                        draft.destination = AggregateDestination::Workspace { workspace_id };
                        draft.destination_edited = true;
                    }
                },
            )),
    );
    body = body.child(
        text("Applies to All downloads, In progress, and Completed when you have multiple workspaces.")
            .font(CAPTION)
            .color(theme.muted),
    );
    if let AggregateDestination::Workspace { workspace_id } = &draft.destination
        && let Some(snapshot) = &state.snapshot
    {
        body = body.child(text("Default workspace").font(BODY).color(theme.text));
        let mut choices = row().gap(8.0);
        for workspace in &snapshot.workspaces {
            let id = workspace.id.clone();
            choices = choices.child(choice(
                &format!("settings-workspace-{}", workspace.id),
                &workspace.name,
                workspace.id == *workspace_id,
                theme,
                move |s| {
                    if let Some(draft) = &mut s.settings_draft {
                        draft.destination = AggregateDestination::Workspace {
                            workspace_id: id.clone(),
                        };
                        draft.destination_edited = true;
                    }
                },
            ));
        }
        body = body.child(choices);
    }
    body = body.child(
        text("Concurrent media downloads")
            .font(BODY)
            .color(theme.text),
    );
    let mut concurrent = row().gap(8.0);
    for value in [1_u32, 2, 3, 4, 5, 8] {
        concurrent = concurrent.child(choice(
            &format!("settings-concurrent-{value}"),
            &format!("{value} at a time"),
            draft.settings.concurrent_downloads == value,
            theme,
            move |s| {
                if let Some(draft) = &mut s.settings_draft {
                    draft.settings.concurrent_downloads = value;
                }
            },
        ));
    }
    body = body.child(concurrent);
    body = body.child(
        text("Applies to video pages and direct file downloads.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = number_field(
        body,
        "setting-max-download",
        "Max download speed (KB/s, 0 for unlimited)",
        &draft.download_kbps,
        theme,
        |s| {
            &mut s
                .settings_draft
                .as_mut()
                .expect("settings draft")
                .download_kbps
        },
    );
    number_field(
        body,
        "setting-max-upload",
        "Max upload speed (KB/s, 0 for unlimited)",
        &draft.upload_kbps,
        theme,
        |s| {
            &mut s
                .settings_draft
                .as_mut()
                .expect("settings draft")
                .upload_kbps
        },
    )
}

fn torrents_section(mut body: El, draft: &crate::settings::SettingsDraft, theme: &Theme) -> El {
    body = body.child(
        text("Connection changes take effect when you restart Opul.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(choice(
        "settings-dht",
        if draft.settings.enable_dht {
            "Peer discovery: on"
        } else {
            "Peer discovery: off"
        },
        draft.settings.enable_dht,
        theme,
        |s| {
            if let Some(draft) = &mut s.settings_draft {
                draft.settings.enable_dht = !draft.settings.enable_dht;
            }
        },
    ));
    body = body.child(
        text("Find peers using the DHT network.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(choice(
        "settings-random-port",
        if draft.settings.randomize_port {
            "Randomize listen port: on"
        } else {
            "Randomize listen port: off"
        },
        draft.settings.randomize_port,
        theme,
        |s| {
            if let Some(draft) = &mut s.settings_draft {
                draft.settings.randomize_port = !draft.settings.randomize_port;
            }
        },
    ));
    if !draft.settings.randomize_port {
        body = number_field(
            body,
            "setting-listen-port",
            "Listen port",
            &draft.listen_port,
            theme,
            |s| {
                &mut s
                    .settings_draft
                    .as_mut()
                    .expect("settings draft")
                    .listen_port
            },
        );
    }
    number_field(
        body,
        "setting-max-connections",
        "Maximum connections",
        &draft.max_connections,
        theme,
        |s| {
            &mut s
                .settings_draft
                .as_mut()
                .expect("settings draft")
                .max_connections
        },
    )
}

fn workspaces_section(mut body: El, draft: &crate::settings::SettingsDraft, theme: &Theme) -> El {
    body = body.child(
        text("Choose how saved-folder branches appear when Opul starts.")
            .font(CAPTION)
            .color(theme.muted),
    );
    body = body.child(
        text("Saved folders on startup")
            .font(BODY)
            .color(theme.text),
    );
    body = body.child(
        row()
            .gap(8.0)
            .child(choice(
                "settings-startup-remember",
                "Remember previous state",
                draft.startup == Startup::Remember,
                theme,
                |s| {
                    if let Some(draft) = &mut s.settings_draft {
                        draft.startup = Startup::Remember;
                        draft.startup_edited = true;
                    }
                },
            ))
            .child(choice(
                "settings-startup-collapsed",
                "Start collapsed",
                draft.startup == Startup::Collapsed,
                theme,
                |s| {
                    if let Some(draft) = &mut s.settings_draft {
                        draft.startup = Startup::Collapsed;
                        draft.startup_edited = true;
                    }
                },
            )),
    );
    body.child(
        text("This setting applies the next time Opul launches. You can still expand and collapse folders during this session.")
            .font(CAPTION)
            .color(theme.muted),
    )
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

fn number_field(
    body: El,
    key: &str,
    label: &str,
    edit: &rune::TextEdit,
    theme: &Theme,
    access: impl for<'a> Fn(&'a mut State) -> &'a mut rune::TextEdit + 'static,
) -> El {
    body.child(text(label).font(CAPTION).color(theme.muted))
        .child(
            field(key, label, "0", edit, true, theme)
                .w_full()
                .on_edit(access),
        )
}

fn set_draft_look(state: &mut State, look: Look) {
    if let Some(draft) = &mut state.settings_draft {
        draft.settings.look = look;
    }
}

fn set_draft_theme(state: &mut State, theme: Appearance) {
    if let Some(draft) = &mut state.settings_draft {
        draft.settings.theme = theme;
    }
}

fn set_draft_list_style(state: &mut State, list_style: crate::library::ListStyle) {
    if let Some(draft) = &mut state.settings_draft {
        draft.settings.list_style = list_style;
    }
}
