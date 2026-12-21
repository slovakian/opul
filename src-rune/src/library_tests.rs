use super::*;
use crate::library::{LibraryPreferences, StatusFilter};
use crate::navigation::Location;
use crate::theme::Look;
use opul_core::{MachineDownloadState, MachineGrouping, MachineLayout, MachineSort};

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key) && e.focused)
}

fn visible_ids(app: &Harness) -> Vec<String> {
    app.rt
        .elements()
        .iter()
        .filter(|element| !element.exiting)
        .filter_map(|element| {
            element
                .key
                .as_deref()
                .and_then(|key| key.strip_prefix("download-"))
                .filter(|id| !id.starts_with("table-") && !id.starts_with("list-"))
                .map(str::to_string)
        })
        .collect()
}

fn type_search(app: &mut Harness, query: &str) {
    app.click("library-search");
    app.rt.state.query.clear();
    app.rt.paste(query);
    app.rt.frame(1.0 / 60.0);
}

fn choose_filter(app: &mut Harness, key: &str) {
    app.click("filter-downloads");
    app.click(key);
}

fn choose_view(app: &mut Harness, key: &str) {
    app.click("sort-group");
    app.click(key);
}

fn wait_views(app: &mut Harness) {
    app.wait(|s| s.views.loaded && !s.views.saving);
}

#[test]
fn search_and_status_filters_keep_location_and_destination() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    let destination = app.rt.state.selected_folder.clone();
    let first = app.submit(&server.url("alpha-notes"));
    app.wait_state(&first, MachineDownloadState::Finished);
    let second = app.submit(&server.url("zeta-clip"));
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|d| d.id == second && d.bytes_downloaded > 0)
    });
    app.click(&format!("pause-{second}"));
    app.wait_state(&second, MachineDownloadState::Paused);
    type_search(&mut app, "alpha");
    assert_eq!(visible_ids(&app), vec![first.clone()]);
    assert_eq!(app.rt.state.location, Location::All);
    assert_eq!(app.rt.state.selected_folder, destination);
    app.rt.state.query.clear();
    app.rt.frame(0.016);
    choose_filter(&mut app, "filter-paused");
    assert_eq!(visible_ids(&app), vec![second.clone()]);
    assert_eq!(app.rt.state.location, Location::All);
    assert_eq!(app.rt.state.selected_folder, destination);
    app.click("nav-progress");
    assert!(app.rt.find("filter-downloads").is_none());
    assert!(visible_ids(&app).is_empty());
    app.click("nav-all");
    assert_eq!(app.rt.state.filter, StatusFilter::All);
    assert_eq!(app.rt.state.query.text, "");
    let workspace = app.rt.state.workspace().unwrap().id.clone();
    app.click(&format!("workspace-{workspace}"));
    type_search(&mut app, "zeta");
    assert_eq!(visible_ids(&app), vec![second]);
    assert_eq!(app.rt.state.selected_folder, destination);
    app.close();
}

#[test]
fn sort_group_list_table_and_card_minimal_keep_row_identity() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    let first = app.submit(&server.url("zeta-clip"));
    app.wait_state(&first, MachineDownloadState::Finished);
    let second = app.submit(&server.url("alpha-notes"));
    app.wait_state(&second, MachineDownloadState::Finished);
    assert_eq!(visible_ids(&app), vec![first.clone(), second.clone()]);
    choose_view(&mut app, "view-sort-name");
    wait_views(&mut app);
    assert_eq!(visible_ids(&app), vec![second.clone(), first.clone()]);
    choose_view(&mut app, "view-group-file-type");
    wait_views(&mut app);
    assert!(app.rt.elements().iter().any(|e| {
        e.key
            .as_deref()
            .is_some_and(|key| key.starts_with("group-") && key.contains("MP4"))
    }));
    app.click("layout-table");
    wait_views(&mut app);
    assert!(app.rt.find("download-table-0").is_some() || app.rt.find("download-table-1").is_some());
    assert!(app.rt.find(&format!("download-{first}")).is_some());
    assert!(app.rt.find(&format!("status-{first}")).is_none());
    app.click("reduced-motion");
    app.click("list-style");
    assert_eq!(app.rt.state.list_style, crate::library::ListStyle::Minimal);
    app.click("layout-list");
    wait_views(&mut app);
    app.rt.frame(0.05);
    let minimal = app
        .rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(&format!("download-{first}")))
        .unwrap();
    app.click("list-style");
    app.rt.frame(0.05);
    let cards = app
        .rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(&format!("download-{first}")))
        .unwrap();
    assert!(
        minimal.rect[3] < cards.rect[3],
        "minimal {} should be shorter than cards {}",
        minimal.rect[3],
        cards.rect[3]
    );
    app.close();
}

