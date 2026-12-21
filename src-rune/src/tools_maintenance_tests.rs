//! Update, diagnose, remove, and recover optional video tools through the Rune interface.
use super::*;
use opul_core::video_tools::{UpdateFlag, VideoToolsState, YtDlpChannel};
use opul_core::{MachineDownloadState, MachineSessionState, MachineSource};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

fn tools_state(app: &Harness) -> VideoToolsState {
    app.rt
        .state
        .video_tools
        .as_ref()
        .expect("video tools")
        .state
        .clone()
}

fn ready_pair(app: &Harness) -> (u64, String) {
    match tools_state(app) {
        VideoToolsState::Ready { installed, .. } => (installed.runtime, installed.yt_dlp),
        state => panic!("expected Ready, got {state:?}"),
    }
}

fn update_flag(app: &Harness) -> UpdateFlag {
    match tools_state(app) {
        VideoToolsState::Ready { update_flag, .. } => update_flag,
        state => panic!("expected Ready, got {state:?}"),
    }
}

fn open_tools_settings(app: &mut Harness) {
    if app.rt.state.setup_open {
        app.dismiss_setup();
    }
    app.click("open-settings");
    app.click("settings-tools");
}

fn setup_ready(app: &mut Harness) {
    media_tests::setup_ready(app);
}

struct SlowMedia {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl SlowMedia {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        thread::spawn(move || {
                            let _ = serve_slow(stream);
                        });
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            address,
            stop,
            thread: Some(thread),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
}

impl Drop for SlowMedia {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve_slow(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = Vec::new();
    loop {
        let mut chunk = [0; 1024];
        let length = stream.read(&mut chunk)?;
        if length == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..length]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8_lossy(&buffer);
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    if path.ends_with("clip.mp4") {
        let body = vec![7_u8; 256 * 1024];
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        for chunk in body.chunks(8 * 1024) {
            stream.write_all(chunk)?;
            thread::sleep(Duration::from_millis(40));
        }
        return Ok(());
    }
    stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")?;
    Ok(())
}

#[test]
fn manual_update_activates_only_after_verification_and_failed_update_keeps_ready() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let files = Server::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    setup_ready(&mut app);
    assert_eq!(ready_pair(&app), (1, "2026.10.26".into()));
    open_tools_settings(&mut app);
    fixture.publish(1, "2026.11.01");
    app.click("settings-check-updates");
    app.wait(|state| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready {
                update_flag: UpdateFlag::Available { .. },
                last_checked: Some(_),
                ..
            })
        ) && state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| snapshot.update_available)
    });
    assert_eq!(ready_pair(&app), (1, "2026.10.26".into()));
    assert!(app.rt.find("settings-update-tools").is_some());
    app.click("settings-done");
    let file_id = app.submit(&files.url("during-available"));
    app.wait_state(&file_id, MachineDownloadState::Finished);

    fixture.tamper("/yt/releases/download/2026.11.01/yt-dlp");
    open_tools_settings(&mut app);
    app.click("settings-update-tools");
    app.wait(|state| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready {
                update_flag: UpdateFlag::Failed { .. },
                ..
            })
        )
    });
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Ready".into())
    );
    assert_eq!(ready_pair(&app), (1, "2026.10.26".into()));
    assert!(matches!(update_flag(&app), UpdateFlag::Failed { .. }));
    app.click("settings-done");
    let file_id = app.submit(&files.url("during-failed-update"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-failed-update", false);
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(&swarm.magnet);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|download| download.source == MachineSource::Torrent)
    });

    fixture.publish(1, "2026.11.02");
    open_tools_settings(&mut app);
    app.click("settings-check-updates");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| snapshot.update_available)
    });
    app.click("settings-update-tools");
    app.wait(|state| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready {
                installed,
                update_flag: UpdateFlag::None,
                ..
            }) if installed.yt_dlp == "2026.11.02"
        )
    });
    assert_eq!(ready_pair(&app), (1, "2026.11.02".into()));
    app.click("settings-keep-up-to-date");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| !snapshot.keep_up_to_date)
    });
    app.close();

    let app = Harness::open_tools(root.path(), &fixture);
    assert_eq!(ready_pair(&app), (1, "2026.11.02".into()));
    assert!(!app.rt.state.video_tools.as_ref().unwrap().keep_up_to_date);
    app.close();
}

