//! Isolated torrent intake, controls, persistence, and shutdown through the Rune interface.
use super::*;
use crate::intake::{DownloadMode, download_mode};
use opul_core::{
    MachineCapabilities, MachineDownload, MachineDownloadState, MachineHoldCause,
    MachineSessionState, MachineSource, MachineTorrentFile,
};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[test]
fn classification_matches_baseline_magnets_torrents_and_file_suffixes() {
    assert_eq!(
        download_mode("magnet:?xt=urn:btih:da39a3ee5e6b4b0d3255bfef95601890afd80709"),
        Some(DownloadMode::Torrent)
    );
    assert_eq!(
        download_mode("https://example.com/files/archive.torrent"),
        Some(DownloadMode::Torrent)
    );
    assert_eq!(
        download_mode("https://example.com/file.zip"),
        Some(DownloadMode::Direct)
    );
    assert_eq!(download_mode("https://example.com/watch?v=12345"), None);
}

#[test]
fn magnet_intake_downloads_from_a_local_peer_and_survives_restart() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("journey", false);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    let id = wait_download(&mut app);
    wait_complete(&mut app, &id);
    let download = download_by_id(&app, &id);
    assert_eq!(download.source, MachineSource::Torrent);
    assert!(download.capabilities.can_stop_seeding);
    assert!(!download.capabilities.can_pause);
    assert!(app.rt.find(&format!("stop-seeding-{id}")).is_some());
    assert!(app.rt.find(&format!("pause-{id}")).is_none());
    app.click(&format!("name-{id}"));
    assert!(app.rt.find("details-sheet").is_some());
    assert!(app.rt.find("details-status").is_some());
    assert!(app.rt.find("details-share-ratio").is_some());
    assert!(app.rt.find("details-peers").is_some());
    assert!(app.rt.find("details-ratio-limit").is_some());
    app.click("close-details");
    assert!(app.rt.find("details-sheet").is_none());
    let output = PathBuf::from(download.output_path.clone().expect("output"));
    assert_eq!(std::fs::read(&output).unwrap(), swarm.payload);
    assert!(
        swarm.pieces_sent.load(Ordering::Acquire) > 0,
        "the journey must observe real peer traffic"
    );
    app.click(&format!("stop-seeding-{id}"));
    app.wait_state(&id, MachineDownloadState::NotSeeding);
    assert!(app.rt.find(&format!("start-seeding-{id}")).is_some());
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);

    let mut app = Harness::open(root.path());
    assert_eq!(app.state(&id), MachineDownloadState::NotSeeding);
    app.click(&format!("start-seeding-{id}"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|item| {
            item.id == id
                && matches!(
                    item.state,
                    MachineDownloadState::CheckingFiles | MachineDownloadState::Seeding
                )
        })
    });
    app.wait_state(&id, MachineDownloadState::Seeding);
    app.click(&format!("remove-{id}"));
    app.wait(|state| !state.busy() && state.workspace().unwrap().downloads.is_empty());
    assert!(
        output.is_file(),
        "Remove from list must retain torrent files"
    );
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
}

#[test]
fn remote_torrent_url_and_native_picker_use_the_displayed_destination() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Saved");
    std::fs::create_dir(&folder).unwrap();
    let swarm = Swarm::start("picker", false);
    let torrent_path = root.path().join("picker.torrent");
    std::fs::write(&torrent_path, &swarm.torrent).unwrap();
    let mut app = Harness::open(root.path());
    app.click("choose-folder");
    app.rt.resolve_file_dialog(Some(folder.clone())).unwrap();
    app.wait(|state| !state.busy() && state.workspace().unwrap().folders.len() == 2);
    let folder_id = app.rt.state.selected_folder.clone().unwrap();

    app.click("intake-options");
    app.click("open-torrent");
    assert!(app.rt.file_dialog().is_some());
    app.rt.resolve_file_dialog(None).unwrap();
    app.rt.frame(0.016);
    assert!(app.rt.state.workspace().unwrap().downloads.is_empty());

    app.click("intake-options");
    app.click("open-torrent");
    app.rt
        .resolve_file_dialog(Some(torrent_path.clone()))
        .unwrap();
    let picked = wait_download(&mut app);
    wait_complete(&mut app, &picked);
    let download = download_by_id(&app, &picked);
    assert_eq!(download.folder_id, folder_id);
    let output = PathBuf::from(download.output_path.clone().unwrap());
    assert!(output.starts_with(&folder));
    assert_eq!(std::fs::read(&output).unwrap(), swarm.payload);

    let remote = Swarm::start("remote", false);
    paste_link(&mut app, &remote.torrent_url);
    app.click("submit-download");
    app.wait(|state| state.workspace().unwrap().downloads.len() == 2);
    let remote_id = app
        .rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|item| item.id != picked)
        .unwrap()
        .id
        .clone();
    wait_complete(&mut app, &remote_id);
    app.close();
}

