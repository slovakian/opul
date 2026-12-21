//! Settings Updates, isolated feeds, persisted choices, and restart confirmation.
use super::*;
use crate::app_updates::{
    AppUpdates, AppUpdatesConfig, HttpSource, Identity, InstallBlocker, Origin, Phase,
    ReleaseChannel, SystemClock,
};
use crate::settings::AppSettings;
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

type FeedRoute = (u16, Vec<u8>);
type FeedRoutes = Arc<Mutex<BTreeMap<String, FeedRoute>>>;

struct Feed {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    routes: FeedRoutes,
    thread: Option<thread::JoinHandle<()>>,
}

impl Feed {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let routes = Arc::new(Mutex::new(BTreeMap::new()));
        let stopping = stop.clone();
        let serving = routes.clone();
        let thread = thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                if stopping.load(Ordering::Acquire) {
                    break;
                }
                let routes = serving.clone();
                thread::spawn(move || {
                    let _ = serve_feed(stream, &routes);
                });
            }
        });
        Self {
            address,
            stop,
            routes,
            thread: Some(thread),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    fn put(&self, path: &str, status: u16, body: Vec<u8>) {
        self.routes
            .lock()
            .unwrap()
            .insert(path.into(), (status, body));
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve_feed(
    mut stream: TcpStream,
    routes: &Mutex<BTreeMap<String, FeedRoute>>,
) -> std::io::Result<()> {
    let mut buffer = [0_u8; 1024];
    let read = stream.read(&mut buffer)?;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (status, body) = routes
        .lock()
        .unwrap()
        .get(&path)
        .cloned()
        .unwrap_or((404, b"missing".to_vec()));
    let reason = if status == 200 { "OK" } else { "Not Found" };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(())
}

fn sign(bytes: &[u8]) -> (String, String) {
    let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let signature = minisign::sign(Some(&pair.pk), &pair.sk, Cursor::new(bytes), None, None)
        .unwrap()
        .into_string();
    (pair.pk.to_base64(), signature)
}

fn archive_with_marker(marker: &str) -> Vec<u8> {
    let mut encoded = Vec::new();
    {
        let encoder = flate2::write::GzEncoder::new(&mut encoded, flate2::Compression::default());
        let mut tar = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(marker.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(
            &mut header,
            "Opul Rune.app/Contents/Resources/version.txt",
            marker.as_bytes(),
        )
        .unwrap();
        tar.finish().unwrap();
    }
    encoded
}

fn throwaway_bundle(root: &Path, marker: &str) -> std::path::PathBuf {
    let bundle = root.join("Opul Rune.app");
    std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    std::fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
    std::fs::write(bundle.join("Contents/MacOS/opul-rune"), b"v1").unwrap();
    std::fs::write(bundle.join("Contents/Resources/version.txt"), marker).unwrap();
    bundle
}

fn open_updates(
    data: &Path,
    identity: Identity,
    blocker: Option<InstallBlocker>,
) -> Arc<AppUpdates> {
    AppUpdates::open(
        AppUpdatesConfig {
            state_file: Some(data.join("app-updates.json")),
            current_version: identity.version.clone(),
            channel: identity.channel,
            install_blocker: blocker,
        },
        Arc::new(HttpSource::new(identity)),
        Arc::new(SystemClock),
        Box::new(|_| {}),
    )
}

#[test]
fn updates_choices_persist_independently_of_settings_look_and_destination() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("open-settings");
    app.click("settings-updates");
    assert!(app.rt.find("updates-check").is_some());
    assert!(app.rt.find("updates-status").is_some());
    app.click("updates-check-automatically");
    app.wait(|state| !state.updates_snapshot.check_automatically);
    app.click("settings-done");
    app.click("look");
    app.wait(|state| state.settings.loaded && !state.settings.saving);
    let settings = AppSettings::read(&root.path().join("data/settings.json")).unwrap();
    assert_eq!(settings.look, crate::theme::Look::QuietLine);
    let stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.path().join("data/app-updates.json")).unwrap())
            .unwrap();
    assert_eq!(stored["check_automatically"], false);
    assert_eq!(stored["install_automatically"], false);
    assert!(
        !std::fs::read_to_string(root.path().join("data/settings.json"))
            .unwrap()
            .contains("check_automatically")
    );
    app.close();

    let app = Harness::open(root.path());
    assert!(!app.updates.snapshot().check_automatically);
    assert_eq!(app.rt.state.look, crate::theme::Look::QuietLine);
    app.close();
}

