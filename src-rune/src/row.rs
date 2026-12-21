//! Download row mapping, witnessed completion, and looking-for-peers linger.
//! Download row presentation, ported from the recorded baseline row mapping.
use opul_core::{MachineDownload, MachineDownloadState, MachineSource};
use std::collections::{HashMap, HashSet};

const FULL: f32 = 100.0;
const MILLIONTHS_PER_PERCENT: f32 = 10_000.0;
const FILL_SETTLE: f64 = 0.3;
const CHECK_HOLD: f64 = 2.7;
const PEER_LINGER: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarMotion {
    Sheen,
    Muted,
    Pulse,
    Still,
    Searching,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarView {
    pub value: Option<f32>,
    pub motion: BarMotion,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatusText {
    Seeding { upload: Option<u64> },
    Waiting { label: String },
    Failed,
    Label { text: String, shimmer: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Progress,
    Text,
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
    pub slot: Slot,
    pub bar: Option<BarView>,
    pub status_text: Option<StatusText>,
    pub ring: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionPhase {
    Idle,
    Filling,
    Check,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub phase: CompletionPhase,
    pub from: Option<MachineDownloadState>,
}

impl Completion {
    fn idle() -> Self {
        Self {
            phase: CompletionPhase::Idle,
            from: None,
        }
    }
}

#[derive(Default)]
pub struct RowMemory {
    seen: HashMap<String, MachineDownloadState>,
    completion: HashMap<String, Completion>,
    due: HashMap<String, f64>,
    stalled_since: HashMap<String, f64>,
    looking: HashMap<String, bool>,
}

impl RowMemory {
    pub fn completion(&self, id: &str) -> Completion {
        self.completion
            .get(id)
            .cloned()
            .unwrap_or_else(Completion::idle)
    }

    pub fn looking_for_peers(&self, download: &MachineDownload, clock: f64) -> bool {
        is_stalled(download)
            && self
                .stalled_since
                .get(&download.id)
                .is_some_and(|since| clock - *since >= PEER_LINGER)
    }

    pub fn observe<'a>(
        &mut self,
        downloads: impl IntoIterator<Item = &'a MachineDownload>,
        clock: f64,
    ) -> bool {
        let downloads: Vec<&MachineDownload> = downloads.into_iter().collect();
        let mut changed = false;
        let live: HashSet<&str> = downloads.iter().map(|d| d.id.as_str()).collect();
        self.seen.retain(|id, _| live.contains(id.as_str()));
        self.completion.retain(|id, _| live.contains(id.as_str()));
        self.due.retain(|id, _| live.contains(id.as_str()));
        self.stalled_since
            .retain(|id, _| live.contains(id.as_str()));
        self.looking.retain(|id, _| live.contains(id.as_str()));

        for download in downloads {
            changed |= self.observe_one(download, clock);
            let looking = self.looking_for_peers(download, clock);
            if self.looking.get(&download.id).copied() != Some(looking) {
                self.looking.insert(download.id.clone(), looking);
                changed = true;
            }
        }
        changed |= self.advance(clock);
        changed
    }

    pub fn next_wake(&self, clock: f64) -> Option<f64> {
        let mut wait: Option<f64> = None;
        let mut consider = |due: f64| {
            let remaining = (due - clock).max(0.0);
            wait = Some(wait.map_or(remaining, |current| current.min(remaining)));
        };
        for due in self.due.values() {
            consider(*due);
        }
        for since in self.stalled_since.values() {
            let due = *since + PEER_LINGER;
            if due > clock {
                consider(due);
            }
        }
        wait
    }

    fn observe_one(&mut self, download: &MachineDownload, clock: f64) -> bool {
        let mut changed = false;
        if is_stalled(download) {
            self.stalled_since
                .entry(download.id.clone())
                .or_insert(clock);
        } else if self.stalled_since.remove(&download.id).is_some() {
            changed = true;
        }

        match self.seen.get(&download.id).copied() {
            None => {
                self.seen.insert(download.id.clone(), download.state);
                self.completion
                    .insert(download.id.clone(), Completion::idle());
            }
            Some(previous) if previous != download.state => {
                self.seen.insert(download.id.clone(), download.state);
                let next = if working(previous) && completed(download.state) {
                    self.due.insert(download.id.clone(), clock + FILL_SETTLE);
                    Completion {
                        phase: CompletionPhase::Filling,
                        from: Some(previous),
                    }
                } else {
                    self.due.remove(&download.id);
                    Completion::idle()
                };
                self.completion.insert(download.id.clone(), next);
                changed = true;
            }
            Some(_) => {}
        }
        changed
    }

    fn advance(&mut self, clock: f64) -> bool {
        let due: Vec<String> = self
            .due
            .iter()
            .filter(|(_, at)| **at <= clock)
            .map(|(id, _)| id.clone())
            .collect();
        let mut changed = false;
        for id in due {
            let Some(completion) = self.completion.get(&id).cloned() else {
                self.due.remove(&id);
                continue;
            };
            match completion.phase {
                CompletionPhase::Filling => {
                    self.completion.insert(
                        id.clone(),
                        Completion {
                            phase: CompletionPhase::Check,
                            from: None,
                        },
                    );
                    self.due.insert(id, clock + CHECK_HOLD);
                    changed = true;
                }
                CompletionPhase::Check => {
                    self.completion.insert(id.clone(), Completion::idle());
                    self.due.remove(&id);
                    changed = true;
                }
                CompletionPhase::Idle => {
                    self.due.remove(&id);
                }
            }
        }
        changed
    }
}

pub fn working(state: MachineDownloadState) -> bool {
    matches!(
        state,
        MachineDownloadState::Starting
            | MachineDownloadState::Fetching
            | MachineDownloadState::Processing
            | MachineDownloadState::Verifying
    )
}

pub fn completed(state: MachineDownloadState) -> bool {
    matches!(
        state,
        MachineDownloadState::Finished
            | MachineDownloadState::Seeding
            | MachineDownloadState::NotSeeding
    )
}

pub fn is_resuming(download: &MachineDownload) -> bool {
    download.state == MachineDownloadState::Starting && download.bytes_downloaded > 0
}

pub fn is_getting_file_info(download: &MachineDownload) -> bool {
    download.source == MachineSource::Torrent
        && matches!(
            download.state,
            MachineDownloadState::Starting | MachineDownloadState::Fetching
        )
        && download.bytes_downloaded == 0
        && download.total_size == 0
}

pub fn is_stalled(download: &MachineDownload) -> bool {
    download.source == MachineSource::Torrent
        && download.state == MachineDownloadState::Fetching
        && download.total_size > 0
        && download.download_rate == 0
        && download.peers == 0
}

pub fn row_view(download: &MachineDownload, looking_for_peers: bool) -> RowView {
    let bar = bar_view(download, looking_for_peers);
    let status_text = status_text_view(download);
    let hint = bar.is_some() && status_text.is_some();
    let slot = if bar.is_some() && !hint {
        Slot::Progress
    } else if status_text.is_some() {
        Slot::Text
    } else {
        Slot::Empty
    };
    RowView {
        slot,
        bar,
        status_text,
        ring: hint,
    }
}

pub fn status_kind(view: &RowView, phase: CompletionPhase) -> Slot {
    if phase == CompletionPhase::Check {
        Slot::Empty
    } else if phase == CompletionPhase::Filling {
        Slot::Progress
    } else {
        view.slot
    }
}

fn progress_state(state: MachineDownloadState) -> bool {
    working(state)
        || matches!(
            state,
            MachineDownloadState::Pausing | MachineDownloadState::Paused
        )
}

fn percent(download: &MachineDownload) -> f32 {
    (download.progress_millionths as f32 / MILLIONTHS_PER_PERCENT).clamp(0.0, FULL)
}

fn bar_value(download: &MachineDownload) -> Option<f32> {
    if download.state == MachineDownloadState::Processing {
        return Some(FULL);
    }
    if download.state == MachineDownloadState::Starting && !is_resuming(download) {
        return None;
    }
    (download.total_size > 0).then_some(percent(download))
}

fn looking(download: &MachineDownload, looking_for_peers: bool) -> bool {
    looking_for_peers && is_stalled(download)
}

fn bar_motion(
    download: &MachineDownload,
    value: Option<f32>,
    looking_for_peers: bool,
) -> BarMotion {
    if looking(download, looking_for_peers) {
        return BarMotion::Searching;
    }
    if matches!(
        download.state,
        MachineDownloadState::Pausing | MachineDownloadState::Paused
    ) {
        return BarMotion::Muted;
    }
    if download.state == MachineDownloadState::Processing {
        return BarMotion::Still;
    }
    if is_resuming(download) && value.is_some() {
        BarMotion::Pulse
    } else {
        BarMotion::Sheen
    }
}

fn state_name(state: MachineDownloadState) -> &'static str {
    match state {
        MachineDownloadState::WaitingForVideoTools => "Waiting for video tools",
        MachineDownloadState::Queued => "Queued",
        MachineDownloadState::Starting => "Starting",
        MachineDownloadState::Fetching => "Downloading",
        MachineDownloadState::Processing => "Processing",
        MachineDownloadState::Verifying => "Verifying",
        MachineDownloadState::Seeding => "Seeding",
        MachineDownloadState::NotSeeding => "Not seeding",
        MachineDownloadState::CheckingFiles => "Checking files",
        MachineDownloadState::Pausing => "Pausing",
        MachineDownloadState::Paused => "Paused",
        MachineDownloadState::Finished => "Completed",
        MachineDownloadState::Failed => "Failed",
        MachineDownloadState::Cancelled => "Cancelled",
    }
}

fn bar_label(download: &MachineDownload, value: Option<f32>, looking_for_peers: bool) -> String {
    if download.state == MachineDownloadState::Processing {
        return "Processing…".into();
    }
    if looking(download, looking_for_peers) {
        return match value {
            Some(value) => format!("{}% · Looking for peers…", value.round() as i32),
            None => "Looking for peers…".into(),
        };
    }
    let held = matches!(
        download.state,
        MachineDownloadState::Pausing | MachineDownloadState::Paused
    );
    let resuming = is_resuming(download);
    if is_getting_file_info(download) {
        return "Getting file info…".into();
    }
    match value {
        None if held => "Paused".into(),
        None if resuming => "Resuming…".into(),
        None => format!("{}…", state_name(download.state)),
        Some(value) if held => format!("Paused at {}%", value.round() as i32),
        Some(value) if resuming => format!("Resuming at {}%", value.round() as i32),
        Some(value) => format!("{}%", value.round() as i32),
    }
}

fn bar_view(download: &MachineDownload, looking_for_peers: bool) -> Option<BarView> {
    if !progress_state(download.state) {
        return None;
    }
    let value = bar_value(download);
    Some(BarView {
        label: bar_label(download, value, looking_for_peers),
        motion: bar_motion(download, value, looking_for_peers),
        value,
    })
}

fn status_text_view(download: &MachineDownload) -> Option<StatusText> {
    if is_getting_file_info(download) {
        return Some(StatusText::Label {
            text: "Getting file info…".into(),
            shimmer: true,
        });
    }
    match download.state {
        MachineDownloadState::Seeding => Some(StatusText::Seeding {
            upload: (download.upload_rate > 0).then_some(download.upload_rate),
        }),
        MachineDownloadState::CheckingFiles => Some(StatusText::Label {
            text: "Checking files…".into(),
            shimmer: true,
        }),
        MachineDownloadState::WaitingForVideoTools => Some(StatusText::Waiting {
            label: download
                .waiting_label
                .clone()
                .unwrap_or_else(|| "Waiting for video tools".into()),
        }),
        MachineDownloadState::Failed => Some(StatusText::Failed),
        MachineDownloadState::Queued | MachineDownloadState::Cancelled => Some(StatusText::Label {
            text: state_name(download.state).into(),
            shimmer: false,
        }),
        _ => None,
    }
}

pub fn description(download: &MachineDownload, looking_for_peers: bool) -> String {
    if is_getting_file_info(download) {
        return "Getting file info…".into();
    }
    if looking(download, looking_for_peers) {
        return match download.total_size {
            0 => "Looking for peers…".into(),
            _ => format!("{}% · Looking for peers…", percent(download).round() as i32),
        };
    }
    if download.state == MachineDownloadState::Processing {
        return "Processing…".into();
    }
    if download.state == MachineDownloadState::Verifying {
        return "Verifying…".into();
    }
    if let Some(error) = &download.error_message {
        return format!("{} · {error}", state_name(download.state));
    }
    if download.state == MachineDownloadState::Finished {
        return format!(
            "Completed · {}",
            download
                .output_path
                .as_deref()
                .unwrap_or("Output unavailable")
        );
    }
    if download.state == MachineDownloadState::Seeding {
        return match download.upload_rate {
            0 => "Seeding".into(),
            rate => format!("Seeding · ↑ {rate} B/s"),
        };
    }
    if download.state == MachineDownloadState::CheckingFiles {
        return "Checking files…".into();
    }
    let label = if is_resuming(download) {
        "Resuming"
    } else {
        state_name(download.state)
    };
    if download.total_size > 0 {
        format!(
            "{label} · {}% · {} / {} bytes · {} B/s",
            download.progress_millionths / 10_000,
            download.bytes_downloaded,
            download.total_size,
            download.download_rate
        )
    } else {
        format!(
            "{label} · {} bytes · {} B/s",
            download.bytes_downloaded, download.download_rate
        )
    }
}

pub fn status_label(text: &StatusText) -> String {
    match text {
        StatusText::Seeding { upload: Some(rate) } => format!("↑ {rate} B/s"),
        StatusText::Seeding { upload: None } => "Seeding".into(),
        StatusText::Waiting { label } => label.clone(),
        StatusText::Failed => "Failed".into(),
        StatusText::Label { text, .. } => text.clone(),
    }
}
