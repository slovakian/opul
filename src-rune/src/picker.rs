//! Shared Workspace emoji and appearance picker for create, edit, and Change icon.
use crate::appearance::{
    can_treat_emoji, color_suggestions, custom_from_preview, emoji_treatment, is_folder_emoji,
    treatment_label, workspace_emoji,
};
use crate::components::{button, field};
use crate::emoji::{
    EmojiPosition, NavKey, RECENT_CATEGORY, category_label, cell_chosen, cell_key, find_sequence,
    navigate, recent_category, session_rows, skin_tone_choices,
};
use crate::model::State;
use crate::theme::{BODY, CAPTION, NAME, Theme};
use opul_core::{AppearancePreference, FolderTreatment, WorkspaceAppearance};
use rune::{El, ScrollSpec, TextEdit, Tx, col, row, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerOrigin {
    Form,
    Editor,
}

pub struct PickerSession {
    pub origin: PickerOrigin,
    pub workspace_id: String,
    pub search: TextEdit,
    pub query: String,
    pub rows: Vec<crate::emoji::EmojiRow>,
    pub active: Option<EmojiPosition>,
    pub custom: bool,
    pub expanded: bool,
    pub folder: Vec<FolderTreatment>,
    pub other: Vec<FolderTreatment>,
    pub saved_preference: AppearancePreference,
    pub recent: Vec<String>,
}

impl PickerSession {
    pub fn open(
        origin: PickerOrigin,
        workspace_id: String,
        appearance: &WorkspaceAppearance,
        emoji: &str,
        recent: Vec<String>,
    ) -> Self {
        let other_seed = uuid::Uuid::new_v4().as_u128() as u32;
        let (folder, other) = color_suggestions(&workspace_id, appearance, other_seed);
        let rows = session_rows("", &recent);
        let active = find_sequence(&rows, emoji).map(|(position, _)| position);
        Self {
            origin,
            workspace_id,
            search: TextEdit::new(""),
            query: String::new(),
            rows,
            active,
            custom: false,
            expanded: false,
            folder,
            other,
            saved_preference: appearance.preference.clone(),
            recent,
        }
    }

    pub fn refresh_rows(&mut self) {
        self.query = self.search.text.clone();
        self.rows = session_rows(&self.query, &self.recent);
        self.active = None;
    }
}

pub struct IconEditor {
    pub workspace_id: String,
    pub emoji: String,
    pub appearance: WorkspaceAppearance,
    pub request_id: Option<String>,
    pub submitted: Option<String>,
    pub error: Option<String>,
    pub loading: bool,
}

pub fn current_draft(state: &State) -> Option<(String, WorkspaceAppearance, String)> {
    if let Some(editor) = &state.icon_editor {
        return Some((
            editor.emoji.clone(),
            editor.appearance.clone(),
            editor.workspace_id.clone(),
        ));
    }
    let form = state.workspace_form.as_ref()?;
    let draft = form.draft.as_ref()?;
    Some((
        form.emoji.clone(),
        form.appearance.clone(),
        draft.workspace_id.clone(),
    ))
}

fn set_draft(state: &mut State, emoji: String, appearance: WorkspaceAppearance) {
    if let Some(editor) = &mut state.icon_editor {
        editor.emoji = emoji;
        editor.appearance = appearance;
        return;
    }
    if let Some(form) = &mut state.workspace_form {
        form.emoji = emoji;
        form.appearance = appearance;
        if let Some(draft) = &mut form.draft {
            draft.appearance = form.appearance.clone();
        }
    }
}

pub fn open_form_picker(state: &mut State) {
    let Some((emoji, appearance, workspace_id)) = current_draft(state) else {
        return;
    };
    state.picker = Some(PickerSession::open(
        PickerOrigin::Form,
        workspace_id,
        &appearance,
        &emoji,
        frozen_recents(state),
    ));
}

fn frozen_recents(state: &State) -> Vec<String> {
    state
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.recent_emoji.clone())
        .unwrap_or_default()
}

pub fn close_picker(state: &mut State, discard_editor: bool) {
    let origin = state.picker.as_ref().map(|picker| picker.origin);
    state.picker = None;
    if discard_editor && origin == Some(PickerOrigin::Editor) {
        state.icon_editor = None;
    }
}

