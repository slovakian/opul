use super::{
    DestinationConfirm, FailedAction, FolderIntent, Overlay, PendingSubmit, Purpose, State,
};
use crate::backend::Command;
use crate::destination::{self, Destination};
use crate::intake::{self, DownloadMode, DownloadType};
use crate::navigation::Location;
use crate::preferences::{AggregateDestination, DestinationPreferences};
use crate::tools::{needs_consent, video_turned_off};
use opul_core::video_tools::VideoToolsOperation;
use opul_core::{
    MachineFolderRequest, MachineFormat, MachineMediaItem, MachineMediaPolicy, MachineMediaRequest,
    MachineTorrentRequest, MachineWorkspace,
};
use rune::Tx;
use std::path::PathBuf;
use uuid::Uuid;

impl State {
    pub fn destination(&self) -> Option<(&MachineWorkspace, &opul_core::MachineFolder)> {
        destination::resolve(
            self.snapshot.as_ref()?,
            &self.location,
            &self.destination_preferences.aggregate_destination,
            self.temporary.as_ref(),
        )
    }

    pub fn destination_label(&self) -> String {
        destination::label(self.destination(), &self.location)
    }
    pub fn workspace_default_format(&self) -> MachineFormat {
        self.destination()
            .map(|(workspace, _)| workspace.default_format)
            .or_else(|| {
                self.snapshot.as_ref().and_then(|snapshot| {
                    destination::recommended_workspace(
                        snapshot,
                        &self.destination_preferences.aggregate_destination,
                        self.last_used.as_deref(),
                    )
                    .map(|workspace| workspace.default_format)
                })
            })
            .unwrap_or(MachineFormat::Best)
    }

    pub fn selected_format(&self) -> MachineFormat {
        self.format_override
            .unwrap_or_else(|| self.workspace_default_format())
    }

    pub fn choose_format(&mut self, format: Option<MachineFormat>) {
        self.format_override = format.filter(|choice| *choice != self.workspace_default_format());
        self.overlay = None;
    }

    pub fn set_workspace_default_format(&mut self) {
        if self.busy() {
            return;
        }
        let Some((workspace, _)) = self.destination() else {
            return;
        };
        let format = self.selected_format();
        if format == workspace.default_format {
            self.format_override = None;
            self.overlay = None;
            return;
        }
        let workspace_id = workspace.id.clone();
        let request_id = Uuid::new_v4().to_string();
        self.send(
            request_id.clone(),
            Purpose::DefaultFormat {
                workspace: workspace_id.clone(),
            },
            Command::SetDefaultFormat {
                request_id,
                workspace_id,
                format,
            },
        );
    }

    pub(in crate::model) fn sync_destination(&mut self) {
        if let Some(temporary) = &self.temporary
            && self.snapshot.as_ref().is_none_or(|snapshot| {
                destination::resolve(
                    snapshot,
                    &self.location,
                    &self.destination_preferences.aggregate_destination,
                    Some(temporary),
                )
                .is_none_or(|(workspace, folder)| {
                    workspace.id != temporary.workspace_id || folder.id != temporary.folder_id
                })
            })
        {
            self.temporary = None;
        }
        let resolved = self
            .destination()
            .map(|(workspace, folder)| (workspace.id.clone(), folder.id.clone()));
        self.selected_workspace = resolved.as_ref().map(|(id, _)| id.clone());
        self.selected_folder = resolved.map(|(_, id)| id);
    }

    pub fn select_destination(&mut self, workspace_id: String, folder_id: String) {
        self.temporary = Some(Destination {
            workspace_id,
            folder_id,
        });
        self.overlay = None;
        self.sync_destination();
    }
    pub(in crate::model) fn accept_destination_preferences(
        &mut self,
        result: Result<DestinationPreferences, String>,
    ) {
        match result {
            Ok(preferences) => {
                self.destination_preferences = preferences;
                self.destination_loaded = true;
                self.destination_error = None;
                if let Some(draft) = &mut self.settings_draft
                    && !draft.destination_edited
                {
                    draft.destination = self.destination_preferences.aggregate_destination.clone();
                    draft.opened_destination = draft.destination.clone();
                }
            }
            Err(error) => {
                self.destination_loaded = false;
                self.destination_error =
                    Some(format!("Couldn't read destination preferences: {error}"));
            }
        }
        self.sync_destination();
    }

