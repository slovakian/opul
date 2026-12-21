use super::source::{detect_install_blocker, extract_archive, replace_bundle, verify_signature};
use super::*;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Condvar;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

type CheckResult = Result<Option<String>, String>;

struct FakeSource {
    checks: AtomicUsize,
    check_result: Mutex<CheckResult>,
    check_permits: Mutex<usize>,
    check_ready: Condvar,
    installs: Mutex<Vec<String>>,
    install_result: Mutex<Result<(), String>>,
}

impl FakeSource {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            checks: AtomicUsize::new(0),
            check_result: Mutex::new(Ok(None)),
            check_permits: Mutex::new(1_000),
            check_ready: Condvar::new(),
            installs: Mutex::new(Vec::new()),
            install_result: Mutex::new(Ok(())),
        })
    }

    fn publish(&self, result: CheckResult) {
        *self.check_result.lock().unwrap() = result;
    }

    fn checks(&self) -> usize {
        self.checks.load(Ordering::SeqCst)
    }

    fn installs(&self) -> Vec<String> {
        self.installs.lock().unwrap().clone()
    }

    fn hold_checks(&self) {
        *self.check_permits.lock().unwrap() = 0;
    }

    fn release_checks(&self) {
        *self.check_permits.lock().unwrap() = 1;
        self.check_ready.notify_all();
    }
}

impl UpdateSource for FakeSource {
    fn check(&self) -> CheckResult {
        self.checks.fetch_add(1, Ordering::SeqCst);
        let mut permits = self.check_permits.lock().unwrap();
        while *permits == 0 {
            permits = self.check_ready.wait(permits).unwrap();
        }
        *permits -= 1;
        self.check_result.lock().unwrap().clone()
    }

    fn install(&self, version: String, mut progress: Progress) -> Result<(), String> {
        self.installs.lock().unwrap().push(version);
        progress(50, Some(100));
        progress(100, Some(100));
        self.install_result.lock().unwrap().clone()
    }
}

#[derive(Default)]
struct FakeClock {
    now: AtomicU64,
    sleeps: Mutex<Vec<(Duration, std::sync::mpsc::Sender<()>)>>,
}

impl Clock for FakeClock {
    fn unix_now(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }

    fn sleep(&self, duration: Duration) {
        let (wake, woken) = std::sync::mpsc::channel();
        self.sleeps.lock().unwrap().push((duration, wake));
        let _ = woken.recv();
    }
}

impl FakeClock {
    fn elapse(&self, expected: Duration) {
        wait_for(|| !self.sleeps.lock().unwrap().is_empty());
        let (duration, wake) = self.sleeps.lock().unwrap().remove(0);
        assert_eq!(duration, expected);
        self.now.fetch_add(duration.as_secs(), Ordering::SeqCst);
        wake.send(()).unwrap();
    }
}

