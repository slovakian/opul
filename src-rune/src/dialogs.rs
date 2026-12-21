use crate::components::{button, checkbox, dialog, form_field, popover};
use crate::destination::{self, folder_name};
use crate::intake::{DownloadMode, DownloadType};
use crate::model::{Overlay, State};
use crate::theme::{BODY, CAPTION, Theme};
use rune::{El, col, row, text};

pub fn overlays(state: &State, theme: &Theme) -> Vec<El> {
    let mut layers = Vec::new();
    if matches!(state.overlay, Some(Overlay::Destination)) {
        layers.push(destination_picker(state, theme));
    }
    if matches!(state.overlay, Some(Overlay::DownloadOptions)) {
        layers.push(download_options(state, theme));
    }
    if state.uncertain.is_some() {
        layers.push(download_type_dialog(state, theme));
    }
    if let Some(form) = &state.workspace_form {
        layers.push(workspace_dialog(state, form, theme));
    }
    if state.delete_workspace.is_some() && state.workspace_form.is_none() {
        layers.push(delete_dialog(state, theme));
    }
    if state.destination_confirm.is_some() {
        layers.push(destination_dialog(state, theme));
        if matches!(state.overlay, Some(Overlay::ConfirmWorkspace)) {
            layers.push(confirm_workspace_menu(state, theme));
        }
        if matches!(state.overlay, Some(Overlay::ConfirmFolder)) {
            layers.push(confirm_folder_menu(state, theme));
        }
    }
    layers
}

fn destination_picker(state: &State, theme: &Theme) -> El {
    let mut items = Vec::new();
    if let Some(snapshot) = &state.snapshot {
        for workspace in &snapshot.workspaces {
            items.push(
                row()
                    .gap(6.0)
                    .center_y()
                    .child(crate::appearance::workspace_artwork_keyed(
                        &format!("destination-artwork-{}", workspace.id),
                        workspace,
                        theme,
                    ))
                    .child(
                        text(&workspace.name)
                            .font(CAPTION)
                            .color(theme.muted)
                            .key(format!("destination-group-{}", workspace.id)),
                    ),
            );
            let mut folders = workspace.folders.clone();
            folders.sort_by_key(|folder| !folder.is_default);
            for folder in folders {
                let selected = state.selected_workspace.as_ref() == Some(&workspace.id)
                    && state.selected_folder.as_ref() == Some(&folder.id);
                let workspace_id = workspace.id.clone();
                let folder_id = folder.id.clone();
                let label = format!(
                    "{}{}",
                    folder_name(&folder.path),
                    if folder.is_default { " (Default)" } else { "" }
                );
                items.push(
                    button(
                        &format!("destination-folder-{}", folder.id),
                        &label,
                        !state.busy(),
                        theme,
                        move |s: &mut State, _| {
                            s.select_destination(workspace_id.clone(), folder_id.clone())
                        },
                    )
                    .role("menuitem")
                    .w_full()
                    .focus_selected(selected),
                );
            }
        }
    }
    items.push(
        button(
            "destination-add-folder",
            "Add new location…",
            !state.busy(),
            theme,
            |s: &mut State, tx| s.choose_destination_folder(tx),
        )
        .w_full(),
    );
    popover(
        "destination-picker",
        "Save location",
        "destination",
        theme,
        items,
        |s: &mut State| s.overlay = None,
    )
}

