//! Workspace emoji and appearance journeys through the production Rune view.
use super::*;
use opul_core::{AppearancePreference, MachineWorkspaceIconKind};

fn focused(app: &Harness, key: &str) -> bool {
    app.rt
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key) && element.focused)
}

fn fill(app: &mut Harness, key: &str, value: &str) {
    app.click(key);
    app.rt.paste(value);
    app.rt.frame(0.016);
}

fn labeled(app: &Harness, key: &str) -> Option<String> {
    app.rt.elements().into_iter().find_map(|element| {
        (element.key.as_deref() == Some(key))
            .then(|| element.label.or(element.text).unwrap_or_default())
    })
}

fn description(app: &Harness, key: &str) -> Option<String> {
    labeled(app, key)
}

fn picker_open(state: &State) -> bool {
    state.picker.is_some()
}

fn wait_draft(app: &mut Harness) {
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.draft.is_some())
    });
}

fn search_emoji(app: &mut Harness, query: &str) {
    app.click("emoji-search");
    app.rt.state.picker.as_mut().unwrap().search = rune::TextEdit::new(query);
    app.rt.frame(0.016);
    app.wait(|state| {
        state
            .picker
            .as_ref()
            .is_some_and(|picker| picker.query == query)
    });
}

fn click_ready(app: &mut Harness, key: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        app.rt.frame(1.0 / 60.0);
        if let Some((x, y)) = app.rt.find(key)
            && let Some((rect, opacity)) = app.rt.presented(key)
            && opacity > 0.95
            && rect[1] >= 0.0
            && let Some(hit) = app.rt.element_at(x, y)
            && (hit.key() == Some(key) || hit.path().contains(&format!("/{key}")))
        {
            app.rt.pointer_down(x, y);
            app.rt.pointer_up(x, y);
            app.rt.frame(1.0 / 60.0);
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "control {key} never became hittable: find={:?} presented={:?} hit={:?}",
            app.rt.find(key),
            app.rt.presented(key),
            app.rt
                .element_at(
                    app.rt.find(key).map(|point| point.0).unwrap_or(-1.0),
                    app.rt.find(key).map(|point| point.1).unwrap_or(-1.0)
                )
                .map(|hit| (hit.key().map(str::to_string), hit.path().to_string()))
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn click_emoji_label(app: &mut Harness, label: &str) {
    app.rt.frame(0.016);
    let key = app
        .rt
        .elements()
        .into_iter()
        .find(|element| {
            element
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("emoji-cell-"))
                && element.label.as_deref() == Some(label)
        })
        .and_then(|element| element.key)
        .unwrap_or_else(|| panic!("missing emoji {label}"));
    app.click(&key);
}

fn wait_suggestions(app: &mut Harness) {
    app.wait(|_| true);
    app.rt.frame(0.016);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while suggestion_ids(app).len() < 6 && std::time::Instant::now() < deadline {
        app.rt.frame(0.016);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn suggestion_ids(app: &Harness) -> Vec<String> {
    let mut ids: Vec<String> = app
        .rt
        .elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .filter_map(|element| {
            element
                .key
                .as_deref()
                .and_then(|key| key.strip_prefix("color-"))
                .filter(|id| *id != "more" && *id != "suggestions" && !id.starts_with("artwork-"))
                .map(str::to_string)
        })
        .collect();
    ids.sort();
    ids
}

fn workspace<'a>(app: &'a Harness, id: &str) -> &'a opul_core::MachineWorkspace {
    app.rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == id)
        .unwrap()
}

