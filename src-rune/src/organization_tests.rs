//! Workspace, Saved Folder and destination journeys through the production Rune view.
use super::*;
use crate::navigation::Location;
use crate::preferences::{AggregateDestination, DestinationPreferences};
use opul_core::{MachineFormat, MachineWorkspaceRequest};

fn two_workspaces(root: &Path) -> (String, String) {
    let paths = paths::Paths {
        data: root.join("data"),
        downloads: root.join("Downloads"),
        resources: None,
        tools_fixture: None,
        nightly_available: false,
    };
    let machine = paths.open().unwrap();
    let first = machine.snapshot().workspaces[0].clone();
    let draft = machine.workspace_draft().unwrap();
    let second = draft.workspace_id.clone();
    let folder = root.join("Research");
    std::fs::create_dir(&folder).unwrap();
    machine
        .create_workspace(MachineWorkspaceRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            expected_revision: None,
            workspace_id: second.clone(),
            name: "Research".into(),
            icon: first.icon.clone(),
            appearance: draft.appearance,
            folder_id: draft.folder_id,
            folder_name: "Research files".into(),
            folder_path: folder.to_string_lossy().into(),
            default_format: first.default_format,
            file_organization: first.file_organization,
        })
        .unwrap();
    machine.begin_shutdown().unwrap();
    (first.id, second)
}

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key) && element.focused)
}

fn fill(app: &mut Harness, key: &str, value: &str) {
    app.click(key);
    app.rt.paste(value);
    app.rt.frame(0.016);
}

fn create_workspace(app: &mut Harness, name: &str, folder: &Path) {
    app.click("new-workspace");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.draft.is_some())
    });
    fill(app, "workspace-name", name);
    app.click("workspace-choose-folder");
    app.rt
        .resolve_file_dialog(Some(folder.to_path_buf()))
        .unwrap();
    app.rt.frame(0.016);
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.workspaces.iter().any(|item| item.name == name))
    });
}

fn library_downloads(state: &State) -> usize {
    state.library_count()
}

#[test]
fn create_rename_and_replace_the_last_workspace() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    assert!(matches!(app.rt.state.look, crate::theme::Look::SoftEdge));
    let original = app.rt.state.snapshot.as_ref().unwrap().workspaces[0].clone();
    let archive = root.path().join("Archive");
    std::fs::create_dir(&archive).unwrap();
    create_workspace(&mut app, "Archive", &archive);
    assert_eq!(app.rt.state.breadcrumb(), "Archive");
    let created = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .find(|item| item.name == "Archive")
        .unwrap()
        .clone();
    assert_eq!(created.folders.len(), 1);
    assert!(created.folders[0].is_default);
    assert_eq!(created.default_format, MachineFormat::Best);

    app.click(&format!("workspace-actions-{}", created.id));
    app.click("menu-edit-workspace");
    app.wait(|state| state.workspace_form.is_some());
    fill(&mut app, "workspace-name", " Papers");
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == created.id && item.name.contains("Papers"))
            })
    });
    let renamed = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .find(|item| item.id == created.id)
        .unwrap();
    assert_eq!(renamed.folders[0].id, created.folders[0].id);
    assert_eq!(renamed.folders[0].path, created.folders[0].path);
    assert_eq!(renamed.default_format, created.default_format);
    assert!(renamed.folders[0].is_default);

    app.click(&format!("workspace-actions-{}", original.id));
    app.click("menu-delete-workspace");
    app.click("delete-confirm");
    app.wait(|state| {
        !state.busy()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.workspaces.len() == 1 && snapshot.workspaces[0].id == created.id
            })
    });

    let replacement = root.path().join("Replacement");
    std::fs::create_dir(&replacement).unwrap();
    app.click(&format!("workspace-actions-{}", created.id));
    app.click("menu-delete-workspace");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.replacement_for.is_some() && form.draft.is_some())
    });
    app.click("workspace-choose-folder");
    app.rt
        .resolve_file_dialog(Some(replacement.clone()))
        .unwrap();
    app.rt.frame(0.016);
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.workspaces.len() == 1 && snapshot.workspaces[0].id != created.id
            })
    });
    let remaining = &app.rt.state.snapshot.as_ref().unwrap().workspaces[0];
    assert_eq!(remaining.name, "Downloads");
    assert!(remaining.folders[0].is_default);
    assert_eq!(remaining.default_format, MachineFormat::Best);
    app.close();

    let app = Harness::open(root.path());
    assert_eq!(app.rt.state.snapshot.as_ref().unwrap().workspaces.len(), 1);
    assert_eq!(
        app.rt.state.snapshot.as_ref().unwrap().workspaces[0].name,
        "Downloads"
    );
    app.close();
}