fn wait_for(condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting");
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Harness {
    updates: Arc<AppUpdates>,
    source: Arc<FakeSource>,
    clock: Arc<FakeClock>,
    published: Arc<Mutex<Vec<AppUpdatesSnapshot>>>,
    directory: tempfile::TempDir,
}

impl Harness {
    fn new(blocker: Option<InstallBlocker>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = FakeSource::new();
        let clock = Arc::new(FakeClock::default());
        let published = Arc::new(Mutex::new(Vec::new()));
        let updates = open(
            directory.path(),
            &source,
            &clock,
            blocker,
            Some(Arc::clone(&published)),
        );
        Self {
            updates,
            source,
            clock,
            published,
            directory,
        }
    }

    fn reopen(&mut self, blocker: Option<InstallBlocker>) {
        self.updates = open(
            self.directory.path(),
            &self.source,
            &self.clock,
            blocker,
            Some(Arc::clone(&self.published)),
        );
    }

    fn phase(&self) -> Phase {
        self.updates.snapshot().phase
    }

    fn settle(&self, expected: &Phase) {
        wait_for(|| &self.phase() == expected);
    }
}

fn open(
    directory: &Path,
    source: &Arc<FakeSource>,
    clock: &Arc<FakeClock>,
    install_blocker: Option<InstallBlocker>,
    published: Option<Arc<Mutex<Vec<AppUpdatesSnapshot>>>>,
) -> Arc<AppUpdates> {
    AppUpdates::open(
        AppUpdatesConfig {
            state_file: Some(directory.join("app-updates.json")),
            current_version: "0.3.0".into(),
            channel: ReleaseChannel::Stable,
            install_blocker,
        },
        Arc::clone(source) as Arc<dyn UpdateSource>,
        Arc::clone(clock) as Arc<dyn Clock>,
        Box::new(move |snapshot| {
            if let Some(published) = &published {
                published.lock().unwrap().push(snapshot.clone());
            }
        }),
    )
}

fn available(version: &str) -> Phase {
    Phase::Available {
        version: version.into(),
    }
}

fn ready(version: &str) -> Phase {
    Phase::Ready {
        version: version.into(),
    }
}

#[test]
fn defaults_check_but_do_not_install_and_survive_older_state_files() {
    let mut harness = Harness::new(None);
    let snapshot = harness.updates.snapshot();
    assert!(snapshot.check_automatically);
    assert!(!snapshot.install_automatically);
    assert_eq!(snapshot.phase, Phase::Idle);
    assert_eq!(snapshot.channel, "stable");
    assert_eq!(snapshot.current_version, "0.3.0");
    fs::write(
        harness.directory.path().join("app-updates.json"),
        br#"{"last_checked":5}"#,
    )
    .unwrap();
    harness.reopen(None);
    let snapshot = harness.updates.snapshot();
    assert!(snapshot.check_automatically);
    assert!(!snapshot.install_automatically);
    assert_eq!(snapshot.last_checked, Some(5));
}

#[test]
fn scheduler_checks_a_minute_after_launch_then_daily_and_respects_the_switch() {
    let harness = Harness::new(None);
    harness.updates.start_schedule();
    assert_eq!(harness.source.checks(), 0);
    harness.clock.elapse(FIRST_CHECK_DELAY);
    wait_for(|| harness.source.checks() == 1);
    harness.settle(&Phase::UpToDate);
    assert_eq!(
        harness.updates.snapshot().last_checked,
        Some(FIRST_CHECK_DELAY.as_secs())
    );
    harness.clock.elapse(CHECK_INTERVAL);
    wait_for(|| harness.source.checks() == 2);
    harness.updates.configure(false, true).unwrap();
    harness.clock.elapse(CHECK_INTERVAL);
    harness.clock.elapse(CHECK_INTERVAL);
    assert_eq!(harness.source.checks(), 2);
}

#[test]
fn manual_checks_are_single_flight() {
    let harness = Harness::new(None);
    harness.source.hold_checks();
    assert_eq!(harness.updates.check(Origin::Manual).phase, Phase::Checking);
    assert_eq!(harness.updates.check(Origin::Manual).phase, Phase::Checking);
    wait_for(|| harness.source.checks() == 1);
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.source.release_checks();
    harness.settle(&available("0.4.0"));
    assert_eq!(harness.source.checks(), 1);
    assert_eq!(
        harness.updates.snapshot().release_notes_url.as_deref(),
        Some("https://github.com/slovakian/opul/releases/tag/v0.4.0")
    );
}

#[test]
fn scheduled_failures_are_silent_and_manual_failures_explain() {
    let harness = Harness::new(None);
    harness.updates.check(Origin::Manual);
    harness.settle(&Phase::UpToDate);
    harness.source.publish(Err("offline".into()));
    harness.updates.check(Origin::Scheduled);
    wait_for(|| harness.source.checks() == 2);
    harness.settle(&Phase::UpToDate);
    harness.updates.check(Origin::Manual);
    harness.settle(&Phase::CheckFailed {
        message: "offline".into(),
    });
}

#[test]
fn notices_are_claimed_once_per_version_across_restarts() {
    let mut harness = Harness::new(None);
    assert_eq!(harness.updates.take_notice().unwrap(), None);
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.updates.check(Origin::Scheduled);
    harness.settle(&available("0.4.0"));
    assert_eq!(harness.source.installs(), Vec::<String>::new());
    assert_eq!(
        harness.updates.take_notice().unwrap().as_deref(),
        Some("0.4.0")
    );
    assert_eq!(harness.updates.take_notice().unwrap(), None);
    harness.reopen(None);
    harness.updates.check(Origin::Scheduled);
    harness.settle(&available("0.4.0"));
    assert_eq!(harness.updates.take_notice().unwrap(), None);
    harness.source.publish(Ok(Some("0.4.1".into())));
    harness.updates.check(Origin::Scheduled);
    harness.settle(&available("0.4.1"));
    assert_eq!(
        harness.updates.take_notice().unwrap().as_deref(),
        Some("0.4.1")
    );
}

#[test]
fn automatic_installs_stay_silent_and_wait_for_a_restart() {
    let harness = Harness::new(None);
    harness.updates.configure(true, true).unwrap();
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.updates.check(Origin::Scheduled);
    harness.settle(&ready("0.4.0"));
    assert_eq!(harness.source.installs(), ["0.4.0"]);
    assert_eq!(harness.updates.take_notice().unwrap(), None);
    assert_eq!(harness.updates.ready_version().as_deref(), Some("0.4.0"));
    let published = harness.published.lock().unwrap().clone();
    assert!(published.iter().any(|snapshot| snapshot.phase
        == Phase::Downloading {
            version: "0.4.0".into(),
            automatic: true,
            downloaded: 50,
            total: Some(100),
        }));
    harness.updates.check(Origin::Manual);
    assert_eq!(harness.source.checks(), 1);
}

#[test]
fn turning_on_automatic_installs_starts_a_waiting_update() {
    let harness = Harness::new(None);
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.updates.check(Origin::Manual);
    harness.settle(&available("0.4.0"));
    harness.updates.configure(false, true).unwrap();
    assert_eq!(harness.phase(), available("0.4.0"));
    harness.updates.configure(true, true).unwrap();
    harness.settle(&ready("0.4.0"));
}

#[test]
fn failed_downloads_can_be_retried() {
    let harness = Harness::new(None);
    assert!(harness.updates.download(false).is_err());
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.updates.check(Origin::Manual);
    harness.settle(&available("0.4.0"));
    *harness.source.install_result.lock().unwrap() = Err("bad signature".into());
    harness.updates.download(false).unwrap();
    harness.settle(&Phase::DownloadFailed {
        version: "0.4.0".into(),
        automatic: false,
        message: "bad signature".into(),
    });
    *harness.source.install_result.lock().unwrap() = Ok(());
    harness.updates.download(false).unwrap();
    harness.settle(&ready("0.4.0"));
}

#[test]
fn blocked_copies_check_but_never_install_or_notify() {
    let harness = Harness::new(Some(InstallBlocker::DiskImage));
    harness.updates.configure(true, true).unwrap();
    harness.source.publish(Ok(Some("0.4.0".into())));
    harness.updates.check(Origin::Manual);
    harness.settle(&available("0.4.0"));
    assert_eq!(harness.updates.take_notice().unwrap(), None);
    assert_eq!(
        harness.updates.download(false).unwrap_err(),
        "Move Opul to your Applications folder to install updates."
    );
    assert_eq!(harness.source.installs(), Vec::<String>::new());
    assert_eq!(
        harness.updates.snapshot().install_blocker,
        Some(InstallBlocker::DiskImage)
    );
}

#[test]
fn install_blockers_follow_where_opul_runs_from() {
    let writable = |_: &Path| true;
    let read_only = |_: &Path| false;
    let detect =
        |path: &str, probe: &dyn Fn(&Path) -> bool| detect_install_blocker(Path::new(path), probe);
    assert_eq!(
        detect("/Users/me/opul/target/debug/Opul", &writable),
        Some(InstallBlocker::Development)
    );
    assert_eq!(
        detect("/Applications/Opul.app/Contents/MacOS/Opul", &read_only),
        None
    );
    assert_eq!(
        detect(
            "/private/var/folders/x/AppTranslocation/ABC/d/Opul.app/Contents/MacOS/Opul",
            &writable
        ),
        Some(InstallBlocker::Translocated)
    );
    assert_eq!(
        detect("/Volumes/Opul/Opul.app/Contents/MacOS/Opul", &read_only),
        Some(InstallBlocker::DiskImage)
    );
    assert_eq!(
        detect(
            "/Volumes/External/Apps/Opul.app/Contents/MacOS/Opul",
            &writable
        ),
        None
    );
}

#[test]
fn nightly_channel_uses_its_own_release_notes() {
    assert_eq!(
        ReleaseChannel::detect("com.opul.rune.nightly", "Opul Rune", None),
        ReleaseChannel::Nightly
    );
    assert_eq!(
        ReleaseChannel::detect("com.opul.rune", "Opul Rune Nightly", None),
        ReleaseChannel::Nightly
    );
    assert_eq!(
        ReleaseChannel::Nightly.release_notes_url("0.4.0"),
        "https://github.com/slovakian/opul/releases/tag/nightly"
    );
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
        let executable = b"v2";
        let mut executable_header = tar::Header::new_gnu();
        executable_header.set_size(executable.len() as u64);
        executable_header.set_mode(0o755);
        executable_header.set_cksum();
        tar.append_data(
            &mut executable_header,
            "Opul Rune.app/Contents/MacOS/opul-rune",
            executable.as_slice(),
        )
        .unwrap();
        tar.finish().unwrap();
    }
    encoded
}

