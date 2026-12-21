use super::*;
use crate::effects::{horizontal_width, ring_shape};
use crate::fixtures;
use crate::row::{
    BarMotion, BarView, CompletionPhase, Slot, is_getting_file_info, is_resuming, is_stalled,
    row_view,
};
use crate::theme::{Look, Theme};
use opul_core::{MachineDownload, MachineDownloadState, MachineSource};
use rune::{Color, Cx, El, Env, Runtime, Shape};

fn keyed(app: &Harness, key: &str) -> rune::ElementInfo {
    app.rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
}

fn has(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key))
}

fn show_fixtures(app: &mut Harness) {
    app.rt
        .update(|state, _| state.fixtures = Some(fixtures::downloads()));
    app.rt.frame(1.0 / 60.0);
    app.rt.frame(1.0 / 60.0);
}

fn shown(app: &Harness, key: &str) -> bool {
    app.rt.elements().into_iter().any(|e| {
        e.key.as_deref() == Some(key) && e.opacity > 0.5 && e.rect[2] > 0.0 && e.rect[3] > 0.0
    })
}

fn fixture(id: &str) -> MachineDownload {
    fixtures::downloads()
        .into_iter()
        .find(|d| d.id == id)
        .unwrap()
}

#[test]
fn row_mapping_matches_baseline_progress_and_text_states() {
    let fetching = fixture("fx-fetching");
    let view = row_view(&fetching, false);
    assert_eq!(view.slot, Slot::Progress);
    assert_eq!(view.bar.as_ref().unwrap().motion, BarMotion::Sheen);
    assert_eq!(view.bar.as_ref().unwrap().value, Some(40.0));

    let starting = fixture("fx-starting");
    assert_eq!(row_view(&starting, false).bar.unwrap().value, None);

    let paused = fixture("fx-paused");
    assert_eq!(
        row_view(&paused, false).bar.unwrap().motion,
        BarMotion::Muted
    );

    let resume = fixture("fx-resume");
    assert!(is_resuming(&resume));
    assert_eq!(
        row_view(&resume, false).bar.unwrap().motion,
        BarMotion::Pulse
    );

    let processing = fixture("fx-processing");
    let processing_view = row_view(&processing, false);
    assert_eq!(
        processing_view.bar.as_ref().unwrap().motion,
        BarMotion::Still
    );
    assert_eq!(processing_view.bar.as_ref().unwrap().value, Some(100.0));

    let magnet = fixture("fx-magnet");
    assert!(is_getting_file_info(&magnet));
    let magnet_view = row_view(&magnet, false);
    assert_eq!(magnet_view.slot, Slot::Text);
    assert!(magnet_view.ring);

    let stalled = fixture("fx-stalled");
    assert!(is_stalled(&stalled));
    assert_eq!(
        row_view(&stalled, true).bar.unwrap().motion,
        BarMotion::Searching
    );

    assert_eq!(row_view(&fixture("fx-seeding"), false).slot, Slot::Text);
    assert_eq!(row_view(&fixture("fx-checking"), false).slot, Slot::Text);
    assert_eq!(row_view(&fixture("fx-finished"), false).slot, Slot::Empty);
    assert_eq!(row_view(&fixture("fx-failed"), false).slot, Slot::Text);
    assert_eq!(fixture("fx-seeding").source, MachineSource::Torrent);
}

#[test]
fn production_rows_show_sheen_shimmer_and_held_states() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    show_fixtures(&mut app);

    let fetching = keyed(&app, "progress-fx-fetching");
    assert_eq!(fetching.role, "progressbar");
    assert!(has(&app, "progress-fx-fetching-sheen"));
    let sheen = keyed(&app, "progress-fx-fetching-sheen");
    assert!(sheen.loop_phase.is_some());
    let fill = keyed(&app, "progress-fx-fetching-fill");
    assert!(fill.rect[2] > 0.0);
    assert!(
        sheen.rect[0] + 1.0 >= fill.rect[0] + fill.rect[2] - 1.0,
        "sheen must stay on the empty track: sheen {:?} fill {:?}",
        sheen.rect,
        fill.rect
    );

    assert!(has(&app, "progress-fx-starting-sheen"));
    assert!(!has(&app, "progress-fx-paused-sheen"));
    assert!(has(&app, "progress-fx-resume-fill"));
    assert!(!has(&app, "progress-fx-processing-sheen"));
    assert!(has(&app, "upload-mask-fx-seeding"));
    assert!(has(&app, "text-sheen-fx-checking"));
    assert!(has(&app, "text-sheen-fx-magnet"));
    assert_eq!(keyed(&app, "status-fx-failed").role, "status");
    assert!(!shown(&app, "check-fx-finished"));

    let submit = keyed(&app, "submit-download");
    assert!(submit.inert || !submit.focusable);
    app.close();
}