#[test]
fn bundled_picker_search_keyboard_and_licenses_stay_offline() {
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources/emoji/LICENSE-emojibase")
            .is_file()
    );
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources/emoji/LICENSE-frimousse")
            .is_file()
    );
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("new-workspace");
    wait_draft(&mut app);
    app.click("workspace-emoji");
    app.wait(picker_open);
    assert!(app.rt.find("emoji-search").is_some());
    assert!(app.rt.find("emoji-category-jump-0").is_some());
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "🐼");
    search_emoji(&mut app, "family man woman girl boy");
    click_emoji_label(&mut app, "family: man, woman, girl, boy");
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "👨‍👩‍👧‍👦");
    search_emoji(&mut app, "face");
    app.click("emoji-cell-0-0");
    let first = app.rt.state.workspace_form.as_ref().unwrap().emoji.clone();
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    app.rt.key(Key::Enter.into());
    app.rt.frame(0.016);
    assert_ne!(app.rt.state.workspace_form.as_ref().unwrap().emoji, first);
    let after_enter = app.rt.state.workspace_form.as_ref().unwrap().emoji.clone();
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    app.rt.key(Key::Text(" ".into()).into());
    app.rt.frame(0.016);
    assert_ne!(
        app.rt.state.workspace_form.as_ref().unwrap().emoji,
        after_enter
    );
    app.click("emoji-category-jump-3");
    app.rt.frame(0.016);
    assert!(
        app.rt
            .state
            .picker
            .as_ref()
            .and_then(|picker| picker.active)
            .is_some()
    );
    app.close();
}

#[test]
fn create_and_edit_share_picker_artwork_and_commit_exact_values() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    assert!(matches!(app.rt.state.look, crate::theme::Look::SoftEdge));
    let original = app.rt.state.snapshot.as_ref().unwrap().workspaces[0].clone();
    let folder = root.path().join("Studio");
    std::fs::create_dir(&folder).unwrap();

    app.click("new-workspace");
    wait_draft(&mut app);
    let draft_id = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .workspace_id
        .clone();
    let automatic = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .appearance
        .automatic_folder
        .clone();
    app.click("workspace-emoji");
    app.wait(picker_open);
    wait_suggestions(&mut app);
    let frozen = suggestion_ids(&app);
    assert_eq!(frozen.len(), 6);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    app.click("appearance-original");
    assert!(picker_open(&app.rt.state), "picker closed after Original");
    search_emoji(&mut app, "file folder");
    click_emoji_label(&mut app, "file folder");
    wait_suggestions(&mut app);
    assert_eq!(suggestion_ids(&app), frozen);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    app.click("appearance-original");
    app.click("icon-done");
    app.rt.frame(0.016);
    assert!(!picker_open(&app.rt.state));
    assert!(app.rt.state.workspace_form.is_some());
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "🐼");
    fill(&mut app, "workspace-name", "Studio");
    app.click("workspace-choose-folder");
    app.rt.resolve_file_dialog(Some(folder.clone())).unwrap();
    app.rt.frame(0.016);
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == draft_id && item.icon.value == "🐼")
            })
    });
    let created = workspace(&app, &draft_id).clone();
    assert_eq!(created.icon.kind, MachineWorkspaceIconKind::Emoji);
    assert_eq!(created.icon.value, "🐼");
    assert_eq!(
        created.appearance.preference,
        AppearancePreference::Original
    );
    assert_eq!(created.appearance.automatic_folder, automatic);
    assert!(
        labeled(&app, &format!("sidebar-artwork-{}", created.id))
            .unwrap()
            .contains("🐼")
    );
    assert!(
        labeled(&app, &format!("heading-artwork-{}", created.id))
            .unwrap()
            .contains("🐼")
    );
    app.click("destination");
    app.rt.frame(0.016);
    assert!(
        labeled(&app, &format!("destination-artwork-{}", created.id))
            .unwrap()
            .contains("🐼")
    );
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);

    app.click(&format!("workspace-{}", created.id));
    app.click(&format!("workspace-actions-{}", created.id));
    app.click("menu-edit-workspace");
    app.wait(|state| state.workspace_form.is_some());
    app.click("workspace-emoji");
    app.wait(picker_open);
    search_emoji(&mut app, "file folder");
    click_emoji_label(&mut app, "file folder");
    click_ready(&mut app, "appearance-automatic");
    assert_eq!(
        app.rt
            .state
            .workspace_form
            .as_ref()
            .unwrap()
            .appearance
            .preference,
        AppearancePreference::Automatic
    );
    app.click("icon-done");
    fill(&mut app, "workspace-name", " Atelier");
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.workspaces.iter().any(|item| {
                    item.id == created.id
                        && item.name.contains("Atelier")
                        && item.icon.value == "📁"
                })
            })
    });
    let edited = workspace(&app, &created.id);
    assert_eq!(edited.icon.value, "📁");
    assert_eq!(
        edited.appearance.preference,
        AppearancePreference::Automatic
    );
    assert_eq!(edited.appearance.automatic_folder, automatic);
    app.close();

    let restarted = Harness::open(root.path());
    let restored = workspace(&restarted, &created.id);
    assert_eq!(restored.icon.value, "📁");
    assert_eq!(
        restored.appearance.preference,
        AppearancePreference::Automatic
    );
    assert_eq!(restored.appearance.automatic_folder, automatic);
    assert_eq!(
        workspace(&restarted, &original.id).icon.value,
        original.icon.value
    );
    restarted.close();
}

