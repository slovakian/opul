use super::*;
use crate::components::{OverlaySpec, dialog, popover, sheet};
use crate::theme::Theme;
use opul_core::MachineDownloadState;
use rune::{Cx, El, Env, Key, Runtime};

fn element(app: &Harness, key: &str) -> rune::ElementInfo {
    app.rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
}

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key) && element.focused)
}

fn add_folder(app: &mut Harness, root: &Path) {
    let folder = root.join("Saved");
    std::fs::create_dir_all(&folder).unwrap();
    app.click("choose-folder");
    app.rt.resolve_file_dialog(Some(folder)).unwrap();
    app.wait(|s| !s.busy() && s.workspace().unwrap().folders.len() == 2);
}

#[test]
fn clicking_a_download_opens_an_overlay_sheet_without_reflowing_the_list() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    add_folder(&mut app, root.path());
    let id = app.submit(&server.url("sheet"));
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|d| d.id == id && d.bytes_downloaded > 0)
    });
    let before = element(&app, "downloads").rect;
    app.click(&format!("name-{id}"));
    assert_eq!(app.rt.state.selected_download.as_deref(), Some(id.as_str()));
    let sheet = element(&app, "details-sheet");
    assert_eq!(sheet.role, "dialog");
    assert_eq!(sheet.label.as_deref(), Some("Download details"));
    assert!(element(&app, "close-details").label.as_deref() == Some("Close details"));
    let after = element(&app, "downloads").rect;
    assert_eq!(
        before[2], after[2],
        "opening details must not narrow the list"
    );
    assert!(element(&app, "application").blur > 0.0);
    assert!(element(&app, &format!("pause-{id}")).inert);
    assert!(!element(&app, "close-details").inert);
    app.rt.key(Key::Tab.into());
    app.rt.frame(0.016);
    assert!(
        !focused(&app, &format!("pause-{id}")),
        "background keyboard focus must stay blocked"
    );
    app.click(&format!("pause-{id}"));
    assert_ne!(app.state(&id), MachineDownloadState::Paused);
    assert!(app.rt.find("details-sheet").is_none());
    app.close();
}

#[test]
fn outside_dismissal_is_consumed_and_escape_closes_nested_popups_first() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    add_folder(&mut app, root.path());
    let first = app.submit(&server.url("first"));
    let second = app.submit(&server.url("second"));
    app.click(&format!("name-{first}"));
    app.click(&format!("name-{second}"));
    assert!(app.rt.find("details-sheet").is_none());
    assert_eq!(app.rt.state.selected_download, None);
    assert!(focused(&app, &format!("download-{first}")));
    app.click(&format!("name-{second}"));
    assert_eq!(
        app.rt.state.selected_download.as_deref(),
        Some(second.as_str())
    );
    app.click("details-actions");
    assert!(app.rt.find("details-menu").is_some());
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.find("details-menu").is_none());
    assert!(app.rt.find("details-sheet").is_some());
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.find("details-sheet").is_none());
    assert!(focused(&app, &format!("download-{second}")));
    app.click(&format!("name-{second}"));
    app.click("close-details");
    assert!(app.rt.find("details-sheet").is_none());
    app.close();
}

#[test]
fn sheet_contains_focus_and_restores_it_when_the_row_disappears() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    add_folder(&mut app, root.path());
    let id = app.submit(&server.url("focus"));
    app.click(&format!("name-{id}"));
    for _ in 0..8 {
        app.rt.key(Key::Tab.into());
        app.rt.frame(0.016);
    }
    let focused_key = app
        .rt
        .elements()
        .into_iter()
        .find(|element| element.focused)
        .and_then(|element| element.key);
    assert!(
        focused_key.as_deref().is_some_and(|key| {
            key.starts_with("details-") || key == "close-details" || key == "details-sheet"
        }),
        "focus escaped the sheet: {focused_key:?}"
    );
    app.click("details-remove");
    app.wait(|s| s.selected_download.is_none() && s.workspace().unwrap().downloads.is_empty());
    assert!(app.rt.find("details-sheet").is_none());
    assert!(
        focused(&app, "nav-all"),
        "removing the selected row should restore focus to the library"
    );
    app.close();
}