    pub fn retry_destination_preferences(&mut self) {
        if self.destination_loaded {
            if let Some(pending) = self.pending_automatic.clone() {
                self.save_destination_preferences(pending);
            }
        } else if let Err(error) = self.client.read_destination_preferences() {
            self.destination_error = Some(error);
        }
    }

    pub(in crate::model) fn save_destination_preferences(
        &mut self,
        preferences: DestinationPreferences,
    ) {
        self.destination_saving = true;
        if let Err(error) = self.client.save_destination_preferences(preferences) {
            self.destination_saving = false;
            self.destination_error = Some(error);
        }
    }
    pub fn submit(&mut self) {
        if self.busy() {
            return;
        }
        let value = self.url.text.trim().to_string();
        if value.is_empty() {
            return;
        }
        let mode = self
            .download_type
            .mode()
            .or_else(|| intake::download_mode(&value));
        let Some(mode) = mode else {
            self.uncertain = Some(value);
            self.type_choice = None;
            self.overlay = Some(Overlay::DownloadType);
            return;
        };
        self.submit_mode(mode);
    }

    pub(in crate::model) fn submit_mode(&mut self, mode: DownloadMode) {
        if self.busy() {
            return;
        }
        let value = self.url.text.trim().to_string();
        if value.is_empty() {
            return;
        }
        if let Err(error) = intake::valid_link(&value, mode) {
            self.error = Some(error);
            self.failed_action = Some(FailedAction::Submit);
            self.failed_submit_mode = Some(mode);
            self.focus_request = Some("direct-url");
            return;
        }
        self.pending_submit = Some(PendingSubmit::Url { value, mode });
        self.dispatch_pending();
    }

    pub fn choose_download_type(&mut self, kind: DownloadType) {
        self.download_type = kind;
        self.overlay = None;
    }

    pub fn choose_uncertain_type(&mut self, mode: DownloadMode) {
        self.type_choice = Some(mode);
    }

    pub fn confirm_uncertain_type(&mut self) {
        if self.busy() {
            return;
        }
        let Some(value) = self.uncertain.clone() else {
            return;
        };
        let Some(mode) = self.type_choice else {
            return;
        };
        if let Err(error) = intake::valid_link(&value, mode) {
            self.error = Some(error);
            self.failed_action = Some(FailedAction::Submit);
            self.failed_submit_mode = Some(mode);
            self.focus_request = Some("direct-url");
            self.uncertain = None;
            self.type_choice = None;
            self.overlay = None;
            return;
        }
        self.uncertain = None;
        self.type_choice = None;
        self.overlay = None;
        self.pending_submit = Some(PendingSubmit::Url { value, mode });
        self.dispatch_pending();
    }

    pub fn cancel_uncertain_type(&mut self) {
        self.uncertain = None;
        self.type_choice = None;
        self.overlay = None;
        self.focus_request = Some("direct-url");
    }

    pub fn open_torrent(&mut self, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        self.overlay = None;
        tx.open_file(
            rune::FileDialogOptions {
                title: "Open a torrent".into(),
                ..Default::default()
            }
            .filter("Torrent", &["torrent"]),
            |state: &mut Self, result, _| match result {
                Ok(Some(path)) => state.add_torrent_path(path),
                Ok(None) => {}
                Err(error) => state.error = Some(error.to_string()),
            },
        );
    }

    pub(in crate::model) fn add_torrent_path(&mut self, path: PathBuf) {
        if self.busy() {
            return;
        }
        if let Some(error) = intake::torrent_file_error(&path) {
            self.error = Some(error);
            self.failed_action = None;
            return;
        }
        if !path.is_file() {
            self.error = Some("Choose a .torrent file smaller than 16 MB.".into());
            return;
        }
        self.pending_submit = Some(PendingSubmit::TorrentFile { path });
        self.dispatch_pending();
    }

    pub(in crate::model) fn dispatch_pending(&mut self) {
        if let Some((workspace, folder)) = self.destination() {
            let workspace = workspace.id.clone();
            let folder = folder.id.clone();
            self.submit_to(workspace, folder);
            return;
        }
        self.open_destination_confirm();
    }

    pub(in crate::model) fn open_destination_confirm(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let Some(workspace) = destination::recommended_workspace(
            snapshot,
            &self.destination_preferences.aggregate_destination,
            self.last_used.as_deref(),
        ) else {
            self.error = Some("Choose a Workspace or Saved Folder before downloading.".into());
            self.failed_action = Some(FailedAction::Submit);
            self.focus_request = Some("direct-url");
            return;
        };
        let folder_id = workspace
            .folders
            .iter()
            .find(|folder| folder.is_default)
            .map(|folder| folder.id.clone());
        self.destination_confirm = Some(DestinationConfirm {
            workspace_id: workspace.id.clone(),
            folder_id,
            automatic: false,
            error: None,
        });
        self.overlay = None;
    }