#[test]
fn change_icon_drafts_cancel_save_custom_exclusions_and_restart() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    let before = workspace(&app, &workspace_id).clone();

    app.click(&format!("workspace-actions-{workspace_id}"));
    app.click("menu-change-icon");
    app.wait(picker_open);
    wait_suggestions(&mut app);
    let frozen = suggestion_ids(&app);
    assert_eq!(frozen.len(), 6);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    wait_suggestions(&mut app);
    let other = suggestion_ids(&app);
    assert_eq!(other.len(), 6);
    search_emoji(&mut app, "file folder");
    click_emoji_label(&mut app, "file folder");
    wait_suggestions(&mut app);
    assert_eq!(suggestion_ids(&app), frozen);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    wait_suggestions(&mut app);
    assert_eq!(suggestion_ids(&app), other);
    assert_eq!(workspace(&app, &workspace_id).icon.value, before.icon.value);
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(!picker_open(&app.rt.state));
    assert_eq!(workspace(&app, &workspace_id).icon.value, before.icon.value);
    assert!(focused(&app, &format!("workspace-actions-{workspace_id}")));

    app.click(&format!("workspace-actions-{workspace_id}"));
    app.click("menu-change-icon");
    app.wait(picker_open);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    app.click("appearance-custom");
    app.rt.frame(0.016);
    assert!(app.rt.find("custom-hue").is_some());
    app.click("custom-hue");
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    app.click("custom-back");
    app.rt.frame(0.016);
    assert!(app.rt.find("emoji-search").is_some());
    let custom = app
        .rt
        .state
        .icon_editor
        .as_ref()
        .unwrap()
        .appearance
        .clone();
    let AppearancePreference::Custom {
        hue,
        saturation,
        brightness,
    } = custom.preference
    else {
        panic!("custom treatment");
    };
    app.click("icon-save");
    app.wait(|state| {
        !state.busy()
            && state.icon_editor.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == workspace_id && item.icon.value == "🐼")
            })
    });
    let saved = workspace(&app, &workspace_id).clone();
    assert_eq!(
        saved.appearance.preference,
        AppearancePreference::Custom {
            hue,
            saturation,
            brightness
        }
    );
    assert_eq!(
        saved.appearance.automatic_folder,
        before.appearance.automatic_folder
    );
    assert!(
        description(&app, &format!("sidebar-artwork-{workspace_id}"))
            .unwrap()
            .contains(&format!("hue {hue}"))
    );

    app.click(&format!("workspace-actions-{workspace_id}"));
    app.click("menu-change-icon");
    app.wait(picker_open);
    search_emoji(&mut app, "white circle");
    click_emoji_label(&mut app, "white circle");
    assert!(
        picker_open(&app.rt.state),
        "picker closed after excluded emoji"
    );
    assert!(app.rt.find("icon-appearance").is_none());
    assert!(app.rt.find("appearance-original").is_none());
    assert!(
        app.rt.find("icon-save").is_some(),
        "save missing; picker keys: {:?}",
        app.rt
            .elements()
            .into_iter()
            .filter_map(|element| element.key)
            .filter(|key| key.contains("icon") || key.contains("emoji") || key.contains("save"))
            .collect::<Vec<_>>()
    );
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "⚪");
    app.click("icon-save");
    app.wait(|state| {
        state
            .icon_editor
            .as_ref()
            .is_some_and(|editor| editor.error.is_some())
            || (!state.busy()
                && state.snapshot.as_ref().is_some_and(|snapshot| {
                    snapshot
                        .workspaces
                        .iter()
                        .any(|item| item.id == workspace_id && item.icon.value.contains('⚪'))
                }))
    });
    assert!(
        app.rt.state.icon_editor.is_none(),
        "save error: {:?}",
        app.rt
            .state
            .icon_editor
            .as_ref()
            .and_then(|editor| editor.error.clone())
    );
    let excluded = workspace(&app, &workspace_id).clone();
    assert_eq!(excluded.appearance.preference, saved.appearance.preference);
    app.close();

    let mut restarted = Harness::open(root.path());
    let restored = workspace(&restarted, &workspace_id);
    assert!(restored.icon.value.contains('⚪'));
    assert_eq!(restored.appearance.preference, saved.appearance.preference);
    restarted.click(&format!("workspace-actions-{workspace_id}"));
    restarted.click("menu-change-icon");
    restarted.wait(picker_open);
    search_emoji(&mut restarted, "panda");
    click_emoji_label(&mut restarted, "panda");
    assert!(restarted.rt.find("saved-custom").is_some());
    restarted.click("saved-custom");
    restarted.rt.frame(0.016);
    assert!(
        picker_open(&restarted.rt.state),
        "picker closed after saved custom"
    );
    restarted.click("icon-save");
    restarted.wait(|state| {
        !state.busy()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == workspace_id && item.icon.value == "🐼")
            })
    });
    assert_eq!(
        workspace(&restarted, &workspace_id).appearance.preference,
        saved.appearance.preference
    );
    restarted.close();
}