#[test]
fn reduced_motion_suppresses_shimmer_and_keeps_status() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    show_fixtures(&mut app);
    app.click("reduced-motion");
    app.rt.frame(1.0 / 60.0);
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert!(app.rt.state.reduced_motion);
    assert!(!has(&app, "progress-fx-fetching-sheen"));
    assert!(!has(&app, "upload-mask-fx-seeding"));
    assert!(!has(&app, "text-sheen-fx-checking"));
    assert_eq!(keyed(&app, "status-fx-fetching").role, "status");
    assert!(keyed(&app, "progress-fx-fetching").rect[2] > 0.0);

    app.click("reduced-motion");
    app.rt.set_system_reduced_motion(true);
    app.rt.frame(1.0 / 60.0);
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert!(!app.rt.state.reduced_motion);
    assert!(!has(&app, "progress-fx-fetching-sheen"));
    app.close();
}

#[test]
fn look_changes_keep_state_focus_and_completion_history() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    show_fixtures(&mut app);
    app.click("direct-url");
    let focused = app
        .rt
        .elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key);
    assert_eq!(focused.as_deref(), Some("direct-url"));
    let paused = keyed(&app, "status-fx-paused").label.clone();
    app.click("look");
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert_eq!(app.rt.state.look, Look::QuietLine);
    assert!(has(&app, "progress-fx-fetching-track"));
    assert_eq!(keyed(&app, "progress-fx-fetching").rect[2], 20.0);
    assert!(keyed(&app, "status-slot-fx-failed").rect[2] >= 120.0);
    assert!(keyed(&app, "status-slot-fx-seeding").rect[2] >= 120.0);
    assert!(keyed(&app, "status-text-fx-failed").rect[2] > 24.0);
    app.click("look");
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert_eq!(app.rt.state.look, Look::InsetPanel);
    app.click("look");
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert_eq!(app.rt.state.look, Look::SoftEdge);
    assert_eq!(keyed(&app, "status-fx-paused").label, paused);
    assert_eq!(
        app.rt.state.rows.completion("fx-finished").phase,
        CompletionPhase::Idle
    );
    assert!(!shown(&app, "check-fx-finished"));
    app.close();
}

#[test]
fn looking_for_peers_waits_then_breathes() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    show_fixtures(&mut app);
    let stalled = keyed(&app, "status-fx-stalled");
    let stalled_text = stalled.text.or(stalled.label).unwrap_or_default();
    assert!(!stalled_text.contains("Looking for peers"));
    for _ in 0..200 {
        app.rt.frame(1.0 / 60.0);
    }
    let looking = keyed(&app, "status-fx-stalled");
    assert!(
        looking
            .text
            .or(looking.label)
            .is_some_and(|label| label.contains("Looking for peers"))
    );
    app.close();
}

#[test]
fn witnessed_completion_celebrates_once_and_skips_restored_items() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    let id = app.submit(&server.url("complete"));
    app.wait_state(&id, MachineDownloadState::Finished);
    assert!(matches!(
        app.rt.state.rows.completion(&id).phase,
        CompletionPhase::Filling | CompletionPhase::Check
    ));
    for _ in 0..24 {
        app.rt.frame(1.0 / 60.0);
    }
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert_eq!(
        app.rt.state.rows.completion(&id).phase,
        CompletionPhase::Check
    );
    assert!(shown(&app, &format!("check-{id}")));
    app.click("look");
    assert_eq!(
        app.rt.state.rows.completion(&id).phase,
        CompletionPhase::Check
    );
    for _ in 0..180 {
        app.rt.frame(1.0 / 60.0);
    }
    assert_eq!(
        app.rt.state.rows.completion(&id).phase,
        CompletionPhase::Idle
    );
    app.close();

    let mut app = Harness::open(root.path());
    app.wait_state(&id, MachineDownloadState::Finished);
    assert_eq!(
        app.rt.state.rows.completion(&id).phase,
        CompletionPhase::Idle
    );
    assert!(!shown(&app, &format!("check-{id}")));
    app.close();
}