fn workspace_dialog(state: &State, form: &crate::model::WorkspaceForm, theme: &Theme) -> El {
    let editing = form.editing.is_some();
    let replacing = form.replacement_for.is_some();
    let title = if replacing {
        "Replace this workspace"
    } else if editing {
        "Edit workspace"
    } else {
        "A place for your downloads"
    };
    let description = if replacing {
        "Deleting the last workspace creates a replacement. Downloaded files stay on disk."
    } else if editing {
        "Give this workspace a name. The default Saved Folder and format stay unchanged."
    } else {
        "Keep a project, a collection, or just your everyday files together."
    };
    let busy = state.busy();
    let can_save = !busy
        && form.draft.is_some()
        && !form.name.text.trim().is_empty()
        && (editing || !form.path.text.trim().is_empty());
    let mut body = vec![
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(crate::picker::form_icon_button(state, theme))
            .child(
                form_field(
                    "workspace-name",
                    "Name",
                    &form.name,
                    "e.g. Personal",
                    !busy,
                    theme,
                    |s: &mut State| &mut s.workspace_form.as_mut().expect("workspace form").name,
                    |s: &mut State, _| s.save_workspace(),
                )
                .autofocus(),
            ),
    ];
    if !editing {
        body.push(
            row()
                .w_full()
                .gap(8.0)
                .child(form_field(
                    "workspace-path",
                    "Save downloads to",
                    &form.path,
                    "/path/to/folder",
                    !busy,
                    theme,
                    |s: &mut State| &mut s.workspace_form.as_mut().expect("workspace form").path,
                    |s: &mut State, _| s.save_workspace(),
                ))
                .child(button(
                    "workspace-choose-folder",
                    "Choose…",
                    !busy,
                    theme,
                    |s: &mut State, tx| s.choose_workspace_path(tx),
                )),
        );
    } else if let Some(workspace) = form.editing.as_ref().and_then(|id| {
        state
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.workspaces.iter().find(|item| &item.id == id))
    }) {
        let default = workspace
            .folders
            .iter()
            .find(|folder| folder.is_default)
            .map(|folder| folder.path.as_str())
            .unwrap_or("");
        body.push(
            text(format!(
                "Default folder: {default} · Format: {}",
                crate::intake::format_name(workspace.default_format)
            ))
            .font(CAPTION)
            .color(theme.muted),
        );
    }
    if let Some(error) = &form.draft_error {
        body.push(text(error).role("alert").font(BODY).color(theme.danger));
        body.push(button(
            "retry-workspace-draft",
            "Try again",
            true,
            theme,
            |s: &mut State, _| s.retry_workspace_draft(),
        ));
    }
    if let Some(error) = &form.error {
        body.push(text(error).role("alert").font(BODY).color(theme.danger));
    }
    body.push(
        row()
            .gap(8.0)
            .child(button(
                "workspace-cancel",
                "Cancel",
                !busy,
                theme,
                |s: &mut State, _| {
                    s.workspace_form = None;
                    s.delete_workspace = None;
                    s.picker = None;
                },
            ))
            .child(button(
                "workspace-save",
                if replacing {
                    "Delete and replace"
                } else if editing {
                    "Save changes"
                } else {
                    "Create workspace"
                },
                can_save,
                theme,
                |s: &mut State, _| s.save_workspace(),
            )),
    );
    dialog(
        "workspace-dialog",
        title,
        description,
        theme,
        body,
        |s: &mut State| {
            if s.picker.is_some() {
                s.picker = None;
                return;
            }
            s.workspace_form = None;
            s.delete_workspace = None;
        },
    )
}

fn delete_dialog(state: &State, theme: &Theme) -> El {
    let name = state
        .delete_workspace
        .as_ref()
        .and_then(|id| {
            state.snapshot.as_ref().and_then(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| &workspace.id == id)
                    .map(|workspace| workspace.name.clone())
            })
        })
        .unwrap_or_else(|| "this workspace".into());
    dialog(
        "delete-workspace-dialog",
        "Delete this workspace?",
        &format!("Delete “{name}” and its download history? Downloaded files stay on disk."),
        theme,
        vec![
            row()
                .gap(8.0)
                .child(button(
                    "delete-keep",
                    "Keep it",
                    !state.busy(),
                    theme,
                    |s: &mut State, _| s.delete_workspace = None,
                ))
                .child(button(
                    "delete-confirm",
                    "Delete workspace",
                    !state.busy(),
                    theme,
                    |s: &mut State, _| s.confirm_delete_workspace(),
                )),
        ],
        |s: &mut State| s.delete_workspace = None,
    )
}