fn recents(app: &Harness) -> Vec<String> {
    app.rt
        .state
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.recent_emoji.clone())
        .unwrap_or_default()
}

fn first_grid_emoji(app: &Harness) -> Option<String> {
    app.rt
        .state
        .picker
        .as_ref()
        .and_then(|picker| picker.rows.first())
        .and_then(|row| row.emojis.first())
        .map(|emoji| emoji.emoji.clone())
}

fn category_header(app: &Harness) -> Option<String> {
    let picker = app.rt.state.picker.as_ref()?;
    let category = picker.rows.first()?.category;
    if category == crate::emoji::RECENT_CATEGORY {
        return Some(crate::emoji::category_label(
            &crate::emoji::recent_category().label,
        ));
    }
    crate::emoji::categories()
        .iter()
        .find(|item| item.index == category)
        .map(|item| crate::emoji::category_label(&item.label))
}

fn preview_emoji(app: &Harness) -> Option<String> {
    labeled(app, "icon-preview").and_then(|label| {
        label
            .strip_prefix("Icon preview: ")
            .map(str::to_string)
            .or(Some(label))
    })
}

fn open_change_icon(app: &mut Harness, workspace_id: &str) {
    app.click(&format!("workspace-actions-{workspace_id}"));
    app.click("menu-change-icon");
    app.wait(picker_open);
}

fn save_appearance(
    app: &mut Harness,
    workspace_id: &str,
    emoji: &str,
    appearance: opul_core::WorkspaceAppearance,
) {
    let request_id = uuid::Uuid::new_v4().to_string();
    app.backend
        .client
        .execute(
            request_id.clone(),
            crate::backend::Command::SetAppearance(opul_core::MachineWorkspaceAppearanceRequest {
                request_id,
                workspace_id: workspace_id.to_string(),
                emoji: emoji.to_string(),
                appearance,
            }),
        )
        .unwrap();
    app.wait(|state| {
        !state.busy()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == workspace_id && item.icon.value == emoji)
            })
    });
}

