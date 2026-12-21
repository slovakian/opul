//! Only the worker calls the core. The UI consumes its existing projection publisher.
use crate::library::{Display, LibraryPreferences};
use crate::paths::Paths;
use crate::preferences::{DestinationPreferences, Preferences};
use crate::settings::AppSettings;
use crate::tools::SetupPreference;
use opul_core::video_tools::{VideoToolsOperation, VideoToolsSnapshot};
use opul_core::{
    BuiltInToolVersions, MachineCommandReceipt, MachineDownloadCommand, MachineFolderRequest,
    MachineFormat, MachineMediaRequest, MachineSessionState, MachineSnapshot,
    MachineTorrentRequest, MachineWorkspaceAppearanceRequest, MachineWorkspaceDraft,
    MachineWorkspaceRequest, OpulStateMachine, WorkspaceAppearance,
};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread::{self, JoinHandle};

#[derive(Clone, Copy, Debug)]
pub enum DownloadAction {
    Pause,
    Resume,
    Cancel,
    Retry,
    Remove,
    StartSeeding,
    StopSeeding,
}

#[derive(Clone)]
pub enum Command {
    Add(MachineMediaRequest),
    AddTorrent(MachineTorrentRequest),
    AddTorrentFile {
        request_id: String,
        workspace_id: String,
        folder_id: String,
        path: std::path::PathBuf,
    },
    AddVideo(MachineMediaRequest),
    Folder(MachineFolderRequest),
    DefaultFolder(MachineFolderRequest),
    RemoveFolder(MachineFolderRequest),
    CreateWorkspace(MachineWorkspaceRequest),
    UpdateWorkspace(MachineWorkspaceRequest),
    SetAppearance(MachineWorkspaceAppearanceRequest),
    DeleteWorkspace {
        request_id: String,
        workspace_id: String,
        replacement: Option<MachineWorkspaceRequest>,
    },
    Download(MachineDownloadCommand, DownloadAction),
    SetSeedRatio {
        request: MachineDownloadCommand,
        limit: Option<f64>,
    },
    SetDefaultFormat {
        request_id: String,
        workspace_id: String,
        format: MachineFormat,
    },
    Recover,
}

impl Command {
    pub fn set_request_id(&mut self, request_id: String) {
        match self {
            Self::Add(request) | Self::AddVideo(request) => {
                request.request_id = request_id;
            }
            Self::AddTorrent(request) => request.request_id = request_id,
            Self::AddTorrentFile {
                request_id: current,
                ..
            } => *current = request_id,
            Self::Folder(request) | Self::DefaultFolder(request) | Self::RemoveFolder(request) => {
                request.request_id = request_id;
            }
            Self::CreateWorkspace(request) | Self::UpdateWorkspace(request) => {
                request.request_id = request_id;
            }
            Self::SetAppearance(request) => request.request_id = request_id,
            Self::DeleteWorkspace {
                request_id: current,
                ..
            } => *current = request_id,
            Self::Download(request, _) => request.request_id = request_id,
            Self::SetSeedRatio { request, .. } => request.request_id = request_id,
            Self::SetDefaultFormat {
                request_id: current,
                ..
            } => *current = request_id,
            Self::Recover => {}
        }
    }

