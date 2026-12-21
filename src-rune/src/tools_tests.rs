//! Consent-driven video tools, waiting media, and persistence through the Rune interface.
use super::*;
use crate::intake::DownloadType;
use crate::settings::SettingsSection;
use crate::tools::SetupPreference;
use opul_core::video_tools::VideoToolsState;
use opul_core::{MachineDownloadState, MachineSessionState, MachineSource};

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key) && element.focused)
}

fn tools_state(app: &Harness) -> VideoToolsState {
    app.rt
        .state
        .video_tools
        .as_ref()
        .expect("video tools")
        .state
        .clone()
}

fn paste_page(app: &mut Harness, url: &str) {
    app.click("intake-options");
    app.click("intake-choice-video");
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(url);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
}

fn paste_magnet(app: &mut Harness, magnet: &str) {
    let count = app.rt.state.workspace().unwrap().downloads.len();
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(magnet);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    app.wait(|state| {
        !state.busy()
            && state.workspace().unwrap().downloads.len() > count
            && state.workspace().unwrap().downloads.iter().any(|download| {
                download.source == MachineSource::Torrent
                    && download.state != MachineDownloadState::Failed
            })
    });
}

fn download_by_id<'a>(app: &'a Harness, id: &str) -> &'a opul_core::MachineDownload {
    app.rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|download| download.id == id)
        .unwrap()
}

#[test]
fn first_launch_setup_never_downloads_and_persists_dismissal() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    assert!(app.rt.state.setup_open);
    assert!(app.rt.find("video-setup-dialog").is_some());
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));
    assert!(focused(&app, "setup-download") || app.rt.find("setup-download").is_some());
    app.click("setup-not-now");
    app.wait(|state| !state.setup_open);
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));
    assert!(
        SetupPreference::read(&root.path().join("data/video-tools-setup.json"))
            .unwrap()
            .shown
    );
    assert!(!root.path().join("data/Tools/python-runtime").exists());
    app.close();

    let mut app = Harness::open_tools(root.path(), &fixture);
    assert!(!app.rt.state.setup_open);
    app.rt.update(|state, _| state.open_setup());
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.state.setup_open);
    app.click("setup-never");
    app.wait(|state| {
        !state.setup_open && matches!(tools_state_from(state), VideoToolsState::TurnedOff)
    });
    app.close();

    let app = Harness::open_tools(root.path(), &fixture);
    assert!(matches!(tools_state(&app), VideoToolsState::TurnedOff));
    assert!(!app.rt.state.setup_open);
    app.close();
}

fn tools_state_from(state: &State) -> VideoToolsState {
    state.video_tools.as_ref().unwrap().state.clone()
}

#[test]
fn settings_tools_renders_five_states_and_keeps_files_and_torrents_usable() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let server = Server::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    app.click("open-settings");
    app.click("settings-tools");
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Not set up".into())
    );
    app.click("settings-done");
    let file_id = app.submit(&server.url("tools-file"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-not-set-up", false);
    paste_magnet(&mut app, &swarm.magnet);
    app.click("open-settings");
    app.click("settings-tools");
    app.click("settings-dont-offer");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::TurnedOff));
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Turned off".into())
    );
    app.click("settings-done");
    let file_id = app.submit(&server.url("turned-off-file"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-turned-off", false);
    paste_magnet(&mut app, &swarm.magnet);
    app.click("open-settings");
    app.click("settings-tools");
    app.click("settings-download-tools");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::SettingUp { .. }));
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Setting up".into())
    );
    app.click("settings-done");
    let file_id = app.submit(&server.url("setting-up-file"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-setting-up", false);
    paste_magnet(&mut app, &swarm.magnet);
    app.click("open-settings");
    app.click("settings-tools");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::Ready { .. }));
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Ready".into())
    );
    assert!(app.rt.find("settings-tools-state").is_some());
    app.click("settings-keep-up-to-date");
    app.wait(|state| {
        state
            .video_tools
            .as_ref()
            .is_some_and(|snapshot| !snapshot.keep_up_to_date)
    });
    app.click("settings-done");
    let swarm = torrent_tests::Swarm::start("tools-ready", false);
    paste_magnet(&mut app, &swarm.magnet);
    app.close();

    let app = Harness::open_tools(root.path(), &fixture);
    assert!(matches!(tools_state(&app), VideoToolsState::Ready { .. }));
    assert!(!app.rt.state.video_tools.as_ref().unwrap().keep_up_to_date);
    app.close();
}

