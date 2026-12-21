use super::{Purpose, State, WorkspaceForm};
use crate::backend::Command;
use crate::destination;
use opul_core::{
    MachineFileOrganization, MachineFolderRequest, MachineFormat,
    MachineWorkspaceAppearanceRequest, MachineWorkspaceDraft, MachineWorkspaceIcon,
    MachineWorkspaceIconKind, MachineWorkspaceRequest, WorkspaceAppearance,
};
use rune::{TextEdit, Tx};
use uuid::Uuid;

impl State {
    pub fn set_default_folder(&mut self, workspace_id: String, folder_id: String) {
        if self.busy() {
            return;
        }
        let Some(folder) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == workspace_id)
                .and_then(|workspace| {
                    workspace
                        .folders
                        .iter()
                        .find(|folder| folder.id == folder_id)
                })
        }) else {
            return;
        };
        let request_id = Uuid::new_v4().to_string();
        let request = MachineFolderRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace_id.clone(),
            folder_id: folder.id.clone(),
            name: folder.name.clone(),
            path: folder.path.clone(),
        };
        self.overlay = None;
        self.send(
            request_id,
            Purpose::DefaultFolder {
                workspace: workspace_id,
                folder: folder_id,
            },
            Command::DefaultFolder(request),
        );
    }

    pub fn remove_folder(&mut self, workspace_id: String, folder_id: String) {
        if self.busy() {
            return;
        }
        let Some(folder) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == workspace_id)
                .and_then(|workspace| {
                    workspace
                        .folders
                        .iter()
                        .find(|folder| folder.id == folder_id)
                })
        }) else {
            return;
        };
        let request_id = Uuid::new_v4().to_string();
        let request = MachineFolderRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace_id.clone(),
            folder_id: folder.id.clone(),
            name: folder.name.clone(),
            path: folder.path.clone(),
        };
        self.send(
            request_id,
            Purpose::RemoveFolder {
                workspace: workspace_id,
                folder: folder_id,
            },
            Command::RemoveFolder(request),
        );
    }

    pub fn open_create_workspace(&mut self) {
        if self.busy() {
            return;
        }
        let mut form = WorkspaceForm::create();
        if let Some(path) = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.workspaces.first())
            .and_then(|workspace| workspace.folders.first())
        {
            form.path = TextEdit::new(&path.path);
        }
        self.workspace_form = Some(form);
        self.overlay = None;
        self.picker = None;
        if let Err(error) = self.client.workspace_draft()
            && let Some(form) = &mut self.workspace_form
        {
            form.draft_error = Some(error);
        }
    }

    pub fn open_edit_workspace(&mut self, workspace_id: String) {
        if self.busy() {
            return;
        }
        let Some(workspace) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == workspace_id)
        }) else {
            return;
        };
        let default = workspace.folders.iter().find(|folder| folder.is_default);
        self.workspace_form = Some(WorkspaceForm {
            editing: Some(workspace.id.clone()),
            replacement_for: None,
            draft: Some(MachineWorkspaceDraft {
                workspace_id: workspace.id.clone(),
                folder_id: default.map(|folder| folder.id.clone()).unwrap_or_default(),
                appearance: workspace.appearance.clone(),
            }),
            draft_error: None,
            name: TextEdit::new(&workspace.name),
            path: TextEdit::new(default.map(|folder| folder.path.as_str()).unwrap_or("")),
            emoji: crate::appearance::workspace_emoji(workspace),
            appearance: workspace.appearance.clone(),
            request_id: None,
            submitted: None,
            error: None,
            pending_rename: None,
            rename_request_id: None,
        });
        self.overlay = None;
        self.picker = None;
        if workspace.appearance.automatic_folder.is_none() {
            let _ = self.client.appearance_draft(workspace.id.clone());
        }
    }

    pub fn retry_workspace_draft(&mut self) {
        if let Err(error) = self.client.workspace_draft()
            && let Some(form) = &mut self.workspace_form
        {
            form.draft_error = Some(error);
        }
    }

    pub fn choose_workspace_path(&mut self, tx: &mut Tx) {
        if self.busy() || self.workspace_form.is_none() {
            return;
        }
        tx.open_folder(
            rune::FileDialogOptions {
                title: "Choose workspace folder".into(),
                ..Default::default()
            },
            |state: &mut Self, result, _| match result {
                Ok(Some(path)) => {
                    if let Some(form) = &mut state.workspace_form {
                        form.path = TextEdit::new(path.to_string_lossy());
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    if let Some(form) = &mut state.workspace_form {
                        form.error = Some(error.to_string());
                    } else {
                        state.error = Some(error.to_string());
                    }
                }
            },
        );
    }

    pub(in crate::model) fn rename_workspace(&mut self, workspace_id: String, name: String) {
        let Some(workspace) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == workspace_id)
                .cloned()
        }) else {
            return;
        };
        let default = workspace
            .folders
            .iter()
            .find(|folder| folder.is_default)
            .cloned();
        let request_id = self
            .workspace_form
            .as_ref()
            .and_then(|form| {
                form.rename_request_id
                    .clone()
                    .or_else(|| form.request_id.clone())
            })
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let request = MachineWorkspaceRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace.id.clone(),
            name,
            icon: workspace.icon,
            appearance: workspace.appearance,
            folder_id: default
                .as_ref()
                .map(|folder| folder.id.clone())
                .unwrap_or_default(),
            folder_name: default
                .as_ref()
                .map(|folder| folder.name.clone())
                .unwrap_or_default(),
            folder_path: default
                .as_ref()
                .map(|folder| folder.path.clone())
                .unwrap_or_default(),
            default_format: workspace.default_format,
            file_organization: workspace.file_organization,
        };
        self.send(
            request_id,
            Purpose::Rename {
                workspace: workspace.id,
            },
            Command::UpdateWorkspace(request),
        );
    }

    pub fn open_icon_editor(&mut self, workspace_id: String) {
        if self.busy() {
            return;
        }
        let Some(workspace) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.id == workspace_id)
                .cloned()
        }) else {
            return;
        };
        self.overlay = None;
        self.workspace_form = None;
        let editor = crate::picker::editor_from_workspace(&workspace);
        let loading = editor.loading;
        self.icon_editor = Some(editor);
        let recent = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.recent_emoji.clone())
            .unwrap_or_default();
        self.picker = Some(crate::picker::PickerSession::open(
            crate::picker::PickerOrigin::Editor,
            workspace.id.clone(),
            &workspace.appearance,
            &crate::appearance::workspace_emoji(&workspace),
            recent,
        ));
        if loading {
            let _ = self.client.appearance_draft(workspace.id);
        }
    }

    pub fn save_icon_editor(&mut self) {
        if self.busy() {
            return;
        }
        let Some(editor) = self.icon_editor.as_ref() else {
            return;
        };
        if editor.loading {
            return;
        }
        let serialized = format!(
            "{}|{}",
            editor.emoji,
            serde_json::to_string(&editor.appearance).unwrap_or_default()
        );
        let request_id = if editor.submitted.as_ref() == Some(&serialized) {
            editor
                .request_id
                .clone()
                .unwrap_or_else(|| Uuid::new_v4().to_string())
        } else {
            Uuid::new_v4().to_string()
        };
        let workspace_id = editor.workspace_id.clone();
        let emoji = editor.emoji.clone();
        let appearance = editor.appearance.clone();
        if let Some(editor) = &mut self.icon_editor {
            editor.request_id = Some(request_id.clone());
            editor.submitted = Some(serialized);
            editor.error = None;
        }
        self.send(
            request_id.clone(),
            Purpose::Appearance {
                workspace: workspace_id.clone(),
                rename: None,
            },
            Command::SetAppearance(MachineWorkspaceAppearanceRequest {
                request_id,
                workspace_id,
                emoji,
                appearance,
            }),
        );
    }

    pub fn save_workspace(&mut self) {
        if self.busy() {
            return;
        }
        let Some(form) = self.workspace_form.as_ref() else {
            return;
        };
        let Some(draft) = form.draft.clone() else {
            return;
        };
        let name = form.name.text.trim().to_string();
        let path = form.path.text.trim().to_string();
        if name.is_empty() || (form.editing.is_none() && path.is_empty()) {
            return;
        }
        let serialized = format!(
            "{}|{}|{}|{}|{}|{}",
            form.editing.clone().unwrap_or_default(),
            form.replacement_for.clone().unwrap_or_default(),
            name,
            path,
            form.emoji,
            serde_json::to_string(&form.appearance).unwrap_or_default()
        );
        let request_id = if form.submitted.as_ref() == Some(&serialized) {
            form.request_id
                .clone()
                .unwrap_or_else(|| Uuid::new_v4().to_string())
        } else {
            Uuid::new_v4().to_string()
        };
        let editing = form.editing.clone();
        let replacement_for = form.replacement_for.clone();
        let emoji = form.emoji.clone();
        let appearance = form.appearance.clone();
        if let Some(form) = &mut self.workspace_form {
            form.request_id = Some(request_id.clone());
            form.submitted = Some(serialized);
            form.error = None;
        }
        if let Some(existing) = editing {
            let Some(workspace) = self.snapshot.as_ref().and_then(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.id == existing)
                    .cloned()
            }) else {
                return;
            };
            let appearance_changed = crate::appearance::workspace_emoji(&workspace) != emoji
                || workspace.appearance != appearance;
            let name_changed = workspace.name != name;
            if appearance_changed {
                if let Some(form) = &mut self.workspace_form {
                    form.pending_rename = name_changed.then(|| name.clone());
                    form.rename_request_id = name_changed.then(|| Uuid::new_v4().to_string());
                }
                self.send(
                    request_id.clone(),
                    Purpose::Appearance {
                        workspace: workspace.id.clone(),
                        rename: name_changed.then_some(name),
                    },
                    Command::SetAppearance(MachineWorkspaceAppearanceRequest {
                        request_id,
                        workspace_id: workspace.id,
                        emoji,
                        appearance,
                    }),
                );
                return;
            }
            if !name_changed {
                self.workspace_form = None;
                self.picker = None;
                return;
            }
            self.rename_workspace(workspace.id, name);
            return;
        }
        let request = MachineWorkspaceRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: draft.workspace_id.clone(),
            name,
            icon: MachineWorkspaceIcon {
                kind: MachineWorkspaceIconKind::Emoji,
                value: emoji,
            },
            appearance,
            folder_id: draft.folder_id,
            folder_name: destination::folder_name(&path),
            folder_path: path,
            default_format: MachineFormat::Best,
            file_organization: MachineFileOrganization::Automatic,
        };
        if let Some(deleted) = replacement_for {
            self.send(
                request_id.clone(),
                Purpose::Delete {
                    workspace: deleted.clone(),
                    replacement: Some(draft.workspace_id.clone()),
                },
                Command::DeleteWorkspace {
                    request_id,
                    workspace_id: deleted,
                    replacement: Some(request),
                },
            );
            return;
        }
        self.send(
            request_id,
            Purpose::Create {
                workspace: draft.workspace_id,
            },
            Command::CreateWorkspace(request),
        );
    }

    pub fn request_delete_workspace(&mut self, workspace_id: String) {
        if self.busy() {
            return;
        }
        let last = self
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.workspaces.len() == 1);
        self.overlay = None;
        if last {
            let mut form = WorkspaceForm::create();
            form.replacement_for = Some(workspace_id.clone());
            if let Some(path) = self
                .snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.workspaces.first())
                .and_then(|workspace| workspace.folders.first())
            {
                form.path = TextEdit::new(&path.path);
            }
            form.name = TextEdit::new("Downloads");
            self.workspace_form = Some(form);
            self.delete_workspace = Some(workspace_id);
            self.picker = None;
            let _ = self.client.workspace_draft();
            return;
        }
        self.delete_workspace = Some(workspace_id);
    }

    pub fn confirm_delete_workspace(&mut self) {
        if self.busy() {
            return;
        }
        let Some(workspace_id) = self.delete_workspace.clone() else {
            return;
        };
        let request_id = Uuid::new_v4().to_string();
        self.send(
            request_id.clone(),
            Purpose::Delete {
                workspace: workspace_id.clone(),
                replacement: None,
            },
            Command::DeleteWorkspace {
                request_id,
                workspace_id,
                replacement: None,
            },
        );
    }

    pub(in crate::model) fn accept_workspace_draft(
        &mut self,
        result: Result<MachineWorkspaceDraft, String>,
    ) {
        if let Some(form) = &mut self.workspace_form {
            match result {
                Ok(draft) => {
                    if form.draft.is_none() {
                        form.appearance = draft.appearance.clone();
                        if let Some(picker) = &mut self.picker {
                            picker.saved_preference = form.appearance.preference.clone();
                        }
                    }
                    form.draft = Some(draft);
                    form.draft_error = None;
                }
                Err(error) => form.draft_error = Some(error),
            }
        }
    }

    pub(in crate::model) fn accept_appearance_draft(
        &mut self,
        workspace_id: String,
        result: Result<WorkspaceAppearance, String>,
    ) {
        if let Some(editor) = &mut self.icon_editor
            && editor.workspace_id == workspace_id
        {
            match &result {
                Ok(appearance) => {
                    if editor.appearance.automatic_folder.is_none() {
                        editor.appearance.automatic_folder = appearance.automatic_folder.clone();
                    }
                    editor.loading = false;
                    editor.error = None;
                }
                Err(error) => {
                    editor.loading = false;
                    editor.error = Some(error.clone());
                }
            }
        }
        if let Some(form) = &mut self.workspace_form
            && form.editing.as_ref() == Some(&workspace_id)
            && let Ok(appearance) = &result
            && form.appearance.automatic_folder.is_none()
        {
            form.appearance.automatic_folder = appearance.automatic_folder.clone();
            if let Some(draft) = &mut form.draft {
                draft.appearance.automatic_folder = form.appearance.automatic_folder.clone();
            }
        }
    }
}