#[test]
fn removal_keeps_files_identity_destination_and_format_then_resumes_after_setup() {
    if media_tests::isolate_developer_ffmpeg() {
        media_tests::reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    media_tests::generate_media(&root.path().join("media"));
    let resources = media_tests::stage_resources(root.path(), false);
    let fixture = tools_fixture::Fixture::start();
    let server = media_tests::MediaServer::start(root.path().join("media"));
    let files = Server::start();
    let mut app =
        Harness::open_tools_with_resources(root.path(), &fixture, Some(resources.clone()));
    setup_ready(&mut app);
    media_tests::paste_video(&mut app, &server.url("/watch"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.source == MachineSource::VideoPage
                && download.state == MachineDownloadState::Finished
        })
    });
    let finished = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.source == MachineSource::VideoPage)
        .unwrap();
    let finished_path = media_tests::output_path(&finished);
    let finished_bytes = fs::read(&finished_path).unwrap();
    let finished_id = finished.id.clone();
    let folder_id = finished.folder_id.clone();
    let format = finished.format;

    let slow = SlowMedia::start();
    media_tests::paste_video(&mut app, &slow.url("/slow"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.page_url.as_deref() == Some(&slow.url("/slow"))
                && matches!(
                    download.state,
                    MachineDownloadState::Fetching | MachineDownloadState::Queued
                )
        })
    });
    let active = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.page_url.as_deref() == Some(&slow.url("/slow")))
        .unwrap();
    let active_id = active.id.clone();
    let active_folder = active.folder_id.clone();
    let active_format = active.format;
    let workspace_id = app.rt.state.workspace().unwrap().id.clone();

    open_tools_settings(&mut app);
    app.click("settings-remove-tools");
    app.wait(|state| state.removal_open);
    assert!(app.rt.find("tools-remove-dialog").is_some());
    app.click("tools-remove-cancel");
    app.wait(|state| !state.removal_open);
    assert!(matches!(tools_state(&app), VideoToolsState::Ready { .. }));
    app.click("settings-remove-tools");
    app.wait(|state| state.removal_open);
    app.click("tools-remove-confirm");
    app.wait(|state| {
        !state.removal_open && matches!(tools_state_from(state), VideoToolsState::NotSetUp)
    });
    app.click("settings-done");

    let finished = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.id == finished_id)
        .unwrap();
    assert_eq!(finished.state, MachineDownloadState::Finished);
    assert_eq!(finished.folder_id, folder_id);
    assert_eq!(finished.format, format);
    assert_eq!(fs::read(&finished_path).unwrap(), finished_bytes);

    let waiting = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.id == active_id)
        .unwrap();
    assert_eq!(waiting.state, MachineDownloadState::WaitingForVideoTools);
    assert_eq!(waiting.id, active_id);
    assert_eq!(waiting.folder_id, active_folder);
    assert_eq!(waiting.format, active_format);
    assert_eq!(app.rt.state.workspace().unwrap().id, workspace_id);

    let file_id = app.submit(&files.url("after-removal"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-after-removal", false);
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(&swarm.magnet);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|download| download.source == MachineSource::Torrent)
    });
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
    assert!(media_tests::owned_processes(root.path()).is_empty());

    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    app.dismiss_setup();
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));
    let restored = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.id == active_id)
        .unwrap();
    assert_eq!(restored.state, MachineDownloadState::WaitingForVideoTools);
    assert_eq!(restored.folder_id, active_folder);
    assert_eq!(restored.format, active_format);
    app.rt.update(|state, _| state.open_setup());
    app.rt.frame(1.0 / 60.0);
    app.click("setup-download");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::Ready { .. }));
    if app.rt.state.setup_open {
        app.click("setup-continue");
        app.wait(|state| !state.setup_open);
    }
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.id == active_id && download.state != MachineDownloadState::WaitingForVideoTools
        })
    });
    let resumed = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.id == active_id)
        .unwrap();
    assert_eq!(resumed.id, active_id);
    assert_eq!(resumed.folder_id, active_folder);
    assert_eq!(resumed.format, active_format);
    app.close();
}

fn tools_state_from(state: &State) -> VideoToolsState {
    state.video_tools.as_ref().unwrap().state.clone()
}

#[test]
fn recovery_retry_and_copy_details_restore_ready_without_losing_files() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let files = Server::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    setup_ready(&mut app);
    let file_id = app.submit(&files.url("before-recovery"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    app.close();

    let interpreter = root.path().join("data/Tools/python-runtime/1/bin/python3");
    assert!(interpreter.is_file());
    fs::remove_file(&interpreter).unwrap();

    let mut app = Harness::open_tools(root.path(), &fixture);
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::NotWorking { .. }));
    open_tools_settings(&mut app);
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Not working".into())
    );
    app.click("settings-tools-details");
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.find("settings-copy-tools-details").is_some());
    app.click("settings-copy-tools-details");
    app.wait(|state| state.copied_tools_details);
    app.click("settings-retry-tools");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::Ready { .. }));
    assert_eq!(ready_pair(&app), (1, "2026.10.26".into()));
    app.click("settings-done");
    let file_id = app.submit(&files.url("after-recovery"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    app.close();

    let app = Harness::open_tools(root.path(), &fixture);
    assert!(matches!(tools_state(&app), VideoToolsState::Ready { .. }));
    app.close();
}

#[test]
fn quit_during_update_keeps_the_last_usable_pair() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    setup_ready(&mut app);
    fixture.publish(2, "2026.11.01");
    open_tools_settings(&mut app);
    app.click("settings-check-updates");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| snapshot.update_available)
    });
    app.click("settings-update-tools");
    app.wait(|state| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready {
                update_flag: UpdateFlag::Updating { .. } | UpdateFlag::None,
                ..
            })
        )
    });
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);

    let app = Harness::open_tools(root.path(), &fixture);
    match tools_state(&app) {
        VideoToolsState::Ready { installed, .. } => {
            assert!(
                (installed.runtime == 1 && installed.yt_dlp == "2026.10.26")
                    || (installed.runtime == 2 && installed.yt_dlp == "2026.11.01"),
                "quit left a mixed pair: {installed:?}"
            );
        }
        state => panic!("expected Ready after quit during update, got {state:?}"),
    }
    app.close();
}