    pub fn confirm_destination(&mut self) {
        if self.busy() {
            return;
        }
        let Some(confirm) = self.destination_confirm.clone() else {
            return;
        };
        let Some(folder_id) = confirm.folder_id.clone() else {
            return;
        };
        if confirm.automatic {
            if !self.destination_loaded {
                if let Some(dialog) = &mut self.destination_confirm {
                    dialog.error = Some(
                        "Couldn't save the automatic workspace until preferences can be read."
                            .into(),
                    );
                }
                return;
            }
            let preferences = DestinationPreferences {
                aggregate_destination: AggregateDestination::Workspace {
                    workspace_id: confirm.workspace_id.clone(),
                },
            };
            self.pending_automatic = Some(preferences.clone());
            self.pending_confirm = Some((confirm.workspace_id, folder_id));
            self.save_destination_preferences(preferences);
            return;
        }
        self.submit_to(confirm.workspace_id, folder_id);
    }

    pub(in crate::model) fn submit_to(&mut self, workspace_id: String, folder_id: String) {
        let Some(pending) = self.pending_submit.clone() else {
            let value = self.url.text.trim().to_string();
            let mode = self
                .download_type
                .mode()
                .or_else(|| intake::download_mode(&value))
                .unwrap_or(DownloadMode::Direct);
            self.pending_submit = Some(PendingSubmit::Url { value, mode });
            self.submit_to(workspace_id, folder_id);
            return;
        };
        if matches!(
            pending,
            PendingSubmit::Url {
                mode: DownloadMode::Page,
                ..
            }
        ) && let Some(snapshot) = &self.video_tools
        {
            if video_turned_off(&snapshot.state) {
                self.error = Some("Needs video tools. Turn on in Settings › Tools.".into());
                self.failed_action = Some(FailedAction::Submit);
                self.failed_submit_mode = Some(DownloadMode::Page);
                self.focus_request = Some("direct-url");
                return;
            }
            if needs_consent(&snapshot.state) && !self.setup_after_add {
                self.pending_submit = Some(pending);
                self.consent_open = true;
                self.consent_turn_off = false;
                self.focus_request = Some("consent-download");
                if snapshot.published_size.is_none() {
                    self.execute_tools(VideoToolsOperation::RefreshPublishedSize);
                }
                return;
            }
        }
        let request_id = Uuid::new_v4().to_string();
        let command = match pending {
            PendingSubmit::TorrentFile { path } => {
                self.submitted_url = None;
                Command::AddTorrentFile {
                    request_id: request_id.clone(),
                    workspace_id: workspace_id.clone(),
                    folder_id: folder_id.clone(),
                    path,
                }
            }
            PendingSubmit::Url { value, mode } => {
                self.submitted_url = Some(value.clone());
                match mode {
                    DownloadMode::Torrent => Command::AddTorrent(MachineTorrentRequest {
                        request_id: request_id.clone(),
                        expected_revision: None,
                        workspace_id: workspace_id.clone(),
                        folder_id: folder_id.clone(),
                        source: value,
                        metainfo: None,
                        seed_ratio_limit: None,
                    }),
                    DownloadMode::Direct | DownloadMode::Page => {
                        let url = url::Url::parse(&value).expect("validated URL");
                        let title = url
                            .path_segments()
                            .and_then(|mut parts| parts.next_back())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Download")
                            .to_string();
                        let format = self
                            .snapshot
                            .as_ref()
                            .and_then(|snapshot| {
                                snapshot
                                    .workspaces
                                    .iter()
                                    .find(|workspace| workspace.id == workspace_id)
                            })
                            .map(|workspace| {
                                self.format_override.unwrap_or(workspace.default_format)
                            })
                            .unwrap_or(MachineFormat::Best);
                        let request = MachineMediaRequest {
                            request_id: request_id.clone(),
                            expected_revision: None,
                            workspace_id: workspace_id.clone(),
                            folder_id: folder_id.clone(),
                            format: if mode == DownloadMode::Page {
                                format
                            } else {
                                MachineFormat::Original
                            },
                            policy: MachineMediaPolicy {
                                download_subtitles: false,
                                subtitle_languages: Vec::new(),
                                embed_subtitles: false,
                                write_thumbnail: false,
                                write_metadata: false,
                                filename_template: "%(title)s.%(ext)s".into(),
                                user_agent: None,
                            },
                            items: vec![MachineMediaItem {
                                url: url.to_string(),
                                title: if mode == DownloadMode::Page {
                                    url.to_string()
                                } else {
                                    title
                                },
                                page_url: url.to_string(),
                                thumbnail_url: None,
                                extractor: None,
                                playlist_index: None,
                            }],
                        };
                        if mode == DownloadMode::Page {
                            Command::AddVideo(request)
                        } else {
                            Command::Add(request)
                        }
                    }
                }
            }
        };
        self.send(
            request_id,
            Purpose::Submit {
                workspace: workspace_id,
                folder: folder_id,
            },
            command,
        );
    }

