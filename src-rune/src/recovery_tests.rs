//! Deterministic loading, startup, command-failure and checkpoint-recovery journeys.
use super::*;
use crate::backend::{self, Command, DownloadAction};
use opul_core::{MachineDownloadCommand, MachineDownloadState, MachineSessionState};

fn role<'a>(app: &'a Harness, key: &str) -> Option<&'a str> {
    app.rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| element.role)
}

fn checkpoint(root: &Path) -> std::path::PathBuf {
    root.join("data/application-state.json")
}

fn prepare_paused_library(root: &Path) -> (String, Server) {
    let server = Server::start();
    let mut app = Harness::open(root);
    let id = app.submit(&server.url("recover"));
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|download| download.id == id && download.bytes_downloaded > 0)
    });
    app.click(&format!("pause-{id}"));
    app.wait_state(&id, MachineDownloadState::Paused);
    app.close();
    (id, server)
}

#[test]
fn loading_empty_startup_failure_and_retry_use_the_production_view() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("data")).unwrap();
    std::fs::write(root.path().join("data/.open-hold"), b"hold").unwrap();
    let mut app = Harness::boot(root.path());
    app.wait(|state| state.loading());
    app.rt.frame(0.016);
    assert_eq!(
        labeled(&app, "library-loading").as_deref(),
        Some("Loading downloads")
    );
    assert_eq!(role(&app, "library-loading"), Some("status"));
    assert!(app.rt.find("empty-library").is_none());
    assert!(app.rt.state.busy());
    std::fs::remove_file(root.path().join("data/.open-hold")).unwrap();
    app.wait(|state| {
        state
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.session == MachineSessionState::Running)
    });
    assert_eq!(
        labeled(&app, "empty-library").as_deref(),
        Some("No downloads yet")
    );
    assert!(app.rt.find("library-loading").is_none());
    app.close();

    let holder = crate::paths::Paths {
        data: root.path().join("data"),
        downloads: root.path().join("Downloads"),
        resources: None,
        tools_fixture: None,
        nightly_available: false,
    }
    .open()
    .unwrap();
    let mut app = Harness::boot(root.path());
    app.wait(|state| state.startup_error.is_some());
    app.rt.frame(0.016);
    assert_eq!(
        labeled(&app, "startup-failure").as_deref(),
        Some("Couldn't open your library")
    );
    assert_eq!(role(&app, "startup-failure"), Some("alert"));
    assert!(
        app.rt
            .state
            .startup_error
            .as_deref()
            .is_some_and(|error| error.contains("already in use"))
    );
    assert_eq!(labeled(&app, "retry-startup").as_deref(), Some("Try again"));
    assert!(focused(&app, "retry-startup"));
    app.click("retry-startup");
    app.wait(|state| state.startup_error.is_some());
    drop(holder);
    app.click("retry-startup");
    app.wait(|state| {
        state.startup_error.is_none()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.session == MachineSessionState::Running)
    });
    assert_eq!(
        labeled(&app, "empty-library").as_deref(),
        Some("No downloads yet")
    );
    app.close();
}

#[test]
fn command_failure_retry_keeps_the_draft_and_focus() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    app.click("direct-url");
    app.rt.paste("file:///tmp/not-a-download");
    app.rt.frame(0.016);
    app.click("submit-download");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.url.text, "file:///tmp/not-a-download");
    assert!(app.rt.find("intake-type-dialog").is_some());
    app.click("uncertain-file");
    app.click("uncertain-download");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.url.text, "file:///tmp/not-a-download");
    assert_eq!(role(&app, "command-error"), Some("alert"));
    assert_eq!(
        labeled(&app, "retry-command").as_deref(),
        Some("Retry command")
    );
    assert!(focused(&app, "direct-url"));
    app.click("retry-command");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.url.text, "file:///tmp/not-a-download");
    assert!(app.rt.state.workspace().unwrap().downloads.is_empty());
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(server.url("fixed"));
    app.rt.frame(0.016);
    app.click("retry-command");
    app.wait(|state| !state.busy() && state.workspace().unwrap().downloads.len() == 1);
    assert!(app.rt.state.url.text.is_empty());
    assert!(app.rt.state.error.is_none());
    app.close();
}

