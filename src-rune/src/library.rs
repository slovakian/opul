//! Search, filter, sort, group, and per-view display over the authoritative projection.
use crate::navigation::Location;
use opul_core::{
    MachineDownload, MachineDownloadState, MachineGrouping, MachineLayout, MachineSnapshot,
    MachineSort, MachineSource, MachineWorkspace,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusFilter {
    #[default]
    All,
    Active,
    Finished,
    Paused,
    Failed,
}

impl StatusFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All downloads",
            Self::Active => "In progress",
            Self::Finished => "Completed",
            Self::Paused => "Paused",
            Self::Failed => "Failed",
        }
    }

    pub fn trigger_label(self) -> &'static str {
        match self {
            Self::All => "Filter downloads",
            Self::Active => "In progress downloads",
            Self::Finished => "Completed downloads",
            Self::Paused => "Paused downloads",
            Self::Failed => "Failed downloads",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListStyle {
    #[default]
    Cards,
    Minimal,
}

impl ListStyle {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cards => "Cards",
            Self::Minimal => "Minimal",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Cards => Self::Minimal,
            Self::Minimal => Self::Cards,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Display {
    #[serde(default = "default_layout")]
    pub layout: MachineLayout,
    #[serde(default = "default_sort")]
    pub sort: MachineSort,
    #[serde(default = "default_grouping")]
    pub grouping: MachineGrouping,
}

fn default_layout() -> MachineLayout {
    MachineLayout::List
}
fn default_sort() -> MachineSort {
    MachineSort::Order
}
fn default_grouping() -> MachineGrouping {
    MachineGrouping::None
}

impl Default for Display {
    fn default() -> Self {
        Self {
            layout: MachineLayout::List,
            sort: MachineSort::Order,
            grouping: MachineGrouping::None,
        }
    }
}

impl Display {
    pub fn from_workspace(workspace: &MachineWorkspace) -> Self {
        Self {
            layout: workspace.layout,
            sort: workspace.sort,
            grouping: workspace.grouping,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregateViews {
    pub all: Display,
    pub active: Display,
    pub finished: Display,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryPreferences {
    pub aggregate_views: AggregateViews,
}

impl LibraryPreferences {
    pub fn read(path: &std::path::Path) -> Result<Self, String> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn write(&self, path: &std::path::Path) -> Result<(), String> {
        use std::io::Write;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let temporary = path.with_extension("json.tmp");
        let mut file = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&temporary, path).map_err(|e| e.to_string())
    }

    pub fn view(&self, location: &Location) -> Display {
        match location {
            Location::All | Location::Workspace(_) | Location::Folder(_, _) => {
                self.aggregate_views.all
            }
            Location::InProgress => self.aggregate_views.active,
            Location::Completed => self.aggregate_views.finished,
        }
    }

    pub fn set_aggregate(&mut self, location: &Location, display: Display) {
        match location {
            Location::All => self.aggregate_views.all = display,
            Location::InProgress => self.aggregate_views.active = display,
            Location::Completed => self.aggregate_views.finished = display,
            Location::Workspace(_) | Location::Folder(_, _) => {}
        }
    }
}

pub fn shows_status_filter(location: &Location) -> bool {
    !matches!(location, Location::InProgress | Location::Completed)
}

pub fn effective_filter(location: &Location, filter: StatusFilter) -> StatusFilter {
    match location {
        Location::InProgress => StatusFilter::Active,
        Location::Completed => StatusFilter::Finished,
        _ => filter,
    }
}

pub fn is_active(state: MachineDownloadState) -> bool {
    use MachineDownloadState::*;
    matches!(
        state,
        WaitingForVideoTools | Queued | Starting | Fetching | Processing | Verifying | Pausing
    )
}

pub fn is_complete(state: MachineDownloadState) -> bool {
    use MachineDownloadState::*;
    matches!(state, Finished | Seeding | NotSeeding | CheckingFiles)
}

pub fn matches_query(download: &MachineDownload, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let needle = query.to_lowercase();
    download.name.to_lowercase().contains(&needle)
        || download.source_url.to_lowercase().contains(&needle)
}

pub fn matches_filter(download: &MachineDownload, filter: StatusFilter) -> bool {
    match filter {
        StatusFilter::All => true,
        StatusFilter::Active => is_active(download.state),
        StatusFilter::Finished => is_complete(download.state),
        StatusFilter::Paused => download.state == MachineDownloadState::Paused,
        StatusFilter::Failed => download.state == MachineDownloadState::Failed,
    }
}

pub fn state_name(state: MachineDownloadState) -> &'static str {
    use MachineDownloadState::*;
    match state {
        WaitingForVideoTools => "Waiting for video tools…",
        Queued => "Queued",
        Starting => "Starting",
        Fetching => "Downloading",
        Processing => "Processing",
        Verifying => "Verifying",
        Seeding => "Seeding",
        NotSeeding => "Not seeding",
        CheckingFiles => "Checking files",
        Pausing => "Pausing",
        Paused => "Paused",
        Finished => "Complete",
        Failed => "Failed",
        Cancelled => "Cancelled",
    }
}

pub fn source_name(source: MachineSource) -> &'static str {
    match source {
        MachineSource::Direct => "Direct link",
        MachineSource::Guided => "Guided",
        MachineSource::Torrent => "Torrent",
        MachineSource::VideoPage => "Video",
    }
}

pub fn kind_name(download: &MachineDownload) -> String {
    download
        .name
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .filter(|ext| !ext.is_empty() && !ext.contains('/') && ext.len() < download.name.len())
        .map_or_else(|| "Other".into(), str::to_uppercase)
}

pub fn folder_name<'a>(snapshot: &'a MachineSnapshot, folder_id: &str) -> &'a str {
    snapshot
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.folders.iter())
        .find(|folder| folder.id == folder_id)
        .map_or("Other", |folder| folder.name.as_str())
}