#[test]
fn saved_folders_defaults_temporary_destinations_and_picker_cancel() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    let workspace = app.rt.state.workspace().unwrap().clone();
    app.click(&format!("workspace-{}", workspace.id));
    let default_folder = workspace.folders[0].id.clone();

    app.click("choose-folder");
    assert!(app.rt.file_dialog().is_some());
    app.rt.resolve_file_dialog(None).unwrap();
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.workspace().unwrap().folders.len(), 1);
    assert_eq!(
        app.rt.state.selected_folder.as_deref(),
        Some(default_folder.as_str())
    );

    let saved = root.path().join("Saved");
    std::fs::create_dir(&saved).unwrap();
    app.click("choose-folder");
    app.rt.resolve_file_dialog(Some(saved.clone())).unwrap();
    app.wait(|state| !state.busy() && state.workspace().unwrap().folders.len() == 2);
    assert!(
        app.rt
            .find(&format!("disclosure-{}", workspace.id))
            .is_some()
    );
    let added = app.rt.state.selected_folder.clone().unwrap();
    assert_ne!(added, default_folder);
    assert_eq!(
        app.rt.state.location,
        Location::Folder(workspace.id.clone(), added.clone())
    );

    app.click(&format!("folder-actions-{added}"));
    app.click("menu-default-folder");
    app.wait(|state| {
        !state.busy()
            && state
                .workspace()
                .unwrap()
                .folders
                .iter()
                .any(|folder| folder.id == added && folder.is_default)
    });

    app.click("destination");
    assert!(app.rt.find("destination-picker").is_some());
    app.click(&format!("destination-folder-{default_folder}"));
    assert_eq!(
        app.rt.state.selected_folder.as_deref(),
        Some(default_folder.as_str())
    );
    assert_eq!(
        app.rt.state.location,
        Location::Folder(workspace.id.clone(), added.clone()),
        "temporary destination must not change the current folder view"
    );
    let download = {
        let count = library_downloads(&app.rt.state);
        app.click("direct-url");
        app.rt.paste(server.url("temporary"));
        app.rt.frame(0.016);
        app.click("submit-download");
        app.wait(|state| !state.busy() && library_downloads(state) > count);
        app.rt
            .state
            .snapshot
            .as_ref()
            .unwrap()
            .workspaces
            .iter()
            .flat_map(|item| item.downloads.iter())
            .find(|item| item.folder_id == default_folder)
            .unwrap()
            .id
            .clone()
    };
    app.wait(|state| {
        state.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.workspaces.iter().any(|workspace| {
                workspace
                    .downloads
                    .iter()
                    .any(|item| item.id == download && item.state == MachineDownloadState::Finished)
            })
        })
    });
    let output = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .flat_map(|item| item.downloads.iter())
        .find(|item| item.id == download)
        .unwrap()
        .output_path
        .clone()
        .unwrap();
    assert!(
        Path::new(&output).starts_with(&workspace.folders[0].path),
        "submitted command must use the displayed temporary destination"
    );

    let extra = root.path().join("Inbox");
    std::fs::create_dir(&extra).unwrap();
    let before = app.rt.state.location.clone();
    app.click("destination");
    app.click("destination-add-folder");
    app.rt.resolve_file_dialog(Some(extra.clone())).unwrap();
    app.wait(|state| !state.busy() && state.workspace().unwrap().folders.len() == 3);
    assert_eq!(app.rt.state.location, before);
    let inbox = app
        .rt
        .state
        .workspace()
        .unwrap()
        .folders
        .iter()
        .find(|folder| folder.path == extra.to_string_lossy())
        .unwrap()
        .id
        .clone();
    assert_eq!(
        app.rt.state.selected_folder.as_deref(),
        Some(inbox.as_str())
    );
    assert!(
        app.rt
            .state
            .workspace()
            .unwrap()
            .folders
            .iter()
            .any(|folder| folder.id == added && folder.is_default)
    );

    app.click("nav-all");
    assert_eq!(
        app.rt.state.selected_folder.as_deref(),
        Some(added.as_str()),
        "navigation resets the temporary destination to the natural default"
    );
    app.close();
}