fn capture_save_request(app: &mut Harness) -> String {
    app.click("icon-save");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if let Some(id) = app
            .rt
            .state
            .icon_editor
            .as_ref()
            .and_then(|editor| editor.request_id.clone())
        {
            return id;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "appearance save never recorded a request id"
        );
        app.rt.frame(0.016);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn skin_tones_and_successful_saves_populate_frozen_recents() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    open_change_icon(&mut app, &workspace_id);
    assert!(app.rt.find("skin-tone").is_none());
    search_emoji(&mut app, "woman technologist");
    click_emoji_label(&mut app, "woman technologist");
    assert!(app.rt.find("skin-tone").is_some());
    app.click("skin-tone-medium");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👩🏽‍💻");
    assert_eq!(preview_emoji(&app).as_deref(), Some("👩🏽‍💻"));
    app.click("icon-save");
    app.wait(|state| {
        !state.busy()
            && state.icon_editor.is_none()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.recent_emoji == ["👩🏽‍💻"])
    });
    open_change_icon(&mut app, &workspace_id);
    assert_eq!(category_header(&app).as_deref(), Some("Recently Used"));
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("👩🏽‍💻"));
    assert!(
        app.rt
            .elements()
            .into_iter()
            .any(|element| element.key.as_deref() == Some("skin-tone-medium") && element.focused)
            || labeled(&app, "skin-tone-medium").as_deref() == Some("Medium skin tone")
    );
    let frozen = recents(&app);
    let appearance = workspace(&app, &workspace_id).appearance.clone();
    save_appearance(&mut app, &workspace_id, "🐼", appearance);
    assert_eq!(recents(&app).first().map(String::as_str), Some("🐼"));
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("👩🏽‍💻"));
    assert_eq!(
        app.rt.state.picker.as_ref().unwrap().recent,
        frozen,
        "open picker must keep the frozen recent list"
    );
    app.close();
}

#[test]
fn tone_controls_are_local_through_search_custom_and_cancel() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    open_change_icon(&mut app, &workspace_id);
    for (search, label) in [
        ("panda", "panda"),
        ("family man woman girl boy", "family: man, woman, girl, boy"),
    ] {
        search_emoji(&mut app, search);
        click_emoji_label(&mut app, label);
        assert!(
            app.rt.find("skin-tone").is_none(),
            "{label} should not offer skin tones"
        );
    }
    search_emoji(&mut app, "thumbs up");
    click_emoji_label(&mut app, "thumbs up");
    assert!(app.rt.find("skin-tone-default").is_some());
    assert!(app.rt.find("skin-tone-dark").is_some());
    app.click("skin-tone-default");
    app.rt.frame(0.016);
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    assert!(focused(&app, "skin-tone-light"));
    app.rt.key(Key::Text(" ".into()).into());
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👍🏻");
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    assert!(focused(&app, "skin-tone-medium-light"));
    app.rt.key(Key::Enter.into());
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👍🏼");
    app.click("skin-tone-default");
    app.rt.frame(0.016);
    app.rt.key(Key::Right.into());
    app.rt.frame(0.016);
    assert!(focused(&app, "skin-tone-light"));
    app.rt.key(Key::Text(" ".into()).into());
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👍🏻");
    app.click("appearance-custom");
    app.rt.frame(0.016);
    app.click("custom-back");
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.picker.as_ref().unwrap().query, "thumbs up");
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👍🏻");
    assert!(recents(&app).is_empty());
    app.click("icon-cancel");
    app.rt.frame(0.016);
    assert!(recents(&app).is_empty());
    assert_ne!(workspace(&app, &workspace_id).icon.value, "👍🏻");
    app.close();
}