#[test]
fn per_view_display_preferences_survive_relaunch_and_failed_writes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    app.click("layout-table");
    choose_view(&mut app, "view-sort-name");
    choose_view(&mut app, "view-group-status");
    wait_views(&mut app);
    app.click("nav-progress");
    choose_view(&mut app, "view-sort-source");
    wait_views(&mut app);
    let workspace = app.rt.state.workspace().unwrap().id.clone();
    app.click(&format!("workspace-{workspace}"));
    choose_view(&mut app, "view-sort-status");
    app.wait(|s| {
        s.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot
                .workspaces
                .iter()
                .any(|item| item.id == workspace && item.sort == MachineSort::State)
        })
    });
    app.close();

    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    app.click("nav-all");
    assert_eq!(app.rt.state.display().layout, MachineLayout::Table);
    assert_eq!(app.rt.state.display().sort, MachineSort::Name);
    assert_eq!(app.rt.state.display().grouping, MachineGrouping::State);
    app.click("nav-progress");
    assert_eq!(app.rt.state.display().sort, MachineSort::Source);
    app.click(&format!("workspace-{workspace}"));
    assert_eq!(app.rt.state.display().sort, MachineSort::State);
    app.close();

    let path = root.path().join("data/library-preferences.json");
    let temporary = path.with_extension("json.tmp");
    std::fs::create_dir(&temporary).unwrap();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    app.click("nav-all");
    app.click("layout-list");
    app.wait(|s| s.views.error.is_some());
    assert_eq!(app.rt.state.display().layout, MachineLayout::List);
    assert_eq!(
        LibraryPreferences::read(&path)
            .unwrap()
            .aggregate_views
            .all
            .layout,
        MachineLayout::Table
    );
    std::fs::remove_dir(&temporary).unwrap();
    app.click("retry-display");
    wait_views(&mut app);
    assert_eq!(
        LibraryPreferences::read(&path)
            .unwrap()
            .aggregate_views
            .all
            .layout,
        MachineLayout::List
    );
    app.close();
}

#[test]
fn look_switching_preserves_identity_query_navigation_scroll_focus_and_drafts() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    assert_eq!(app.rt.state.look, Look::SoftEdge);
    let mut ids = Vec::new();
    for name in [
        "one", "two", "three", "four", "five", "six", "seven", "eight",
    ] {
        let id = app.submit(&server.url(name));
        ids.push(id);
    }
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .filter(|d| d.bytes_downloaded > 0)
            .count()
            >= 1
    });
    let paused = ids[0].clone();
    app.click(&format!("pause-{paused}"));
    app.wait_state(&paused, MachineDownloadState::Paused);
    app.click("direct-url");
    app.rt.paste("https://example.com/draft.mp4");
    type_search(&mut app, "e");
    let location = app.rt.state.location.clone();
    let destination = app.rt.state.selected_folder.clone();
    if let Some((x, y)) = app.rt.find("library-scroll") {
        app.rt.wheel(x, y + 40.0, 180.0);
        app.rt.frame(0.05);
    }
    let scrolled = app
        .rt
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(&format!("download-{}", ids[3])))
        .map(|e| e.scrolled);
    app.click("library-search");
    assert!(focused(&app, "library-search"));
    for expected in [Look::QuietLine, Look::InsetPanel, Look::SoftEdge] {
        app.click("look");
        app.rt.frame(0.05);
        assert_eq!(app.rt.state.look, expected);
        assert_eq!(app.state(&paused), MachineDownloadState::Paused);
        assert_eq!(app.rt.state.query.text, "e");
        assert_eq!(app.rt.state.location, location);
        assert_eq!(app.rt.state.selected_folder, destination);
        assert_eq!(app.rt.state.url.text, "https://example.com/draft.mp4");
        assert!(app.rt.find(&format!("download-{paused}")).is_some());
        app.click("library-search");
        assert!(focused(&app, "library-search"));
        assert_eq!(app.rt.state.query.text, "e");
    }
    if let Some(before) = scrolled {
        let after = app
            .rt
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(&format!("download-{}", ids[3])))
            .map(|e| e.scrolled);
        assert_eq!(after, Some(before));
    }
    app.close();
}