#[test]
fn ambiguity_choices_explicit_torrent_and_duplicate_detection() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("choice", false);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, "https://example.com/watch?id=123");
    app.click("submit-download");
    app.rt.frame(0.016);
    assert!(app.rt.find("intake-type-dialog").is_some());
    app.click("uncertain-cancel");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.url.text, "https://example.com/watch?id=123");
    assert!(app.rt.state.workspace().unwrap().downloads.is_empty());

    paste_link(&mut app, &swarm.ambiguous_url);
    app.click("intake-options");
    app.click("intake-choice-torrent");
    app.click("submit-download");
    let id = wait_download(&mut app);
    wait_complete(&mut app, &id);

    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    app.wait(|state| !state.busy() && state.error.is_some());
    assert_eq!(app.rt.state.workspace().unwrap().downloads.len(), 1);
    assert!(
        app.rt
            .state
            .error
            .as_deref()
            .is_some_and(|error| error.to_ascii_lowercase().contains("torrent")),
        "duplicate rejection should stay visible: {:?}",
        app.rt.state.error
    );
    app.close();
}

#[test]
fn pause_resume_and_deliberate_holds_survive_restart() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("hold", true);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    let id = wait_download(&mut app);
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|item| {
            item.id == id
                && item.total_size > 0
                && matches!(
                    item.state,
                    MachineDownloadState::Fetching | MachineDownloadState::Starting
                )
        })
    });
    app.click(&format!("pause-{id}"));
    app.wait_state(&id, MachineDownloadState::Paused);
    assert_eq!(
        download_by_id(&app, &id).hold_cause,
        Some(MachineHoldCause::Person)
    );
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);

    let mut app = Harness::open(root.path());
    assert_eq!(app.state(&id), MachineDownloadState::Paused);
    swarm.release();
    app.click(&format!("resume-{id}"));
    wait_complete(&mut app, &id);
    app.close();
}

#[test]
fn oversized_or_non_torrent_picker_files_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let text = root.path().join("notes.txt");
    std::fs::write(&text, b"not a torrent").unwrap();
    let huge = root.path().join("huge.torrent");
    std::fs::write(&huge, vec![0_u8; 16 * 1024 * 1024 + 1]).unwrap();
    let mut app = Harness::open(root.path());
    app.click("intake-options");
    app.click("open-torrent");
    app.rt.resolve_file_dialog(Some(text)).unwrap();
    app.rt.frame(0.016);
    assert!(app.rt.state.error.is_some());
    assert!(app.rt.state.workspace().unwrap().downloads.is_empty());
    app.click("intake-options");
    app.click("open-torrent");
    app.rt.resolve_file_dialog(Some(huge)).unwrap();
    app.rt.frame(0.016);
    assert!(
        app.rt
            .state
            .error
            .as_deref()
            .is_some_and(|error| error.contains("16 MB"))
    );
    app.close();
}

#[test]
fn aggregate_torrent_intake_asks_for_a_destination() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("aggregate", false);
    let paths = paths::Paths {
        data: root.path().join("data"),
        downloads: root.path().join("Downloads"),
        resources: None,
        tools_fixture: None,
        nightly_available: false,
    };
    let machine = paths.open().unwrap();
    let first = machine.snapshot().workspaces[0].clone();
    let draft = machine.workspace_draft().unwrap();
    let second = draft.workspace_id.clone();
    let folder = root.path().join("Research");
    std::fs::create_dir(&folder).unwrap();
    machine
        .create_workspace(opul_core::MachineWorkspaceRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            expected_revision: None,
            workspace_id: second,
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
    drop(machine);

    let mut app = Harness::open(root.path());
    app.click("nav-all");
    assert_eq!(app.rt.state.destination_label(), "Choose…");
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    app.rt.frame(0.016);
    assert!(app.rt.find("destination-dialog").is_some());
    app.click("confirm-download");
    let id = wait_any_download(&mut app);
    wait_complete_any(&mut app, &id);
    app.close();
}

