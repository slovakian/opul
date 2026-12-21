//! Isolated presentation fixtures for controlled-clock effect captures.
//! Enabled only by `OPUL_RUNE_EFFECT_FIXTURES`. Never writes the library.
use opul_core::{MachineCapabilities, MachineDownload, MachineDownloadState, MachineSource};

pub fn enabled() -> bool {
    std::env::var_os("OPUL_RUNE_EFFECT_FIXTURES").is_some()
}

pub fn downloads() -> Vec<MachineDownload> {
    vec![
        download(Spec {
            id: "fx-fetching",
            name: "Fetching sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Fetching,
            bytes: 4_000_000,
            total: 10_000_000,
            millionths: 400_000,
            download_rate: 1_200_000,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-starting",
            name: "Starting sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Starting,
            bytes: 0,
            total: 0,
            millionths: 0,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-paused",
            name: "Paused sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Paused,
            bytes: 4_200_000,
            total: 10_000_000,
            millionths: 420_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-resume",
            name: "Resuming sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Starting,
            bytes: 4_200_000,
            total: 10_000_000,
            millionths: 420_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-processing",
            name: "Processing sample",
            source: MachineSource::VideoPage,
            state: MachineDownloadState::Processing,
            bytes: 10_000_000,
            total: 10_000_000,
            millionths: 1_000_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-failed",
            name: "Failed sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Failed,
            bytes: 1_000_000,
            total: 10_000_000,
            millionths: 100_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .error("Connection lost"),
        download(Spec {
            id: "fx-finished",
            name: "Finished sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Finished,
            bytes: 10_000_000,
            total: 10_000_000,
            millionths: 1_000_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .output("fixture-finished.bin"),
        download(Spec {
            id: "fx-seeding",
            name: "Seeding sample",
            source: MachineSource::Torrent,
            state: MachineDownloadState::Seeding,
            bytes: 10_000_000,
            total: 10_000_000,
            millionths: 1_000_000,
            download_rate: 0,
            upload_rate: 820_000,
            peers: 4,
        })
        .0,
        download(Spec {
            id: "fx-checking",
            name: "Checking sample",
            source: MachineSource::Torrent,
            state: MachineDownloadState::CheckingFiles,
            bytes: 10_000_000,
            total: 10_000_000,
            millionths: 1_000_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-magnet",
            name: "Magnet sample",
            source: MachineSource::Torrent,
            state: MachineDownloadState::Starting,
            bytes: 0,
            total: 0,
            millionths: 0,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-stalled",
            name: "Stalled sample",
            source: MachineSource::Torrent,
            state: MachineDownloadState::Fetching,
            bytes: 2_000_000,
            total: 10_000_000,
            millionths: 200_000,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
        download(Spec {
            id: "fx-queued",
            name: "Queued sample",
            source: MachineSource::Direct,
            state: MachineDownloadState::Queued,
            bytes: 0,
            total: 0,
            millionths: 0,
            download_rate: 0,
            upload_rate: 0,
            peers: 0,
        })
        .0,
    ]
}

struct Fixture(MachineDownload);

impl Fixture {
    fn error(mut self, message: &str) -> MachineDownload {
        self.0.error_message = Some(message.into());
        self.0
    }
    fn output(mut self, path: &str) -> MachineDownload {
        self.0.output_path = Some(path.into());
        self.0
    }
}

struct Spec {
    id: &'static str,
    name: &'static str,
    source: MachineSource,
    state: MachineDownloadState,
    bytes: u64,
    total: u64,
    millionths: u32,
    download_rate: u64,
    upload_rate: u64,
    peers: u32,
}

fn download(spec: Spec) -> Fixture {
    let Spec {
        id,
        name,
        source,
        state,
        bytes,
        total,
        millionths,
        download_rate,
        upload_rate,
        peers,
    } = spec;
    Fixture(MachineDownload {
        needs_video_tools: false,
        relies_on_video_tools: false,
        id: id.into(),
        folder_id: "fixture-folder".into(),
        name: name.into(),
        source,
        source_url: format!("https://example.test/{id}"),
        page_url: None,
        format: None,
        state,
        hold_cause: None,
        info_hash: None,
        total_size: total,
        bytes_downloaded: bytes,
        bytes_uploaded: 0,
        seed_ratio: 0.0,
        seed_ratio_limit: None,
        download_rate,
        upload_rate,
        eta_seconds: None,
        peers,
        seeds: 0,
        progress_millionths: millionths,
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
        capabilities: capabilities(state),
    })
}

fn capabilities(state: MachineDownloadState) -> MachineCapabilities {
    MachineCapabilities {
        can_set_up_video_tools: false,
        can_retry_video_tools: false,
        can_update_video_tools: false,
        can_pause: matches!(
            state,
            MachineDownloadState::Fetching | MachineDownloadState::Starting
        ),
        can_resume: state == MachineDownloadState::Paused,
        can_retry: state == MachineDownloadState::Failed,
        can_cancel: matches!(
            state,
            MachineDownloadState::Fetching
                | MachineDownloadState::Starting
                | MachineDownloadState::Paused
                | MachineDownloadState::Queued
        ),
        can_stop_seeding: state == MachineDownloadState::Seeding,
        can_start_seeding: false,
        can_change_file_selection: false,
        can_remove: matches!(
            state,
            MachineDownloadState::Finished
                | MachineDownloadState::Failed
                | MachineDownloadState::Cancelled
                | MachineDownloadState::Seeding
        ),
        can_reveal_output: state == MachineDownloadState::Finished,
        can_move: false,
    }
}