    fn execute(self, machine: &OpulStateMachine) -> Result<MachineCommandReceipt, String> {
        if let Self::AddTorrentFile {
            request_id,
            workspace_id,
            folder_id,
            path,
        } = self
        {
            let bytes = read_torrent_file(&path)?;
            return machine
                .add_torrent(MachineTorrentRequest {
                    request_id,
                    expected_revision: None,
                    workspace_id,
                    folder_id,
                    source: path.to_string_lossy().into_owned(),
                    metainfo: Some(bytes),
                    seed_ratio_limit: None,
                })
                .map_err(|error| error.to_string());
        }
        let result = match self {
            Self::Add(request) => machine.add_direct_media(request),
            Self::AddTorrent(request) => machine.add_torrent(request),
            Self::AddTorrentFile { .. } => unreachable!("torrent files settle above"),
            Self::AddVideo(request) => machine.add_video_page(request),
            Self::Folder(request) => machine.add_folder(request, false),
            Self::DefaultFolder(request) => machine.set_default_folder(request),
            Self::RemoveFolder(request) => machine.remove_folder(request, false),
            Self::CreateWorkspace(request) => machine.create_workspace(request),
            Self::UpdateWorkspace(request) => machine.update_workspace(request),
            Self::SetAppearance(request) => machine.set_workspace_appearance(request),
            Self::DeleteWorkspace {
                request_id,
                workspace_id,
                replacement,
            } => machine.delete_workspace(request_id, None, workspace_id, replacement, false),
            Self::Recover => machine.acknowledge_recovery(),
            Self::Download(request, action) => match action {
                DownloadAction::Pause => machine.pause_download(request),
                DownloadAction::Resume => machine.resume_download(request),
                DownloadAction::Cancel => machine.cancel_download(request),
                DownloadAction::Retry => machine.retry_download(request),
                DownloadAction::StartSeeding => machine.start_seeding(request),
                DownloadAction::StopSeeding => machine.stop_seeding(request),
                // Baseline Remove from list retains files. Trash is a separate future action.
                DownloadAction::Remove => machine.remove_downloads(
                    request.request_id,
                    request.expected_revision,
                    vec![request.download_id],
                    false,
                ),
            },
            Self::SetSeedRatio { request, limit } => machine.set_seed_ratio(request, limit),
            Self::SetDefaultFormat {
                request_id,
                workspace_id,
                format,
            } => machine.set_default_format(request_id, None, workspace_id, format),
        };
        result.map_err(|e| e.to_string())
    }
}

pub enum Event {
    Snapshot(MachineSnapshot),
    Settled(String, Result<MachineCommandReceipt, String>),
    Failed(String),
    StartupFailed(String),
    Preferences(Result<Preferences, String>),
    PreferencesSaved(u64, Result<(), String>),
    LibraryPreferences(Result<LibraryPreferences, String>),
    LibraryPreferencesSaved(u64, Result<(), String>),
    WorkspaceViewSaved(u64, String, Result<(), String>),
    DestinationPreferences(Result<DestinationPreferences, String>),
    DestinationPreferencesSaved(Result<(), String>),
    Settings(Result<AppSettings, String>),
    SettingsSaved(u64, Result<(), String>),
    Draft(Result<MachineWorkspaceDraft, String>),
    AppearanceDraft(String, Result<WorkspaceAppearance, String>),
    VideoTools(VideoToolsSnapshot, BuiltInToolVersions),
    VideoToolsFailed(String),
    VideoToolsDetails(Result<String, String>),
    VideoToolsUpdateNotice(Result<Option<opul_core::video_tools::UpdateNotice>, String>),
    SetupPreference(Result<SetupPreference, String>),
    SetupPreferenceSaved(Result<(), String>),
}

enum Work {
    Execute(String, Box<Command>),
    Shutdown,
    RetryOpen,
    ReadPreferences,
    SavePreferences(u64, Preferences),
    ReadLibraryPreferences,
    SaveLibraryPreferences(u64, LibraryPreferences),
    SetWorkspaceView(u64, String, Display),
    ReadDestinationPreferences,
    SaveDestinationPreferences(DestinationPreferences),
    ReadSettings,
    SaveSettings(u64, AppSettings),
    ApplyLiveSettings {
        download_bps: u64,
        upload_bps: u64,
        concurrent_downloads: u32,
    },
    Draft,
    AppearanceDraft(String),
    VideoTools(VideoToolsOperation),
    RemoveVideoTools {
        turn_off: bool,
    },
    VideoToolsDetails,
    TakeVideoToolsUpdateNotice,
    SaveSetupPreference(SetupPreference),
}

type ShutdownResult = Arc<(Mutex<Option<Result<MachineSnapshot, String>>>, Condvar)>;

#[derive(Clone)]
pub struct Client {
    commands: Sender<Work>,
    stopped: ShutdownResult,
}