#[test]
fn folder_removal_normalizes_only_after_the_core_confirms() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace = app.rt.state.workspace().unwrap().clone();
    app.click(&format!("workspace-{}", workspace.id));
    for name in ["Second", "Third"] {
        let folder = root.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        app.click("choose-folder");
        app.rt.resolve_file_dialog(Some(folder)).unwrap();
        app.wait(|state| {
            !state.busy()
                && state
                    .workspace()
                    .unwrap()
                    .folders
                    .iter()
                    .any(|item| item.name == name)
        });
    }
    let selected = app.rt.state.selected_folder.clone().unwrap();
    if app.rt.find(&format!("folder-{selected}")).is_none() {
        app.click(&format!("disclosure-{}", workspace.id));
    }
    app.click(&format!("folder-{selected}"));
    app.click(&format!("folder-actions-{selected}"));
    app.click("menu-remove-folder");
    app.wait(|state| {
        !state.busy()
            && state
                .workspace()
                .unwrap()
                .folders
                .iter()
                .all(|folder| folder.id != selected)
    });
    assert_eq!(
        app.rt.state.location,
        Location::Workspace(workspace.id.clone())
    );
    assert!(
        app.rt
            .find(&format!("disclosure-{}", workspace.id))
            .is_some()
    );

    let remaining = app
        .rt
        .state
        .workspace()
        .unwrap()
        .folders
        .iter()
        .find(|folder| !folder.is_default)
        .unwrap()
        .id
        .clone();
    if app.rt.find(&format!("folder-{remaining}")).is_none() {
        app.click(&format!("disclosure-{}", workspace.id));
    }
    app.click(&format!("folder-{remaining}"));
    app.click(&format!("folder-actions-{remaining}"));
    app.click("menu-remove-folder");
    app.wait(|state| !state.busy() && state.workspace().unwrap().folders.len() == 1);
    assert_eq!(
        app.rt.state.location,
        Location::Workspace(workspace.id.clone())
    );
    assert!(
        app.rt
            .find(&format!("disclosure-{}", workspace.id))
            .is_none()
    );
    app.close();
}

#[test]
fn aggregate_intake_asks_then_honors_the_saved_automatic_workspace() {
    let root = tempfile::tempdir().unwrap();
    let (first, second) = two_workspaces(root.path());
    let server = Server::start();
    let mut app = Harness::open(root.path());
    app.click("nav-all");
    assert!(app.rt.state.selected_folder.is_none());
    assert_eq!(app.rt.state.destination_label(), "Choose…");
    app.click("direct-url");
    app.rt.paste(server.url("aggregate"));
    app.rt.frame(0.016);
    app.click("submit-download");
    app.rt.frame(0.016);
    assert!(app.rt.find("destination-dialog").is_some());
    assert_eq!(app.rt.state.url.text, server.url("aggregate"));
    app.click("automatic-destination");
    app.click("confirm-download");
    app.wait(|state| !state.busy() && library_downloads(state) == 1);
    assert!(app.rt.state.url.text.is_empty());
    let saved =
        DestinationPreferences::read(&root.path().join("data/destination-preferences.json"))
            .unwrap();
    assert!(matches!(
        saved.aggregate_destination,
        AggregateDestination::Workspace { .. }
    ));
    app.click("nav-all");
    assert!(app.rt.state.selected_folder.is_some());
    let download = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.downloads.iter())
        .next()
        .unwrap()
        .clone();
    let owner = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .find(|workspace| {
            workspace
                .downloads
                .iter()
                .any(|item| item.id == download.id)
        })
        .unwrap()
        .id
        .clone();
    assert!(owner == first || owner == second);
    app.close();

    let mut app = Harness::open(root.path());
    app.click("nav-all");
    assert_eq!(
        app.rt.state.selected_workspace.as_deref(),
        Some(owner.as_str())
    );
    app.close();
}