#[test]
fn isolated_feed_manual_check_notice_and_development_install_block() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("data")).unwrap();
    let feed = Feed::start();
    let archive = archive_with_marker("0.2.0");
    let (pubkey, signature) = sign(&archive);
    feed.put(
        "/rune-latest.json",
        200,
        serde_json::to_vec(&serde_json::json!({
            "version": "0.2.0",
            "url": feed.url("/Opul-Rune.app.tar.gz"),
            "signature": signature,
        }))
        .unwrap(),
    );
    feed.put("/Opul-Rune.app.tar.gz", 200, archive);
    let identity = Identity {
        version: "0.1.0".into(),
        channel: ReleaseChannel::Stable,
        feed: feed.url("/rune-latest.json"),
        pubkey,
        bundle: None,
        install_blocker: Some(InstallBlocker::Development),
    };
    let updates = open_updates(
        &root.path().join("data"),
        identity,
        Some(InstallBlocker::Development),
    );
    let mut app = Harness::open_with_updates(root.path(), updates);
    app.rt
        .update(|state, _| state.check_for_updates_from_menu());
    app.wait(|state| matches!(state.updates_snapshot.phase, Phase::Available { .. }));
    assert_eq!(
        app.rt.state.updates_snapshot.release_notes_url.as_deref(),
        Some("https://github.com/slovakian/opul/releases/tag/v0.2.0")
    );
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.find("settings-dialog").is_some());
    assert_eq!(
        app.rt.state.settings_section,
        crate::settings::SettingsSection::Updates
    );
    app.rt.update(|state, _| {
        state.open_release_notes("https://github.com/slovakian/opul/releases/tag/v0.2.0")
    });
    assert_eq!(
        app.rt.state.last_release_notes.as_deref(),
        Some("https://github.com/slovakian/opul/releases/tag/v0.2.0")
    );
    app.rt.update(|state, _| state.download_update());
    assert_eq!(
        app.rt.state.update_error.as_deref(),
        Some("Development builds can't install updates.")
    );
    app.close();
}