pub fn choose_emoji(state: &mut State, emoji: String) {
    let Some((_, mut appearance, _)) = current_draft(state) else {
        return;
    };
    if is_folder_emoji(&emoji) && appearance.automatic_folder.is_none() {
        appearance.automatic_folder = state
            .workspace_form
            .as_ref()
            .and_then(|form| form.draft.as_ref())
            .and_then(|draft| draft.appearance.automatic_folder.clone())
            .or_else(|| {
                state
                    .icon_editor
                    .as_ref()
                    .and_then(|editor| editor.appearance.automatic_folder.clone())
            });
    }
    set_draft(state, emoji.clone(), appearance);
    if let Some(picker) = &mut state.picker {
        picker.active = find_sequence(&picker.rows, &emoji).map(|(position, _)| position);
    }
}

pub fn set_preference(state: &mut State, preference: AppearancePreference) {
    let Some((emoji, mut appearance, _)) = current_draft(state) else {
        return;
    };
    appearance.preference = preference;
    set_draft(state, emoji, appearance);
}

pub fn enter_custom(state: &mut State) {
    let Some((emoji, appearance, _)) = current_draft(state) else {
        return;
    };
    if !can_treat_emoji(&emoji) {
        return;
    }
    let preference = custom_from_preview(&emoji, &appearance);
    set_preference(state, preference);
    if let Some(picker) = &mut state.picker {
        picker.custom = true;
    }
}

pub fn leave_custom(state: &mut State) {
    if let Some(picker) = &mut state.picker {
        picker.custom = false;
    }
}

pub fn set_custom_value(state: &mut State, channel: CustomChannel, value: u16) {
    let Some((emoji, mut appearance, _)) = current_draft(state) else {
        return;
    };
    let AppearancePreference::Custom {
        hue,
        saturation,
        brightness,
    } = &mut appearance.preference
    else {
        return;
    };
    match channel {
        CustomChannel::Hue => *hue = value.min(359),
        CustomChannel::Saturation => *saturation = value.min(1000),
        CustomChannel::Brightness => *brightness = value.clamp(50, 150),
    }
    set_draft(state, emoji, appearance);
}

#[derive(Clone, Copy)]
pub enum CustomChannel {
    Hue,
    Saturation,
    Brightness,
}

pub fn picker_overlay(state: &State, theme: &Theme) -> Option<El> {
    let picker = state.picker.as_ref()?;
    let (emoji, appearance, _) = current_draft(state)?;
    let trigger = match picker.origin {
        PickerOrigin::Form => "workspace-emoji".to_string(),
        PickerOrigin::Editor => format!("workspace-actions-{}", picker.workspace_id),
    };
    let title = match picker.origin {
        PickerOrigin::Form => "Choose workspace icon",
        PickerOrigin::Editor => "Change icon",
    };
    let treatment = emoji_treatment(&emoji, &appearance);
    let preview_label = crate::emoji::details(&emoji)
        .map(|item| item.label.clone())
        .unwrap_or_else(|| emoji.clone());
    let preview = row()
        .gap(8.0)
        .center_y()
        .child(crate::appearance::artwork(
            "icon-preview-artwork",
            &emoji,
            &appearance,
            NAME,
        ))
        .child(
            col()
                .child(text("Selected icon").font(CAPTION).color(theme.muted))
                .child(
                    text(format!("Icon preview: {preview_label}"))
                        .key("icon-preview")
                        .label(format!("Icon preview: {emoji}"))
                        .description(treatment_label(treatment.as_ref()))
                        .font(BODY)
                        .color(theme.text),
                ),
        );
    let (browse, colors) = if picker.custom && can_treat_emoji(&emoji) {
        (custom_panel(state, &emoji, &appearance, theme), None)
    } else {
        (
            browse_panel(picker, &emoji, theme),
            can_treat_emoji(&emoji).then(|| color_panel(picker, &emoji, &appearance, theme)),
        )
    };
    let actions = if let Some(editor) = &state.icon_editor {
        let mut actions = col().gap(6.0).w_full();
        if let Some(error) = &editor.error {
            actions = actions.child(text(error).role("alert").font(BODY).color(theme.danger));
        }
        actions.child(
            row()
                .gap(8.0)
                .child(button(
                    "icon-cancel",
                    "Cancel",
                    !state.busy(),
                    theme,
                    |s: &mut State, _| close_picker(s, true),
                ))
                .child(button(
                    "icon-save",
                    "Save",
                    !state.busy() && !editor.loading,
                    theme,
                    |s: &mut State, _| s.save_icon_editor(),
                )),
        )
    } else {
        col().child(button(
            "icon-done",
            "Done",
            true,
            theme,
            |s: &mut State, _| close_picker(s, false),
        ))
    };
    Some(
        col()
            .key(format!("emoji-picker-{}", picker.workspace_id))
            .role("dialog")
            .label(title)
            .focus_group()
            .focus_return(&trigger)
            .modal(true, |s: &mut State| {
                let editor = s
                    .picker
                    .as_ref()
                    .is_some_and(|picker| picker.origin == PickerOrigin::Editor);
                close_picker(s, editor);
            })
            .anchored_fit(&trigger, rune::Side::Bottom, rune::Align::Start, 6.0)
            .w(336.0)
            .h(420.0)
            .min_h(0.0)
            .padding(10.0)
            .gap(8.0)
            .radius(theme.look.radius())
            .fill(theme.surface)
            .border(1.0, theme.border)
            .shadow(4.0, 12.0, rune::Color::BLACK.alpha(0.15))
            .child(text(title).font(NAME).color(theme.text))
            .child(preview)
            .child(
                col()
                    .key("emoji-picker-body")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(browse),
            )
            .children(colors)
            .child(actions),
    )
}