#[test]
fn consented_setup_cancel_retry_and_waiting_page_resume() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let server = Server::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    paste_page(&mut app, "https://example.test/watch");
    app.wait(|state| state.consent_open);
    assert!(app.rt.find("video-consent-dialog").is_some());
    app.click("consent-not-now");
    app.wait(|state| !state.consent_open);
    assert!(app.rt.state.workspace().unwrap().downloads.is_empty());
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));

    paste_page(&mut app, "https://example.test/watch");
    app.wait(|state| state.consent_open);
    app.click("consent-download");
    app.wait(|state| {
        !state.busy()
            && state
                .workspace()
                .unwrap()
                .downloads
                .iter()
                .any(|download| download.state == MachineDownloadState::WaitingForVideoTools)
    });
    let waiting = app
        .rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .last()
        .unwrap()
        .clone();
    assert_eq!(waiting.source, MachineSource::VideoPage);
    assert_eq!(
        waiting.page_url.as_deref(),
        Some("https://example.test/watch")
    );
    let workspace_id = app.rt.state.workspace().unwrap().id.clone();
    let folder_id = waiting.folder_id.clone();
    let format = waiting.format;
    let id = waiting.id.clone();

    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::SettingUp { .. }));
    app.click("open-settings");
    app.click("settings-tools");
    app.click("settings-cancel-setup");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::NotSetUp));
    app.click("settings-done");
    let waiting = download_by_id(&app, &id);
    assert_eq!(waiting.state, MachineDownloadState::WaitingForVideoTools);
    assert_eq!(waiting.folder_id, folder_id);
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
            download.id == id && download.state != MachineDownloadState::WaitingForVideoTools
        })
    });
    let resumed = download_by_id(&app, &id);
    assert_eq!(resumed.id, id);
    assert_eq!(resumed.folder_id, folder_id);
    assert_eq!(resumed.format, format);
    assert_eq!(app.rt.state.workspace().unwrap().id, workspace_id);
    let file_id = app.submit(&server.url("during-ready"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
}

#[test]
fn help_and_settings_reopen_setup_without_installing() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    app.rt.update(|state, _| state.open_setup());
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.find("video-setup-dialog").is_some());
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));
    app.click("setup-not-now");
    app.click("open-settings");
    app.click("settings-tools");
    app.click("settings-open-setup");
    assert!(app.rt.state.setup_open);
    assert!(matches!(tools_state(&app), VideoToolsState::NotSetUp));
    app.click("setup-not-now");
    app.close();
}

#[test]
fn quit_stops_setup_and_direct_files_work_while_not_working() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let server = Server::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    app.rt.update(|state, _| {
        state.execute_tools(opul_core::video_tools::VideoToolsOperation::SetUp);
    });
    app.wait(|state| {
        matches!(
            tools_state_from(state),
            VideoToolsState::SettingUp { .. } | VideoToolsState::Ready { .. }
        )
    });
    let file_id = app.submit(&server.url("quit-file"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);

    std::fs::write(root.path().join("data/Tools/state.json"), b"{not-json").unwrap();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::NotWorking { .. }));
    app.click("open-settings");
    app.click("settings-tools");
    assert_eq!(
        app.rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("settings-tools-state"))
            .and_then(|element| element.label),
        Some("Not working".into())
    );
    app.click("settings-done");
    let file_id = app.submit(&server.url("broken-tools-file"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = torrent_tests::Swarm::start("tools-not-working", false);
    paste_magnet(&mut app, &swarm.magnet);
    app.close();
}

#[test]
fn turned_off_video_choice_explains_settings_and_settings_json_stays_independent() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    app.click("open-settings");
    app.click("settings-tools");
    app.click("settings-dont-offer");
    app.wait(|state| matches!(tools_state_from(state), VideoToolsState::TurnedOff));
    app.click("settings-done");
    app.click("intake-options");
    assert!(app.rt.elements().iter().any(|element| {
        element.key.as_deref() == Some("intake-choice-video")
            && element
                .label
                .as_deref()
                .is_some_and(|label| label.contains("Needs video tools"))
    }));
    app.rt.update(|state, _| state.overlay = None);
    let settings =
        std::fs::read_to_string(root.path().join("data/settings.json")).unwrap_or_default();
    assert!(!settings.contains("keep_up_to_date"));
    assert!(!settings.contains("turned_off"));
    assert!(root.path().join("data/Tools/state.json").is_file());
    assert!(root.path().join("data/video-tools-setup.json").is_file());
    let _ = DownloadType::Page;
    let _ = SettingsSection::Tools;
    app.close();
}