#[test]
fn failed_save_retry_lost_response_and_restart_keep_exact_tones() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    let backup = root.path().join("data/application-state.json.bak");
    if backup.exists() {
        std::fs::remove_file(&backup).unwrap();
    }
    std::fs::create_dir(&backup).unwrap();
    open_change_icon(&mut app, &workspace_id);
    search_emoji(&mut app, "woman technologist");
    click_emoji_label(&mut app, "woman technologist");
    app.click("skin-tone-dark");
    app.click("icon-save");
    app.wait(|state| {
        state
            .icon_editor
            .as_ref()
            .is_some_and(|editor| editor.error.is_some())
    });
    assert!(recents(&app).is_empty());
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👩🏿‍💻");
    app.click("icon-cancel");
    app.rt.frame(0.016);
    std::fs::remove_dir(&backup).unwrap();
    let _ = app.backend.finish();

    let mut app = Harness::open(root.path());
    open_change_icon(&mut app, &workspace_id);
    search_emoji(&mut app, "woman technologist");
    click_emoji_label(&mut app, "woman technologist");
    app.click("skin-tone-dark");
    let request_id = capture_save_request(&mut app);
    app.wait(|state| {
        !state.busy()
            && state.icon_editor.is_none()
            && state
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.recent_emoji == ["👩🏿‍💻"])
    });
    let appearance = workspace(&app, &workspace_id).appearance.clone();
    app.backend
        .client
        .execute(
            request_id.clone(),
            crate::backend::Command::SetAppearance(opul_core::MachineWorkspaceAppearanceRequest {
                request_id,
                workspace_id: workspace_id.clone(),
                emoji: "👩🏿‍💻".into(),
                appearance,
            }),
        )
        .unwrap();
    app.wait(|state| !state.busy());
    assert_eq!(recents(&app), vec!["👩🏿‍💻".to_string()]);
    app.close();

    let mut restarted = Harness::open(root.path());
    assert_eq!(recents(&restarted), vec!["👩🏿‍💻".to_string()]);
    assert_eq!(workspace(&restarted, &workspace_id).icon.value, "👩🏿‍💻");
    open_change_icon(&mut restarted, &workspace_id);
    assert_eq!(first_grid_emoji(&restarted).as_deref(), Some("👩🏿‍💻"));
    restarted.click("icon-save");
    restarted.wait(|state| !state.busy() && state.icon_editor.is_none());
    assert_eq!(recents(&restarted), vec!["👩🏿‍💻".to_string()]);
    restarted.close();
}

#[test]
fn creation_keeps_nested_tone_choices_and_records_only_successful_retry() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    app.click("new-workspace");
    wait_draft(&mut app);
    fill(&mut app, "workspace-name", "Hands");
    app.click("workspace-emoji");
    app.wait(picker_open);
    search_emoji(&mut app, "thumbs up");
    click_emoji_label(&mut app, "thumbs up");
    app.click("skin-tone-medium-dark");
    app.rt.frame(0.016);
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(!picker_open(&app.rt.state));
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "👍🏾");
    assert!(focused(&app, "workspace-emoji"));
    assert!(recents(&app).is_empty());
    app.click("workspace-cancel");
    app.wait(|state| state.workspace_form.is_none());
    assert!(recents(&app).is_empty());

    app.click("new-workspace");
    wait_draft(&mut app);
    fill(&mut app, "workspace-name", "Hands");
    let folder = root.path().join("Hands");
    std::fs::create_dir(&folder).unwrap();
    app.click("workspace-choose-folder");
    app.rt.resolve_file_dialog(Some(folder.clone())).unwrap();
    app.rt.frame(0.016);
    app.click("workspace-emoji");
    app.wait(picker_open);
    search_emoji(&mut app, "thumbs up");
    click_emoji_label(&mut app, "thumbs up");
    app.click("skin-tone-medium-dark");
    app.click("icon-done");
    let draft_id = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .workspace_id
        .clone();
    let original_folder = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .folder_id
        .clone();
    let existing_folder = app.rt.state.snapshot.as_ref().unwrap().workspaces[0].folders[0]
        .id
        .clone();
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = existing_folder;
    app.click("workspace-save");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.error.is_some())
    });
    assert!(recents(&app).is_empty());
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "👍🏾");
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = original_folder;
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.recent_emoji == ["👍🏾"]
                    && snapshot
                        .workspaces
                        .iter()
                        .any(|item| item.id == draft_id && item.icon.value == "👍🏾")
            })
    });
    app.close();

    let mut restarted = Harness::open(root.path());
    assert_eq!(recents(&restarted), vec!["👍🏾".to_string()]);
    open_change_icon(&mut restarted, &draft_id);
    assert_eq!(first_grid_emoji(&restarted).as_deref(), Some("👍🏾"));
    restarted.close();
}