#[test]
fn quit_stops_in_progress_torrent_work() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("quit", true);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    let id = wait_download(&mut app);
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|item| {
            item.id == id
                && item.total_size > 0
                && matches!(
                    item.state,
                    MachineDownloadState::Fetching | MachineDownloadState::Starting
                )
        })
    });
    swarm.release();
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|item| item.id == id && item.bytes_downloaded > 0)
    });
    let before = swarm.pieces_sent.load(Ordering::Acquire);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
    thread::sleep(Duration::from_millis(400));
    let after = swarm.pieces_sent.load(Ordering::Acquire);
    assert!(
        after <= before + 1,
        "Quit must stop torrent peer traffic: before {before}, after {after}"
    );
    let app = Harness::open(root.path());
    assert!(
        app.rt
            .state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|item| item.id == id)
    );
    app.close();
}

#[test]
fn torrent_fixture_sheet_shows_files_trackers_and_handles_invalid_ratio() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let folder_id = app.rt.state.workspace().unwrap().folders[0].id.clone();
    inject_download(
        &mut app,
        torrent_fixture(
            "fixture-torrent",
            &folder_id,
            MachineDownloadState::Fetching,
            true,
        ),
    );
    app.click("name-fixture-torrent");
    assert_eq!(element_text(&app, "details-peers"), "4 / 2");
    assert_eq!(element_text(&app, "details-uploaded"), "1.0 KB");
    assert_eq!(element_text(&app, "details-share-ratio"), "0.25");
    assert!(app.rt.find("details-file-0").is_none());
    app.click("details-files");
    assert_eq!(element_text(&app, "details-file-0"), "Album/one.bin");
    assert_eq!(element_text(&app, "details-file-1"), "Album/two.bin");
    assert!(app.rt.find("details-file-priority").is_none());
    assert!(app.rt.find("select-file-0").is_none());
    app.click("details-trackers");
    app.click("details-tracker-0");
    assert_eq!(
        app.rt.state.last_opened_tracker.as_deref(),
        Some("http://tracker.example/announce")
    );
    app.click("details-ratio-limit");
    app.rt.state.seed_ratio = rune::TextEdit::new("");
    app.rt.paste("not-a-ratio");
    app.rt.frame(0.016);
    app.click("details-ratio-save");
    assert!(app.rt.find("details-ratio-error").is_some());
    assert!(app.rt.state.seed_ratio_error.is_some());
    app.click("details-ratio-limit");
    app.rt.state.seed_ratio = rune::TextEdit::new("");
    app.rt.paste("1.5");
    app.rt.frame(0.016);
    app.click("details-ratio-save");
    app.wait(|state| !state.busy() && state.error.is_some());
    assert!(app.rt.find("details-command-error").is_some());
    assert_eq!(app.rt.state.seed_ratio.text, "1.5");
    app.click("details-actions");
    assert!(app.rt.find("details-menu").is_some());
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.find("details-menu").is_none());
    assert!(app.rt.find("details-sheet").is_some());
    let mut missing = app.rt.state.snapshot.clone().unwrap();
    missing.sequence += 1;
    missing.workspaces[0].downloads.clear();
    app.events.send(backend::Event::Snapshot(missing)).unwrap();
    app.rt.frame(0.016);
    assert!(app.rt.find("details-sheet").is_none());
    app.rt.state.save_seed_ratio();
    app.rt.update(|state, tx| {
        state.open_tracker("fixture-torrent", "http://tracker.example/announce", tx);
    });
    assert!(app.rt.state.selected_download.is_none());
    app.close();
}

#[test]
fn unresolved_torrent_fixture_reports_missing_metadata() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let folder_id = app.rt.state.workspace().unwrap().folders[0].id.clone();
    let mut download = torrent_fixture(
        "fixture-magnet",
        &folder_id,
        MachineDownloadState::Starting,
        false,
    );
    download.files.clear();
    download.trackers.clear();
    download.total_size = 0;
    download.name = "Magnet sample".into();
    inject_download(&mut app, download);
    app.click("name-fixture-magnet");
    assert_eq!(
        element_text(&app, "details-files"),
        "File information is not available yet."
    );
    assert_eq!(
        element_text(&app, "details-trackers"),
        "No tracker information yet."
    );
    app.close();
}

