use crate::backend::{Client, Command, DownloadAction, Event};
use crate::library::{Display, ListStyle, StatusFilter};
use crate::library_prefs::LibraryViews;
use crate::navigation::Location;
use crate::preferences::{Expansion, Startup};
use crate::theme::Look;
use opul_core::{
    MachineCommandReceipt, MachineDownloadCommand, MachineFolderRequest, MachineFormat,
    MachineMediaItem, MachineMediaPolicy, MachineMediaRequest, MachineSessionState,
    MachineSnapshot, MachineWorkspace,
};
use opul_core::{MachineGrouping, MachineLayout, MachineSort};
use rune::{TextEdit, Tx};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc::Receiver};
use uuid::Uuid;

pub type Wake = Arc<Mutex<Option<rune::Waker>>>;

#[derive(Clone, PartialEq, Eq)]
enum Purpose {
    Submit,
    Folder(String, String),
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
    pub location: Location,
    pub expansion: Expansion,
    pub navigation_open: bool,
    pub workspace_menu: Option<String>,
    pub error: Option<String>,
    pub startup_error: Option<String>,
    pub look: Look,
    pub reduced_motion: bool,
    pub quitting: bool,
    pub query: TextEdit,
    pub filter: StatusFilter,
    pub list_style: ListStyle,
    pub library_menu: Option<LibraryMenu>,
    pub views: LibraryViews,
    pending: Option<Pending>,
    failed_action: Option<FailedAction>,
    focus_request: Option<&'static str>,
    saw_recovery: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryMenu {
    Filter,
    View,
}

impl State {
    pub fn new(client: Client, events: Receiver<Event>, wake: Wake) -> Self {
        Self {
            client,
            events,
            wake,
            snapshot: None,
            url: TextEdit::new(""),
            selected_folder: None,
            location: Location::All,
            expansion: Expansion::default(),
            navigation_open: false,
            workspace_menu: None,
            error: None,
            startup_error: None,
            pending: None,
            failed_action: None,
            focus_request: None,
            saw_recovery: false,
            look: Look::default(),
            reduced_motion: false,
            quitting: false,
            query: TextEdit::new(""),
            filter: StatusFilter::All,
            list_style: ListStyle::Cards,
            library_menu: None,
            views: LibraryViews::default(),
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
        self.location.workspace(snapshot).or_else(|| {
            // The baseline has an unambiguous contextual destination with one Workspace.
            (snapshot.workspaces.len() == 1).then(|| &snapshot.workspaces[0])
        })
    }

    pub fn navigate(&mut self, location: Location) {
        self.location = location;
        if let Some(snapshot) = &self.snapshot {
            self.location.normalize(snapshot);
        }
        self.sync_destination();
        self.navigation_open = false;
        self.workspace_menu = None;
        self.library_menu = None;
        self.filter = StatusFilter::All;
    }

    fn sync_destination(&mut self) {
        self.selected_folder = self
            .workspace()
            .and_then(|w| {
                if let Location::Folder(_, folder) = &self.location {
                    w.folders.iter().find(|f| &f.id == folder)
                } else {
                    w.folders.iter().find(|f| f.is_default)
                }
            })
            .map(|f| f.id.clone());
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

    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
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
                                self.failed_action = Some(if purpose == Purpose::Submit {
                                    FailedAction::Submit
                                } else {
                                    FailedAction::Command {
                                        purpose: purpose.clone(),
                                        command: Box::new(pending.command.clone()),
                                    }
                                });
                                self.error = Some(error);
                                self.pending = None;
                                self.focus_request = Some(match purpose {
                                    Purpose::Submit => "direct-url",
                                    Purpose::Recover => "acknowledge-recovery",
                                    Purpose::Folder(_, _) | Purpose::Control => "retry-command",
                                });
                            }
                        }
                    }
                }
            }
            self.settle();
        }
        if let Some(key) = self.focus_request.take() {
            tx.focus_when_shown(key, true);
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
        let snapshot = self.snapshot.as_ref().unwrap();
        if snapshot.session == MachineSessionState::RecoveryRequired && !self.saw_recovery {
            self.saw_recovery = true;
            self.focus_request = Some("acknowledge-recovery");
        } else if snapshot.session == MachineSessionState::Running
            && previous != Some(MachineSessionState::Running)
        {
            self.saw_recovery = false;
            self.focus_request = Some("direct-url");
        }
        self.views.observe_snapshot(snapshot);
        self.location.normalize(snapshot);
        if self
            .workspace_menu
            .as_ref()
            .is_some_and(|id| !snapshot.workspaces.iter().any(|w| &w.id == id))
        {
            self.workspace_menu = None;
        }
        self.sync_destination();
        // Telemetry does not initiate writes. Only confirmed membership changes do.
        let before = self.expansion.desired.clone();
        self.clean_expansion();
        if before != self.expansion.desired {
            self.save_expansion();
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
        match self
            .pending
            .take()
            .expect("committed pending command")
            .purpose
        {
            Purpose::Submit => self.url = TextEdit::new(""),
            Purpose::Folder(workspace, id) => {
                if self.snapshot.as_ref().is_some_and(|s| {
                    s.workspaces
                        .iter()
                        .any(|w| w.id == workspace && w.folders.iter().any(|f| f.id == id))
                }) {
                    self.navigate(Location::Folder(workspace.clone(), id));
                    self.expansion.set(workspace, true);
                    self.save_expansion();
                }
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
                self.failed_action = Some(if purpose == Purpose::Submit {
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
        let value = self.url.text.trim();
        let url = match url::Url::parse(value) {
            Ok(url)
                if matches!(url.scheme(), "http" | "https")
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none() =>
            {
                url
            }
            _ => {
                self.error = Some("Enter a direct HTTP or HTTPS file link.".into());
                self.failed_action = Some(FailedAction::Submit);
                self.focus_request = Some("direct-url");
                return;
            }
        };
        let Some(workspace) = self.workspace() else {
            self.error = Some("Choose a Workspace or Saved Folder before downloading.".into());
            self.failed_action = Some(FailedAction::Submit);
            self.focus_request = Some("direct-url");
            return;
        };
        let Some(folder_id) = &self.selected_folder else {
            return;
        };
        let request_id = Uuid::new_v4().to_string();
        let title = url
            .path_segments()
            .and_then(|mut parts| parts.next_back())
            .filter(|s| !s.is_empty())
            .unwrap_or("Download")
            .to_string();
        let request = MachineMediaRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace.id.clone(),
            folder_id: folder_id.clone(),
            format: MachineFormat::Original,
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
                title,
                page_url: url.to_string(),
                thumbnail_url: None,
                extractor: None,
                playlist_index: None,
            }],
        };
        self.send(request_id, Purpose::Submit, Command::Add(request));
    }

    pub fn choose_folder(&mut self, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        let Some(workspace) = self.workspace() else {
            return;
        };
        let workspace_id = workspace.id.clone();
        self.choose_folder_for(workspace_id, tx);
    }

    pub fn choose_folder_for(&mut self, workspace_id: String, tx: &mut Tx) {
        if self.busy() {
            return;
        }
        tx.open_folder(
            rune::FileDialogOptions {
                title: "Add a Saved Folder".into(),
                ..Default::default()
            },
            move |state: &mut Self, result, _| match result {
                Ok(Some(path)) => state.add_folder(&workspace_id, path),
                Ok(None) => {}
                Err(error) => state.error = Some(error.to_string()),
            },
        );
    }

    fn add_folder(&mut self, workspace_id: &str, path: PathBuf) {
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
            self.navigate(Location::Folder(workspace.id.clone(), folder.id.clone()));
            return;
        }
        let id = Uuid::new_v4().to_string();
        let request_id = Uuid::new_v4().to_string();
        let request = MachineFolderRequest {
            request_id: request_id.clone(),
            expected_revision: None,
            workspace_id: workspace.id.clone(),
            folder_id: id.clone(),
            name: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            path: path.to_string_lossy().into_owned(),
        };
        self.send(
            request_id,
            Purpose::Folder(workspace_id.into(), id),
            Command::Folder(request),
        );
    }

    pub fn control(&mut self, download_id: String, action: DownloadAction) {
        if self.busy() {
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
            FailedAction::Submit => self.submit(),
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
                    Command::Add(request) => request.request_id = id.clone(),
                    Command::Folder(request) => request.request_id = id.clone(),
                    Command::Download(request, _) => request.request_id = id.clone(),
                    Command::Recover => {}
                }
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
            // AppKit may terminate after this hook. Await the worker's durable Stopped
            // projection here; doing it only after App::run returns misses native Quit.
            if let Err(error) = self.client.wait_for_shutdown() {
                eprintln!("Rune shutdown failed: {error}");
                std::process::exit(1);
            }
        }
    }
}
