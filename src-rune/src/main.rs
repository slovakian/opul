mod app_updates;
mod appearance;
mod backend;
mod components;
mod destination;
mod details;
mod dialogs;
mod effects;
mod emoji;
mod fixtures;
mod intake;
mod library;
mod library_prefs;
mod library_view;
mod model;
mod navigation;
mod paths;
mod picker;
mod preferences;
mod row;
mod settings;
mod settings_view;
mod sidebar;
mod theme;
mod tools;
mod tools_view;
mod updates_view;
mod view;

use backend::Backend;
use model::{State, Wake};
use rune::{App, AppSpec, MenuItem};
use std::sync::{Arc, Mutex, mpsc};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    rune::orderly_exit();
    rune::set_app_id("com.opul.rune");
    let paths = paths::Paths::discover()?;
    eprintln!(
        "Rune data: {}\nRune downloads: {}\nRune resources: {:?}",
        paths.data.display(),
        paths.downloads.display(),
        paths.resources
    );
    let (events, receiver) = mpsc::channel();
    let wake: Wake = Arc::new(Mutex::new(None));
    let worker_wake = wake.clone();
    let backend = Backend::start(
        paths.clone(),
        events,
        Arc::new(move || {
            if let Some(wake) = worker_wake
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
            {
                wake();
            }
        }),
    )?;
    let updates = app_updates::open_for_paths(&paths, wake.clone());
    updates.start_schedule();
    let state = State::new(backend.client.clone(), receiver, wake, updates);
    let app = App::new(AppSpec {
        min_size: Some((560.0, 540.0)),
        setup: Some(|s: &mut State, wake| {
            *s.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(wake)
        }),
        poll: Some(|s, clock, tx| s.poll(clock, tx)),
        on_key: Some(|s, event, tx| s.handle_shortcut(event, tx)),
        ..AppSpec::new(
            "Opul",
            (1180.0, 760.0),
            || unreachable!("state supplied by App::init"),
            view::view,
        )
    })
    .init(move || state)
    .tab_visits_controls(true)
    .standard_menus()
    .menu_item(
        MenuItem::new("Check for Updates…", |s: &mut State, tx| {
            s.check_for_updates_from_menu();
            tx.focus_when_shown("settings-updates", true);
        })
        .id("check-for-updates"),
    )
    .menu_item(
        MenuItem::new("Settings…", |s: &mut State, tx| {
            s.open_settings();
            tx.focus_when_shown("settings-appearance", true);
        })
        .id("settings")
        .key_equivalent("mod+,".parse().expect("Settings shortcut")),
    )
    .menu_item(
        MenuItem::new("New Download…", |s: &mut State, tx| {
            s.focus_intake();
            tx.focus_when_shown("direct-url", true);
        })
        .id("new-download")
        .menu("File")
        .key_equivalent("mod+n".parse().expect("New Download shortcut")),
    )
    .menu_item(
        MenuItem::new("Find…", |s: &mut State, tx| {
            s.focus_search();
            tx.focus_when_shown("library-search", true);
        })
        .id("find")
        .menu("Edit")
        .key_equivalent("mod+f".parse().expect("Find shortcut")),
    )
    .menu_item(
        MenuItem::new("Set Up Video Tools…", |s: &mut State, tx| {
            s.open_setup();
            tx.focus_when_shown("setup-download", true);
        })
        .id("setup-video-tools")
        .menu("Help"),
    )
    .on_quit(|s, _| s.shutdown())
    .on_close(|s, _| s.shutdown());
    let result = app.try_run();
    backend.finish()?;
    result?;
    Ok(())
}

#[cfg(test)]
mod tests;
