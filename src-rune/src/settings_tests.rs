//! Settings persistence, draft ordering, shortcuts, and fresh-process restore.
use super::*;
use crate::library::{LibraryPreferences, ListStyle};
use crate::preferences::{AggregateDestination, DestinationPreferences, Preferences, Startup};
use crate::settings::{AppSettings, Appearance};
use crate::theme::Look;

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key) && element.focused)
}

fn wait_settings(app: &mut Harness) {
    app.wait(|state| {
        state.settings.loaded && !state.settings.saving && state.settings.error.is_none()
    });
}

fn fill(app: &mut Harness, key: &str, value: &str) {
    app.click(key);
    app.command('a');
    app.rt.paste(value);
    app.rt.frame(0.016);
}

fn settings_path(root: &Path) -> std::path::PathBuf {
    root.join("data/settings.json")
}

#[test]
fn look_list_style_and_reduced_motion_persist_without_overwriting_other_preferences() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    assert_eq!(app.rt.state.look, Look::SoftEdge);
    assert_eq!(app.rt.state.list_style, ListStyle::Cards);
    assert!(!app.rt.state.reduced_motion);
    app.click("layout-table");
    app.wait(|state| state.views.loaded && !state.views.saving);
    app.click("expansion-startup");
    app.wait(|state| state.expansion.loaded && !state.expansion.saving);
    let navigation =
        Preferences::read(&root.path().join("data/navigation-preferences.json")).unwrap();
    let library =
        LibraryPreferences::read(&root.path().join("data/library-preferences.json")).unwrap();
    app.click("look");
    app.click("list-style");
    app.click("reduced-motion");
    wait_settings(&mut app);
    assert_eq!(app.rt.state.look, Look::QuietLine);
    assert_eq!(app.rt.state.list_style, ListStyle::Minimal);
    assert!(app.rt.state.reduced_motion);
    let saved = AppSettings::read(&settings_path(root.path())).unwrap();
    assert_eq!(saved.look, Look::QuietLine);
    assert_eq!(saved.list_style, ListStyle::Minimal);
    assert!(saved.reduced_motion);
    assert_eq!(
        Preferences::read(&root.path().join("data/navigation-preferences.json")).unwrap(),
        navigation
    );
    assert_eq!(
        LibraryPreferences::read(&root.path().join("data/library-preferences.json")).unwrap(),
        library
    );
    app.close();

    let app = Harness::open(root.path());
    assert_eq!(app.rt.state.look, Look::QuietLine);
    assert_eq!(app.rt.state.list_style, ListStyle::Minimal);
    assert!(app.rt.state.reduced_motion);
    assert_eq!(
        app.rt.state.display().layout,
        opul_core::MachineLayout::Table
    );
    assert_eq!(
        app.rt.state.expansion.desired.workspace_expansion_startup,
        Startup::Collapsed
    );
    app.close();
}

#[test]
fn settings_save_theme_destination_limits_and_restore_in_a_fresh_process() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("open-settings");
    assert!(app.rt.find("settings-dialog").is_some());
    assert!(app.rt.elements().iter().any(|element| {
        element.key.as_deref() == Some("settings-dialog")
            && element.role == "dialog"
            && element.label.as_deref() == Some("Settings")
    }));
    app.click("settings-look-inset-panel");
    app.click("settings-theme-dark");
    app.click("settings-list-minimal");
    app.click("settings-reduce-motion");
    app.click("settings-downloads");
    app.click("settings-concurrent-5");
    fill(&mut app, "setting-max-download", "2048");
    fill(&mut app, "setting-max-upload", "512");
    app.click("settings-torrents");
    app.click("settings-dht");
    app.click("settings-random-port");
    app.rt.frame(1.0 / 60.0);
    fill(&mut app, "setting-listen-port", "7001");
    fill(&mut app, "setting-max-connections", "80");
    app.click("settings-workspaces");
    app.click("settings-startup-collapsed");
    app.click("settings-save");
    wait_settings(&mut app);
    app.wait(|state| !state.settings_open && !state.destination_saving && !state.expansion.saving);
    assert_eq!(app.rt.state.look, Look::InsetPanel);
    assert_eq!(app.rt.state.appearance, Appearance::Dark);
    assert_eq!(app.rt.state.list_style, ListStyle::Minimal);
    assert!(app.rt.state.reduced_motion);
    let saved = AppSettings::read(&settings_path(root.path())).unwrap();
    assert_eq!(saved.look, Look::InsetPanel);
    assert_eq!(saved.theme, Appearance::Dark);
    assert_eq!(saved.concurrent_downloads, 5);
    assert_eq!(saved.max_download_kbps, 2048);
    assert_eq!(saved.max_upload_kbps, 512);
    assert!(!saved.enable_dht);
    assert!(!saved.randomize_port);
    assert_eq!(saved.listen_port, 7001);
    assert_eq!(saved.max_connections, 80);
    assert_eq!(
        Preferences::read(&root.path().join("data/navigation-preferences.json"))
            .unwrap()
            .workspace_expansion_startup,
        Startup::Collapsed
    );
    app.close();

    let app = Harness::open(root.path());
    assert_eq!(app.rt.state.look, Look::InsetPanel);
    assert_eq!(app.rt.state.appearance, Appearance::Dark);
    assert_eq!(app.rt.state.list_style, ListStyle::Minimal);
    assert!(app.rt.state.reduced_motion);
    assert_eq!(app.rt.state.settings.session.concurrent_downloads, 5);
    assert_eq!(app.rt.state.settings.session.listen_port, 7001);
    assert!(!app.rt.state.settings.session.enable_dht);
    app.close();
}