#[test]
fn reduced_motion_settles_look_changes_without_losing_readable_state() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    let id = app.submit(&server.url("motion"));
    app.wait_state(&id, MachineDownloadState::Finished);
    app.click("reduced-motion");
    app.rt.set_system_reduced_motion(true);
    app.rt.frame(0.016);
    app.click("look");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.look, Look::QuietLine);
    let row = app
        .rt
        .elements()
        .into_iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(&format!("download-{id}")))
        .unwrap();
    assert!((row.rect[3] - 56.0).abs() < 1.5);
    assert!(app.rt.elements().iter().any(|e| {
        e.key.as_deref() == Some(&format!("status-{id}"))
            && e.text
                .as_deref()
                .is_some_and(|text| text.contains("Completed"))
    }));
    app.close();
}

#[test]
fn narrow_keyboard_controls_and_empty_results_remain_usable() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    app.rt.set_viewport((680.0, 650.0), 1.0);
    app.rt.frame(0.016);
    assert!(app.rt.find("library-search").is_some());
    assert!(app.rt.find("empty-library").is_some());
    app.click("library-search");
    app.rt.paste("missing");
    app.rt.frame(0.016);
    assert!(app.rt.elements().iter().any(|e| {
        e.key.as_deref() == Some("empty-library")
            && e.text
                .as_deref()
                .is_some_and(|text| text.contains("No matching downloads"))
    }));
    app.click("sort-group");
    assert!(app.rt.find("view-menu").is_some());
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.find("view-menu").is_none());
    assert!(focused(&app, "sort-group"));
    app.click("sort-group");
    app.click("view-layout-table");
    wait_views(&mut app);
    assert_eq!(app.rt.state.display().layout, MachineLayout::Table);
    app.close();
}

#[test]
fn live_updates_and_large_libraries_keep_identity_focus_and_interaction() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    wait_views(&mut app);
    let live = app.submit(&server.url("live-update"));
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|d| d.id == live && d.bytes_downloaded > 0)
    });
    app.click(&format!("pause-{live}"));
    app.wait_state(&live, MachineDownloadState::Paused);
    type_search(&mut app, "live-update");
    app.click("library-search");
    let mut snapshot = app.rt.state.snapshot.clone().unwrap();
    snapshot.sequence += 10_000;
    let template = snapshot.workspaces[0].downloads[0].clone();
    snapshot.workspaces[0].downloads = (0..500)
        .map(|index| {
            let mut download = template.clone();
            download.id = format!("library-{index}");
            download.name = format!("Library item {index:03}.bin");
            download.source_url = format!("https://example.com/{index}.bin");
            download.state = if index == 0 {
                MachineDownloadState::Paused
            } else {
                MachineDownloadState::Finished
            };
            download
        })
        .collect();
    snapshot.workspaces[0].downloads[0].id = live.clone();
    snapshot.workspaces[0].downloads[0].name = "live-update.mp4".into();
    let started = std::time::Instant::now();
    app.events
        .send(backend::Event::Snapshot(snapshot.clone()))
        .unwrap();
    app.rt.frame(0.016);
    type_search(&mut app, "Library item 499");
    assert_eq!(visible_ids(&app), vec!["library-499".to_string()]);
    type_search(&mut app, "live-update");
    assert_eq!(visible_ids(&app), vec![live.clone()]);
    app.click("library-search");
    assert!(focused(&app, "library-search"));
    snapshot.sequence += 1;
    snapshot.workspaces[0].downloads[0].download_rate = 2048;
    snapshot.workspaces[0].downloads[0].bytes_downloaded = 4096;
    snapshot.workspaces[0].downloads[0].state = MachineDownloadState::Paused;
    app.events.send(backend::Event::Snapshot(snapshot)).unwrap();
    app.rt.frame(0.016);
    app.rt.frame(0.016);
    assert!(
        app.rt.find("library-search").is_some(),
        "search field must survive pushed updates"
    );
    assert_eq!(app.rt.state.query.text, "live-update");
    assert!(focused(&app, "library-search"));
    assert!(app.rt.find(&format!("download-{live}")).is_some());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "large-library search and pushed updates should stay interactive"
    );
    app.close();
}