pub fn sort_name(sort: MachineSort) -> &'static str {
    match sort {
        MachineSort::Order => "Date added",
        MachineSort::Name => "Name",
        MachineSort::State => "Status",
        MachineSort::Source => "Source",
    }
}

pub fn grouping_name(grouping: MachineGrouping) -> &'static str {
    match grouping {
        MachineGrouping::None => "No grouping",
        MachineGrouping::State => "Status",
        MachineGrouping::Folder => "Save location",
        MachineGrouping::Kind => "File type",
        MachineGrouping::Source => "Source",
    }
}

pub fn layout_name(layout: MachineLayout) -> &'static str {
    match layout {
        MachineLayout::List => "List",
        MachineLayout::Table => "Table",
    }
}

/// Visible rows for the current location, query, filter, and sort. Ownership stays on the core.
pub fn visible_downloads<'a>(
    snapshot: &'a MachineSnapshot,
    location: &Location,
    query: &str,
    filter: StatusFilter,
    sort: MachineSort,
) -> Vec<(&'a MachineWorkspace, &'a MachineDownload)> {
    let filter = effective_filter(location, filter);
    let mut rows: Vec<_> = snapshot
        .workspaces
        .iter()
        .flat_map(|workspace| {
            workspace.downloads.iter().filter_map(move |download| {
                (location.includes(workspace, download)
                    && matches_query(download, query)
                    && matches_filter(download, filter))
                .then_some((workspace, download))
            })
        })
        .collect();
    match sort {
        MachineSort::Order => {}
        MachineSort::Name => rows.sort_by(|a, b| {
            a.1.name
                .to_lowercase()
                .cmp(&b.1.name.to_lowercase())
                .then_with(|| a.1.id.cmp(&b.1.id))
        }),
        MachineSort::State => rows.sort_by(|a, b| {
            state_name(a.1.state)
                .cmp(state_name(b.1.state))
                .then_with(|| a.1.id.cmp(&b.1.id))
        }),
        MachineSort::Source => rows.sort_by(|a, b| {
            source_name(a.1.source)
                .cmp(source_name(b.1.source))
                .then_with(|| a.1.id.cmp(&b.1.id))
        }),
    }
    rows
}

pub fn group_label(
    snapshot: &MachineSnapshot,
    download: &MachineDownload,
    grouping: MachineGrouping,
) -> String {
    match grouping {
        MachineGrouping::None => String::new(),
        MachineGrouping::State => state_name(download.state).into(),
        MachineGrouping::Source => source_name(download.source).into(),
        MachineGrouping::Kind => kind_name(download),
        MachineGrouping::Folder => folder_name(snapshot, &download.folder_id).into(),
    }
}

pub fn grouped_downloads<'a>(
    snapshot: &'a MachineSnapshot,
    rows: &[(&'a MachineWorkspace, &'a MachineDownload)],
    grouping: MachineGrouping,
) -> Vec<(String, Vec<(&'a MachineWorkspace, &'a MachineDownload)>)> {
    if grouping == MachineGrouping::None {
        return vec![(String::new(), rows.to_vec())];
    }
    let mut groups: Vec<(String, Vec<(&'a MachineWorkspace, &'a MachineDownload)>)> = Vec::new();
    for row in rows {
        let label = group_label(snapshot, row.1, grouping);
        if let Some((_, items)) = groups.iter_mut().find(|(name, _)| name == &label) {
            items.push(*row);
        } else {
            groups.push((label, vec![*row]));
        }
    }
    groups
}