impl Client {
    pub fn read_preferences(&self) -> Result<(), String> {
        self.commands
            .send(Work::ReadPreferences)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn save_preferences(
        &self,
        generation: u64,
        preferences: Preferences,
    ) -> Result<(), String> {
        self.commands
            .send(Work::SavePreferences(generation, preferences))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn read_destination_preferences(&self) -> Result<(), String> {
        self.commands
            .send(Work::ReadDestinationPreferences)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn save_destination_preferences(
        &self,
        preferences: DestinationPreferences,
    ) -> Result<(), String> {
        self.commands
            .send(Work::SaveDestinationPreferences(preferences))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn read_settings(&self) -> Result<(), String> {
        self.commands
            .send(Work::ReadSettings)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn save_settings(&self, generation: u64, settings: AppSettings) -> Result<(), String> {
        self.commands
            .send(Work::SaveSettings(generation, settings))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn apply_live_settings(
        &self,
        download_bps: u64,
        upload_bps: u64,
        concurrent_downloads: u32,
    ) -> Result<(), String> {
        self.commands
            .send(Work::ApplyLiveSettings {
                download_bps,
                upload_bps,
                concurrent_downloads,
            })
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn execute_video_tools(&self, operation: VideoToolsOperation) -> Result<(), String> {
        self.commands
            .send(Work::VideoTools(operation))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn remove_video_tools(&self, turn_off: bool) -> Result<(), String> {
        self.commands
            .send(Work::RemoveVideoTools { turn_off })
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn video_tools_details(&self) -> Result<(), String> {
        self.commands
            .send(Work::VideoToolsDetails)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn take_video_tools_update_notice(&self) -> Result<(), String> {
        self.commands
            .send(Work::TakeVideoToolsUpdateNotice)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn save_setup_preference(&self, preference: SetupPreference) -> Result<(), String> {
        self.commands
            .send(Work::SaveSetupPreference(preference))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn workspace_draft(&self) -> Result<(), String> {
        self.commands
            .send(Work::Draft)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn appearance_draft(&self, workspace_id: String) -> Result<(), String> {
        self.commands
            .send(Work::AppearanceDraft(workspace_id))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn execute(&self, id: String, command: Command) -> Result<(), String> {
        self.commands
            .send(Work::Execute(id, Box::new(command)))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn retry_open(&self) -> Result<(), String> {
        self.commands
            .send(Work::RetryOpen)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn read_library_preferences(&self) -> Result<(), String> {
        self.commands
            .send(Work::ReadLibraryPreferences)
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn save_library_preferences(
        &self,
        generation: u64,
        preferences: LibraryPreferences,
    ) -> Result<(), String> {
        self.commands
            .send(Work::SaveLibraryPreferences(generation, preferences))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn set_workspace_view(
        &self,
        generation: u64,
        workspace_id: String,
        display: Display,
    ) -> Result<(), String> {
        self.commands
            .send(Work::SetWorkspaceView(generation, workspace_id, display))
            .map_err(|_| "The library worker stopped.".into())
    }
    pub fn shutdown(&self) {
        let _ = self.commands.send(Work::Shutdown);
    }
    pub fn wait_for_shutdown(&self) -> Result<MachineSnapshot, String> {
        self.shutdown();
        let mut result = self.stopped.0.lock().unwrap_or_else(|e| e.into_inner());
        while result.is_none() {
            result = self
                .stopped
                .1
                .wait(result)
                .unwrap_or_else(|e| e.into_inner());
        }
        result.as_ref().expect("completed shutdown").clone()
    }
}

pub struct Backend {
    pub client: Client,
    worker: JoinHandle<Result<MachineSnapshot, String>>,
}

impl Backend {
    pub fn start(
        paths: Paths,
        events: Sender<Event>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel();
        let stopped: ShutdownResult = Arc::new((Mutex::new(None), Condvar::new()));
        let client = Client {
            commands: sender,
            stopped: stopped.clone(),
        };
        let worker = thread::Builder::new()
            .name("opul-rune-commands".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(paths, &events, &wake, receiver)
                }))
                .unwrap_or_else(|_| Err("The library worker panicked.".into()))
                .and_then(|snapshot| {
                    if let Some(path) = std::env::var_os("OPUL_RUNE_STATE_OUTPUT") {
                        let bytes =
                            serde_json::to_vec_pretty(&snapshot).map_err(|e| e.to_string())?;
                        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
                    }
                    Ok(snapshot)
                });
                if let Err(error) = &result {
                    let _ = events.send(Event::Failed(error.clone()));
                    wake();
                }
                *stopped.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(result.clone());
                stopped.1.notify_all();
                result
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { client, worker })
    }

    /// Called after Rune's orderly event-loop return, for Quit AND last-window close.
    /// The process cannot terminate until the core and projection worker have joined.
    pub fn finish(self) -> Result<MachineSnapshot, String> {
        self.client.shutdown();
        self.worker
            .join()
            .map_err(|_| "The library worker panicked.".to_string())?
    }
}

fn read_torrent_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if !metadata.is_file()
        || metadata.len() > crate::intake::TORRENT_FILE_LIMIT
        || !path
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".torrent")
    {
        return Err("Choose a .torrent file smaller than 16 MB.".into());
    }
    std::fs::read(path).map_err(|error| error.to_string())
}

fn unopened_stopped() -> MachineSnapshot {
    MachineSnapshot {
        revision: 0,
        boot_id: None,
        sequence: 0,
        session: MachineSessionState::Stopped,
        workspaces: Vec::new(),
        recent_emoji: Vec::new(),
        recovery_notices: Vec::new(),
    }
}

#[cfg(test)]
fn wait_for_test_open_hold(paths: &Paths) {
    let hold = paths.data.join(".open-hold");
    while hold.exists() {
        thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn run(
    paths: Paths,
    events: &Sender<Event>,
    wake: &Arc<dyn Fn() + Send + Sync>,
    commands: Receiver<Work>,
) -> Result<MachineSnapshot, String> {
    let settings_path = paths.data.join("settings.json");
    let machine = loop {
        #[cfg(test)]
        wait_for_test_open_hold(&paths);
        let boot = AppSettings::read(&settings_path).unwrap_or_default();
        match paths.open_with(&boot) {
            Ok(machine) => break machine,
            Err(error) => {
                let _ = events.send(Event::StartupFailed(error));
                wake();
                loop {
                    match commands.recv() {
                        Ok(Work::RetryOpen) => break,
                        Ok(Work::Shutdown) | Err(_) => return Ok(unopened_stopped()),
                        Ok(_) => {
                            let _ = events.send(Event::Failed("The library is not open.".into()));
                            wake();
                        }
                    }
                }
            }
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    let publisher = {
        let machine = machine.clone();
        let stop = stop.clone();
        let events = events.clone();
        let wake = wake.clone();
        thread::Builder::new()
            .name("opul-rune-projections".into())
            .spawn(move || {
                let mut current = machine.snapshot();
                loop {
                    let boot = current.boot_id.clone();
                    let sequence = current.sequence;
                    if events.send(Event::Snapshot(current)).is_err() {
                        break;
                    }
                    wake();
                    loop {
                        if stop.load(Ordering::Acquire) {
                            return;
                        }
                        current = machine.wait_for_snapshot(boot.clone(), sequence, 250);
                        if current.boot_id != boot || current.sequence > sequence {
                            break;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?
    };
    let tools_publisher = {
        let machine = machine.clone();
        let stop = stop.clone();
        let events = events.clone();
        let wake = wake.clone();
        thread::Builder::new()
            .name("opul-rune-video-tools".into())
            .spawn(move || {
                let tools = machine.video_tools().clone();
                let mut snapshots = tools.subscribe();
                loop {
                    if stop.load(Ordering::Acquire) {
                        return;
                    }
                    let snapshot = snapshots.borrow_and_update().clone();
                    if events
                        .send(Event::VideoTools(
                            snapshot,
                            machine.built_in_tool_versions(),
                        ))
                        .is_err()
                    {
                        break;
                    }
                    wake();
                    // Wait for a real tools change. A 250 ms timeout used to
                    // republish the same snapshot and rebuild the whole library.
                    loop {
                        if stop.load(Ordering::Acquire) {
                            return;
                        }
                        match snapshots.has_changed() {
                            Ok(true) => break,
                            Ok(false) => {
                                thread::sleep(std::time::Duration::from_millis(20));
                            }
                            Err(_) => return,
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?
    };
    let preferences_path = paths.data.join("navigation-preferences.json");
    let library_preferences_path = paths.data.join("library-preferences.json");
    let destination_path = paths.data.join("destination-preferences.json");
    let setup_path = paths.data.join("video-tools-setup.json");
    let _ = events.send(Event::Preferences(Preferences::read(&preferences_path)));
    let _ = events.send(Event::LibraryPreferences(LibraryPreferences::read(
        &library_preferences_path,
    )));
    let _ = events.send(Event::DestinationPreferences(DestinationPreferences::read(
        &destination_path,
    )));
    let _ = events.send(Event::Settings(AppSettings::read(&settings_path)));
    let _ = events.send(Event::SetupPreference(SetupPreference::read(&setup_path)));
    wake();
    while let Ok(work) = commands.recv() {
        let event = match work {
            Work::Execute(id, command) => Event::Settled(id, command.execute(&machine)),
            Work::ReadPreferences => Event::Preferences(Preferences::read(&preferences_path)),
            Work::SavePreferences(generation, preferences) => {
                Event::PreferencesSaved(generation, preferences.write(&preferences_path))
            }
            Work::RetryOpen => continue,
            Work::ReadLibraryPreferences => {
                Event::LibraryPreferences(LibraryPreferences::read(&library_preferences_path))
            }
            Work::SaveLibraryPreferences(generation, preferences) => {
                Event::LibraryPreferencesSaved(
                    generation,
                    preferences.write(&library_preferences_path),
                )
            }
            Work::SetWorkspaceView(generation, workspace_id, display) => {
                let request_id = uuid::Uuid::new_v4().to_string();
                let result = machine
                    .set_workspace_view(
                        request_id,
                        None,
                        workspace_id.clone(),
                        display.layout,
                        display.sort,
                        display.grouping,
                    )
                    .map(|_| ())
                    .map_err(|e| e.to_string());
                Event::WorkspaceViewSaved(generation, workspace_id, result)
            }
            Work::ReadDestinationPreferences => {
                Event::DestinationPreferences(DestinationPreferences::read(&destination_path))
            }
            Work::SaveDestinationPreferences(preferences) => {
                Event::DestinationPreferencesSaved(preferences.write(&destination_path))
            }
            Work::ReadSettings => Event::Settings(AppSettings::read(&settings_path)),
            Work::SaveSettings(generation, settings) => {
                Event::SettingsSaved(generation, settings.write(&settings_path))
            }
            Work::ApplyLiveSettings {
                download_bps,
                upload_bps,
                concurrent_downloads,
            } => {
                machine.set_speed_limits(download_bps, upload_bps);
                machine.set_max_concurrent_media_downloads(concurrent_downloads);
                continue;
            }
            Work::Draft => Event::Draft(machine.workspace_draft().map_err(|e| e.to_string())),
            Work::AppearanceDraft(workspace_id) => Event::AppearanceDraft(
                workspace_id.clone(),
                machine
                    .workspace_appearance_draft(workspace_id)
                    .map_err(|e| e.to_string()),
            ),
            Work::VideoTools(operation) => match machine.video_tools().execute(operation) {
                Ok(snapshot) => Event::VideoTools(snapshot, machine.built_in_tool_versions()),
                Err(error) => Event::VideoToolsFailed(error),
            },
            Work::RemoveVideoTools { turn_off } => match machine.remove_video_tools(turn_off) {
                Ok(snapshot) => Event::VideoTools(snapshot, machine.built_in_tool_versions()),
                Err(error) => Event::VideoToolsFailed(error),
            },
            Work::VideoToolsDetails => {
                Event::VideoToolsDetails(Ok(machine.video_tools().diagnostics()))
            }
            Work::TakeVideoToolsUpdateNotice => {
                Event::VideoToolsUpdateNotice(machine.video_tools().take_update_notice())
            }
            Work::SaveSetupPreference(preference) => {
                Event::SetupPreferenceSaved(preference.write(&setup_path))
            }
            Work::Shutdown => break,
        };
        let _ = events.send(event);
        wake();
    }
    let shutdown = machine.begin_shutdown().map_err(|e| e.to_string());
    stop.store(true, Ordering::Release);
    publisher
        .join()
        .map_err(|_| "The projection publisher panicked.".to_string())?;
    tools_publisher
        .join()
        .map_err(|_| "The video tools publisher panicked.".to_string())?;
    shutdown?;
    let snapshot = machine.snapshot();
    if snapshot.session != MachineSessionState::Stopped {
        return Err(format!("Shutdown did not settle: {:?}", snapshot.session));
    }
    Ok(snapshot)
}