fn destination_dialog(state: &State, theme: &Theme) -> El {
    let confirm = state.destination_confirm.as_ref().expect("confirm");
    let workspace_name = state
        .snapshot
        .as_ref()
        .and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == confirm.workspace_id)
                .map(|workspace| workspace.name.clone())
        })
        .unwrap_or_else(|| "Workspace".into());
    let folder_name = state
        .snapshot
        .as_ref()
        .and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == confirm.workspace_id)
                .and_then(|workspace| {
                    destination::workspace_destination(workspace, confirm.folder_id.as_deref())
                        .map(|(_, folder)| folder_name(&folder.path))
                })
        })
        .unwrap_or_else(|| "Save location".into());
    let mut body = vec![
        button(
            "confirm-workspace",
            &format!("Download workspace: {workspace_name}"),
            !state.busy(),
            theme,
            |s: &mut State, _| s.overlay = Some(Overlay::ConfirmWorkspace),
        )
        .w_full(),
        button(
            "confirm-folder",
            &format!("Save location: {folder_name}"),
            !state.busy(),
            theme,
            |s: &mut State, _| s.overlay = Some(Overlay::ConfirmFolder),
        )
        .w_full(),
        checkbox(
            "automatic-destination",
            "Use this workspace automatically next time",
            confirm.automatic,
            !state.busy() && state.destination_loaded,
            theme,
            |s: &mut State, _| {
                if let Some(confirm) = &mut s.destination_confirm {
                    confirm.automatic = !confirm.automatic;
                }
            },
        ),
    ];
    if let Some(error) = &confirm.error {
        body.push(text(error).role("alert").font(BODY).color(theme.danger));
        body.push(button(
            "retry-destination-save",
            "Try again",
            !state.busy(),
            theme,
            |s: &mut State, _| s.confirm_destination(),
        ));
    }
    body.push(
        row()
            .gap(8.0)
            .child(button(
                "confirm-cancel",
                "Cancel",
                !state.busy(),
                theme,
                |s: &mut State, _| {
                    s.destination_confirm = None;
                    s.overlay = None;
                },
            ))
            .child(button(
                "confirm-download",
                "Download",
                !state.busy() && confirm.folder_id.is_some(),
                theme,
                |s: &mut State, _| s.confirm_destination(),
            )),
    );
    dialog(
        "destination-dialog",
        "Choose download destination",
        "Choose where to save this download.",
        theme,
        body,
        |s: &mut State| {
            s.destination_confirm = None;
            s.overlay = None;
        },
    )
}

fn confirm_workspace_menu(state: &State, theme: &Theme) -> El {
    let mut items = Vec::new();
    if let Some(snapshot) = &state.snapshot {
        for workspace in &snapshot.workspaces {
            let id = workspace.id.clone();
            items.push(
                button(
                    &format!("confirm-workspace-{}", workspace.id),
                    &workspace.name,
                    true,
                    theme,
                    move |s: &mut State, _| {
                        if let Some(confirm) = &mut s.destination_confirm {
                            confirm.workspace_id = id.clone();
                            confirm.folder_id = s.snapshot.as_ref().and_then(|snapshot| {
                                snapshot
                                    .workspaces
                                    .iter()
                                    .find(|workspace| workspace.id == id)
                                    .and_then(|workspace| {
                                        workspace
                                            .folders
                                            .iter()
                                            .find(|folder| folder.is_default)
                                            .or_else(|| workspace.folders.first())
                                            .map(|folder| folder.id.clone())
                                    })
                            });
                        }
                        s.overlay = None;
                    },
                )
                .w_full(),
            );
        }
    }
    popover(
        "confirm-workspace-menu",
        "Download workspace",
        "confirm-workspace",
        theme,
        items,
        |s: &mut State| s.overlay = None,
    )
}

fn confirm_folder_menu(state: &State, theme: &Theme) -> El {
    let mut items = Vec::new();
    if let (Some(snapshot), Some(confirm)) = (&state.snapshot, &state.destination_confirm)
        && let Some(workspace) = snapshot
            .workspaces
            .iter()
            .find(|workspace| workspace.id == confirm.workspace_id)
    {
        for folder in &workspace.folders {
            let id = folder.id.clone();
            items.push(
                button(
                    &format!("confirm-folder-{}", folder.id),
                    &folder_name(&folder.path),
                    true,
                    theme,
                    move |s: &mut State, _| {
                        if let Some(confirm) = &mut s.destination_confirm {
                            confirm.folder_id = Some(id.clone());
                        }
                        s.overlay = None;
                    },
                )
                .w_full(),
            );
        }
    }
    popover(
        "confirm-folder-menu",
        "Save location",
        "confirm-folder",
        theme,
        items,
        |s: &mut State| s.overlay = None,
    )
}