#[test]
fn recent_variants_are_searchable_keyboard_selectable_and_keep_unicode() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    let appearance = workspace(&app, &workspace_id).appearance.clone();
    for emoji in ["👍🏿", "🏳️‍🌈", "🫱🏿‍🫲🏻", "🫱🏻‍🫲🏿", "👩🏽‍💻"]
    {
        save_appearance(&mut app, &workspace_id, emoji, appearance.clone());
    }
    assert_eq!(
        recents(&app),
        vec![
            "👩🏽‍💻".to_string(),
            "🫱🏻‍🫲🏿".to_string(),
            "🫱🏿‍🫲🏻".to_string(),
            "🏳️‍🌈".to_string(),
            "👍🏿".to_string()
        ]
    );
    open_change_icon(&mut app, &workspace_id);
    search_emoji(&mut app, "handshake");
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("🫱🏻‍🫲🏿"));
    app.click("emoji-cell-0-0");
    app.rt.key(Key::Enter.into());
    app.rt.frame(0.016);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "🫱🏻‍🫲🏿");
    let handshake_label = app
        .rt
        .state
        .picker
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .flat_map(|row| row.emojis.iter())
        .find(|emoji| emoji.emoji == "🫱🏿‍🫲🏻")
        .map(|emoji| emoji.label.clone())
        .expect("mixed-tone handshake recent");
    click_emoji_label(&mut app, &handshake_label);
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "🫱🏿‍🫲🏻");
    search_emoji(&mut app, "");
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("👩🏽‍💻"));
    app.click("emoji-cell-0-0");
    assert_eq!(app.rt.state.icon_editor.as_ref().unwrap().emoji, "👩🏽‍💻");
    app.click("icon-save");
    app.wait(|state| !state.busy() && state.icon_editor.is_none());
    assert_eq!(
        recents(&app),
        vec![
            "👩🏽‍💻".to_string(),
            "🫱🏻‍🫲🏿".to_string(),
            "🫱🏿‍🫲🏻".to_string(),
            "🏳️‍🌈".to_string(),
            "👍🏿".to_string()
        ]
    );
    app.close();
}

#[test]
fn recent_history_is_bounded_and_usable_at_the_minimum_window() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    let appearance = workspace(&app, &workspace_id).appearance.clone();
    let seeded = [
        "🐱",
        "🐶",
        "🍎",
        "🌈",
        "✨",
        "🌱",
        "💻",
        "📷",
        "🎨",
        "🎮",
        "📚",
        "🎵",
        "🎬",
        "💼",
        "🏠",
        "📁",
        "🐼",
        "👨‍👩‍👧‍👦",
        "🏳️‍🌈",
        "🫱🏻‍🫲🏿",
        "👍🏿",
        "👩🏽‍💻",
        "🚀",
        "⭐",
        "🔥",
    ];
    for emoji in seeded {
        save_appearance(&mut app, &workspace_id, emoji, appearance.clone());
    }
    assert_eq!(recents(&app).len(), 24);
    assert_eq!(recents(&app).first().map(String::as_str), Some("🔥"));
    assert!(!recents(&app).iter().any(|emoji| emoji == "🐱"));
    open_change_icon(&mut app, &workspace_id);
    search_emoji(&mut app, "rocket");
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("🚀"));
    app.click("emoji-cell-0-0");
    app.click("icon-save");
    app.wait(|state| {
        !state.busy()
            && state.icon_editor.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.recent_emoji.first().map(String::as_str) == Some("🚀")
            })
    });
    assert_eq!(recents(&app).len(), 24);
    assert_eq!(recents(&app)[1], "🔥");
    app.rt.set_viewport((560.0, 540.0), 1.0);
    app.rt.set_system_reduced_motion(true);
    app.rt.frame(0.016);
    app.click("open-navigation");
    open_change_icon(&mut app, &workspace_id);
    assert!(app.rt.find("emoji-search").is_some());
    assert!(app.rt.find("icon-save").is_some());
    search_emoji(&mut app, "woman technologist");
    assert_eq!(first_grid_emoji(&app).as_deref(), Some("👩🏽‍💻"));
    app.click("icon-cancel");
    app.close();

    let restarted = Harness::open(root.path());
    assert_eq!(recents(&restarted).first().map(String::as_str), Some("🚀"));
    assert_eq!(recents(&restarted).len(), 24);
    restarted.close();
}