#[test]
fn invalid_limits_failed_writes_and_stale_drafts_keep_live_choices() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("open-settings");
    app.click("settings-torrents");
    app.click("settings-random-port");
    app.rt.frame(1.0 / 60.0);
    fill(&mut app, "setting-listen-port", "0");
    app.click("settings-save");
    assert!(app.rt.state.settings_open);
    assert!(
        app.rt
            .state
            .settings_draft
            .as_ref()
            .and_then(|draft| draft.error.as_ref())
            .is_some()
    );
    app.click("settings-cancel");
    assert!(!app.rt.state.settings_open);

    app.click("look");
    wait_settings(&mut app);
    let path = settings_path(root.path());
    let temporary = path.with_extension("json.tmp");
    std::fs::create_dir(&temporary).unwrap();
    app.click("look");
    app.wait(|state| state.settings.error.is_some());
    assert_eq!(app.rt.state.look, Look::InsetPanel);
    assert_eq!(AppSettings::read(&path).unwrap().look, Look::QuietLine);
    std::fs::remove_dir(&temporary).unwrap();
    app.click("retry-settings");
    wait_settings(&mut app);
    assert_eq!(AppSettings::read(&path).unwrap().look, Look::InsetPanel);

    app.click("open-settings");
    app.click("settings-downloads");
    let workspace_id = app.rt.state.workspace().unwrap().id.clone();
    let live = DestinationPreferences {
        aggregate_destination: AggregateDestination::Workspace {
            workspace_id: workspace_id.clone(),
        },
    };
    app.rt.update(|state, _| {
        state.pending_automatic = Some(live.clone());
        state
            .client
            .save_destination_preferences(live.clone())
            .unwrap();
        state.destination_saving = true;
    });
    app.wait(|state| {
        !state.destination_saving
            && matches!(
                state.destination_preferences.aggregate_destination,
                AggregateDestination::Workspace { .. }
            )
    });
    app.click("settings-save");
    wait_settings(&mut app);
    app.wait(|state| !state.settings_open && !state.destination_saving);
    assert_eq!(
        DestinationPreferences::read(&root.path().join("data/destination-preferences.json"))
            .unwrap()
            .aggregate_destination,
        AggregateDestination::Workspace { workspace_id }
    );
    app.close();
}

#[test]
fn command_shortcuts_focus_intake_settings_and_library_search() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.command('n');
    assert!(focused(&app, "direct-url"));
    app.command(',');
    assert!(app.rt.state.settings_open);
    app.wait(|state| state.settings_open);
    app.rt.frame(1.0 / 60.0);
    assert!(focused(&app, "settings-appearance"));
    app.command('f');
    assert!(!app.rt.state.settings_open);
    app.rt.frame(1.0 / 60.0);
    assert!(focused(&app, "library-search"));
    app.command('n');
    assert!(focused(&app, "direct-url"));
    app.close();
}

#[test]
fn persisted_reduced_motion_and_os_request_keep_effect_suppression() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("reduced-motion");
    wait_settings(&mut app);
    app.close();

    let mut app = Harness::open(root.path());
    assert!(app.rt.state.reduced_motion);
    app.rt
        .update(|state, _| state.fixtures = Some(crate::fixtures::downloads()));
    app.rt.frame(1.0 / 60.0);
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert!(
        !app.rt
            .elements()
            .iter()
            .any(|element| { element.key.as_deref() == Some("progress-fx-fetching-sheen") })
    );

    app.click("reduced-motion");
    wait_settings(&mut app);
    assert!(!app.rt.state.reduced_motion);
    app.rt.set_system_reduced_motion(true);
    app.rt.frame(1.0 / 60.0);
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert!(
        !app.rt
            .elements()
            .iter()
            .any(|element| { element.key.as_deref() == Some("progress-fx-fetching-sheen") })
    );
    app.close();
}