fn download_options(state: &State, theme: &Theme) -> El {
    let mut items = Vec::new();
    for (kind, label) in DownloadType::CHOICES {
        let selected = state.download_type == kind;
        let turned_off = kind == DownloadType::Page
            && state
                .video_tools
                .as_ref()
                .is_some_and(|snapshot| crate::tools::video_turned_off(&snapshot.state));
        items.push(
            button(
                intake_choice_key(kind),
                if turned_off {
                    "Video or playlist — Needs video tools. Turn on in Settings › Tools."
                } else {
                    label
                },
                !state.busy() && !turned_off,
                theme,
                move |s: &mut State, _| s.choose_download_type(kind),
            )
            .role("menuitem")
            .w_full()
            .focus_selected(selected),
        );
    }
    let selected_format = state.selected_format();
    let workspace_default = state.workspace_default_format();
    items.push(text("Video format").font(CAPTION).color(theme.muted));
    items.push(
        button(
            "intake-format-default",
            "Workspace default",
            !state.busy(),
            theme,
            |s: &mut State, _| s.choose_format(None),
        )
        .role("menuitem")
        .w_full()
        .focus_selected(state.format_override.is_none()),
    );
    for (format, label) in crate::intake::FORMAT_CHOICES {
        let selected = if state.format_override.is_some() {
            selected_format == format
        } else {
            format == workspace_default
        };
        items.push(
            button(
                crate::intake::format_key(format),
                label,
                !state.busy(),
                theme,
                move |s: &mut State, _| s.choose_format(Some(format)),
            )
            .role("menuitem")
            .w_full()
            .focus_selected(selected),
        );
    }
    let can_save_default =
        state.destination().is_some() && selected_format != workspace_default && !state.busy();
    items.push(
        button(
            "intake-format-save-default",
            "Set as workspace default",
            can_save_default,
            theme,
            |s: &mut State, _| s.set_workspace_default_format(),
        )
        .w_full(),
    );
    items.push(
        button(
            "open-torrent",
            "Open .torrent",
            !state.busy(),
            theme,
            |s: &mut State, tx| s.open_torrent(tx),
        )
        .w_full(),
    );
    crate::components::popover_wide(
        "intake-options-menu",
        "Download options",
        "intake-options",
        theme,
        items,
        |s: &mut State| s.overlay = None,
    )
}

fn download_type_dialog(state: &State, theme: &Theme) -> El {
    let mut body = Vec::new();
    for mode in [
        DownloadMode::Direct,
        DownloadMode::Page,
        DownloadMode::Torrent,
    ] {
        let selected = state.type_choice == Some(mode);
        let turned_off = mode == DownloadMode::Page
            && state
                .video_tools
                .as_ref()
                .is_some_and(|snapshot| crate::tools::video_turned_off(&snapshot.state));
        body.push(
            button(
                &format!(
                    "uncertain-{}",
                    mode.label().to_ascii_lowercase().replace(' ', "-")
                ),
                if turned_off {
                    "Video or playlist — Needs video tools. Turn on in Settings › Tools."
                } else {
                    mode.label()
                },
                !state.busy() && !turned_off,
                theme,
                move |s: &mut State, _| s.choose_uncertain_type(mode),
            )
            .w_full()
            .focus_selected(selected),
        );
    }
    body.push(
        row()
            .gap(8.0)
            .child(button(
                "uncertain-cancel",
                "Cancel",
                !state.busy(),
                theme,
                |s: &mut State, _| s.cancel_uncertain_type(),
            ))
            .child(button(
                "uncertain-download",
                "Download",
                !state.busy() && state.type_choice.is_some(),
                theme,
                |s: &mut State, _| s.confirm_uncertain_type(),
            )),
    );
    dialog(
        "intake-type-dialog",
        "Choose download type",
        "This link could be a file, video, or torrent. Choose how to download it.",
        theme,
        body,
        |s: &mut State| s.cancel_uncertain_type(),
    )
}

fn intake_choice_key(kind: DownloadType) -> &'static str {
    match kind {
        DownloadType::Automatic => "intake-choice-automatic",
        DownloadType::Direct => "intake-choice-file",
        DownloadType::Page => "intake-choice-video",
        DownloadType::Torrent => "intake-choice-torrent",
    }
}

pub fn destination_control(state: &State, theme: &Theme) -> El {
    let destination = state.destination();
    let label = format!("Save location: {}", state.destination_label());
    let path = destination
        .map(|(_, folder)| folder.path.clone())
        .unwrap_or_else(|| "Choose a download destination".into());
    let aggregate = matches!(
        state.location,
        crate::navigation::Location::All
            | crate::navigation::Location::InProgress
            | crate::navigation::Location::Completed
    );
    col()
        .gap(2.0)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .children(if aggregate {
                    destination.map(|(workspace, _)| {
                        crate::appearance::workspace_artwork_keyed(
                            &format!("destination-control-artwork-{}", workspace.id),
                            workspace,
                            theme,
                        )
                    })
                } else {
                    None
                })
                .child(
                    button(
                        "destination",
                        &label,
                        !state.busy(),
                        theme,
                        |s: &mut State, _| s.overlay = Some(Overlay::Destination),
                    )
                    .description(path),
                ),
        )
        .child(
            text(
                destination
                    .map(|(_, folder)| folder.path.as_str())
                    .unwrap_or("Choose a destination"),
            )
            .key("destination-path")
            .font(CAPTION)
            .color(theme.muted)
            .truncate(),
        )
}