#[test]
fn live_pause_resume_and_error_keep_truthful_progress() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    let mut app = Harness::open(root.path());
    let id = app.submit(&server.url("motion"));
    app.wait(|s| {
        s.workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|d| d.id == id && d.bytes_downloaded > 0)
    });
    app.rt.frame(1.0 / 60.0);
    assert_eq!(keyed(&app, &format!("progress-{id}")).role, "progressbar");
    app.click(&format!("pause-{id}"));
    app.wait_state(&id, MachineDownloadState::Paused);
    app.rt.settle_all();
    app.rt.frame(1.0 / 60.0);
    assert!(!has(&app, &format!("progress-{id}-sheen")));
    app.click(&format!("resume-{id}"));
    app.wait_state(&id, MachineDownloadState::Fetching);
    app.close();

    let root = tempfile::tempdir().unwrap();
    let server = Server::start();
    server.fail.store(true, Ordering::Release);
    let mut app = Harness::open(root.path());
    app.click("direct-url");
    app.rt.paste("file:///etc/passwd");
    app.rt.frame(0.016);
    app.click("submit-download");
    app.rt.frame(0.016);
    assert!(app.rt.find("intake-type-dialog").is_some());
    app.click("uncertain-file");
    app.click("uncertain-download");
    app.rt.frame(0.016);
    assert!(app.rt.state.error.is_some());
    assert!(has(&app, "command-error"));
    app.close();

    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let failed = app.submit(&server.url("fail"));
    app.wait_state(&failed, MachineDownloadState::Failed);
    assert!(
        keyed(&app, &format!("status-{failed}"))
            .label
            .as_deref()
            .is_some_and(|label| label.contains("Failed"))
    );
    let retry = keyed(&app, &format!("retry-{failed}"));
    assert_eq!(retry.role, "button");
    app.close();
}

#[test]
fn ring_shape_at_or_below_zero_is_empty() {
    let color = Color::WHITE;
    assert_eq!(ring_shape(0.0, color, 20.0, 3.0), Shape::new());
    assert_eq!(ring_shape(-0.25, color, 20.0, 3.0), Shape::new());
    assert_ne!(ring_shape(1.0, color, 20.0, 3.0), Shape::new());
}

fn wide_sheen_bar(_: &(), _: &mut Cx<()>) -> El {
    horizontal_width(
        "wide-progress",
        &BarView {
            value: Some(40.0),
            motion: BarMotion::Sheen,
            label: "Download progress".into(),
        },
        false,
        false,
        &Theme::new(false, Look::SoftEdge),
        280.0,
    )
}

#[test]
fn horizontal_width_sheen_overlay_uses_requested_width() {
    let mut rt = Runtime::new((), wide_sheen_bar, (400.0, 80.0), Env::new(false, 1.0));
    rt.frame(1.0 / 60.0);
    let track = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("wide-progress"))
        .expect("missing wide-progress");
    let empty = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("wide-progress-empty"))
        .expect("missing wide-progress-empty");
    let start = 0.4;
    let width = 280.0;
    assert!(
        (track.rect[2] - width).abs() < 0.5,
        "track width {:?} should be {width}",
        track.rect
    );
    assert!(
        (empty.rect[0] - (track.rect[0] + start * width)).abs() < 1.0,
        "empty overlay x {:?} should follow width {width}, not 120",
        empty.rect
    );
    assert!(
        (empty.rect[2] - width * (1.0 - start)).abs() < 1.0,
        "empty overlay width {:?} should follow width {width}, not 120",
        empty.rect
    );
}

#[test]
fn shimmer_status_text_exposes_label_when_motion_is_enabled() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    show_fixtures(&mut app);
    assert!(!app.rt.state.reduced_motion);
    assert!(has(&app, "upload-mask-fx-seeding"));
    assert!(has(&app, "text-sheen-fx-checking"));
    assert_eq!(
        keyed(&app, "status-text-fx-seeding").label.as_deref(),
        Some("↑ 820000 B/s")
    );
    assert_eq!(
        keyed(&app, "status-text-fx-checking").label.as_deref(),
        Some("Checking files…")
    );
    app.close();
}