#[test]
fn nested_escape_drafts_failures_and_unrelated_updates_keep_appearance() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Harness::open(root.path());
    let workspace_id = app.rt.state.snapshot.as_ref().unwrap().workspaces[0]
        .id
        .clone();
    app.click("new-workspace");
    wait_draft(&mut app);
    app.click("workspace-emoji");
    app.wait(picker_open);
    wait_suggestions(&mut app);
    let frozen = suggestion_ids(&app);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    app.rt.frame(0.05);
    app.rt.frame(0.05);
    search_emoji(&mut app, "file folder");
    click_emoji_label(&mut app, "file folder");
    wait_suggestions(&mut app);
    assert_eq!(suggestion_ids(&app), frozen);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "🐼");
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(!picker_open(&app.rt.state));
    assert!(app.rt.state.workspace_form.is_some());
    assert!(focused(&app, "workspace-emoji"));
    app.rt.key(Key::Escape.into());
    app.rt.frame(0.016);
    assert!(app.rt.state.workspace_form.is_none());
    app.wait(|_| true);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while app.rt.find("new-workspace").is_none() && std::time::Instant::now() < deadline {
        app.rt.frame(0.016);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let pos = app
        .rt
        .find("new-workspace")
        .expect("new-workspace after cancel");
    app.rt.pointer_down(pos.0, pos.1);
    app.rt.pointer_up(pos.0, pos.1);
    app.rt.frame(0.016);
    wait_draft(&mut app);
    let draft_id = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .workspace_id
        .clone();
    app.click("workspace-emoji");
    app.wait(picker_open);
    search_emoji(&mut app, "panda");
    click_emoji_label(&mut app, "panda");
    app.click("appearance-original");
    app.click("icon-done");
    fill(&mut app, "workspace-name", "Retry");
    let folder = root.path().join("Retry");
    std::fs::create_dir(&folder).unwrap();
    app.click("workspace-choose-folder");
    app.rt.resolve_file_dialog(Some(folder.clone())).unwrap();
    app.rt.frame(0.016);
    let existing_folder = app.rt.state.snapshot.as_ref().unwrap().workspaces[0].folders[0]
        .id
        .clone();
    let original_folder = app
        .rt
        .state
        .workspace_form
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .folder_id
        .clone();
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = existing_folder;
    app.click("workspace-save");
    app.wait(|state| {
        state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.error.is_some())
    });
    assert_eq!(
        app.rt
            .state
            .workspace_form
            .as_ref()
            .unwrap()
            .draft
            .as_ref()
            .unwrap()
            .workspace_id,
        draft_id
    );
    assert_eq!(app.rt.state.workspace_form.as_ref().unwrap().emoji, "🐼");
    assert!(
        app.rt
            .state
            .snapshot
            .as_ref()
            .unwrap()
            .workspaces
            .iter()
            .all(|item| item.id != draft_id)
    );
    app.rt
        .state
        .workspace_form
        .as_mut()
        .unwrap()
        .draft
        .as_mut()
        .unwrap()
        .folder_id = original_folder;
    app.click("workspace-save");
    app.wait(|state| {
        !state.busy()
            && state.workspace_form.is_none()
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .workspaces
                    .iter()
                    .any(|item| item.id == draft_id && item.icon.value == "🐼")
            })
    });
    let request_id = app
        .rt
        .state
        .snapshot
        .as_ref()
        .unwrap()
        .workspaces
        .iter()
        .find(|item| item.id == draft_id)
        .unwrap()
        .appearance
        .clone();
    app.click(&format!("workspace-actions-{workspace_id}"));
    app.click("menu-edit-workspace");
    app.wait(|state| state.workspace_form.is_some());
    app.click("workspace-save");
    app.wait(|state| !state.busy() && state.workspace_form.is_none());
    assert_eq!(workspace(&app, &draft_id).appearance, request_id);

    app.rt.set_viewport((560.0, 540.0), 1.0);
    app.rt.set_system_reduced_motion(true);
    app.rt.frame(0.016);
    app.click("open-navigation");
    app.click("new-workspace");
    wait_draft(&mut app);
    app.click("workspace-emoji");
    app.wait(picker_open);
    assert!(app.rt.find("emoji-search").is_some());
    assert!(app.rt.find("icon-done").is_some());
    app.click("icon-done");
    app.click("workspace-cancel");
    app.close();
}