#[test]
fn unacknowledged_recovery_fences_transfers_until_the_core_allows_them() {
    let root = tempfile::tempdir().unwrap();
    let (id, server) = prepare_paused_library(root.path());
    let primary = checkpoint(root.path());
    assert!(primary.is_file());
    std::fs::write(&primary, b"corrupted JSON").unwrap();

    let mut app = Harness::boot(root.path());
    app.wait(|state| {
        state
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.session == MachineSessionState::RecoveryRequired)
    });
    app.rt.frame(0.016);
    assert_eq!(
        labeled(&app, "recovery-title").as_deref(),
        Some("Your library needs attention")
    );
    assert_eq!(role(&app, "recovery-title"), Some("alert"));
    assert_eq!(
        labeled(&app, "acknowledge-recovery").as_deref(),
        Some("Acknowledge recovery")
    );
    assert!(focused(&app, "acknowledge-recovery"));
    assert!(app.rt.find(&format!("resume-{id}")).is_none());
    assert!(app.rt.state.busy());
    let paused = app
        .rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|download| download.id == id)
        .unwrap()
        .clone();
    assert_eq!(paused.state, MachineDownloadState::Paused);
    assert!(!paused.capabilities.can_resume);

    let current = app.rt.state.snapshot.clone().unwrap();
    let mut stale = current.clone();
    stale.sequence = current.sequence.saturating_sub(1);
    stale.session = MachineSessionState::Running;
    stale.workspaces[0].downloads[0].capabilities.can_resume = true;
    app.events.send(backend::Event::Snapshot(stale)).unwrap();
    app.rt.frame(0.016);
    assert_eq!(
        app.rt.state.snapshot.as_ref().unwrap().session,
        MachineSessionState::RecoveryRequired
    );
    assert!(app.rt.find(&format!("resume-{id}")).is_none());

    app.rt.state.control(id.clone(), DownloadAction::Resume);
    app.rt
        .state
        .client
        .execute(
            "stale-resume".into(),
            Command::Download(
                MachineDownloadCommand {
                    request_id: "stale-resume".into(),
                    expected_revision: None,
                    download_id: id.clone(),
                },
                DownloadAction::Resume,
            ),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut held = Vec::new();
    let settled = loop {
        match app.rt.state.events.try_recv() {
            Ok(event) => {
                if let backend::Event::Settled(id, result) = event {
                    if id == "stale-resume" {
                        break result;
                    }
                    held.push(backend::Event::Settled(id, result));
                } else {
                    held.push(event);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                assert!(
                    Instant::now() < deadline,
                    "stale-resume never settled while RecoveryRequired"
                );
                thread::sleep(Duration::from_millis(10));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                panic!("backend event channel closed before stale-resume settled");
            }
        }
    };
    assert!(
        settled.is_err(),
        "resume during RecoveryRequired must be rejected: {settled:?}"
    );
    for event in held {
        app.events.send(event).unwrap();
    }
    app.events
        .send(backend::Event::Settled("stale-resume".into(), settled))
        .unwrap();
    app.rt.frame(0.016);
    let still = app
        .rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|download| download.id == id)
        .unwrap();
    assert_eq!(still.state, MachineDownloadState::Paused);
    assert_eq!(still.bytes_downloaded, paused.bytes_downloaded);

    app.click("direct-url");
    app.rt.paste("https://example.com/draft.mp4");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.url.text, "https://example.com/draft.mp4");
    app.click("submit-download");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.workspace().unwrap().downloads.len(), 1);
    assert_eq!(app.rt.state.url.text, "https://example.com/draft.mp4");
    app.click("acknowledge-recovery");
    app.wait(|state| {
        !state.busy()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.session == MachineSessionState::Running)
    });
    assert!(app.rt.find("acknowledge-recovery").is_none());
    assert!(app.rt.find("recovery-title").is_none());
    assert_eq!(app.rt.state.url.text, "https://example.com/draft.mp4");
    assert_eq!(app.state(&id), MachineDownloadState::Paused);
    assert!(focused(&app, "direct-url"));
    app.close();

    let mut app = Harness::open(root.path());
    assert_eq!(
        app.rt.state.snapshot.as_ref().unwrap().session,
        MachineSessionState::Running
    );
    assert!(app.rt.find("acknowledge-recovery").is_none());
    assert_eq!(app.state(&id), MachineDownloadState::Paused);
    app.click(&format!("resume-{id}"));
    app.wait_state(&id, MachineDownloadState::Finished);
    let output = app.rt.state.workspace().unwrap().downloads[0]
        .output_path
        .clone()
        .unwrap();
    assert_eq!(std::fs::read(output).unwrap(), *server.payload);
    app.close();
}

#[test]
fn navigation_preference_errors_stay_independent_of_library_recovery() {
    let root = tempfile::tempdir().unwrap();
    let (_id, _server) = prepare_paused_library(root.path());
    std::fs::write(checkpoint(root.path()), b"corrupted JSON").unwrap();
    std::fs::write(
        root.path().join("data/navigation-preferences.json"),
        b"malformed",
    )
    .unwrap();
    let mut app = Harness::boot(root.path());
    app.wait(|state| {
        state.expansion.error.is_some()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.session == MachineSessionState::RecoveryRequired)
    });
    assert!(app.rt.find("retry-expansion").is_some());
    assert!(app.rt.find("acknowledge-recovery").is_some());
    crate::preferences::Preferences::default()
        .write(&root.path().join("data/navigation-preferences.json"))
        .unwrap();
    app.click("retry-expansion");
    app.wait(|state| state.expansion.loaded && state.expansion.error.is_none());
    assert_eq!(
        app.rt.state.snapshot.as_ref().unwrap().session,
        MachineSessionState::RecoveryRequired
    );
    app.click("acknowledge-recovery");
    app.wait(|state| {
        state
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.session == MachineSessionState::Running)
    });
    app.close();
}