    pub fn choose_folder(&mut self, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        let Some(workspace) = self.workspace() else {
            return;
        };
        let workspace_id = workspace.id.clone();
        self.choose_folder_for(workspace_id, FolderIntent::Sidebar, tx);
    }

    pub fn choose_destination_folder(&mut self, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        let workspace_id = self
            .destination()
            .map(|(workspace, _)| workspace.id.clone())
            .or_else(|| {
                self.snapshot.as_ref().and_then(|snapshot| {
                    destination::recommended_workspace(
                        snapshot,
                        &self.destination_preferences.aggregate_destination,
                        self.last_used.as_deref(),
                    )
                    .map(|workspace| workspace.id.clone())
                })
            });
        let Some(workspace_id) = workspace_id else {
            return;
        };
        self.overlay = None;
        self.choose_folder_for(workspace_id, FolderIntent::Destination, tx);
    }

    pub fn choose_folder_for(&mut self, workspace_id: String, intent: FolderIntent, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        tx.open_folder(
            rune::FileDialogOptions {
                title: "Add a Saved Folder".into(),
                ..Default::default()
            },
            move |state: &mut Self, result, _| match result {
                Ok(Some(path)) => state.add_folder(&workspace_id, path, intent),
                Ok(None) => {}
                Err(error) => state.error = Some(error.to_string()),
            },
        );
    }

    pub(in crate::model) fn add_folder(
        &mut self,
        workspace_id: &str,
        path: PathBuf,
        intent: FolderIntent,
    ) {
        if self.busy() {
            return;
        }
        let Some(workspace) = self
            .snapshot
            .as_ref()
            .and_then(|s| s.workspaces.iter().find(|w| w.id == workspace_id))
        else {
            return;
        };
        if let Some(folder) = workspace
            .folders
            .iter()
            .find(|f| std::path::Path::new(&f.path) == path)
        {
            match intent {
                FolderIntent::Sidebar => {
                    self.navigate(Location::Folder(workspace.id.clone(), folder.id.clone()));
                }
                FolderIntent::Destination => {
                    self.select_destination(workspace.id.clone(), folder.id.clone());
                }
            }
            return;
        }
        let id = Uuid::new_v4().to_string();
        let request_id = Uuid::new_v4().to_string();
        let request = MachineFolderRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace.id.clone(),
            folder_id: id.clone(),
            name: destination::folder_name(&path.to_string_lossy()),
            path: path.to_string_lossy().into_owned(),
        };
        self.send(
            request_id,
            Purpose::Folder {
                workspace: workspace_id.into(),
                id,
                intent,
            },
            Command::Folder(request),
        );
    }

    pub(in crate::model) fn accept_destination_preferences_saved(
        &mut self,
        result: Result<(), String>,
    ) {
        self.destination_saving = false;
        match result {
            Ok(()) => {
                self.destination_error = None;
                if let Some(preferences) = self.pending_automatic.take() {
                    self.destination_preferences = preferences;
                    if let Some(draft) = &mut self.settings_draft
                        && !draft.destination_edited
                    {
                        draft.destination =
                            self.destination_preferences.aggregate_destination.clone();
                        draft.opened_destination = draft.destination.clone();
                    }
                }
                if let Some(confirm) = &mut self.destination_confirm {
                    confirm.error = None;
                }
                if let Some((workspace, folder)) = self.pending_confirm.take() {
                    self.submit_to(workspace, folder);
                }
            }
            Err(error) => {
                self.destination_error =
                    Some(format!("Couldn't write preferences. Try again. {error}"));
                if let Some(confirm) = &mut self.destination_confirm {
                    confirm.error = Some("Couldn't write preferences. Try again.".into());
                }
            }
        }
    }
}