#[test]
fn isolated_torrent_sheet_persists_ratio_and_seeding_intent() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("details", false);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    let id = wait_download(&mut app);
    wait_complete(&mut app, &id);
    app.click(&format!("name-{id}"));
    assert!(app.rt.find("details-stop-seeding").is_some());
    assert!(app.rt.find("details-pause").is_none());
    let download = download_by_id(&app, &id);
    assert!(!download.files.is_empty());
    assert!(!download.trackers.is_empty());
    assert_eq!(element_text(&app, "details-file-0"), download.files[0].path);
    app.click("details-tracker-0");
    assert_eq!(
        app.rt.state.last_opened_tracker.as_deref(),
        Some(download.trackers[0].as_str())
    );
    app.click("details-ratio-limit");
    app.rt.state.seed_ratio = rune::TextEdit::new("");
    app.rt.paste("1.5");
    app.rt.frame(0.016);
    app.click("details-ratio-save");
    app.wait(|state| {
        !state.busy()
            && state
                .workspace()
                .unwrap()
                .downloads
                .iter()
                .any(|item| item.id == id && item.seed_ratio_limit == Some(1.5))
    });
    app.click("details-stop-seeding");
    app.wait_state(&id, MachineDownloadState::NotSeeding);
    assert!(app.rt.find("details-start-seeding").is_some());
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);

    let mut app = Harness::open(root.path());
    assert_eq!(app.state(&id), MachineDownloadState::NotSeeding);
    assert_eq!(download_by_id(&app, &id).seed_ratio_limit, Some(1.5));
    app.click(&format!("name-{id}"));
    assert_eq!(app.rt.state.seed_ratio.text, "1.5");
    app.click("details-start-seeding");
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|item| {
            item.id == id
                && matches!(
                    item.state,
                    MachineDownloadState::CheckingFiles | MachineDownloadState::Seeding
                )
        })
    });
    app.wait_state(&id, MachineDownloadState::Seeding);
    assert_eq!(download_by_id(&app, &id).seed_ratio_limit, Some(1.5));
    app.close();
}

#[test]
fn starting_again_after_a_reached_ratio_limit_clears_the_field() {
    let root = tempfile::tempdir().unwrap();
    let swarm = Swarm::start("ratio", false);
    let mut app = Harness::open(root.path());
    paste_link(&mut app, &swarm.magnet);
    app.click("submit-download");
    let id = wait_download(&mut app);
    wait_complete(&mut app, &id);
    swarm.leech();
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|item| item.id == id && item.bytes_uploaded > 0)
    });
    app.click(&format!("name-{id}"));
    app.click("details-ratio-limit");
    app.rt.state.seed_ratio = rune::TextEdit::new("");
    app.rt.paste("0.0001");
    app.rt.frame(0.016);
    app.click("details-ratio-save");
    app.wait_state(&id, MachineDownloadState::NotSeeding);
    assert_eq!(download_by_id(&app, &id).seed_ratio_limit, Some(0.0001));
    app.click("details-start-seeding");
    app.wait(|state| {
        !state.busy()
            && state.workspace().unwrap().downloads.iter().any(|item| {
                item.id == id
                    && item.seed_ratio_limit.is_none()
                    && matches!(
                        item.state,
                        MachineDownloadState::CheckingFiles | MachineDownloadState::Seeding
                    )
            })
    });
    assert_eq!(app.rt.state.seed_ratio.text, "");
    app.close();
}

fn element_text(app: &Harness, key: &str) -> String {
    app.rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .and_then(|element| element.text.or(element.label))
        .unwrap_or_else(|| panic!("missing text for {key}"))
}

fn inject_download(app: &mut Harness, download: MachineDownload) {
    let mut snapshot = app.rt.state.snapshot.clone().unwrap();
    snapshot.sequence += 1;
    snapshot.workspaces[0].downloads = vec![download];
    app.events.send(backend::Event::Snapshot(snapshot)).unwrap();
    app.rt.frame(0.016);
}