#[test]
fn nightly_switch_is_isolated_from_stable_tools_state() {
    let stable_root = tempfile::tempdir().unwrap();
    let nightly_root = tempfile::tempdir().unwrap();
    let stable = tools_fixture::Fixture::start();
    let nightly = tools_fixture::Fixture::start_nightly();
    let mut app = Harness::open_tools(stable_root.path(), &stable);
    setup_ready(&mut app);
    open_tools_settings(&mut app);
    assert!(app.rt.find("settings-nightly-tools").is_none());
    assert!(!app.rt.state.video_tools.as_ref().unwrap().nightly_available);
    app.close();

    let mut app = Harness::open_tools(nightly_root.path(), &nightly);
    setup_ready(&mut app);
    open_tools_settings(&mut app);
    assert!(app.rt.find("settings-nightly-tools").is_some());
    app.click("settings-nightly-tools");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| snapshot.use_nightly)
            && matches!(
                state.video_tools.as_ref().map(|snapshot| &snapshot.state),
                Some(VideoToolsState::Ready { installed, .. })
                    if installed.yt_dlp_channel == YtDlpChannel::Nightly
            )
    });
    app.close();

    let app = Harness::open_tools(nightly_root.path(), &nightly);
    assert!(app.rt.state.video_tools.as_ref().unwrap().use_nightly);
    match tools_state(&app) {
        VideoToolsState::Ready { installed, .. } => {
            assert_eq!(installed.yt_dlp_channel, YtDlpChannel::Nightly);
        }
        state => panic!("expected Nightly Ready, got {state:?}"),
    }
    app.close();

    let app = Harness::open_tools(stable_root.path(), &stable);
    assert!(!app.rt.state.video_tools.as_ref().unwrap().use_nightly);
    match tools_state(&app) {
        VideoToolsState::Ready { installed, .. } => {
            assert_eq!(installed.yt_dlp_channel, YtDlpChannel::Stable);
            assert_eq!(installed.yt_dlp, "2026.10.26");
        }
        state => panic!("expected Stable Ready, got {state:?}"),
    }
    app.close();
}

#[test]
fn failed_media_offers_update_advice_when_automatic_install_is_off() {
    if media_tests::isolate_developer_ffmpeg() {
        media_tests::reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    media_tests::generate_media(&root.path().join("media"));
    let resources = media_tests::stage_resources(root.path(), false);
    let fixture = tools_fixture::Fixture::start();
    let server = media_tests::MediaServer::start(root.path().join("media"));
    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    setup_ready(&mut app);
    open_tools_settings(&mut app);
    app.click("settings-keep-up-to-date");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| !snapshot.keep_up_to_date)
    });
    fixture.publish(1, "2026.11.01");
    app.click("settings-check-updates");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| snapshot.update_available)
    });
    app.click("settings-done");
    media_tests::paste_video(&mut app, &server.url("/fail"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.state == MachineDownloadState::Failed
                && download.capabilities.can_update_video_tools
        })
    });
    let failed = media_tests::downloads(&app)
        .into_iter()
        .find(|download| download.capabilities.can_update_video_tools)
        .unwrap();
    assert!(
        app.rt
            .find(&format!("update-tools-{}", failed.id))
            .is_some()
    );
    app.click(&format!("name-{}", failed.id));
    app.wait(|state| state.selected_download.as_deref() == Some(failed.id.as_str()));
    assert!(app.rt.find("details-update-tools").is_some());
    app.close();
}

#[test]
fn removal_with_turn_off_persists_across_a_fresh_process() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    setup_ready(&mut app);
    open_tools_settings(&mut app);
    app.click("settings-remove-tools");
    app.wait(|state| state.removal_open);
    app.click("tools-remove-turn-off");
    app.click("tools-remove-confirm");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::TurnedOff));
    app.close();

    let app = Harness::open_tools(root.path(), &fixture);
    assert!(matches!(tools_state(&app), VideoToolsState::TurnedOff));
    app.close();
}
