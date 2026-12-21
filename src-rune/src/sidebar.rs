use crate::components::{button, disclosure, menu};
use crate::model::State;
use crate::navigation::Location;
use crate::preferences::Startup;
use crate::theme::{CAPTION, NAME, Theme};
use rune::{El, ScrollSpec, col, row, text};

fn navigation(key: &str, label: &str, location: Location, state: &State, theme: &Theme) -> El {
    let selected = state.location == location;
    button(key, label, true, theme, move |s: &mut State, _| {
        s.navigate(location.clone())
    })
    .w_full()
    .min_w(0.0)
    .fill(if selected {
        theme.control
    } else {
        theme.surface
    })
    .focus_selected(selected)
    .description(if selected { "Current location" } else { "" })
}

pub fn sidebar(state: &State, theme: &Theme) -> El {
    let mut list = col().key("navigation-list").w_full().gap(5.0);
    for (key, label, location) in [
        ("nav-all", "All", Location::All),
        ("nav-progress", "In progress", Location::InProgress),
        ("nav-completed", "Completed", Location::Completed),
    ] {
        list = list.child(navigation(
            key,
            &format!("{label} · {}", state.count(&location)),
            location,
            state,
            theme,
        ));
    }
    list = list.child(text("Workspaces").font(CAPTION).color(theme.muted).mt(16.0));
    if let Some(snapshot) = &state.snapshot {
        for workspace in &snapshot.workspaces {
            let id = &workspace.id;
            let expandable = workspace.folders.len() > 1;
            let expanded = expandable && state.expansion.expanded(id);
            let selected = match &state.location {
                Location::Workspace(selected) => selected == id,
                Location::Folder(selected, _) => selected == id && !expanded,
                _ => false,
            };
            let navigation_id = id.clone();
            let mut heading = row()
                .key(format!("workspace-row-{id}"))
                .focus_return("nav-all")
                .w_full()
                .min_w(0.0)
                .h(30.0)
                .hover_group()
                .radius(6.0)
                .fill(if selected {
                    theme.control
                } else {
                    theme.surface
                });
            // The icon remains in the leading slot; the disclosure replaces it on hover/focus.
            let artwork = crate::appearance::workspace_artwork_keyed(
                &format!("sidebar-artwork-{}", workspace.id),
                workspace,
                theme,
            );
            let mut leading = row()
                .key(format!("workspace-icon-{id}"))
                .size(24.0, 28.0)
                .center()
                .child(artwork.group_opacity(1.0, if expandable { 0.0 } else { 1.0 }));
            if expandable {
                leading = leading.child(
                    disclosure(
                        &format!("disclosure-{id}"),
                        &format!("Toggle {} folders", workspace.name),
                        expanded,
                        theme,
                        id.clone(),
                    )
                    .absolute(0.0, 0.0),
                );
            } else {
                let id = id.clone();
                leading = leading
                    .on_press(move |s: &mut State| s.navigate(Location::Workspace(id.clone())));
            }
            heading = heading.child(leading).child(
                button(
                    &format!("workspace-{id}"),
                    &format!("{} · {}", workspace.name, workspace.downloads.len()),
                    true,
                    theme,
                    move |s: &mut State, _| s.navigate(Location::Workspace(navigation_id.clone())),
                )
                .label(format!("{} workspace", workspace.name))
                .grow(1.0)
                .min_w(0.0)
                .px(4.0)
                .fill(if selected {
                    theme.control
                } else {
                    theme.surface
                })
                .focus_selected(selected)
                .description(if selected { "Current location" } else { "" }),
            );
            let menu_id = id.clone();
            heading = heading.child(
                button(
                    &format!("workspace-actions-{id}"),
                    "…",
                    true,
                    theme,
                    move |s: &mut State, _| {
                        s.overlay = Some(crate::model::Overlay::WorkspaceMenu(menu_id.clone()))
                    },
                )
                .label(format!("{} actions", workspace.name))
                .expanded(matches!(
                    &state.overlay,
                    Some(crate::model::Overlay::WorkspaceMenu(open)) if open == id
                ))
                .w(24.0)
                .px(0.0),
            );
            list = list.child(heading);
            if expanded {
                let mut folders = col()
                    .key(format!("folders-{id}"))
                    .focus_return(format!("workspace-{id}"))
                    .w_full()
                    .pl(18.0)
                    .gap(4.0);
                for folder in &workspace.folders {
                    let location = Location::Folder(id.clone(), folder.id.clone());
                    let label = format!(
                        "{}{} · {}",
                        folder.name,
                        if folder.is_default { " (Default)" } else { "" },
                        state.count(&location)
                    );
                    let folder_id = folder.id.clone();
                    let workspace_id = id.clone();
                    let mut folder_row = row()
                        .key(format!("folder-row-{}", folder.id))
                        .w_full()
                        .gap(4.0)
                        .center_y()
                        .child(
                            navigation(
                                &format!("folder-{}", folder.id),
                                &label,
                                location,
                                state,
                                theme,
                            )
                            .grow(1.0)
                            .focus_return(format!("workspace-{id}")),
                        );
                    folder_row = folder_row.child(
                        button(
                            &format!("folder-actions-{}", folder.id),
                            "…",
                            true,
                            theme,
                            move |s: &mut State, _| {
                                s.overlay = Some(crate::model::Overlay::FolderMenu {
                                    workspace: workspace_id.clone(),
                                    folder: folder_id.clone(),
                                })
                            },
                        )
                        .label(format!("{} folder actions", folder.name))
                        .w(24.0)
                        .px(0.0),
                    );
                    folders = folders.child(folder_row);
                }
                list = list.child(folders);
            }
        }
    }
    let mut panel = col()
        .key("workspace")
        .role("navigation")
        .label("Library navigation")
        .w(232.0)
        .h_full()
        .padding(16.0)
        .pt(38.0)
        .gap(10.0)
        .fill(theme.surface)
        .child(text("Opul").font(NAME).color(theme.text))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(button(
            "new-workspace",
            "New workspace",
            !state.busy(),
            theme,
            |s: &mut State, _| s.open_create_workspace(),
        ))
        .child(button(
            "choose-folder",
            "Add Saved Folder…",
            !state.busy() && state.workspace().is_some(),
            theme,
            |s: &mut State, tx| s.choose_folder(tx),
        ))
        .child(button(
            "open-settings",
            "Settings…",
            true,
            theme,
            |s: &mut State, _| s.open_settings(),
        ));
    if let Some(label) = state
        .video_tools
        .as_ref()
        .and_then(crate::tools::setup_progress_label)
    {
        panel = panel.child(button(
            "sidebar-setup-progress",
            &label,
            true,
            theme,
            |s: &mut State, _| s.open_setup(),
        ));
    }
    let remember = state.expansion.desired.workspace_expansion_startup == Startup::Remember;
    panel = panel.child(button(
        "expansion-startup",
        if remember {
            "Startup: Remember"
        } else {
            "Startup: Collapsed"
        },
        true,
        theme,
        |s: &mut State, _| {
            s.set_startup(
                if s.expansion.desired.workspace_expansion_startup == Startup::Remember {
                    Startup::Collapsed
                } else {
                    Startup::Remember
                },
            )
        },
    ));
    if let Some(error) = &state.expansion.error {
        panel = panel
            .child(
                text(error)
                    .key("expansion-error")
                    .role("alert")
                    .font(CAPTION)
                    .color(theme.danger),
            )
            .child(button(
                "retry-expansion",
                "Retry navigation preferences",
                true,
                theme,
                |s: &mut State, _| s.retry_expansion(),
            ));
    }
    panel
}