fn torrent_fixture(
    id: &str,
    folder_id: &str,
    state: MachineDownloadState,
    complete_metadata: bool,
) -> MachineDownload {
    MachineDownload {
        needs_video_tools: false,
        relies_on_video_tools: false,
        id: id.into(),
        folder_id: folder_id.into(),
        name: "Fixture torrent".into(),
        source: MachineSource::Torrent,
        source_url: "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        page_url: None,
        format: None,
        state,
        hold_cause: None,
        info_hash: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
        total_size: 2048,
        bytes_downloaded: 1024,
        bytes_uploaded: 1024,
        seed_ratio: 0.25,
        seed_ratio_limit: None,
        download_rate: 512,
        upload_rate: 256,
        eta_seconds: Some(12),
        peers: 4,
        seeds: 2,
        progress_millionths: 500_000,
        piece_length: 16384,
        piece_count: 1,
        comment: None,
        trackers: if complete_metadata {
            vec![
                "http://tracker.example/announce".into(),
                "udp://tracker.example:80/announce".into(),
            ]
        } else {
            Vec::new()
        },
        output_path: None,
        content_folder: None,
        thumbnail_url: None,
        extractor: None,
        playlist_index: None,
        error_message: None,
        waiting_label: None,
        files: if complete_metadata {
            vec![
                MachineTorrentFile {
                    index: 0,
                    path: "Album/one.bin".into(),
                    size: 1024,
                    priority: "normal".into(),
                },
                MachineTorrentFile {
                    index: 1,
                    path: "Album/two.bin".into(),
                    size: 1024,
                    priority: "skip".into(),
                },
            ]
        } else {
            Vec::new()
        },
        capabilities: MachineCapabilities {
            can_set_up_video_tools: false,
            can_retry_video_tools: false,
            can_update_video_tools: false,
            can_pause: state == MachineDownloadState::Fetching,
            can_resume: false,
            can_retry: false,
            can_cancel: true,
            can_stop_seeding: state == MachineDownloadState::Seeding,
            can_start_seeding: state == MachineDownloadState::NotSeeding,
            can_change_file_selection: false,
            can_remove: true,
            can_reveal_output: false,
            can_move: false,
        },
    }
}

fn paste_link(app: &mut Harness, value: &str) {
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(value);
    app.rt.frame(0.016);
}

fn wait_download(app: &mut Harness) -> String {
    app.wait(|state| !state.busy() && !state.workspace().unwrap().downloads.is_empty());
    app.rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .last()
        .unwrap()
        .id
        .clone()
}

fn wait_any_download(app: &mut Harness) -> String {
    app.wait(|state| {
        !state.busy()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|workspace| !workspace.downloads.is_empty())
            })
    });
    app.rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .flat_map(|workspace| workspace.downloads.iter())
        .next()
        .unwrap()
        .id
        .clone()
}

fn wait_complete(app: &mut Harness, id: &str) {
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|item| {
            item.id == id
                && matches!(
                    item.state,
                    MachineDownloadState::Seeding | MachineDownloadState::NotSeeding
                )
        })
    });
}

fn wait_complete_any(app: &mut Harness, id: &str) {
    app.wait(|state| {
        state.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.workspaces.iter().any(|workspace| {
                workspace.downloads.iter().any(|item| {
                    item.id == id
                        && matches!(
                            item.state,
                            MachineDownloadState::Seeding | MachineDownloadState::NotSeeding
                        )
                })
            })
        })
    });
}

fn download_by_id(app: &Harness, id: &str) -> opul_core::MachineDownload {
    app.rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|item| item.id == id)
        .unwrap()
        .clone()
}