fn write_throwaway_bundle(root: &Path, marker: &str) -> PathBuf {
    let bundle = root.join("Opul Rune.app");
    fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
    fs::write(bundle.join("Contents/MacOS/opul-rune"), b"v1").unwrap();
    fs::write(bundle.join("Contents/Resources/version.txt"), marker).unwrap();
    bundle
}

#[test]
fn invalid_signatures_are_rejected_and_the_installed_bundle_stays() {
    let root = tempfile::tempdir().unwrap();
    let bundle = write_throwaway_bundle(root.path(), "0.1.0");
    let archive = archive_with_marker("0.2.0");
    let (pubkey, signature) = sign(&archive);
    assert!(verify_signature(&pubkey, &archive, &signature).is_ok());
    assert!(verify_signature(&pubkey, b"tampered", &signature).is_err());
    assert!(verify_signature(&pubkey, &archive, "not-a-signature").is_err());
    let before = fs::read(bundle.join("Contents/Resources/version.txt")).unwrap();
    assert!(verify_signature(&pubkey, b"tampered", &signature).is_err());
    assert_eq!(
        fs::read(bundle.join("Contents/Resources/version.txt")).unwrap(),
        before
    );
}

#[test]
fn a_signed_archive_replaces_a_throwaway_bundle_and_a_bad_archive_restores_it() {
    let root = tempfile::tempdir().unwrap();
    let bundle = write_throwaway_bundle(root.path(), "0.1.0");
    let archive = archive_with_marker("0.2.0");
    let (pubkey, signature) = sign(&archive);
    verify_signature(&pubkey, &archive, &signature).unwrap();
    replace_bundle(&bundle, &archive).unwrap();
    assert_eq!(
        fs::read_to_string(bundle.join("Contents/Resources/version.txt")).unwrap(),
        "0.2.0"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(bundle.join("Contents/MacOS/opul-rune"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o111,
            0o111,
            "updated executable lost its execute bit"
        );
    }

    let broken = write_throwaway_bundle(root.path(), "keep-me");
    assert!(replace_bundle(&broken, b"not-an-archive").is_err());
    assert_eq!(
        fs::read_to_string(broken.join("Contents/Resources/version.txt")).unwrap(),
        "keep-me"
    );
}

fn gzip_tar_with_raw_entry(
    path: &[u8],
    payload: &[u8],
    entry_type: tar::EntryType,
    link_name: Option<&[u8]>,
) -> Vec<u8> {
    let mut encoded = Vec::new();
    {
        let encoder = flate2::write::GzEncoder::new(&mut encoded, flate2::Compression::default());
        let mut tar = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(entry_type);
        {
            let name = &mut header.as_old_mut().name;
            name.fill(0);
            name[..path.len()].copy_from_slice(path);
        }
        if let Some(link_name) = link_name {
            let link = &mut header.as_old_mut().linkname;
            link.fill(0);
            link[..link_name.len()].copy_from_slice(link_name);
        }
        header.set_cksum();
        tar.append(&header, payload).unwrap();
        tar.finish().unwrap();
    }
    encoded
}

#[test]
fn extract_archive_writes_regular_files_and_directories() {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("staging");
    fs::create_dir_all(&destination).unwrap();
    extract_archive(&archive_with_marker("0.2.0"), &destination).unwrap();
    assert_eq!(
        fs::read_to_string(destination.join("Opul Rune.app/Contents/Resources/version.txt"))
            .unwrap(),
        "0.2.0"
    );
}

#[test]
fn extract_archive_rejects_absolute_and_escaping_paths() {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("staging");
    fs::create_dir_all(&destination).unwrap();
    let escaped = root.path().join("escaped.txt");
    let absolute = escaped.to_string_lossy();
    let absolute_archive =
        gzip_tar_with_raw_entry(absolute.as_bytes(), b"pwned", tar::EntryType::Regular, None);
    assert_eq!(
        extract_archive(&absolute_archive, &destination).unwrap_err(),
        "The update archive contained an unsafe path."
    );
    assert!(!escaped.exists());

    let parent_archive =
        gzip_tar_with_raw_entry(b"../escaped.txt", b"pwned", tar::EntryType::Regular, None);
    assert_eq!(
        extract_archive(&parent_archive, &destination).unwrap_err(),
        "The update archive contained an unsafe path."
    );
    assert!(!escaped.exists());

    let nested_archive = gzip_tar_with_raw_entry(
        b"Opul Rune.app/../../escaped.txt",
        b"pwned",
        tar::EntryType::Regular,
        None,
    );
    assert_eq!(
        extract_archive(&nested_archive, &destination).unwrap_err(),
        "The update archive contained an unsafe path."
    );
    assert!(!escaped.exists());
}

#[test]
fn extract_archive_rejects_links_and_device_entries() {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("staging");
    fs::create_dir_all(&destination).unwrap();

    let symlink = gzip_tar_with_raw_entry(
        b"Opul Rune.app/Contents/MacOS/opul-rune",
        b"",
        tar::EntryType::Symlink,
        Some(b"/tmp/escaped"),
    );
    assert_eq!(
        extract_archive(&symlink, &destination).unwrap_err(),
        "The update archive contained an unsupported entry."
    );

    let hardlink = gzip_tar_with_raw_entry(
        b"Opul Rune.app/Contents/Resources/version.txt",
        b"",
        tar::EntryType::Link,
        Some(b"Opul Rune.app/Contents/MacOS/opul-rune"),
    );
    assert_eq!(
        extract_archive(&hardlink, &destination).unwrap_err(),
        "The update archive contained an unsupported entry."
    );

    let device = gzip_tar_with_raw_entry(
        b"Opul Rune.app/Contents/Resources/null",
        b"",
        tar::EntryType::Char,
        None,
    );
    assert_eq!(
        extract_archive(&device, &destination).unwrap_err(),
        "The update archive contained an unsupported entry."
    );
}

fn write_packaged_identity(
    resources: &Path,
    application: &str,
    identifier: &str,
    feed: &str,
    nightly_feed: &str,
) {
    fs::create_dir_all(resources).unwrap();
    fs::write(
        resources.join("rune-update.json"),
        format!(
            r#"{{
  "application": "{application}",
  "identifier": "{identifier}",
  "version": "1.2.3",
  "feed": "{feed}",
  "nightly_feed": "{nightly_feed}",
  "pubkey": "packaged-test-key"
}}"#
        ),
    )
    .unwrap();
}