#[test]
fn live_details_copy_reveal_and_missing_selection_stay_truthful() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    add_folder(&mut app, root.path());
    let url = server.url("live");
    let id = app.submit(&url);
    app.click(&format!("name-{id}"));
    assert_eq!(
        element(&app, "details-source").text.as_deref(),
        Some("Direct link")
    );
    assert_eq!(
        element(&app, "details-format").text.as_deref(),
        Some("Original file")
    );
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|d| d.id == id && d.bytes_downloaded > 0)
    });
    let live = element(&app, "details-status");
    assert_eq!(live.role, "status");
    app.click("details-copy-source");
    assert_eq!(app.rt.copy_request.as_deref(), Some(url.as_str()));
    app.wait_state(&id, MachineDownloadState::Finished);
    assert!(app.rt.find("details-reveal").is_some());
    let output = app.rt.state.download(&id).unwrap().output_path.clone();
    app.click("details-reveal");
    assert_eq!(app.rt.state.last_reveal, output);
    let mut missing = app.rt.state.snapshot.clone().unwrap();
    missing.sequence += 50;
    missing.workspaces[0].downloads.clear();
    app.events.send(backend::Event::Snapshot(missing)).unwrap();
    app.rt.frame(0.016);
    assert!(app.rt.state.selected_download.is_none());
    assert!(app.rt.find("details-sheet").is_none());
    app.rt.state.control(id, backend::DownloadAction::Pause);
    assert!(
        app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
            .downloads
            .is_empty()
    );
    app.close();
}

#[derive(Default)]
struct OverlayFixture {
    sheet: bool,
    dialog: bool,
    popover: bool,
}

fn overlay_view(state: &OverlayFixture, _: &mut Cx<OverlayFixture>) -> El {
    let theme = Theme::new(false, crate::theme::Look::SoftEdge);
    let mut root = rune::el()
        .key("fixture")
        .w_full()
        .h_full()
        .child(crate::components::button(
            "open-sheet",
            "Open sheet",
            true,
            &theme,
            |s: &mut OverlayFixture, _| s.sheet = true,
        ));
    root = root.child(crate::components::button(
        "open-dialog",
        "Open dialog",
        true,
        &theme,
        |s: &mut OverlayFixture, _| s.dialog = true,
    ));
    root = root.child(crate::components::button(
        "open-popover",
        "Open popover",
        true,
        &theme,
        |s: &mut OverlayFixture, _| s.popover = true,
    ));
    if state.sheet {
        root = root.child(sheet(
            OverlaySpec {
                key: "fixture-sheet",
                title: "Fixture sheet",
                description: "Owned sheet primitive.",
                close_key: "close-fixture-sheet",
                close_label: "Close sheet",
                focus_return: "open-sheet".into(),
                motion: true,
            },
            &theme,
            |s: &mut OverlayFixture| s.sheet = false,
            rune::text("Sheet body"),
        ));
    }
    if state.dialog {
        root = root.child(dialog(
            "fixture-dialog",
            "Fixture dialog",
            "Owned dialog primitive.",
            &theme,
            vec![rune::text("Dialog body")],
            |s: &mut OverlayFixture| s.dialog = false,
        ));
    }
    if state.popover {
        root = root.child(popover(
            "fixture-popover",
            "Fixture popover",
            "open-popover",
            &theme,
            vec![rune::text("Popover body")],
            |s: &mut OverlayFixture| s.popover = false,
        ));
    }
    root
}

fn tap(rt: &mut Runtime<OverlayFixture>, key: &str) {
    let mut point = None;
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
        if let Some((x, y)) = rt.find(key)
            && (0.0..800.0).contains(&x)
            && (0.0..600.0).contains(&y)
        {
            point = Some((x, y));
            break;
        }
    }
    let (x, y) = point.unwrap_or_else(|| panic!("missing or off-screen {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

#[test]
fn owned_sheet_dialog_and_popover_follow_modal_dismissal() {
    let mut rt = Runtime::new(
        OverlayFixture::default(),
        overlay_view,
        (800.0, 600.0),
        Env::new(false, 1.0),
    );
    tap(&mut rt, "open-sheet");
    let sheet = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("fixture-sheet"))
        .unwrap();
    assert_eq!(sheet.role, "dialog");
    assert_eq!(sheet.label.as_deref(), Some("Fixture sheet"));
    tap(&mut rt, "open-dialog");
    assert!(!rt.state.sheet, "outside click should dismiss the sheet");
    assert!(
        !rt.state.dialog,
        "outside click on a background control is consumed"
    );
    tap(&mut rt, "open-sheet");
    tap(&mut rt, "close-fixture-sheet");
    assert!(!rt.state.sheet);
    tap(&mut rt, "open-dialog");
    assert!(
        rt.elements()
            .iter()
            .any(|element| element.key.as_deref() == Some("fixture-dialog")
                && element.role == "dialog"
                && element.label.as_deref() == Some("Fixture dialog"))
    );
    rt.key(Key::Escape.into());
    rt.frame(0.016);
    assert!(!rt.state.dialog);
    tap(&mut rt, "open-popover");
    assert!(
        rt.elements()
            .iter()
            .any(|element| element.key.as_deref() == Some("fixture-popover"))
    );
    rt.key(Key::Escape.into());
    rt.frame(0.016);
    assert!(!rt.state.popover);
}