#[test]
fn failed_destination_save_keeps_the_draft_and_retries() {
    let root = tempfile::tempdir().unwrap();
    two_workspaces(root.path());
    let server = Server::start();
    let mut app = Harness::open(root.path());
    app.click("nav-all");
    app.click("direct-url");
    app.rt.paste(server.url("retry-destination"));
    app.rt.frame(0.016);
    app.click("submit-download");
    app.rt.frame(0.016);
    assert!(app.rt.find("destination-dialog").is_some());
    let path = root.path().join("data/destination-preferences.json");
    std::fs::create_dir(path.with_extension("json.tmp")).unwrap();
    app.click("automatic-destination");
    app.wait(|state| {
        state
            .destination_confirm
            .as_ref()
            .is_some_and(|confirm| confirm.automatic)
    });
    app.click("confirm-download");
    app.wait(|state| {
        state.destination_error.is_some()
            || state
                .destination_confirm
                .as_ref()
                .is_some_and(|confirm| confirm.error.is_some())
    });
    assert_eq!(app.rt.state.url.text, server.url("retry-destination"));
    assert_eq!(library_downloads(&app.rt.state), 0);
    std::fs::remove_dir(path.with_extension("json.tmp")).unwrap();
    app.click("confirm-download");
    app.wait(|state| !state.busy() && library_downloads(state) == 1);
    assert!(app.rt.state.destination_confirm.is_none());
    app.close();
}

#[test]
fn destination_picker_keyboard_dismissal_and_rejected_create_keep_the_draft() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("destination");
    assert!(app.rt.find("destination-picker").is_some());
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.find("destination-picker").is_none());
    assert!(focused(&app, "destination"));

    app.click("choose-folder");
    assert!(app.rt.file_dialog().is_some());
    app.click("choose-folder");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.workspace().unwrap().folders.len(), 1);
    assert!(app.rt.state.error.is_some());
    app.rt.resolve_file_dialog(None).unwrap();
    app.rt.frame(0.016);

    let existing_folder = app.rt.state.workspace().unwrap().folders[0].id.clone();
    let folder = root.path().join("Retry");
    std::fs::create_dir(&folder).unwrap();
    app.click("new-workspace");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.draft.is_some())
    });
    let draft_id = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .workspace_id
        .clone();
    let original_folder = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .folder_id
        .clone();
    fill(&mut app, "workspace-name", "Broken");
    app.click("workspace-choose-folder");
    app.rt.resolve_file_dialog(Some(folder.clone())).unwrap();
    app.rt.frame(0.016);
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = existing_folder;
    app.click("workspace-save");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.error.is_some())
    });
    assert_eq!(
        app.rt
            .state
            .workspace_form
            .as_ref()
            .unwrap()
            .draft
            .as_ref()
            .unwrap()
            .workspace_id,
        draft_id
    );
    assert_eq!(
        app.rt.state.workspace_form.as_ref().unwrap().name.text,
        "Broken"
    );
    assert_eq!(app.rt.state.snapshot.as_ref().unwrap().workspaces.len(), 1);
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = original_folder;
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.workspaces.iter().any(|item| item.name == "Broken")
            })
    });
    app.close();
}