pub fn is_filtered(location: &Location, query: &str, filter: StatusFilter) -> bool {
    !query.trim().is_empty() || (shows_status_filter(location) && filter != StatusFilter::All)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opul_core::{
        MachineCapabilities, MachineDownload, MachineDownloadState, MachineFolder, MachineSource,
        MachineWorkspace, MachineWorkspaceIcon, MachineWorkspaceIconKind,
    };

    fn download(id: &str, name: &str, state: MachineDownloadState, url: &str) -> MachineDownload {
        MachineDownload {
            needs_video_tools: false,
            relies_on_video_tools: false,
            id: id.into(),
            folder_id: "folder".into(),
            name: name.into(),
            source: MachineSource::Direct,
            source_url: url.into(),
            page_url: None,
            format: None,
            state,
            hold_cause: None,
            info_hash: None,
            total_size: 10,
            bytes_downloaded: 4,
            bytes_uploaded: 0,
            seed_ratio: 0.0,
            seed_ratio_limit: None,
            download_rate: 0,
            upload_rate: 0,
            eta_seconds: None,
            peers: 0,
            seeds: 0,
            progress_millionths: 400_000,
            piece_length: 0,
            piece_count: 0,
            comment: None,
            trackers: Vec::new(),
            output_path: None,
            content_folder: None,
            thumbnail_url: None,
            extractor: None,
            playlist_index: None,
            error_message: None,
            waiting_label: None,
            files: Vec::new(),
            capabilities: MachineCapabilities {
                can_set_up_video_tools: false,
                can_retry_video_tools: false,
                can_update_video_tools: false,
                can_pause: true,
                can_resume: false,
                can_retry: false,
                can_cancel: true,
                can_stop_seeding: false,
                can_start_seeding: false,
                can_change_file_selection: false,
                can_remove: false,
                can_reveal_output: false,
                can_move: false,
            },
        }
    }

    fn snapshot() -> MachineSnapshot {
        MachineSnapshot {
            revision: 1,
            boot_id: Some("boot".into()),
            sequence: 1,
            session: opul_core::MachineSessionState::Running,
            workspaces: vec![MachineWorkspace {
                id: "ws".into(),
                name: "Downloads".into(),
                icon: MachineWorkspaceIcon {
                    kind: MachineWorkspaceIconKind::Symbol,
                    value: "folder".into(),
                },
                appearance: Default::default(),
                folders: vec![MachineFolder {
                    id: "folder".into(),
                    name: "Saved".into(),
                    path: "/tmp/saved".into(),
                    is_default: true,
                }],
                default_format: opul_core::MachineFormat::Original,
                file_organization: opul_core::MachineFileOrganization::Automatic,
                layout: MachineLayout::List,
                sort: MachineSort::Order,
                grouping: MachineGrouping::None,
                downloads: vec![
                    download(
                        "a",
                        "zeta.mp4",
                        MachineDownloadState::Fetching,
                        "https://example.com/zeta.mp4",
                    ),
                    download(
                        "b",
                        "alpha.pdf",
                        MachineDownloadState::Paused,
                        "https://cdn.example.com/alpha.pdf",
                    ),
                    download(
                        "c",
                        "notes",
                        MachineDownloadState::Finished,
                        "https://example.com/notes",
                    ),
                ],
            }],
            recent_emoji: Vec::new(),
            recovery_notices: Vec::new(),
        }
    }

    #[test]
    fn search_and_status_filters_stay_inside_the_selected_location() {
        let snapshot = snapshot();
        let all = visible_downloads(
            &snapshot,
            &Location::All,
            "alpha",
            StatusFilter::All,
            MachineSort::Order,
        );
        assert_eq!(
            all.iter().map(|(_, d)| d.id.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
        let paused = visible_downloads(
            &snapshot,
            &Location::Workspace("ws".into()),
            "",
            StatusFilter::Paused,
            MachineSort::Order,
        );
        assert_eq!(
            paused
                .iter()
                .map(|(_, d)| d.id.as_str())
                .collect::<Vec<_>>(),
            ["b"]
        );
        let progress = visible_downloads(
            &snapshot,
            &Location::InProgress,
            "",
            StatusFilter::Paused,
            MachineSort::Order,
        );
        assert_eq!(
            progress
                .iter()
                .map(|(_, d)| d.id.as_str())
                .collect::<Vec<_>>(),
            ["a"]
        );
    }

    #[test]
    fn sort_and_group_preserve_download_identity() {
        let snapshot = snapshot();
        let named = visible_downloads(
            &snapshot,
            &Location::All,
            "",
            StatusFilter::All,
            MachineSort::Name,
        );
        assert_eq!(
            named
                .iter()
                .map(|(_, d)| d.name.as_str())
                .collect::<Vec<_>>(),
            ["alpha.pdf", "notes", "zeta.mp4"]
        );
        let groups = grouped_downloads(&snapshot, &named, MachineGrouping::Kind);
        assert_eq!(
            groups
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["PDF", "Other", "MP4"]
        );
        assert_eq!(kind_name(&snapshot.workspaces[0].downloads[2]), "Other");
    }
}