#[test]
fn signed_isolated_feed_installs_into_a_throwaway_bundle_and_rejects_a_bad_signature() {
    let root = tempfile::tempdir().unwrap();
    let bundle = throwaway_bundle(root.path(), "0.1.0");
    let feed = Feed::start();
    let archive = archive_with_marker("0.2.0");
    let (pubkey, signature) = sign(&archive);
    feed.put(
        "/rune-latest.json",
        200,
        serde_json::to_vec(&serde_json::json!({
            "version": "0.2.0",
            "url": feed.url("/Opul-Rune.app.tar.gz"),
            "signature": signature,
        }))
        .unwrap(),
    );
    feed.put("/Opul-Rune.app.tar.gz", 200, archive.clone());
    let identity = Identity::for_bundle(
        "0.1.0",
        ReleaseChannel::Stable,
        feed.url("/rune-latest.json"),
        pubkey.clone(),
        bundle.clone(),
    );
    assert_eq!(identity.install_blocker, None);
    let updates = open_updates(&root.path().join("data"), identity, None);
    updates.check(Origin::Manual);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(updates.snapshot().phase, Phase::Available { .. }) {
        assert!(Instant::now() < deadline, "check timed out");
        thread::sleep(Duration::from_millis(10));
    }
    updates.download(false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(updates.snapshot().phase, Phase::Ready { .. }) {
        assert!(
            Instant::now() < deadline,
            "install timed out: {:?}",
            updates.snapshot().phase
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(bundle.join("Contents/Resources/version.txt")).unwrap(),
        "0.2.0"
    );

    let bad_root = tempfile::tempdir().unwrap();
    let bad_bundle = throwaway_bundle(bad_root.path(), "keep-me");
    feed.put("/Opul-Rune.app.tar.gz", 200, b"tampered".to_vec());
    let identity = Identity::for_bundle(
        "0.1.0",
        ReleaseChannel::Stable,
        feed.url("/rune-latest.json"),
        pubkey,
        bad_bundle.clone(),
    );
    let updates = open_updates(&bad_root.path().join("data"), identity, None);
    updates.check(Origin::Manual);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(updates.snapshot().phase, Phase::Available { .. }) {
        assert!(Instant::now() < deadline, "check timed out");
        thread::sleep(Duration::from_millis(10));
    }
    updates.download(false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(updates.snapshot().phase, Phase::DownloadFailed { .. }) {
        assert!(
            Instant::now() < deadline,
            "failure timed out: {:?}",
            updates.snapshot().phase
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        std::fs::read_to_string(bad_bundle.join("Contents/Resources/version.txt")).unwrap(),
        "keep-me"
    );
}

#[test]
fn restart_confirms_active_transfers_and_waits_for_core_shutdown() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("data")).unwrap();
    let bundle = throwaway_bundle(root.path(), "0.1.0");
    let feed = Feed::start();
    let archive = archive_with_marker("0.2.0");
    let (pubkey, signature) = sign(&archive);
    feed.put(
        "/rune-latest.json",
        200,
        serde_json::to_vec(&serde_json::json!({
            "version": "0.2.0",
            "url": feed.url("/Opul-Rune.app.tar.gz"),
            "signature": signature,
        }))
        .unwrap(),
    );
    feed.put("/Opul-Rune.app.tar.gz", 200, archive);
    let identity = Identity::for_bundle(
        "0.1.0",
        ReleaseChannel::Stable,
        feed.url("/rune-latest.json"),
        pubkey,
        bundle,
    );
    let updates = open_updates(&root.path().join("data"), identity, None);
    let mut app = Harness::open_with_updates(root.path(), updates);
    let server = Server::start();
    let download = app.submit(&server.url("active-update"));
    app.wait_state(&download, MachineDownloadState::Fetching);
    app.rt.update(|state, _| state.check_for_updates());
    app.wait(|state| matches!(state.updates_snapshot.phase, Phase::Available { .. }));
    app.rt.update(|state, _| state.download_update());
    app.wait(|state| matches!(state.updates_snapshot.phase, Phase::Ready { .. }));
    app.rt.update(|state, tx| state.request_update_restart(tx));
    assert!(app.rt.state.update_restart_confirm);
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.find("update-restart-dialog").is_some());
    app.click("update-restart-later");
    assert!(!app.rt.state.update_restart_confirm);
    assert!(!app.rt.state.update_restart_requested);
    app.rt.update(|state, tx| state.request_update_restart(tx));
    app.click("update-restart-confirm");
    assert!(app.rt.state.update_restart_requested);
    assert!(app.rt.state.quitting);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
}

#[test]
fn nightly_identity_selects_the_nightly_feed() {
    let identity = Identity {
        version: "0.1.0".into(),
        channel: ReleaseChannel::detect("com.opul.rune.nightly", "Opul Rune Nightly", None),
        feed: "https://github.com/slovakian/opul/releases/download/nightly/rune-nightly.json"
            .into(),
        pubkey: String::new(),
        bundle: None,
        install_blocker: Some(InstallBlocker::Development),
    };
    assert_eq!(identity.channel, ReleaseChannel::Nightly);
    assert!(identity.feed.contains("nightly"));
}