pub fn workspace_menu(state: &State, theme: &Theme) -> Option<El> {
    let crate::model::Overlay::WorkspaceMenu(id) = state.overlay.as_ref()? else {
        return None;
    };
    let workspace = state
        .snapshot
        .as_ref()?
        .workspaces
        .iter()
        .find(|w| &w.id == id)?;
    let workspace_id = id.clone();
    let edit_id = id.clone();
    let icon_id = id.clone();
    let delete_id = id.clone();
    let add = button(
        "menu-add-folder",
        "Add Saved Folder…",
        !state.busy(),
        theme,
        move |s: &mut State, tx| {
            s.overlay = None;
            s.choose_folder_for(
                workspace_id.clone(),
                crate::model::FolderIntent::Sidebar,
                tx,
            );
        },
    )
    .role("menuitem")
    .w_full();
    let edit = button(
        "menu-edit-workspace",
        "Edit workspace",
        !state.busy(),
        theme,
        move |s: &mut State, _| s.open_edit_workspace(edit_id.clone()),
    )
    .role("menuitem")
    .w_full();
    let change_icon = button(
        "menu-change-icon",
        "Change icon…",
        !state.busy(),
        theme,
        move |s: &mut State, _| s.open_icon_editor(icon_id.clone()),
    )
    .role("menuitem")
    .w_full();
    let delete = button(
        "menu-delete-workspace",
        "Delete workspace",
        !state.busy(),
        theme,
        move |s: &mut State, _| s.request_delete_workspace(delete_id.clone()),
    )
    .role("menuitem")
    .w_full();
    Some(menu(
        "workspace-menu",
        &format!("{} actions", workspace.name),
        &format!("workspace-actions-{id}"),
        theme,
        vec![add, edit, change_icon, delete],
        |s: &mut State| s.overlay = None,
    ))
}

pub fn folder_menu(state: &State, theme: &Theme) -> Option<El> {
    let crate::model::Overlay::FolderMenu { workspace, folder } = state.overlay.as_ref()? else {
        return None;
    };
    let item = state
        .snapshot
        .as_ref()?
        .workspaces
        .iter()
        .find(|w| &w.id == workspace)?;
    let saved = item.folders.iter().find(|item| &item.id == folder)?;
    let can_remove = item.folders.len() > 1;
    let default_workspace = workspace.clone();
    let default_folder = folder.clone();
    let remove_workspace = workspace.clone();
    let remove_folder = folder.clone();
    let set_default = button(
        "menu-default-folder",
        "Set as default",
        !state.busy() && !saved.is_default,
        theme,
        move |s: &mut State, _| {
            s.set_default_folder(default_workspace.clone(), default_folder.clone())
        },
    )
    .role("menuitem")
    .w_full();
    let remove = button(
        "menu-remove-folder",
        "Remove saved folder",
        !state.busy() && can_remove,
        theme,
        move |s: &mut State, _| s.remove_folder(remove_workspace.clone(), remove_folder.clone()),
    )
    .role("menuitem")
    .w_full();
    Some(menu(
        "folder-menu",
        &format!("{} folder actions", saved.name),
        &format!("folder-actions-{folder}"),
        theme,
        vec![set_default, remove],
        |s: &mut State| s.overlay = None,
    ))
}
