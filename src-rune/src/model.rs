use crate::app_updates::{AppUpdates, AppUpdatesSnapshot, Phase};
use crate::backend::{Client, Command, DownloadAction, Event};
use crate::destination::{self, Destination};
use crate::intake::{self, DownloadMode, DownloadType};
use crate::library::{Display, ListStyle, StatusFilter};
use crate::library_prefs::LibraryViews;
use crate::navigation::Location;
use crate::picker::{IconEditor, PickerSession};
use crate::preferences::{AggregateDestination, DestinationPreferences, Expansion, Startup};
use crate::row::RowMemory;
use crate::settings::{AppSettings, Appearance, SettingsDraft, SettingsSection, SettingsStore};
use crate::theme::Look;
use crate::tools::{SetupPreference, needs_consent, video_turned_off};
use opul_core::video_tools::{VideoToolsOperation, VideoToolsSnapshot, VideoToolsState};
use opul_core::{
    BuiltInToolVersions, MachineCommandReceipt, MachineDownload, MachineDownloadCommand,
    MachineFileOrganization, MachineFolderRequest, MachineFormat, MachineMediaItem,
    MachineMediaPolicy, MachineMediaRequest, MachineSessionState, MachineSnapshot, MachineSource,
    MachineTorrentRequest, MachineWorkspace, MachineWorkspaceAppearanceRequest,
    MachineWorkspaceDraft, MachineWorkspaceIcon, MachineWorkspaceIconKind, MachineWorkspaceRequest,
    WorkspaceAppearance,
};
use opul_core::{MachineGrouping, MachineLayout, MachineSort};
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

    pub fn display(&self) -> Display {
        self.views.display(&self.location, self.snapshot.as_ref())
    }

    pub fn visible_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            crate::library::visible_downloads(
                snapshot,
                &self.location,
                self.query.text.trim(),
                self.filter,
                self.display().sort,
            )
            .len()
        })
    }

    pub fn set_layout(&mut self, layout: MachineLayout) {
        let mut display = self.display();
        display.layout = layout;
        self.apply_display(display);
    }

    pub fn set_sort(&mut self, sort: MachineSort) {
        let mut display = self.display();
        display.sort = sort;
        self.apply_display(display);
    }

    pub fn set_grouping(&mut self, grouping: MachineGrouping) {
        let mut display = self.display();
        display.grouping = grouping;
        self.apply_display(display);
    }

    fn apply_display(&mut self, display: Display) {
        self.views.set_display(&self.location, display);
        self.save_views();
    }

    fn save_views(&mut self) {
        if let Some((generation, preferences)) = self.views.write_aggregates()
            && let Err(error) = self
                .client
                .save_library_preferences(generation, preferences)
        {
            self.views.aggregates_saved(generation, Err(error));
        }
        for (generation, workspace_id, display) in self.views.pending_workspace_writes() {
            if let Err(error) =
                self.client
                    .set_workspace_view(generation, workspace_id.clone(), display)
            {
                self.views
                    .workspace_saved(generation, &workspace_id, Err(error));
            }
        }
    }

    fn apply_session_settings(&mut self) {
        self.look = self.settings.session.look;
        self.reduced_motion = self.settings.session.reduced_motion;
        self.appearance = self.settings.session.theme;
        self.list_style = self.settings.session.list_style;
    }

    fn persist_live_settings(&mut self) {
        let mut next = self.settings.session.clone();
        next.look = self.look;
        next.reduced_motion = self.reduced_motion;
        next.theme = self.appearance;
        next.list_style = self.list_style;
        self.settings.replace(next);
        if let Some(draft) = &mut self.settings_draft {
            draft.settings.look = self.look;
            draft.settings.reduced_motion = self.reduced_motion;
            draft.settings.theme = self.appearance;
            draft.settings.list_style = self.list_style;
        }
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if let Some((generation, settings)) = self.settings.write()
            && let Err(error) = self.client.save_settings(generation, settings)
        {
            self.settings.saved(generation, Err(error));
        }
    }

    fn accept_settings(&mut self, result: Result<AppSettings, String>) {
        self.settings.loaded(result);
        if self.settings.loaded {
            self.apply_session_settings();
            self.refresh_unedited_settings_draft();
            self.save_settings();
            let _ = self.client.apply_live_settings(
                self.settings.session.download_bps(),
                self.settings.session.upload_bps(),
                self.settings.session.concurrent_downloads,
            );
        }
    }

    fn refresh_unedited_settings_draft(&mut self) {
        let Some(draft) = &mut self.settings_draft else {
            return;
        };
        let session = &self.settings.session;
        if draft.settings.look == draft.opened.look {
            draft.settings.look = session.look;
        }
        if draft.settings.reduced_motion == draft.opened.reduced_motion {
            draft.settings.reduced_motion = session.reduced_motion;
        }
        if draft.settings.theme == draft.opened.theme {
            draft.settings.theme = session.theme;
        }
        if draft.settings.list_style == draft.opened.list_style {
            draft.settings.list_style = session.list_style;
        }
        if draft.settings.max_download_kbps == draft.opened.max_download_kbps {
            draft.settings.max_download_kbps = session.max_download_kbps;
            draft.download_kbps = TextEdit::new(session.max_download_kbps.to_string());
        }
        if draft.settings.max_upload_kbps == draft.opened.max_upload_kbps {
            draft.settings.max_upload_kbps = session.max_upload_kbps;
            draft.upload_kbps = TextEdit::new(session.max_upload_kbps.to_string());
        }
        if draft.settings.concurrent_downloads == draft.opened.concurrent_downloads {
            draft.settings.concurrent_downloads = session.concurrent_downloads;
        }
        if draft.settings.listen_port == draft.opened.listen_port {
            draft.settings.listen_port = session.listen_port;
            draft.listen_port = TextEdit::new(session.listen_port.to_string());
        }
        if draft.settings.randomize_port == draft.opened.randomize_port {
            draft.settings.randomize_port = session.randomize_port;
        }
        if draft.settings.enable_dht == draft.opened.enable_dht {
            draft.settings.enable_dht = session.enable_dht;
        }
        if draft.settings.max_connections == draft.opened.max_connections {
            draft.settings.max_connections = session.max_connections;
            draft.max_connections = TextEdit::new(session.max_connections.to_string());
        }
        draft.opened = session.clone();
    }

    fn settings_saved(&mut self, generation: u64, result: Result<(), String>) {
        let closing = self
            .settings_draft
            .as_ref()
            .is_some_and(|draft| draft.saving);
        self.settings.saved(generation, result.clone());
        if let Some(draft) = &mut self.settings_draft {
            draft.saving = false;
            match result {
                Ok(()) => {
                    draft.error = None;
                    if closing {
                        self.settings_draft = None;
                        self.settings_open = false;
                        self.focus_request = Some("open-settings");
                    }
                }
                Err(error) => {
                    draft.error = Some(format!("Couldn't write preferences. Try again. {error}"));
                }
            }
        }
    }

    pub fn retry_settings(&mut self) {
        if self.settings.loaded {
            if self.settings.retry() {
                self.save_settings();
            }
        } else if let Err(error) = self.client.read_settings() {
            self.settings.error = Some(error);
        }
    }

    pub fn set_look(&mut self, look: Look) {
        self.look = look;
        self.persist_live_settings();
    }

    pub fn cycle_look(&mut self) {
        self.set_look(self.look.next());
    }

    pub fn set_list_style(&mut self, list_style: ListStyle) {
        self.list_style = list_style;
        self.persist_live_settings();
    }

    pub fn cycle_list_style(&mut self) {
        self.set_list_style(self.list_style.next());
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        self.persist_live_settings();
    }

    pub fn toggle_reduced_motion(&mut self) {
        self.set_reduced_motion(!self.reduced_motion);
    }

    pub fn open_settings(&mut self) {
        self.close_details();
        self.library_menu = None;
        self.overlay = None;
        self.settings_open = true;
        self.settings_section = SettingsSection::Appearance;
        self.settings_draft = Some(SettingsDraft::open(
            self.settings.session.clone(),
            self.destination_preferences.aggregate_destination.clone(),
            self.expansion.desired.workspace_expansion_startup,
        ));
        self.focus_request = Some("settings-appearance");
    }

    pub fn close_settings(&mut self) {
        if self
            .settings_draft
            .as_ref()
            .is_some_and(|draft| draft.saving)
        {
            return;
        }
        self.settings_open = false;
        self.settings_draft = None;
        self.focus_request = Some("open-settings");
    }

    pub fn save_settings_draft(&mut self) {
        let Some(draft) = self.settings_draft.as_mut() else {
            return;
        };
        let parsed = match draft.parsed() {
            Ok(settings) => settings,
            Err(error) => {
                draft.error = Some(error);
                return;
            }
        };
        let destination = if draft.destination_edited {
            draft.destination.clone()
        } else {
            self.destination_preferences.aggregate_destination.clone()
        };
        let startup = if draft.startup_edited {
            draft.startup
        } else {
            self.expansion.desired.workspace_expansion_startup
        };
        draft.saving = true;
        draft.error = None;
        self.settings.replace(parsed.clone());
        self.apply_session_settings();
        self.save_settings();
        if destination != self.destination_preferences.aggregate_destination {
            self.destination_preferences.aggregate_destination = destination.clone();
            self.save_destination_preferences(DestinationPreferences {
                aggregate_destination: destination,
            });
            self.sync_destination();
        }
        if startup != self.expansion.desired.workspace_expansion_startup {
            self.set_startup(startup);
        }
        let _ = self.client.apply_live_settings(
            parsed.download_bps(),
            parsed.upload_bps(),
            parsed.concurrent_downloads,
        );
        if !self.settings.loaded {
            if let Some(draft) = &mut self.settings_draft {
                draft.saving = false;
                draft.error =
                    Some("Settings are unavailable until preferences can be read.".into());
            }
            return;
        }
        if !self.settings.saving && self.settings.error.is_none() {
            self.settings_draft = None;
            self.settings_open = false;
            self.focus_request = Some("open-settings");
        }
    }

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

    pub fn refresh_updates(&mut self) -> bool {
        let snapshot = self.updates.snapshot();
        if snapshot == self.updates_snapshot {
            self.sync_update_notice();
            return false;
        }
        self.updates_snapshot = snapshot;
        self.sync_update_notice();
        true
    }

    fn sync_update_notice(&mut self) {
        match &self.updates_snapshot.phase {
            Phase::Available { version } => {
                if self.update_notice.is_none()
                    && let Ok(Some(claimed)) = self.updates.take_notice()
                {
                    self.update_notice = Some(UpdateNotice::Available(claimed));
                } else if matches!(
                    &self.update_notice,
                    Some(UpdateNotice::Available(current)) if current != version
                ) {
                    self.update_notice = None;
                }
            }
            Phase::Ready { version } => {
                self.update_notice = Some(UpdateNotice::Ready(version.clone()));
            }
            Phase::DownloadFailed {
                version,
                automatic: false,
                message,
            } => {
                self.update_notice = Some(UpdateNotice::Failed {
                    version: version.clone(),
                    message: message.clone(),
                });
            }
            Phase::Downloading {
                automatic: false, ..
            } => {}
            _ => {
                if matches!(
                    self.update_notice,
                    Some(UpdateNotice::Ready(_) | UpdateNotice::Failed { .. })
                ) {
                    self.update_notice = None;
                }
            }
        }
    }

    pub fn check_for_updates(&mut self) {
        self.update_error = None;
        self.updates_snapshot = self.updates.check(crate::app_updates::Origin::Manual);
        self.sync_update_notice();
    }

    pub fn check_for_updates_from_menu(&mut self) {
        self.open_settings();
        self.settings_section = crate::settings::SettingsSection::Updates;
        self.focus_request = Some("settings-updates");
        self.check_for_updates();
    }

    pub fn download_update(&mut self) {
        match self.updates.download(false) {
            Ok(snapshot) => {
                self.update_error = None;
                self.updates_snapshot = snapshot;
            }
            Err(error) => self.update_error = Some(error),
        }
        self.sync_update_notice();
    }

    pub fn configure_updates(&mut self, check_automatically: bool, install_automatically: bool) {
        match self
            .updates
            .configure(check_automatically, install_automatically)
        {
            Ok(snapshot) => {
                self.update_error = None;
                self.updates_snapshot = snapshot;
            }
            Err(error) => self.update_error = Some(error),
        }
        self.sync_update_notice();
    }

    pub fn activate_update_notice(&mut self, tx: &mut Tx) {
        match self.update_notice.clone() {
            Some(UpdateNotice::Available(_) | UpdateNotice::Failed { .. }) => {
                self.download_update()
            }
            Some(UpdateNotice::Ready(_)) => self.request_update_restart(tx),
            None => {}
        }
    }

    pub fn dismiss_update_notice(&mut self) {
        self.update_notice = None;
    }

    pub fn active_download_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            snapshot
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.downloads.iter())
                .filter(|download| crate::library::is_active(download.state))
                .count()
        })
    }

    pub fn request_update_restart(&mut self, tx: &mut Tx) {
        if self.updates.ready_version().is_none() {
            self.update_error = Some("There's no update waiting to finish.".into());
            return;
        }
        if self.active_download_count() > 0 {
            self.update_restart_confirm = true;
            return;
        }
        self.confirm_update_restart(tx);
    }

    pub fn cancel_update_restart(&mut self) {
        self.update_restart_confirm = false;
    }

    pub fn confirm_update_restart(&mut self, tx: &mut Tx) {
        self.update_restart_confirm = false;
        if self.updates.ready_version().is_none() {
            self.update_error = Some("There's no update waiting to finish.".into());
            return;
        }
        self.shutdown();
        self.update_restart_requested = true;
        // Headless and unit tests stop at the core Stopped barrier. A packaged
        // process has to quit so Rune can start the replaced bundle again.
        if cfg!(test) || rune::is_headless() {
            return;
        }
        tx.relaunch();
    }

    pub fn open_release_notes(&mut self, url: &str) {
        self.last_release_notes = Some(url.to_string());
        if cfg!(test) || rune::is_headless() {
            return;
        }
        #[cfg(target_os = "macos")]
        let opener = "open";
        #[cfg(not(target_os = "macos"))]
        let opener = "xdg-open";
        if let Err(error) = std::process::Command::new(opener).arg(url).status() {
            self.update_error = Some(error.to_string());
        }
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

    pub fn retry_views(&mut self) {
        if self.views.loaded {
            if self.views.retry() {
                self.save_views();
            }
        } else if let Err(error) = self.client.read_library_preferences() {
            self.views.error = Some(error);
        }
    }

    pub fn workspace(&self) -> Option<&MachineWorkspace> {
        let snapshot = self.snapshot.as_ref()?;
        self.location
            .workspace(snapshot)
            .or_else(|| (snapshot.workspaces.len() == 1).then(|| &snapshot.workspaces[0]))
    }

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

    fn sync_destination(&mut self) {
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

    pub fn count(&self, location: &Location) -> usize {
        self.snapshot.as_ref().map_or(0, |s| {
            s.workspaces
                .iter()
                .map(|w| {
                    w.downloads
                        .iter()
                        .filter(|d| location.includes(w, d))
                        .count()
                })
                .sum()
        })
    }

    pub fn breadcrumb(&self) -> String {
        match &self.location {
            Location::All => "All".into(),
            Location::InProgress => "In progress".into(),
            Location::Completed => "Completed".into(),
            Location::Workspace(_) => self
                .workspace()
                .map_or_else(|| "All".into(), |w| w.name.clone()),
            Location::Folder(_, id) => self.workspace().map_or_else(
                || "All".into(),
                |w| {
                    format!(
                        "{} › {}",
                        w.name,
                        w.folders
                            .iter()
                            .find(|f| &f.id == id)
                            .map_or("", |f| &f.name)
                    )
                },
            ),
        }
    }

    pub fn toggle_expansion(&mut self, id: String) {
        self.expansion.toggle(id);
        self.save_expansion();
    }

    pub fn set_startup(&mut self, startup: Startup) {
        self.expansion.startup(startup);
        if let Some(draft) = &mut self.settings_draft
            && !draft.startup_edited
        {
            draft.startup = startup;
            draft.opened_startup = startup;
        }
        self.save_expansion();
    }

    fn save_expansion(&mut self) {
        if let Some((generation, preferences)) = self.expansion.write()
            && let Err(error) = self.client.save_preferences(generation, preferences)
        {
            self.expansion.saved(generation, Err(error));
        }
    }

    pub fn retry_expansion(&mut self) {
        if self.expansion.loaded {
            self.save_expansion();
        } else if let Err(error) = self.client.read_preferences() {
            self.expansion.error = Some(error);
        }
    }

    fn clean_expansion(&mut self) {
        if let Some(snapshot) = &self.snapshot {
            self.expansion
                .retain(&snapshot.workspaces.iter().map(|w| w.id.clone()).collect());
        }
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

    pub fn library_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            snapshot
                .workspaces
                .iter()
                .map(|workspace| workspace.downloads.len())
                .sum()
        })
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
                Event::VideoToolsFailed(error) => {
                    self.tools_busy = false;
                    self.tools_error = Some(error);
                }
                Event::VideoToolsDetails(result) => match result {
                    Ok(details) => {
                        tx.copy(details);
                        self.copied_tools_details = true;
                    }
                    Err(error) => {
                        self.tools_error = Some(error);
                    }
                },
                Event::VideoToolsUpdateNotice(result) => {
                    self.tools_notice_requested = false;
                    if let Ok(Some(notice)) = result {
                        self.tools_update_notice = Some(notice.version);
                    }
                }
                Event::SetupPreference(result) => self.accept_setup_preference(result),
                Event::SetupPreferenceSaved(result) => {
                    if let Err(error) = result {
                        self.tools_error = Some(format!("Couldn't remember Setup: {error}"));
                    }
                }
                Event::DestinationPreferencesSaved(result) => {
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
                                confirm.error =
                                    Some("Couldn't write preferences. Try again.".into());
                            }
                        }
                    }
                }
                Event::Draft(result) => {
                    if let Some(form) = &mut self.workspace_form {
                        match result {
                            Ok(draft) => {
                                if form.draft.is_none() {
                                    form.appearance = draft.appearance.clone();
                                    if let Some(picker) = &mut self.picker {
                                        picker.saved_preference =
                                            form.appearance.preference.clone();
                                    }
                                }
                                form.draft = Some(draft);
                                form.draft_error = None;
                            }
                            Err(error) => form.draft_error = Some(error),
                        }
                    }
                }
                Event::AppearanceDraft(workspace_id, result) => {
                    if let Some(editor) = &mut self.icon_editor
                        && editor.workspace_id == workspace_id
                    {
                        match &result {
                            Ok(appearance) => {
                                if editor.appearance.automatic_folder.is_none() {
                                    editor.appearance.automatic_folder =
                                        appearance.automatic_folder.clone();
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
                            draft.appearance.automatic_folder =
                                form.appearance.automatic_folder.clone();
                        }
                    }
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
        let downloads: Vec<MachineDownload> = if let Some(fixtures) = &self.fixtures {
            fixtures.clone()
        } else {
            self.snapshot
                .as_ref()
                .map(|snapshot| {
                    snapshot
                        .workspaces
                        .iter()
                        .flat_map(|workspace| workspace.downloads.iter().cloned())
                        .collect()
                })
                .unwrap_or_default()
        };
        changed |= self.rows.observe(&downloads, clock);
        if let Some(wait) = self.rows.next_wake(clock) {
            tx.wake_after(Duration::from_secs_f64(wait.max(1.0 / 120.0)));
        }
        self.maybe_refresh_published_size();
        if changed {
            tx.animated();
        }
        changed
    }

    fn accept_destination_preferences(&mut self, result: Result<DestinationPreferences, String>) {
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

    fn save_destination_preferences(&mut self, preferences: DestinationPreferences) {
        self.destination_saving = true;
        if let Err(error) = self.client.save_destination_preferences(preferences) {
            self.destination_saving = false;
            self.destination_error = Some(error);
        }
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

    fn submit_mode(&mut self, mode: DownloadMode) {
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

    fn add_torrent_path(&mut self, path: PathBuf) {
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

    fn dispatch_pending(&mut self) {
        if let Some((workspace, folder)) = self.destination() {
            let workspace = workspace.id.clone();
            let folder = folder.id.clone();
            self.submit_to(workspace, folder);
            return;
        }
        self.open_destination_confirm();
    }

    fn open_destination_confirm(&mut self) {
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

    fn submit_to(&mut self, workspace_id: String, folder_id: String) {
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

    fn add_folder(&mut self, workspace_id: &str, path: PathBuf, intent: FolderIntent) {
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

    fn rename_workspace(&mut self, workspace_id: String, name: String) {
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
        if let Some(form) = &mut self.workspace_form {
            form.request_id = Some(request_id.clone());
            form.submitted = Some(serialized);
            form.error = None;
        }
        let editing = self
            .workspace_form
            .as_ref()
            .and_then(|form| form.editing.clone());
        let replacement_for = self
            .workspace_form
            .as_ref()
            .and_then(|form| form.replacement_for.clone());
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
            let appearance_changed = crate::appearance::workspace_emoji(&workspace)
                != self
                    .workspace_form
                    .as_ref()
                    .map(|form| form.emoji.clone())
                    .unwrap_or_default()
                || workspace.appearance
                    != self
                        .workspace_form
                        .as_ref()
                        .map(|form| form.appearance.clone())
                        .unwrap_or_default();
            let name_changed = workspace.name != name;
            if appearance_changed {
                let emoji = self
                    .workspace_form
                    .as_ref()
                    .map(|form| form.emoji.clone())
                    .unwrap_or_else(|| "📁".into());
                let appearance = self
                    .workspace_form
                    .as_ref()
                    .map(|form| form.appearance.clone())
                    .unwrap_or_default();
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
                value: self
                    .workspace_form
                    .as_ref()
                    .map(|form| form.emoji.clone())
                    .unwrap_or_else(|| "📁".into()),
            },
            appearance: self
                .workspace_form
                .as_ref()
                .map(|form| form.appearance.clone())
                .unwrap_or(draft.appearance),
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

    pub fn download(&self, id: &str) -> Option<&opul_core::MachineDownload> {
        self.snapshot
            .as_ref()?
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .downloads
                    .iter()
                    .find(|download| download.id == id)
            })
    }

    pub fn download_workspace(
        &self,
        id: &str,
    ) -> Option<(&MachineWorkspace, &opul_core::MachineDownload)> {
        self.snapshot
            .as_ref()?
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .downloads
                    .iter()
                    .find(|download| download.id == id)
                    .map(|download| (workspace, download))
            })
    }

    pub fn details_focus_return(&self) -> String {
        if let Some(id) = &self.selected_download
            && self.download_row_visible(id)
        {
            return format!("download-{id}");
        }
        if self.navigation_open {
            "open-navigation".into()
        } else {
            "nav-all".into()
        }
    }

    fn download_row_visible(&self, id: &str) -> bool {
        self.snapshot.as_ref().is_some_and(|snapshot| {
            crate::library::visible_downloads(
                snapshot,
                &self.location,
                self.query.text.trim(),
                self.filter,
                self.display().sort,
            )
            .iter()
            .any(|(_, download)| download.id == id)
        })
    }

    pub fn open_details(&mut self, download_id: String) {
        if self.download(&download_id).is_none() {
            return;
        }
        self.selected_download = Some(download_id);
        self.details_menu = false;
        self.copied_source = false;
        self.details_files_open = false;
        self.details_trackers_open = false;
        self.seed_ratio_error = None;
        self.overlay = None;
        self.library_menu = None;
        self.navigation_open = false;
        self.seed_ratio_seen.clear();
        self.sync_seed_ratio();
    }

    pub fn close_details(&mut self) {
        self.selected_download = None;
        self.details_menu = false;
        self.copied_source = false;
        self.details_files_open = false;
        self.details_trackers_open = false;
        self.seed_ratio = TextEdit::new("");
        self.seed_ratio_seen.clear();
        self.seed_ratio_error = None;
    }

    fn sync_seed_ratio(&mut self) {
        let Some(id) = self.selected_download.clone() else {
            return;
        };
        let Some(download) = self.download(&id) else {
            return;
        };
        if download.source != MachineSource::Torrent {
            return;
        }
        let saved = download
            .seed_ratio_limit
            .map(|value| value.to_string())
            .unwrap_or_default();
        if self.seed_ratio_seen != saved {
            self.seed_ratio_seen = saved.clone();
            self.seed_ratio = TextEdit::new(&saved);
            self.seed_ratio_error = None;
        }
    }

    pub fn save_seed_ratio(&mut self) {
        if self.busy() {
            return;
        }
        let Some(download_id) = self.selected_download.clone() else {
            return;
        };
        let Some(download) = self.download(&download_id) else {
            self.close_details();
            return;
        };
        if download.source != MachineSource::Torrent {
            return;
        }
        let editable = download.capabilities.can_stop_seeding
            || download.capabilities.can_start_seeding
            || download.capabilities.can_pause
            || download.capabilities.can_resume;
        if !editable {
            return;
        }
        let trimmed = self.seed_ratio.text.trim().to_string();
        let limit = if trimmed.is_empty() {
            None
        } else {
            match trimmed.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                _ => {
                    self.seed_ratio_error = Some(
                        "Enter a positive ratio, or leave the field empty to keep seeding.".into(),
                    );
                    return;
                }
            }
        };
        self.seed_ratio_error = None;
        let request_id = Uuid::new_v4().to_string();
        self.send(
            request_id.clone(),
            Purpose::Control,
            Command::SetSeedRatio {
                request: MachineDownloadCommand {
                    request_id,
                    expected_revision: None,
                    download_id,
                },
                limit,
            },
        );
    }

    pub fn toggle_details_files(&mut self) {
        if self.selected_download.is_some() {
            self.details_files_open = !self.details_files_open;
        }
    }

    pub fn toggle_details_trackers(&mut self) {
        if self.selected_download.is_some() {
            self.details_trackers_open = !self.details_trackers_open;
        }
    }

    pub fn open_tracker(&mut self, download_id: &str, tracker: &str, tx: &mut Tx) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if self.selected_download.as_deref() != Some(download_id)
            || !download.trackers.iter().any(|item| item == tracker)
        {
            return;
        }
        self.last_opened_tracker = Some(tracker.to_string());
        let web_tracker = tracker.starts_with("http://") || tracker.starts_with("https://");
        if web_tracker && let Err(error) = tx.open_url(tracker) {
            self.error = Some(error.to_string());
        }
    }

    pub fn copy_source(&mut self, download_id: &str, tx: &mut Tx) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if download.source_url.is_empty() {
            return;
        }
        tx.copy(download.source_url.clone());
        self.copied_source = true;
    }

    pub fn reveal_output(&mut self, download_id: &str) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if !download.capabilities.can_reveal_output {
            return;
        }
        let Some(path) = download.output_path.clone() else {
            return;
        };
        self.last_reveal = Some(path.clone());
        if cfg!(test) || rune::is_headless() {
            return;
        }
        if let Err(error) = reveal_in_file_manager(&path) {
            self.error = Some(error);
        }
    }

    pub fn control(&mut self, download_id: String, action: DownloadAction) {
        if self.busy() {
            return;
        }
        let Some(download) = self.download(&download_id) else {
            if self.selected_download.as_deref() == Some(download_id.as_str()) {
                self.close_details();
            }
            return;
        };
        let allowed = match action {
            DownloadAction::Pause => download.capabilities.can_pause,
            DownloadAction::Resume => download.capabilities.can_resume,
            DownloadAction::Cancel => download.capabilities.can_cancel,
            DownloadAction::Retry => download.capabilities.can_retry,
            DownloadAction::Remove => download.capabilities.can_remove,
            DownloadAction::StartSeeding => download.capabilities.can_start_seeding,
            DownloadAction::StopSeeding => download.capabilities.can_stop_seeding,
        };
        if !allowed {
            return;
        }
        let id = Uuid::new_v4().to_string();
        let request = MachineDownloadCommand {
            request_id: id.clone(),
            expected_revision: None,
            download_id,
        };
        self.send(id, Purpose::Control, Command::Download(request, action));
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
                match command.as_mut() {
                    Command::Add(request) | Command::AddVideo(request) => {
                        request.request_id = id.clone();
                    }
                    Command::AddTorrent(request) => request.request_id = id.clone(),
                    Command::AddTorrentFile { request_id, .. } => *request_id = id.clone(),
                    Command::Folder(request)
                    | Command::DefaultFolder(request)
                    | Command::RemoveFolder(request) => request.request_id = id.clone(),
                    Command::CreateWorkspace(request) | Command::UpdateWorkspace(request) => {
                        request.request_id = id.clone();
                    }
                    Command::SetAppearance(request) => request.request_id = id.clone(),
                    Command::DeleteWorkspace { request_id, .. } => *request_id = id.clone(),
                    Command::Download(request, _) => request.request_id = id.clone(),
                    Command::SetSeedRatio { request, .. } => request.request_id = id.clone(),
                    Command::SetDefaultFormat { request_id, .. } => *request_id = id.clone(),
                    Command::Recover => {}
                }
                self.send(id, purpose, *command);
            }
        }
    }

    pub fn can_retry_command(&self) -> bool {
        self.error.is_some() && self.failed_action.is_some() && !self.quitting
    }

    fn accept_video_tools(&mut self, snapshot: VideoToolsSnapshot, built_in: BuiltInToolVersions) {
        if self
            .video_tools
            .as_ref()
            .is_some_and(|current| snapshot.sequence < current.sequence)
        {
            return;
        }
        let previous = self
            .video_tools
            .as_ref()
            .map(|current| current.state.clone());
        self.video_tools = Some(snapshot);
        self.built_in_tools = Some(built_in);
        self.tools_busy = false;
        if matches!(previous, Some(VideoToolsState::SettingUp { .. }))
            && matches!(
                self.video_tools.as_ref().map(|snapshot| &snapshot.state),
                Some(VideoToolsState::Ready { .. })
            )
            && !self.setup_open
        {
            self.error = None;
        }
        if !matches!(
            self.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready { .. } | VideoToolsState::NotWorking { .. })
        ) {
            self.removal_open = false;
            self.removal_turn_off = false;
        }
        if !matches!(
            self.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::NotWorking { .. })
        ) {
            self.tools_details_open = false;
            self.copied_tools_details = false;
        }
        self.maybe_offer_setup();
        self.maybe_refresh_published_size();
        self.maybe_claim_tools_update_notice();
    }

    fn accept_setup_preference(&mut self, result: Result<SetupPreference, String>) {
        match result {
            Ok(preference) => {
                self.setup_preference = preference;
                self.setup_loaded = true;
                self.maybe_offer_setup();
            }
            Err(error) => {
                self.tools_error = Some(format!("Couldn't read Setup preference: {error}"));
            }
        }
    }

    fn maybe_offer_setup(&mut self) {
        if self.offered_setup || !self.setup_loaded {
            return;
        }
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        if self.setup_preference.shown {
            self.offered_setup = true;
            return;
        }
        self.offered_setup = true;
        self.setup_preference.shown = true;
        if let Err(error) = self
            .client
            .save_setup_preference(self.setup_preference.clone())
        {
            self.tools_error = Some(error);
        }
        if !matches!(
            snapshot.state,
            VideoToolsState::Ready { .. } | VideoToolsState::TurnedOff
        ) {
            self.open_setup();
        }
    }

    fn maybe_refresh_published_size(&mut self) {
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        if self.refreshed_published_size || snapshot.published_size.is_some() {
            return;
        }
        if matches!(
            snapshot.state,
            VideoToolsState::NotSetUp | VideoToolsState::TurnedOff
        ) && (self.setup_open
            || self.consent_open
            || (self.settings_open
                && self.settings_section == crate::settings::SettingsSection::Tools))
        {
            self.refreshed_published_size = true;
            self.execute_tools(VideoToolsOperation::RefreshPublishedSize);
        }
    }

    pub fn open_setup(&mut self) {
        self.close_details();
        self.settings_open = false;
        self.settings_draft = None;
        self.library_menu = None;
        self.overlay = None;
        self.setup_open = true;
        self.focus_request = Some("setup-download");
        self.maybe_refresh_published_size();
    }

    pub fn close_setup(&mut self) {
        self.setup_open = false;
        self.focus_request = Some("direct-url");
    }

    pub fn decline_setup(&mut self, turn_off: bool) {
        if turn_off {
            self.execute_tools(VideoToolsOperation::TurnOff);
        }
        self.close_setup();
    }

    pub fn execute_tools(&mut self, operation: VideoToolsOperation) {
        self.tools_error = None;
        self.tools_busy = !matches!(
            operation,
            VideoToolsOperation::SetKeepUpToDate { .. } | VideoToolsOperation::RefreshPublishedSize
        );
        if let Err(error) = self.client.execute_video_tools(operation) {
            self.tools_busy = false;
            self.tools_error = Some(error);
        }
    }

    pub fn open_removal(&mut self) {
        self.removal_open = true;
        self.removal_turn_off = false;
        self.tools_error = None;
        self.focus_request = Some("tools-remove-confirm");
    }

    pub fn cancel_removal(&mut self) {
        self.removal_open = false;
        self.removal_turn_off = false;
        self.focus_request = Some("settings-remove-tools");
    }

    pub fn remove_tools(&mut self, turn_off: bool) {
        self.tools_error = None;
        self.tools_busy = true;
        if let Err(error) = self.client.remove_video_tools(turn_off) {
            self.tools_busy = false;
            self.tools_error = Some(error);
        }
    }

    pub fn confirm_removal(&mut self) {
        self.remove_tools(self.removal_turn_off);
    }

    pub fn copy_tools_details(&mut self) {
        self.copied_tools_details = false;
        if let Err(error) = self.client.video_tools_details() {
            self.tools_error = Some(error);
        }
    }

    pub fn activate_tools_update_notice(&mut self) {
        self.tools_update_notice = None;
        self.execute_tools(VideoToolsOperation::Update);
        self.open_settings();
        self.settings_section = crate::settings::SettingsSection::Tools;
    }

    pub fn dismiss_tools_update_notice(&mut self) {
        self.tools_update_notice = None;
    }

    fn maybe_claim_tools_update_notice(&mut self) {
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        let available = !snapshot.keep_up_to_date
            && matches!(
                snapshot.state,
                VideoToolsState::Ready {
                    update_flag: opul_core::video_tools::UpdateFlag::Available { .. },
                    ..
                }
            );
        if !available {
            if snapshot.keep_up_to_date
                || !matches!(
                    snapshot.state,
                    VideoToolsState::Ready {
                        update_flag: opul_core::video_tools::UpdateFlag::Available { .. },
                        ..
                    }
                )
            {
                self.tools_update_notice = None;
            }
            return;
        }
        if self.tools_update_notice.is_some() || self.tools_notice_requested {
            return;
        }
        self.tools_notice_requested = true;
        if let Err(error) = self.client.take_video_tools_update_notice() {
            self.tools_notice_requested = false;
            self.tools_error = Some(error);
        }
    }

    pub fn accept_consent(&mut self) {
        self.consent_open = false;
        self.setup_after_add = true;
        if let Some((workspace, folder)) = self.destination() {
            let workspace = workspace.id.clone();
            let folder = folder.id.clone();
            self.submit_to(workspace, folder);
        } else {
            self.dispatch_pending();
        }
    }

    pub fn decline_consent(&mut self) {
        if self.consent_turn_off {
            self.execute_tools(VideoToolsOperation::TurnOff);
        }
        self.consent_open = false;
        self.consent_turn_off = false;
        self.pending_submit = None;
        self.setup_after_add = false;
        self.focus_request = Some("direct-url");
    }

    pub fn recover_waiting_tools(&mut self, retry: bool) {
        self.execute_tools(if retry {
            VideoToolsOperation::Retry
        } else {
            VideoToolsOperation::SetUp
        });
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

fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", path])
            .status()
            .map_err(|error| error.to_string())
            .and_then(|status| {
                status
                    .success()
                    .then_some(())
                    .ok_or_else(|| "Couldn't reveal this download.".into())
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let parent = std::path::Path::new(path)
            .parent()
            .unwrap_or_else(|| std::path::Path::new(path));
        std::process::Command::new("xdg-open")
            .arg(parent)
            .status()
            .map_err(|error| error.to_string())
            .and_then(|status| {
                status
                    .success()
                    .then_some(())
                    .ok_or_else(|| "Couldn't reveal this download.".into())
            })
    }
}