fn browse_panel(picker: &PickerSession, emoji: &str, theme: &Theme) -> El {
    let mut panel = col().gap(8.0).w_full().grow(1.0).min_h(0.0);
    panel = panel.child(
        row().w_full().child(
            field(
                "emoji-search",
                "Search emoji",
                "Search emoji…",
                &picker.search,
                true,
                theme,
            )
            .autofocus()
            .on_edit(|s: &mut State| &mut s.picker.as_mut().expect("picker").search)
            .on_key(|s: &mut State, key, tx| handle_search_key(s, key, tx)),
        ),
    );
    let tones = skin_tone_choices(emoji);
    if !tones.is_empty() {
        let mut group = row()
            .key("skin-tone")
            .role("group")
            .label("Skin tone")
            .gap(4.0)
            .w_full();
        for choice in &tones {
            let selected = crate::emoji::presentation_key(&choice.emoji)
                == crate::emoji::presentation_key(emoji);
            let value = choice.emoji.clone();
            let tone = choice.emoji.clone();
            group = group.child(
                button(
                    &format!("skin-tone-{}", choice.key),
                    &choice.emoji,
                    true,
                    theme,
                    move |s: &mut State, _| choose_emoji(s, value.clone()),
                )
                .label(&choice.label)
                .w(32.0)
                .px(0.0)
                .focus_selected(selected)
                .on_key(move |s: &mut State, key, tx| handle_tone_key(s, key, tx, &tone)),
            );
        }
        panel = panel.child(group);
    }
    let categories = picker_categories(picker);
    let mut category_tabs = row()
        .key("emoji-categories")
        .role("tablist")
        .label("Emoji categories")
        .gap(4.0)
        .w_full();
    for category in &categories {
        if !picker
            .rows
            .iter()
            .any(|emoji_row| emoji_row.category == category.index)
        {
            continue;
        }
        let index = category.index;
        category_tabs = category_tabs.child(
            button(
                &format!("emoji-category-jump-{}", category.index),
                &category_label(&category.label),
                true,
                theme,
                move |s: &mut State, tx| jump_category(s, index, tx),
            )
            .role("tab")
            .h(24.0)
            .px(6.0),
        );
    }
    panel = panel.child(
        col()
            .key("emoji-category-strip")
            .w_full()
            .h(28.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(category_tabs),
    );
    let mut grid = col()
        .key("emoji-grid")
        .role("grid")
        .label("Emoji categories")
        .w_full()
        .gap(4.0)
        .on_key(|s: &mut State, key, tx| handle_grid_key(s, key, tx));
    if picker.rows.is_empty() {
        grid = grid.child(text("No emoji found.").font(CAPTION).color(theme.muted));
    }
    let mut last_category = None;
    for (row_index, emoji_row) in picker.rows.iter().enumerate() {
        if last_category != Some(emoji_row.category) {
            last_category = Some(emoji_row.category);
            if let Some(category) = categories
                .iter()
                .find(|category| category.index == emoji_row.category)
            {
                grid = grid.child(
                    text(category_label(&category.label))
                        .key(format!("emoji-category-{}", category.index))
                        .font(CAPTION)
                        .color(theme.muted),
                );
            }
        }
        let mut line = row()
            .key(format!("emoji-row-{row_index}"))
            .role("row")
            .gap(2.0);
        for (column, item) in emoji_row.emojis.iter().enumerate() {
            let selected = cell_chosen(&item.emoji, emoji);
            let active = picker.active
                == Some(EmojiPosition {
                    row: row_index,
                    column,
                });
            let value = item.emoji.clone();
            let cell = cell_key(EmojiPosition {
                row: row_index,
                column,
            });
            line = line.child(
                button(&cell, &item.emoji, true, theme, move |s: &mut State, _| {
                    choose_emoji(s, value.clone())
                })
                .role("gridcell")
                .label(&item.label)
                .w(32.0)
                .px(0.0)
                .focus_selected(selected || active)
                .on_key(|s: &mut State, key, tx| handle_grid_key(s, key, tx)),
            );
        }
        grid = grid.child(line);
    }
    panel = panel.child(
        col()
            .key("emoji-viewport")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(grid),
    );
    panel
}

fn color_panel(
    picker: &PickerSession,
    emoji: &str,
    appearance: &WorkspaceAppearance,
    theme: &Theme,
) -> El {
    let folder = is_folder_emoji(emoji);
    let choices = if folder {
        &picker.folder
    } else {
        &picker.other
    };
    let visible = if picker.expanded {
        choices.as_slice()
    } else {
        &choices[..choices.len().min(6)]
    };
    let remaining = choices.len().saturating_sub(visible.len());
    let mut panel = col()
        .key("icon-appearance")
        .role("group")
        .label("Icon appearance")
        .gap(6.0)
        .w_full();
    let mut header = row().w_full().gap(8.0).center_y().child(
        text("Color suggestions")
            .font(CAPTION)
            .color(theme.muted)
            .grow(1.0),
    );
    if remaining > 0 {
        header = header.child(button(
            "color-more",
            &format!("+{remaining}"),
            true,
            theme,
            |s: &mut State, _| {
                if let Some(picker) = &mut s.picker {
                    picker.expanded = true;
                }
            },
        ));
    }
    panel = panel.child(header);
    let mut suggestions = row()
        .key("color-suggestions")
        .role("group")
        .label("Color suggestions")
        .gap(6.0);
    for (index, treatment) in visible.iter().enumerate() {
        let selected = matches!(
            &appearance.preference,
            AppearancePreference::Preset { treatment: saved } if saved.preset_id == treatment.preset_id
        );
        let choice = treatment.clone();
        let preview = WorkspaceAppearance {
            automatic_folder: appearance.automatic_folder.clone(),
            preference: AppearancePreference::Preset {
                treatment: treatment.clone(),
            },
        };
        suggestions = suggestions.child(
            button(
                &format!("color-{}", treatment.preset_id),
                &treatment.preset_id,
                true,
                theme,
                move |s: &mut State, _| {
                    set_preference(
                        s,
                        AppearancePreference::Preset {
                            treatment: choice.clone(),
                        },
                    )
                },
            )
            .label(if folder {
                format!("Preview {} Treatment", capitalize(&treatment.preset_id))
            } else {
                format!("color suggestion {}", index + 1)
            })
            .w(36.0)
            .px(0.0)
            .focus_selected(selected)
            .child(crate::appearance::artwork(
                &format!("color-artwork-{}", treatment.preset_id),
                emoji,
                &preview,
                CAPTION,
            )),
        );
    }
    panel = panel.child(suggestions);
    let mut options = row().gap(6.0).w_full();
    options = options.child(
        button(
            "appearance-original",
            "Original",
            true,
            theme,
            |s: &mut State, _| set_preference(s, AppearancePreference::Original),
        )
        .grow(1.0)
        .focus_selected(matches!(
            appearance.preference,
            AppearancePreference::Original
        )),
    );
    if folder {
        options = options.child(
            button(
                "appearance-automatic",
                "Automatic",
                true,
                theme,
                |s: &mut State, _| set_preference(s, AppearancePreference::Automatic),
            )
            .grow(1.0)
            .focus_selected(matches!(
                appearance.preference,
                AppearancePreference::Automatic
            )),
        );
    }
    options = options.child(
        button(
            "appearance-custom",
            "Custom",
            true,
            theme,
            |s: &mut State, _| enter_custom(s),
        )
        .grow(1.0)
        .focus_selected(matches!(
            appearance.preference,
            AppearancePreference::Custom { .. }
        )),
    );
    panel = panel.child(options);
    if let AppearancePreference::Custom {
        hue,
        saturation,
        brightness,
    } = picker.saved_preference
    {
        panel = panel.child(button(
            "saved-custom",
            "Saved custom treatment",
            true,
            theme,
            move |s: &mut State, _| {
                set_preference(
                    s,
                    AppearancePreference::Custom {
                        hue,
                        saturation,
                        brightness,
                    },
                )
            },
        ));
    }
    panel
}

fn custom_panel(
    _state: &State,
    emoji: &str,
    appearance: &WorkspaceAppearance,
    theme: &Theme,
) -> El {
    let AppearancePreference::Custom {
        hue,
        saturation,
        brightness,
    } = appearance.preference
    else {
        return col();
    };
    col()
        .key("custom-treatment")
        .gap(8.0)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(button(
            "custom-back",
            "Back to emoji browsing",
            true,
            theme,
            |s: &mut State, _| leave_custom(s),
        ))
        .child(text("Custom treatment").font(BODY).color(theme.text))
        .child(crate::appearance::artwork(
            "custom-preview",
            emoji,
            appearance,
            NAME,
        ))
        .child(slider(
            "custom-hue",
            "Hue",
            hue,
            0,
            359,
            theme,
            CustomChannel::Hue,
        ))
        .child(slider(
            "custom-saturation",
            "Saturation",
            saturation,
            0,
            1000,
            theme,
            CustomChannel::Saturation,
        ))
        .child(slider(
            "custom-brightness",
            "Brightness",
            brightness,
            50,
            150,
            theme,
            CustomChannel::Brightness,
        ))
}

fn slider(
    key: &str,
    label: &str,
    value: u16,
    min: u16,
    max: u16,
    theme: &Theme,
    channel: CustomChannel,
) -> El {
    let span = f32::from(max.saturating_sub(min).max(1));
    let fraction = f32::from(value.saturating_sub(min)) / span;
    col()
        .gap(4.0)
        .child(text(label).font(CAPTION).color(theme.muted))
        .child(
            row()
                .key(key)
                .role("slider")
                .label(label)
                .w_full()
                .h(20.0)
                .radius(6.0)
                .fill(theme.control)
                .focusable(true)
                .focus_ring(2.0, 2.0, theme.focus)
                .range_value(f64::from(value), f64::from(min), f64::from(max))
                .range_step(1.0)
                .child(
                    rune::el()
                        .w_frac(fraction.clamp(0.0, 1.0))
                        .h_full()
                        .fill(theme.focus)
                        .a11y_hidden(),
                )
                .on_step(move |s: &mut State, delta, _| {
                    nudge_custom(s, channel, delta);
                })
                .on_step_limit(move |s: &mut State, end, _| {
                    set_custom_value(s, channel, if end { max } else { min });
                })
                .on_drag(move |s: &mut State, drag, _| {
                    if drag.cancelled() {
                        return;
                    }
                    let width = drag.w.max(1.0);
                    let fraction = (drag.x / width).clamp(0.0, 1.0);
                    let next = min + ((f32::from(max - min) * fraction).round() as u16);
                    set_custom_value(s, channel, next);
                }),
        )
}

fn nudge_custom(state: &mut State, channel: CustomChannel, delta: i32) {
    let Some((_, appearance, _)) = current_draft(state) else {
        return;
    };
    let AppearancePreference::Custom {
        hue,
        saturation,
        brightness,
    } = appearance.preference
    else {
        return;
    };
    let (value, min, max) = match channel {
        CustomChannel::Hue => (hue, 0, 359),
        CustomChannel::Saturation => (saturation, 0, 1000),
        CustomChannel::Brightness => (brightness, 50, 150),
    };
    let next = (i32::from(value) + delta).clamp(min, max) as u16;
    set_custom_value(state, channel, next);
}

fn picker_categories(picker: &PickerSession) -> Vec<crate::emoji::EmojiCategory> {
    let mut categories = Vec::new();
    if picker
        .rows
        .iter()
        .any(|emoji_row| emoji_row.category == RECENT_CATEGORY)
    {
        categories.push(recent_category());
    }
    categories.extend(crate::emoji::categories().iter().cloned());
    categories
}

fn handle_tone_key(state: &mut State, key: &rune::KeyEvent, tx: &mut Tx, choice: &str) -> bool {
    let activate = matches!(&key.key, rune::Key::Enter)
        || matches!(&key.key, rune::Key::Text(text) if text == " ");
    if activate {
        if key.mods != rune::Mods::default() {
            return false;
        }
        if !tx.key_repeat() {
            choose_emoji(state, choice.to_string());
        }
        return true;
    }
    let Some((emoji, _, _)) = current_draft(state) else {
        return false;
    };
    let choices = skin_tone_choices(&emoji);
    if choices.is_empty() {
        return false;
    }
    let current = choices.iter().position(|choice| {
        crate::emoji::presentation_key(&choice.emoji) == crate::emoji::presentation_key(&emoji)
    });
    let next = match key.key {
        rune::Key::Right => current
            .map(|index| (index + 1).min(choices.len() - 1))
            .or(Some(0)),
        rune::Key::Left => current.map(|index| index.saturating_sub(1)).or(Some(0)),
        rune::Key::Home => Some(0),
        rune::Key::End => Some(choices.len() - 1),
        _ => return false,
    };
    let Some(index) = next else {
        return false;
    };
    tx.focus_when_shown(format!("skin-tone-{}", choices[index].key), true);
    true
}

fn jump_category(state: &mut State, category: i32, tx: &mut Tx) {
    let Some(picker) = &mut state.picker else {
        return;
    };
    let Some(row) = picker
        .rows
        .iter()
        .position(|emoji_row| emoji_row.category == category)
    else {
        return;
    };
    picker.active = Some(EmojiPosition { row, column: 0 });
    let key = cell_key(EmojiPosition { row, column: 0 });
    tx.focus_when_shown(key.clone(), true);
    tx.scroll_into_view(key);
}

fn handle_search_key(state: &mut State, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if let Some(picker) = &mut state.picker
        && picker.search.text != picker.query
    {
        picker.refresh_rows();
    }
    match key.key {
        rune::Key::Down | rune::Key::Up => handle_grid_key(state, key, tx),
        _ => false,
    }
}

fn select_active_emoji(state: &mut State, tx: &Tx) {
    if tx.key_repeat() {
        return;
    }
    let Some(emoji) = state.picker.as_ref().and_then(|picker| {
        let active = picker.active?;
        picker
            .rows
            .get(active.row)
            .and_then(|row| row.emojis.get(active.column))
            .map(|emoji| emoji.emoji.clone())
    }) else {
        return;
    };
    choose_emoji(state, emoji);
}

fn handle_grid_key(state: &mut State, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let nav = match &key.key {
        rune::Key::Down => NavKey::Down,
        rune::Key::Up => NavKey::Up,
        rune::Key::Right => NavKey::Right,
        rune::Key::Left => NavKey::Left,
        rune::Key::Home => NavKey::Home,
        rune::Key::End => NavKey::End,
        rune::Key::PageDown => NavKey::PageDown,
        rune::Key::PageUp => NavKey::PageUp,
        rune::Key::Enter => {
            select_active_emoji(state, tx);
            return true;
        }
        rune::Key::Text(text) if text == " " => {
            select_active_emoji(state, tx);
            return true;
        }
        _ => return false,
    };
    let control = key.mods.cmd || key.mods.ctrl;
    let Some(picker) = &mut state.picker else {
        return false;
    };
    picker.active = navigate(&picker.rows, picker.active, nav, control);
    if let Some(position) = picker.active {
        let key = cell_key(position);
        tx.focus_when_shown(key.clone(), true);
        tx.scroll_into_view(key);
    }
    true
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn form_icon_button(state: &State, theme: &Theme) -> El {
    let (emoji, appearance) = state
        .workspace_form
        .as_ref()
        .map(|form| (form.emoji.clone(), form.appearance.clone()))
        .unwrap_or_else(|| ("📁".into(), WorkspaceAppearance::default()));
    let enabled = !state.busy()
        && state
            .workspace_form
            .as_ref()
            .is_some_and(|form| form.draft.is_some());
    button(
        "workspace-emoji",
        &format!("Workspace emoji: {emoji}"),
        enabled,
        theme,
        |s: &mut State, _| open_form_picker(s),
    )
    .w(48.0)
    .child(crate::appearance::artwork(
        "workspace-form-artwork",
        &emoji,
        &appearance,
        NAME,
    ))
}

pub fn editor_from_workspace(workspace: &opul_core::MachineWorkspace) -> IconEditor {
    IconEditor {
        workspace_id: workspace.id.clone(),
        emoji: workspace_emoji(workspace),
        appearance: workspace.appearance.clone(),
        request_id: None,
        submitted: None,
        error: None,
        loading: workspace.appearance.automatic_folder.is_none(),
    }
}