#[test]
fn identity_discover_selects_stable_and_nightly_packaged_feeds() {
    assert!(
        std::env::var_os("OPUL_RUNE_CHANNEL").is_none(),
        "OPUL_RUNE_CHANNEL would override packaged channel detection"
    );
    assert!(
        std::env::var_os("OPUL_RUNE_UPDATE_FEED").is_none(),
        "OPUL_RUNE_UPDATE_FEED would override packaged feed selection"
    );

    let root = tempfile::tempdir().unwrap();
    let stable_resources = root.path().join("stable");
    write_packaged_identity(
        &stable_resources,
        "Opul Rune",
        "com.opul.rune",
        "https://example.test/stable.json",
        "https://example.test/nightly.json",
    );
    let stable = Identity::discover(Some(&stable_resources));
    assert_eq!(stable.channel, ReleaseChannel::Stable);
    assert_eq!(stable.feed, "https://example.test/stable.json");
    if std::env::var_os("OPUL_RUNE_VERSION").is_none() {
        assert_eq!(stable.version, "1.2.3");
    }
    if std::env::var_os("OPUL_RUNE_UPDATE_PUBKEY").is_none() {
        assert_eq!(stable.pubkey, "packaged-test-key");
    }

    let nightly_resources = root.path().join("nightly");
    write_packaged_identity(
        &nightly_resources,
        "Opul Rune Nightly",
        "com.opul.rune.nightly",
        "https://example.test/stable.json",
        "https://example.test/nightly.json",
    );
    let nightly = Identity::discover(Some(&nightly_resources));
    assert_eq!(nightly.channel, ReleaseChannel::Nightly);
    assert_eq!(nightly.feed, "https://example.test/nightly.json");
    if std::env::var_os("OPUL_RUNE_VERSION").is_none() {
        assert_eq!(nightly.version, "1.2.3");
    }
}
