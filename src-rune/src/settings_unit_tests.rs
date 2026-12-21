use super::*;
use crate::theme::Look;

#[test]
fn defaults_match_the_current_settings_baseline() {
    let settings = AppSettings::default();
    assert_eq!(settings.look, Look::SoftEdge);
    assert_eq!(settings.concurrent_downloads, 3);
    assert_eq!(settings.max_connections, 200);
    assert!(settings.enable_dht);
    assert!(settings.randomize_port);
    assert_eq!(settings.listen_port, 6881);
    assert!(settings.validate().is_ok());
}

#[test]
fn invalid_limits_are_rejected_without_changing_defaults() {
    let settings = AppSettings {
        concurrent_downloads: 0,
        ..AppSettings::default()
    };
    assert!(settings.validate().is_err());
    let settings = AppSettings {
        max_connections: 0,
        ..AppSettings::default()
    };
    assert!(settings.validate().is_err());
    let settings = AppSettings {
        randomize_port: false,
        listen_port: 0,
        ..AppSettings::default()
    };
    assert!(settings.validate().is_err());
}

#[test]
fn delayed_reads_keep_early_look_and_failed_writes_retry_latest() {
    let mut store = SettingsStore::default();
    let early = AppSettings {
        look: Look::QuietLine,
        ..AppSettings::default()
    };
    store.replace(early.clone());
    assert!(store.write().is_none());
    store.loaded(Ok(AppSettings::default()));
    assert_eq!(store.session.look, Look::QuietLine);
    let (generation, written) = store.write().unwrap();
    assert_eq!(written.look, Look::QuietLine);
    store.replace(AppSettings {
        look: Look::InsetPanel,
        ..early
    });
    store.saved(generation, Ok(()));
    assert_eq!(store.session.look, Look::InsetPanel);
    let (latest, desired) = store.write().unwrap();
    store.saved(latest, Err("disk full".into()));
    assert!(store.error.is_some());
    assert!(store.retry());
    assert_eq!(store.write().unwrap().1, desired);
}

#[test]
fn real_atomic_failure_preserves_settings_file() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.json");
    let original = AppSettings::default();
    original.write(&path).unwrap();
    let temporary = path.with_extension("json.tmp");
    std::fs::create_dir(&temporary).unwrap();
    let latest = AppSettings {
        look: Look::QuietLine,
        theme: Appearance::Dark,
        ..original.clone()
    };
    assert!(latest.write(&path).is_err());
    assert_eq!(AppSettings::read(&path).unwrap(), original);
    std::fs::remove_dir(&temporary).unwrap();
    latest.write(&path).unwrap();
    assert_eq!(AppSettings::read(&path).unwrap(), latest);
}
