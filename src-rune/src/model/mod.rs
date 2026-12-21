use crate::app_updates::{AppUpdates, AppUpdatesSnapshot};
use crate::backend::{Client, Command, Event};
use crate::destination::Destination;
use crate::intake::{DownloadMode, DownloadType};
use crate::library::{ListStyle, StatusFilter};
use crate::library_prefs::LibraryViews;
use crate::navigation::Location;
use crate::picker::{IconEditor, PickerSession};
use crate::preferences::{AggregateDestination, DestinationPreferences, Expansion};
use crate::row::RowMemory;
use crate::settings::{Appearance, SettingsDraft, SettingsSection, SettingsStore};
use crate::theme::Look;
use crate::tools::SetupPreference;
use opul_core::video_tools::{VideoToolsOperation, VideoToolsSnapshot};
use opul_core::{
    BuiltInToolVersions, MachineCommandReceipt, MachineDownload, MachineFormat,
    MachineSessionState, MachineSnapshot, MachineWorkspace, MachineWorkspaceDraft,
    WorkspaceAppearance,
};
use rune::{TextEdit, Tx};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc::Receiver};
use std::time::Duration;
use uuid::Uuid;

pub type Wake = Arc<Mutex<Option<rune::Waker>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    WorkspaceMenu(String),
    FolderMenu { workspace: String, folder: String },
    Destination,
    ConfirmWorkspace,
    ConfirmFolder,
    DownloadOptions,
    DownloadType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderIntent {
    Sidebar,
    Destination,
}

pub struct WorkspaceForm {
    pub editing: Option<String>,
    pub replacement_for: Option<String>,
    pub draft: Option<MachineWorkspaceDraft>,
    pub draft_error: Option<String>,
    pub name: TextEdit,
    pub path: TextEdit,
    pub emoji: String,
    pub appearance: WorkspaceAppearance,
    pub request_id: Option<String>,
    pub submitted: Option<String>,
    pub error: Option<String>,
    pub pending_rename: Option<String>,
    pub rename_request_id: Option<String>,
}

impl WorkspaceForm {
    fn create() -> Self {
        Self {
            editing: None,
            replacement_for: None,
            draft: None,
            draft_error: None,
            name: TextEdit::new(""),
            path: TextEdit::new(""),
            emoji: "📁".into(),
            appearance: WorkspaceAppearance::default(),
            request_id: None,
            submitted: None,
            error: None,
            pending_rename: None,
            rename_request_id: None,
        }
    }
}