pub(crate) struct Swarm {
    payload: Vec<u8>,
    torrent: Vec<u8>,
    pub(crate) magnet: String,
    torrent_url: String,
    ambiguous_url: String,
    info_hash: [u8; 20],
    announced_port: Arc<Mutex<Option<u16>>>,
    pieces_sent: Arc<std::sync::atomic::AtomicUsize>,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Swarm {
    pub(crate) fn start(name: &str, gated: bool) -> Self {
        let payload = format!("Opul CC0 torrent {name}\n").repeat(64).into_bytes();
        let info = BTreeMap::from([
            (
                b"name".to_vec(),
                BValue::Bytes(format!("{name}.bin").into_bytes()),
            ),
            (b"length".to_vec(), BValue::Int(payload.len() as i64)),
            (b"piece length".to_vec(), BValue::Int(16384)),
            (
                b"pieces".to_vec(),
                BValue::Bytes(piece_hashes(&payload, 16384)),
            ),
        ]);
        let info_bytes = bencode(&BValue::Dict(info.clone()));
        let metadata = info_bytes.clone();
        let info_hash = Sha1::digest(&info_bytes);
        let peer = TcpListener::bind("127.0.0.1:0").unwrap();
        let peer_port = peer.local_addr().unwrap().port();
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        let http_addr = http.local_addr().unwrap();
        let tracker = format!("http://{http_addr}/announce");
        let torrent = bencode(&BValue::Dict(BTreeMap::from([
            (
                b"announce".to_vec(),
                BValue::Bytes(tracker.as_bytes().to_vec()),
            ),
            (b"info".to_vec(), BValue::Dict(info)),
        ])));
        let torrent_url = format!("http://{http_addr}/{name}.torrent");
        let ambiguous_url = format!("http://{http_addr}/download/{name}");
        let served_torrent_url = torrent_url.clone();
        let served_ambiguous_url = ambiguous_url.clone();
        let magnet = format!(
            "magnet:?xt=urn:btih:{}&dn={name}.bin&tr={}",
            hex_encode(&info_hash),
            urlencoding_tracker(&tracker)
        );
        let stop = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(!gated));
        let pieces_sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let announced_port = Arc::new(Mutex::new(None));
        let payloads = Arc::new(Mutex::new(payload.clone()));
        let torrent_bytes = Arc::new(torrent.clone());
        let mut threads = Vec::new();
        let stopping = stop.clone();
        let releasing = release.clone();
        let sent = pieces_sent.clone();
        let peer_payload = payloads.clone();
        let peer_metadata = metadata.clone();
        threads.push(thread::spawn(move || {
            peer.set_nonblocking(true).ok();
            while !stopping.load(Ordering::Acquire) {
                match peer.accept() {
                    Ok((stream, _)) => {
                        let payload = peer_payload.lock().unwrap().clone();
                        let release = releasing.clone();
                        let sent = sent.clone();
                        let stop = stopping.clone();
                        let metadata = peer_metadata.clone();
                        thread::spawn(move || {
                            serve_peer(
                                stream,
                                payload,
                                metadata,
                                info_hash.into(),
                                release,
                                sent,
                                stop,
                            )
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        }));
        let stopping = stop.clone();
        let announcing = announced_port.clone();
        threads.push(thread::spawn(move || {
            http.set_nonblocking(true).ok();
            while !stopping.load(Ordering::Acquire) {
                match http.accept() {
                    Ok((stream, _)) => {
                        let torrent = torrent_bytes.clone();
                        let torrent_url = served_torrent_url.clone();
                        let ambiguous_url = served_ambiguous_url.clone();
                        let announcing = announcing.clone();
                        thread::spawn(move || {
                            let _ = serve_http(
                                stream,
                                &torrent,
                                &torrent_url,
                                &ambiguous_url,
                                peer_port,
                                &announcing,
                            );
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        }));
        Self {
            payload,
            torrent,
            magnet,
            torrent_url: format!("http://{http_addr}/{name}.torrent"),
            ambiguous_url: format!("http://{http_addr}/download/{name}"),
            info_hash: info_hash.into(),
            announced_port,
            pieces_sent,
            release,
            stop,
            threads,
        }
    }

    fn release(&self) {
        self.release.store(true, Ordering::Release);
    }

    fn leech(&self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let port = loop {
            if let Some(port) = *self.announced_port.lock().unwrap() {
                break port;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the isolated torrent never announced a listen port"
            );
            thread::sleep(Duration::from_millis(20));
        };
        let payload_len = self.payload.len();
        let info_hash = self.info_hash;
        let stop = self.stop.clone();
        thread::spawn(move || {
            let _ = leech_peer(port, info_hash, payload_len, stop);
        });
    }
}

impl Drop for Swarm {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.release.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn serve_peer(
    mut stream: TcpStream,
    payload: Vec<u8>,
    metadata: Vec<u8>,
    info_hash: [u8; 20],
    release: Arc<AtomicBool>,
    pieces_sent: Arc<std::sync::atomic::AtomicUsize>,
    stop: Arc<AtomicBool>,
) {
    stream.set_nonblocking(false).ok();
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let mut handshake = [0_u8; 68];
    if stream.read_exact(&mut handshake).is_err() || handshake[28..48] != info_hash {
        return;
    }
    let mut reply = Vec::from(*b"\x13BitTorrent protocol");
    let mut reserved = [0_u8; 8];
    reserved[5] = 0x10;
    reply.extend_from_slice(&reserved);
    reply.extend_from_slice(&info_hash);
    reply.extend_from_slice(b"-OP0111-000000000000");
    if stream.write_all(&reply).is_err() {
        return;
    }
    let _ = send_extended(
        &mut stream,
        0,
        &bencode(&BValue::Dict(BTreeMap::from([
            (
                b"m".to_vec(),
                BValue::Dict(BTreeMap::from([(b"ut_metadata".to_vec(), BValue::Int(1))])),
            ),
            (
                b"metadata_size".to_vec(),
                BValue::Int(metadata.len() as i64),
            ),
        ]))),
        &[],
    );
    let pieces = payload.len().div_ceil(16384);
    let mut bitfield = vec![0_u8; pieces.div_ceil(8)];
    for index in 0..pieces {
        bitfield[index / 8] |= 0x80 >> (index % 8);
    }
    let mut bitfield_message = (bitfield.len() as u32 + 1).to_be_bytes().to_vec();
    bitfield_message.push(5);
    bitfield_message.extend_from_slice(&bitfield);
    let _ = stream.write_all(&bitfield_message);
    let _ = stream.write_all(&[0, 0, 0, 1, 1]);
    let mut client_metadata_id = 1_u8;
    while !stop.load(Ordering::Acquire) {
        let mut length_bytes = [0_u8; 4];
        if stream.read_exact(&mut length_bytes).is_err() {
            return;
        }
        let length = u32::from_be_bytes(length_bytes) as usize;
        if length == 0 {
            continue;
        }
        if length > 65536 {
            return;
        }
        let mut message = vec![0_u8; length];
        if stream.read_exact(&mut message).is_err() {
            return;
        }
        if message[0] == 2 {
            let _ = stream.write_all(&[0, 0, 0, 1, 1]);
            continue;
        }
        if message[0] == 20 && message.len() >= 2 {
            if message[1] == 0 {
                if let Some(id) = metadata_id_from_handshake(&message[2..]) {
                    client_metadata_id = id;
                }
            } else if message[1] == 1 {
                let piece = metadata_request_piece(&message[2..]).unwrap_or(0);
                let header = bencode(&BValue::Dict(BTreeMap::from([
                    (b"msg_type".to_vec(), BValue::Int(1)),
                    (b"piece".to_vec(), BValue::Int(piece as i64)),
                    (b"total_size".to_vec(), BValue::Int(metadata.len() as i64)),
                ])));
                let _ = send_extended(&mut stream, client_metadata_id, &header, &metadata);
            }
            continue;
        }
        if message[0] != 6 || message.len() < 13 {
            continue;
        }
        while !release.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(10));
        }
        let index = u32::from_be_bytes(message[1..5].try_into().unwrap()) as usize;
        let begin = u32::from_be_bytes(message[5..9].try_into().unwrap()) as usize;
        let size = u32::from_be_bytes(message[9..13].try_into().unwrap()) as usize;
        let start = index * 16384 + begin;
        let end = (start + size).min(payload.len());
        if start >= payload.len() {
            return;
        }
        let data = &payload[start..end];
        let mut piece = ((data.len() + 9) as u32).to_be_bytes().to_vec();
        piece.push(7);
        piece.extend_from_slice(&(index as u32).to_be_bytes());
        piece.extend_from_slice(&(begin as u32).to_be_bytes());
        piece.extend_from_slice(data);
        if stream.write_all(&piece).is_err() {
            return;
        }
        pieces_sent.fetch_add(1, Ordering::AcqRel);
    }
}

fn leech_peer(
    port: u16,
    info_hash: [u8; 20],
    payload_len: usize,
    stop: Arc<AtomicBool>,
) -> std::io::Result<()> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut handshake = Vec::from(*b"\x13BitTorrent protocol");
    handshake.extend_from_slice(&[0_u8; 8]);
    handshake.extend_from_slice(&info_hash);
    handshake.extend_from_slice(b"-OP0112-000000000000");
    stream.write_all(&handshake)?;
    let mut reply = [0_u8; 68];
    stream.read_exact(&mut reply)?;
    stream.write_all(&[0, 0, 0, 1, 2])?;
    let pieces = payload_len.div_ceil(16384);
    let mut requested = false;
    while !stop.load(Ordering::Acquire) {
        let mut length_bytes = [0_u8; 4];
        if stream.read_exact(&mut length_bytes).is_err() {
            return Ok(());
        }
        let length = u32::from_be_bytes(length_bytes) as usize;
        if length == 0 {
            continue;
        }
        if length > 1_048_576 {
            return Ok(());
        }
        let mut message = vec![0_u8; length];
        if stream.read_exact(&mut message).is_err() {
            return Ok(());
        }
        if message[0] == 1 && !requested {
            requested = true;
            for index in 0..pieces {
                let begin = 0_u32;
                let size = 16384_u32.min((payload_len - index * 16384) as u32);
                let mut request = vec![0, 0, 0, 13, 6];
                request.extend_from_slice(&(index as u32).to_be_bytes());
                request.extend_from_slice(&begin.to_be_bytes());
                request.extend_from_slice(&size.to_be_bytes());
                stream.write_all(&request)?;
            }
        }
    }
    Ok(())
}

fn send_extended(
    stream: &mut TcpStream,
    extended_id: u8,
    header: &[u8],
    payload: &[u8],
) -> std::io::Result<()> {
    let mut message = ((header.len() + payload.len() + 2) as u32)
        .to_be_bytes()
        .to_vec();
    message.push(20);
    message.push(extended_id);
    message.extend_from_slice(header);
    message.extend_from_slice(payload);
    stream.write_all(&message)
}

fn metadata_id_from_handshake(bytes: &[u8]) -> Option<u8> {
    let text = String::from_utf8_lossy(bytes);
    let marker = "ut_metadatai";
    let start = text.find(marker)? + marker.len();
    let end = text[start..].find('e')? + start;
    text[start..end].parse().ok()
}

fn metadata_request_piece(bytes: &[u8]) -> Option<i64> {
    let text = String::from_utf8_lossy(bytes);
    let marker = "5:piecei";
    let start = text.find(marker)? + marker.len();
    let end = text[start..].find('e')? + start;
    text[start..end].parse().ok()
}

fn serve_http(
    mut stream: TcpStream,
    torrent: &[u8],
    torrent_url: &str,
    ambiguous_url: &str,
    peer_port: u16,
    announced_port: &Mutex<Option<u16>>,
) -> std::io::Result<()> {
    stream.set_nonblocking(false).ok();
    let mut buffer = [0_u8; 2048];
    let read = stream.read(&mut buffer)?;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let target = request.split_whitespace().nth(1).unwrap_or("/");
    if let Some(query) = target.split('?').nth(1)
        && let Some(port) = query.split('&').find_map(|pair| {
            pair.strip_prefix("port=")
                .and_then(|value| value.parse::<u16>().ok())
        })
    {
        *announced_port.lock().unwrap() = Some(port);
    }
    let path = target.split('?').next().unwrap_or("/");
    let torrent_path = url::Url::parse(torrent_url)
        .ok()
        .map(|url| url.path().to_string())
        .unwrap_or_default();
    let ambiguous_path = url::Url::parse(ambiguous_url)
        .ok()
        .map(|url| url.path().to_string())
        .unwrap_or_default();
    let (content_type, body) = if path == "/announce" {
        let mut peers = Vec::from([127, 0, 0, 1]);
        peers.extend_from_slice(&peer_port.to_be_bytes());
        (
            "text/plain",
            bencode(&BValue::Dict(BTreeMap::from([
                (b"complete".to_vec(), BValue::Int(1)),
                (b"incomplete".to_vec(), BValue::Int(0)),
                (b"interval".to_vec(), BValue::Int(1)),
                (b"peers".to_vec(), BValue::Bytes(peers)),
            ]))),
        )
    } else if path == torrent_path || path == ambiguous_path {
        ("application/x-bittorrent", torrent.to_vec())
    } else {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return Ok(());
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

#[derive(Clone)]
enum BValue {
    Int(i64),
    Bytes(Vec<u8>),
    Dict(BTreeMap<Vec<u8>, BValue>),
}

fn bencode(value: &BValue) -> Vec<u8> {
    match value {
        BValue::Int(number) => format!("i{number}e").into_bytes(),
        BValue::Bytes(bytes) => {
            let mut encoded = format!("{}:", bytes.len()).into_bytes();
            encoded.extend_from_slice(bytes);
            encoded
        }
        BValue::Dict(entries) => {
            let mut encoded = vec![b'd'];
            for (key, item) in entries {
                encoded.extend(bencode(&BValue::Bytes(key.clone())));
                encoded.extend(bencode(item));
            }
            encoded.push(b'e');
            encoded
        }
    }
}

fn piece_hashes(payload: &[u8], piece_length: usize) -> Vec<u8> {
    payload
        .chunks(piece_length)
        .flat_map(|chunk| Sha1::digest(chunk).to_vec())
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn urlencoding_tracker(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace(':', "%3A")
        .replace('/', "%2F")
}