#[derive(Clone)]
pub struct DestinationConfirm {
    pub workspace_id: String,
    pub folder_id: Option<String>,
    pub automatic: bool,
    pub error: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
enum Purpose {
    Submit {
        workspace: String,
        folder: String,
    },
    Folder {
        workspace: String,
        id: String,
        intent: FolderIntent,
    },
    Create {
        workspace: String,
    },
    Rename {
        workspace: String,
    },
    Appearance {
        workspace: String,
        rename: Option<String>,
    },
    Delete {
        workspace: String,
        replacement: Option<String>,
    },
    DefaultFolder {
        workspace: String,
        folder: String,
    },
    RemoveFolder {
        workspace: String,
        folder: String,
    },
    DefaultFormat {
        workspace: String,
    },
    Control,
    Recover,
}

#[derive(Clone)]
struct Pending {
    id: String,
    purpose: Purpose,
    command: Command,
    receipt: Option<MachineCommandReceipt>,
}

#[derive(Clone)]
enum FailedAction {
    Submit,
    Command {
        purpose: Purpose,
        command: Box<Command>,
    },
}

pub struct State {
    pub client: Client,
    pub events: Receiver<Event>,
    pub wake: Wake,
    pub snapshot: Option<MachineSnapshot>,
    pub url: TextEdit,
    pub selected_folder: Option<String>,
    pub selected_workspace: Option<String>,
    pub location: Location,
    pub expansion: Expansion,
    pub navigation_open: bool,
    pub overlay: Option<Overlay>,
    pub workspace_form: Option<WorkspaceForm>,
    pub picker: Option<PickerSession>,
    pub icon_editor: Option<IconEditor>,
    pub delete_workspace: Option<String>,
    pub destination_confirm: Option<DestinationConfirm>,
    pub temporary: Option<Destination>,
    pub last_used: Option<String>,
    pub destination_preferences: DestinationPreferences,
    pub destination_loaded: bool,
    pub destination_error: Option<String>,
    pub destination_saving: bool,
    pub pending_automatic: Option<DestinationPreferences>,
    pub selected_download: Option<String>,
    pub details_menu: bool,
    pub copied_source: bool,
    pub last_reveal: Option<String>,
    pub last_opened_tracker: Option<String>,
    pub seed_ratio: TextEdit,
    pub seed_ratio_seen: String,
    pub seed_ratio_error: Option<String>,
    pub details_files_open: bool,
    pub details_trackers_open: bool,
    restore_focus: Option<String>,
    pub error: Option<String>,
    pub startup_error: Option<String>,
    pub look: Look,
    pub reduced_motion: bool,
    pub appearance: Appearance,
    pub settings: SettingsStore,
    pub settings_open: bool,
    pub settings_section: SettingsSection,
    pub settings_draft: Option<SettingsDraft>,
    pub updates: Arc<AppUpdates>,
    pub updates_snapshot: AppUpdatesSnapshot,
    pub update_notice: Option<UpdateNotice>,
    pub update_error: Option<String>,
    pub update_restart_confirm: bool,
    pub update_restart_requested: bool,
    pub last_release_notes: Option<String>,
    pub quitting: bool,
    pub query: TextEdit,
    pub filter: StatusFilter,
    pub list_style: ListStyle,
    pub library_menu: Option<LibraryMenu>,
    pub views: LibraryViews,
    pub clock: f64,
    pub rows: RowMemory,
    pub fixtures: Option<Vec<MachineDownload>>,
    pending: Option<Pending>,
    failed_action: Option<FailedAction>,
    focus_request: Option<&'static str>,
    saw_recovery: bool,
    submitted_url: Option<String>,
    pending_confirm: Option<(String, String)>,
    pub download_type: DownloadType,
    pub format_override: Option<MachineFormat>,
    pub uncertain: Option<String>,
    pub type_choice: Option<DownloadMode>,
    pending_submit: Option<PendingSubmit>,
    failed_submit_mode: Option<DownloadMode>,
    pub video_tools: Option<VideoToolsSnapshot>,
    pub built_in_tools: Option<BuiltInToolVersions>,
    pub setup_preference: SetupPreference,
    pub setup_loaded: bool,
    pub setup_open: bool,
    pub consent_open: bool,
    pub consent_turn_off: bool,
    pub tools_error: Option<String>,
    pub tools_busy: bool,
    pub removal_open: bool,
    pub removal_turn_off: bool,
    pub tools_details_open: bool,
    pub copied_tools_details: bool,
    pub tools_update_notice: Option<String>,
    tools_notice_requested: bool,
    setup_after_add: bool,
    offered_setup: bool,
    refreshed_published_size: bool,
}

#[derive(Clone)]
enum PendingSubmit {
    Url { value: String, mode: DownloadMode },
    TorrentFile { path: PathBuf },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryMenu {
    Filter,
    View,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNotice {
    Available(String),
    Ready(String),
    Failed { version: String, message: String },
}

impl State {
    pub fn new(
        client: Client,
        events: Receiver<Event>,
        wake: Wake,
        updates: Arc<AppUpdates>,
    ) -> Self {
        let updates_snapshot = updates.snapshot();
        Self {
            updates,
            updates_snapshot,
            client,
            events,
            wake,
            snapshot: None,
            url: TextEdit::new(""),
            selected_folder: None,
            selected_workspace: None,
            location: Location::All,
            expansion: Expansion::default(),
            navigation_open: false,
            overlay: None,
            workspace_form: None,
            picker: None,
            icon_editor: None,
            delete_workspace: None,
            destination_confirm: None,
            temporary: None,
            last_used: None,
            destination_preferences: DestinationPreferences::default(),
            destination_loaded: false,
            destination_error: None,
            destination_saving: false,
            pending_automatic: None,
            selected_download: None,
            details_menu: false,
            copied_source: false,
            last_reveal: None,
            last_opened_tracker: None,
            seed_ratio: TextEdit::new(""),
            seed_ratio_seen: String::new(),
            seed_ratio_error: None,
            details_files_open: false,
            details_trackers_open: false,
            restore_focus: None,
            error: None,
            startup_error: None,
            pending: None,
            failed_action: None,
            focus_request: None,
            saw_recovery: false,
            submitted_url: None,
            pending_confirm: None,
            download_type: DownloadType::Automatic,
            format_override: None,
            uncertain: None,
            type_choice: None,
            pending_submit: None,
            failed_submit_mode: None,
            look: Look::default(),
            reduced_motion: false,
            appearance: Appearance::System,
            settings: SettingsStore::default(),
            settings_open: false,
            settings_section: SettingsSection::Appearance,
            settings_draft: None,
            update_notice: None,
            update_error: None,
            update_restart_confirm: false,
            update_restart_requested: false,
            last_release_notes: None,
            quitting: false,
            query: TextEdit::new(""),
            filter: StatusFilter::All,
            list_style: ListStyle::Cards,
            library_menu: None,
            views: LibraryViews::default(),
            clock: 0.0,
            rows: RowMemory::default(),
            fixtures: crate::fixtures::enabled().then(crate::fixtures::downloads),
            video_tools: None,
            built_in_tools: None,
            setup_preference: SetupPreference::default(),
            setup_loaded: false,
            setup_open: false,
            consent_open: false,
            consent_turn_off: false,
            tools_error: None,
            tools_busy: false,
            removal_open: false,
            removal_turn_off: false,
            tools_details_open: false,
            copied_tools_details: false,
            tools_update_notice: None,
            tools_notice_requested: false,
            setup_after_add: false,
            offered_setup: false,
            refreshed_published_size: false,
        }
    }
}

mod details;
mod intake;
mod settings;
mod tools;
mod updates;
mod workspaces;

impl State {
    pub fn focus_intake(&mut self) {
        if self.settings_open {
            self.close_settings();
        }
        self.close_details();
        self.focus_request = Some("direct-url");
    }

    pub fn focus_search(&mut self) {
        if self.settings_open {
            self.close_settings();
        }
        self.close_details();
        self.focus_request = Some("library-search");
    }
    pub fn handle_shortcut(&mut self, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        if event.is_command('n') {
            self.focus_intake();
            tx.focus_when_shown("direct-url", true);
            return true;
        }
        if event.is_command(',') {
            self.open_settings();
            tx.focus_when_shown("settings-appearance", true);
            return true;
        }
        if event.is_command('f') {
            self.focus_search();
            tx.focus_when_shown("library-search", true);
            return true;
        }
        false
    }

    pub fn workspace(&self) -> Option<&MachineWorkspace> {
        let snapshot = self.snapshot.as_ref()?;
        self.location
            .workspace(snapshot)
            .or_else(|| (snapshot.workspaces.len() == 1).then(|| &snapshot.workspaces[0]))
    }
    pub fn navigate(&mut self, location: Location) {
        self.location = location;
        if let Some(snapshot) = &self.snapshot {
            self.location.normalize(snapshot);
        }
        self.temporary = None;
        self.format_override = None;
        self.sync_destination();
        self.navigation_open = false;
        self.overlay = None;
        self.library_menu = None;
        self.filter = StatusFilter::All;
        self.close_details();
    }

    pub fn busy(&self) -> bool {
        self.quitting
            || self.pending.is_some()
            || self.startup_error.is_some()
            || self.destination_saving
            || self
                .snapshot
                .as_ref()
                .is_none_or(|s| s.session != MachineSessionState::Running)
    }

    pub fn loading(&self) -> bool {
        self.snapshot.is_none() && self.startup_error.is_none()
    }

    pub fn pending_idle(&self) -> bool {
        self.pending.is_none()
    }

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        self.clock = clock;
        let mut changed = self.refresh_updates();
        if let Some(picker) = &mut self.picker
            && picker.search.text != picker.query
        {
            picker.refresh_rows();
            changed = true;
        }
        while let Ok(event) = self.events.try_recv() {
            changed = true;
            match event {
                Event::Preferences(result) => {
                    self.expansion.loaded(result);
                    self.clean_expansion();
                    self.save_expansion();
                }
                Event::PreferencesSaved(generation, result) => {
                    self.expansion.saved(generation, result)
                }
                Event::LibraryPreferences(result) => {
                    self.views.loaded(result);
                    self.save_views();
                }
                Event::LibraryPreferencesSaved(generation, result) => {
                    self.views.aggregates_saved(generation, result)
                }
                Event::WorkspaceViewSaved(generation, workspace_id, result) => self
                    .views
                    .workspace_saved(generation, &workspace_id, result),
                Event::DestinationPreferences(result) => {
                    self.accept_destination_preferences(result)
                }
                Event::Settings(result) => self.accept_settings(result),
                Event::SettingsSaved(generation, result) => self.settings_saved(generation, result),
                Event::VideoTools(snapshot, built_in) => {
                    self.accept_video_tools(snapshot, built_in)
                }
                Event::VideoToolsFailed(error) => self.accept_video_tools_failed(error),
                Event::VideoToolsDetails(result) => self.accept_video_tools_details(result, tx),
                Event::VideoToolsUpdateNotice(result) => {
                    self.accept_video_tools_update_notice(result)
                }
                Event::SetupPreference(result) => self.accept_setup_preference(result),
                Event::SetupPreferenceSaved(result) => self.accept_setup_preference_saved(result),
                Event::DestinationPreferencesSaved(result) => {
                    self.accept_destination_preferences_saved(result)
                }
                Event::Draft(result) => self.accept_workspace_draft(result),
                Event::AppearanceDraft(workspace_id, result) => {
                    self.accept_appearance_draft(workspace_id, result)
                }
                Event::Snapshot(snapshot) => self.accept_snapshot(snapshot),
                Event::StartupFailed(error) => {
                    self.startup_error = Some(error);
                    self.pending = None;
                    self.focus_request = Some("retry-startup");
                }
                Event::Failed(error) => {
                    if self.snapshot.is_none() {
                        self.startup_error = Some(error);
                        self.focus_request = Some("retry-startup");
                    } else {
                        self.error = Some(error);
                        self.focus_request = Some("retry-command");
                    }
                    self.pending = None;
                }
                Event::Settled(id, result) => {
                    if let Some(pending) = &mut self.pending
                        && pending.id == id
                    {
                        match result {
                            Ok(receipt) => pending.receipt = Some(receipt),
                            Err(error) => {
                                let purpose = pending.purpose.clone();
                                self.failed_action =
                                    Some(if matches!(purpose, Purpose::Submit { .. }) {
                                        FailedAction::Submit
                                    } else {
                                        FailedAction::Command {
                                            purpose: purpose.clone(),
                                            command: Box::new(pending.command.clone()),
                                        }
                                    });
                                self.error = Some(error.clone());
                                if let Some(form) = &mut self.workspace_form {
                                    form.error = Some(error.clone());
                                }
                                if let Some(editor) = &mut self.icon_editor {
                                    editor.error = Some(
                                        "Couldn't save the icon. Your changes are kept here; try again."
                                            .into(),
                                    );
                                }
                                if let Some(confirm) = &mut self.destination_confirm {
                                    confirm.error =
                                        Some("Couldn't add download. Try again.".into());
                                }
                                self.pending = None;
                                self.focus_request = Some(match purpose {
                                    Purpose::Submit { .. } => "direct-url",
                                    Purpose::Recover => "acknowledge-recovery",
                                    Purpose::Create { .. }
                                    | Purpose::Rename { .. }
                                    | Purpose::Delete { .. } => "workspace-save",
                                    Purpose::Appearance { .. } => {
                                        if self.icon_editor.is_some() {
                                            "icon-save"
                                        } else {
                                            "workspace-save"
                                        }
                                    }
                                    Purpose::Folder { .. }
                                    | Purpose::DefaultFolder { .. }
                                    | Purpose::RemoveFolder { .. }
                                    | Purpose::DefaultFormat { .. }
                                    | Purpose::Control => "retry-command",
                                });
                            }
                        }
                    }
                }
            }
            self.settle();
        }
        if let Some(key) = self.restore_focus.take() {
            tx.focus_when_shown(key, true);
            changed = true;
        }
        if let Some(key) = self.focus_request.take() {
            tx.focus_when_shown(key, true);
            changed = true;
        }
        match (&self.fixtures, &self.snapshot) {
            (Some(fixtures), _) => {
                changed |= self.rows.observe(fixtures, clock);
            }
            (None, Some(snapshot)) => {
                changed |= self.rows.observe(
                    snapshot
                        .workspaces
                        .iter()
                        .flat_map(|workspace| workspace.downloads.iter()),
                    clock,
                );
            }
            (None, None) => {
                changed |= self.rows.observe(std::iter::empty(), clock);
            }
        }
        if let Some(wait) = self.rows.next_wake(clock) {
            tx.wake_after(Duration::from_secs_f64(wait.max(1.0 / 120.0)));
        }
        self.maybe_refresh_published_size();
        if changed {
            tx.animated();
        }
        changed
    }
    fn accept_snapshot(&mut self, snapshot: MachineSnapshot) {
        if let Some(current) = &self.snapshot
            && (snapshot.boot_id != current.boot_id || snapshot.sequence <= current.sequence)
        {
            return;
        }
        let previous = self.snapshot.as_ref().map(|current| current.session);
        self.snapshot = Some(snapshot);
        self.startup_error = None;
        let session = self.snapshot.as_ref().expect("snapshot").session;
        if session == MachineSessionState::RecoveryRequired && !self.saw_recovery {
            self.saw_recovery = true;
            self.focus_request = Some("acknowledge-recovery");
        } else if session == MachineSessionState::Running
            && previous != Some(MachineSessionState::Running)
        {
            self.saw_recovery = false;
            self.focus_request = Some("direct-url");
        }
        self.views
            .observe_snapshot(self.snapshot.as_ref().expect("snapshot"));
        let workspace_ids: Vec<String> = self
            .snapshot
            .as_ref()
            .expect("snapshot")
            .workspaces
            .iter()
            .map(|workspace| workspace.id.clone())
            .collect();
        let folders: Vec<(String, String)> = self
            .snapshot
            .as_ref()
            .expect("snapshot")
            .workspaces
            .iter()
            .flat_map(|workspace| {
                workspace
                    .folders
                    .iter()
                    .map(|folder| (workspace.id.clone(), folder.id.clone()))
            })
            .collect();
        self.location
            .normalize(self.snapshot.as_ref().expect("snapshot"));
        if let Some(Overlay::WorkspaceMenu(id) | Overlay::FolderMenu { workspace: id, .. }) =
            &self.overlay
            && !workspace_ids.iter().any(|item| item == id)
        {
            self.overlay = None;
        }
        if let Some(Overlay::FolderMenu { workspace, folder }) = &self.overlay
            && !folders
                .iter()
                .any(|(item, saved)| item == workspace && saved == folder)
        {
            self.overlay = None;
        }
        if self
            .selected_download
            .as_ref()
            .is_some_and(|id| self.download(id).is_none())
        {
            let restore = self.details_focus_return();
            self.close_details();
            self.restore_focus = Some(restore);
        } else {
            self.sync_seed_ratio();
        }
        self.sync_destination();
        let before = self.expansion.desired.clone();
        self.clean_expansion();
        if before != self.expansion.desired {
            self.save_expansion();
        }
        if let AggregateDestination::Workspace { workspace_id } =
            &self.destination_preferences.aggregate_destination
            && self.destination_loaded
            && !workspace_ids.iter().any(|id| id == workspace_id)
        {
            let preferences = DestinationPreferences {
                aggregate_destination: AggregateDestination::Prompt,
            };
            self.destination_preferences = preferences.clone();
            self.save_destination_preferences(preferences);
        }
    }

    fn settle(&mut self) {
        let committed = self
            .pending
            .as_ref()
            .and_then(|p| p.receipt.as_ref())
            .zip(self.snapshot.as_ref())
            .is_some_and(|(r, s)| s.revision >= r.revision);
        if !committed {
            return;
        }
        let pending = self.pending.take().expect("committed pending command");
        match pending.purpose.clone() {
            Purpose::Submit { workspace, folder } => {
                if self
                    .submitted_url
                    .as_ref()
                    .is_some_and(|submitted| self.url.text.trim() == submitted)
                {
                    self.url = TextEdit::new("");
                }
                self.submitted_url = None;
                self.pending_submit = None;
                self.failed_submit_mode = None;
                self.download_type = DownloadType::Automatic;
                self.uncertain = None;
                self.type_choice = None;
                self.last_used = Some(workspace.clone());
                self.temporary = Some(Destination {
                    workspace_id: workspace,
                    folder_id: folder,
                });
                self.destination_confirm = None;
                self.sync_destination();
                if self.setup_after_add {
                    self.setup_after_add = false;
                    self.execute_tools(VideoToolsOperation::SetUp);
                }
            }
            Purpose::Folder {
                workspace,
                id,
                intent,
            } => {
                if self.snapshot.as_ref().is_some_and(|s| {
                    s.workspaces
                        .iter()
                        .any(|w| w.id == workspace && w.folders.iter().any(|f| f.id == id))
                }) {
                    match intent {
                        FolderIntent::Sidebar => {
                            self.navigate(Location::Folder(workspace.clone(), id));
                            self.expansion.set(workspace, true);
                            self.save_expansion();
                        }
                        FolderIntent::Destination => {
                            if self.snapshot.as_ref().is_some_and(|s| {
                                s.workspaces
                                    .iter()
                                    .any(|w| w.id == workspace && w.folders.len() > 1)
                            }) {
                                self.expansion.set(workspace.clone(), true);
                                self.save_expansion();
                            }
                            self.select_destination(workspace, id);
                        }
                    }
                } else {
                    self.pending = Some(pending);
                    return;
                }
            }
            Purpose::Create { workspace } => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.workspaces.iter().any(|w| w.id == workspace))
                {
                    self.workspace_form = None;
                    self.picker = None;
                    self.navigate(Location::Workspace(workspace));
                } else {
                    self.pending = Some(pending);
                    return;
                }
            }
            Purpose::Rename { workspace } => {
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.workspaces.iter().any(|w| w.id == workspace))
                {
                    self.workspace_form = None;
                    self.picker = None;
                } else {
                    self.pending = Some(pending);
                    return;
                }
            }
            Purpose::Appearance { workspace, rename } => {
                let expected = match &pending.command {
                    Command::SetAppearance(request) => {
                        Some((request.emoji.clone(), request.appearance.clone()))
                    }
                    _ => None,
                };
                let saved = self.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.workspaces.iter().any(|item| {
                        item.id == workspace
                            && expected.as_ref().is_none_or(|(emoji, appearance)| {
                                item.icon.value == *emoji && item.appearance == *appearance
                            })
                    })
                });
                if !saved {
                    self.pending = Some(pending);
                    return;
                }
                self.icon_editor = None;
                self.picker = None;
                if let Some(name) = rename {
                    if let Some(form) = &mut self.workspace_form {
                        form.pending_rename = None;
                        if form.rename_request_id.is_none() {
                            form.rename_request_id = Some(Uuid::new_v4().to_string());
                        }
                    }
                    self.rename_workspace(workspace, name);
                    return;
                }
                self.workspace_form = None;
            }
            Purpose::Delete {
                workspace,
                replacement,
            } => {
                let gone = self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.workspaces.iter().all(|w| w.id != workspace));
                let replaced = replacement.as_ref().is_none_or(|id| {
                    self.snapshot
                        .as_ref()
                        .is_some_and(|s| s.workspaces.iter().any(|w| &w.id == id))
                });
                if gone && replaced {
                    self.delete_workspace = None;
                    self.workspace_form = None;
                    if let Some(replacement) = replacement {
                        self.navigate(Location::Workspace(replacement));
                    } else {
                        self.location.normalize(self.snapshot.as_ref().unwrap());
                        self.temporary = None;
                        self.sync_destination();
                    }
                } else {
                    self.pending = Some(pending);
                    return;
                }
            }
            Purpose::DefaultFolder { workspace, folder } => {
                let confirmed = self.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot.workspaces.iter().any(|item| {
                        item.id == workspace
                            && item
                                .folders
                                .iter()
                                .any(|saved| saved.id == folder && saved.is_default)
                    })
                });
                if !confirmed {
                    self.pending = Some(pending);
                    return;
                }
                self.overlay = None;
                self.sync_destination();
            }
            Purpose::RemoveFolder { workspace, folder } => {
                let removed = self.snapshot.as_ref().is_some_and(|s| {
                    s.workspaces.iter().all(|w| {
                        w.id != workspace || w.folders.iter().all(|item| item.id != folder)
                    })
                });
                if removed {
                    self.overlay = None;
                    if let Some(snapshot) = &self.snapshot {
                        self.location.normalize(snapshot);
                    }
                    self.sync_destination();
                } else {
                    self.pending = Some(pending);
                    return;
                }
            }
            Purpose::DefaultFormat { .. } => {
                self.format_override = None;
                self.overlay = None;
            }
            Purpose::Control | Purpose::Recover => {}
        }
        self.failed_action = None;
    }

    fn send(&mut self, id: String, purpose: Purpose, command: Command) {
        if self.quitting || self.pending.is_some() {
            return;
        }
        match self.client.execute(id.clone(), command.clone()) {
            Ok(()) => {
                self.error = None;
                self.pending = Some(Pending {
                    id,
                    purpose,
                    command,
                    receipt: None,
                });
            }
            Err(error) => {
                self.failed_action = Some(if matches!(purpose, Purpose::Submit { .. }) {
                    FailedAction::Submit
                } else {
                    FailedAction::Command {
                        purpose,
                        command: Box::new(command),
                    }
                });
                self.error = Some(error);
                self.focus_request = Some("retry-command");
            }
        }
    }
    pub fn recover(&mut self) {
        if self.quitting
            || self.pending.is_some()
            || self
                .snapshot
                .as_ref()
                .is_none_or(|snapshot| snapshot.session != MachineSessionState::RecoveryRequired)
        {
            return;
        }
        self.send(
            Uuid::new_v4().to_string(),
            Purpose::Recover,
            Command::Recover,
        );
    }

    pub fn retry_startup(&mut self) {
        if self.quitting || self.startup_error.is_none() {
            return;
        }
        self.startup_error = None;
        if let Err(error) = self.client.retry_open() {
            self.startup_error = Some(error);
            self.focus_request = Some("retry-startup");
        }
    }

    pub fn retry_command(&mut self) {
        let Some(failed) = self.failed_action.clone() else {
            return;
        };
        match failed {
            FailedAction::Submit => {
                if let Some(mode) = self.failed_submit_mode {
                    self.submit_mode(mode);
                } else {
                    self.submit();
                }
            }
            FailedAction::Command {
                purpose: Purpose::Recover,
                ..
            } => self.recover(),
            FailedAction::Command {
                purpose,
                mut command,
            } => {
                if self.busy() {
                    return;
                }
                let id = Uuid::new_v4().to_string();
                command.set_request_id(id.clone());
                self.send(id, purpose, *command);
            }
        }
    }

    pub fn can_retry_command(&self) -> bool {
        self.error.is_some() && self.failed_action.is_some() && !self.quitting
    }
    pub fn shutdown(&mut self) {
        if !self.quitting {
            self.quitting = true;
            if let Err(error) = self.client.wait_for_shutdown() {
                eprintln!("Rune shutdown failed: {error}");
                std::process::exit(1);
            }
        }
    }
}
