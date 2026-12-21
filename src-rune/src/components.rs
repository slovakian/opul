//! Owned, reduced primitives adapted from Rune-kit at cca5df6. See ../NOTICE.md.
use crate::theme::{BODY, CAPTION, NAME, Theme};
use rune::{El, Icon, TextEdit, Tx, col, icon, row, text, text_input};

pub fn button<S: 'static>(
    key: &str,
    label: &str,
    enabled: bool,
    theme: &Theme,
    action: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let element = row()
        .key(key)
        .role("button")
        .label(label)
        .h(28.0)
        .px(11.0)
        .center()
        .radius(theme.look.radius().min(8.0))
        .fill(theme.control)
        .border(1.0, theme.border)
        .focus_ring(2.0, 2.0, theme.focus)
        .focusable(enabled)
        .disabled(!enabled)
        .child(
            text(label)
                .font(BODY)
                .color(theme.text)
                .truncate()
                .a11y_hidden(),
        );
    if enabled {
        let action = std::rc::Rc::new(action);
        let keyboard = action.clone();
        element
            .hover(theme.text.alpha(0.06))
            .on_press_tx(move |s, tx| action(s, tx))
            .on_key(move |s, key, tx| {
                let activate = matches!(key.key, rune::Key::Enter)
                    || matches!(&key.key, rune::Key::Text(text) if text == " ");
                if !activate || key.mods != rune::Mods::default() {
                    return false;
                }
                if !tx.key_repeat() {
                    keyboard(s, tx);
                }
                true
            })
    } else {
        element.layer_opacity(0.45)
    }
}

pub fn field(
    key: &str,
    label: &str,
    placeholder: &str,
    edit: &TextEdit,
    enabled: bool,
    theme: &Theme,
) -> El {
    text_input(edit, BODY)
        .key(key)
        .label(label)
        .single_line()
        .grow(1.0)
        .min_w(80.0)
        .h(32.0)
        .padding(7.0)
        .placeholder(placeholder, theme.muted)
        .color(theme.text)
        .fill(theme.control)
        .radius(6.0)
        .border(1.0, theme.border)
        .focus_ring(2.0, 2.0, theme.focus)
        .disabled(!enabled)
}

pub fn input(edit: &TextEdit, enabled: bool, theme: &Theme) -> El {
    let element = field(
        "direct-url",
        "Download link",
        "Paste a link, magnet, or torrent URL",
        edit,
        enabled,
        theme,
    );
    if enabled {
        element
            .on_edit(|s: &mut crate::model::State| &mut s.url)
            .on_submit(|s: &mut crate::model::State, _| s.submit())
    } else {
        element
    }
}

pub fn search(edit: &TextEdit, theme: &Theme) -> El {
    field(
        "library-search",
        "Search downloads",
        "Search downloads",
        edit,
        true,
        theme,
    )
    .on_edit(|s: &mut crate::model::State| &mut s.query)
}

#[allow(clippy::too_many_arguments)]
pub fn form_field<S: 'static>(
    key: &str,
    label: &str,
    edit: &TextEdit,
    placeholder: &str,
    enabled: bool,
    theme: &Theme,
    access: impl for<'a> Fn(&'a mut S) -> &'a mut TextEdit + 'static,
    submit: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let element = field(key, label, placeholder, edit, enabled, theme).w_full();
    if enabled {
        element.on_edit(access).on_submit(submit)
    } else {
        element
    }
}

pub fn checkbox<S: 'static>(
    key: &str,
    label: &str,
    checked: bool,
    enabled: bool,
    theme: &Theme,
    action: impl Fn(&mut S, &mut Tx) + 'static,
) -> El {
    let caption = if checked {
        format!("☑ {label}")
    } else {
        format!("☐ {label}")
    };
    button(key, &caption, enabled, theme, action)
        .role("checkbox")
        .checked(checked)
        .w_full()
}

static FOLDER: Icon = Icon {
    name: "saved-folder",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M3 6h7l2 3h9v11H3Z"/></g>"#,
};

pub fn folder_icon(theme: &Theme) -> El {
    icon(&FOLDER, 20.0).color(theme.muted).a11y_hidden()
}

/// Independent disclosure target: Enter/Space toggle; Left/Right close/open.
pub fn disclosure(key: &str, label: &str, open: bool, theme: &Theme, id: String) -> El {
    let keyboard_id = id.clone();
    button(
        key,
        if open { "⌄" } else { "›" },
        true,
        theme,
        move |s: &mut crate::model::State, _| s.toggle_expansion(id.clone()),
    )
    .label(label)
    .expanded(open)
    .w(24.0)
    .px(0.0)
    .group_opacity(0.0, 1.0)
    .on_key(move |s: &mut crate::model::State, key, tx| {
        if key.mods != rune::Mods::default() {
            return false;
        }
        let activate = matches!(key.key, rune::Key::Enter)
            || matches!(&key.key, rune::Key::Text(text) if text == " ");
        if activate {
            if !tx.key_repeat() {
                s.toggle_expansion(keyboard_id.clone());
            }
            return true;
        }
        let expanded = match key.key {
            rune::Key::Left => false,
            rune::Key::Right => true,
            _ => return false,
        };
        if s.expansion.expanded(&keyboard_id) != expanded {
            s.toggle_expansion(keyboard_id.clone());
        }
        true
    })
}

/// Selected/unselected choice control used by Settings and Updates.
pub fn choice<S: 'static>(
    key: &str,
    label: &str,
    selected: bool,
    theme: &Theme,
    action: impl Fn(&mut S) + 'static,
) -> El {
    button(key, label, true, theme, move |s, _| action(s))
        .focus_selected(selected)
        .fill(if selected {
            theme.control
        } else {
            theme.surface
        })
}

/// Named overlay chrome shared by the owned sheet primitive.
pub struct OverlaySpec<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub close_key: &'a str,
    pub close_label: &'a str,
    pub focus_return: String,
    pub motion: bool,
}

/// Right-hand modal sheet. Adapted from Rune-kit dialog/sheet composition and
/// shadcn/Base UI: named title, close control, focus trap, Escape/outside dismiss.
pub fn sheet<S: 'static>(
    spec: OverlaySpec<'_>,
    theme: &Theme,
    dismiss: impl Fn(&mut S) + Clone + 'static,
    body: El,
) -> El {
    let close = dismiss.clone();
    let mut panel = rune::col()
        .key(spec.key)
        .role("dialog")
        .label(spec.title)
        .description(spec.description)
        .focus_return(spec.focus_return)
        .modal(true, dismiss)
        .pin(None, Some(0.0), Some(0.0), Some(0.0))
        .w(320.0)
        .h_full()
        .fill(theme.surface)
        .border(1.0, theme.border)
        .shadow(0.0, 24.0, rune::Color::BLACK.alpha(0.10));
    if spec.motion {
        panel = panel.transition(rune::Transition::move_edge(rune::Edge::Trailing));
    }
    panel
        .child(
            row()
                .w_full()
                .h(56.0)
                .px(16.0)
                .justify_between()
                .center_y()
                .child(text(spec.title).font(BODY).color(theme.text))
                .child(
                    button(
                        spec.close_key,
                        spec.close_label,
                        true,
                        theme,
                        move |s, _| close(s),
                    )
                    .autofocus(),
                ),
        )
        .child(body)
}

/// Shared owned list surface for card and minimal presentations.
pub fn list(key: &str, gap: f32, children: Vec<El>) -> El {
    rune::col()
        .key(key)
        .role("list")
        .label("Downloads")
        .w_full()
        .gap(gap)
        .children(children)
}

/// Shared owned table surface. Narrow windows keep Name, Status, Size and Actions.
pub fn table(key: &str, header: El, rows: Vec<El>, theme: &Theme) -> El {
    rune::col()
        .key(key)
        .role("table")
        .label("Downloads")
        .w_full()
        .radius(theme.look.radius())
        .border(1.0, theme.border)
        .fill(theme.surface)
        .child(header)
        .children(rows)
}

pub fn table_row(key: &str, theme: &Theme, cells: Vec<El>) -> El {
    rune::row()
        .key(key)
        .role("row")
        .w_full()
        .min_h(theme.look.row_height().min(56.0))
        .px(12.0)
        .gap(12.0)
        .center_y()
        .border(1.0, theme.border)
        .children(cells)
}

/// Reduced owned menu surface, adapted from Rune-kit's menu.rs. Rune owns roving
/// keys, focus containment, outside/Escape dismissal and trigger restoration.
pub fn menu(
    key: &str,
    label: &str,
    trigger: &str,
    theme: &Theme,
    items: Vec<El>,
    dismiss: impl Fn(&mut crate::model::State) + 'static,
) -> El {
    col()
        .key(key)
        .role("menu")
        .label(label)
        .focus_group()
        .focus_return(trigger)
        .modal(true, dismiss)
        .anchored_fit(trigger, rune::Side::Bottom, rune::Align::End, 6.0)
        .w(240.0)
        .padding(6.0)
        .gap(4.0)
        .radius(theme.look.radius())
        .fill(theme.surface)
        .border(1.0, theme.border)
        .shadow(4.0, 12.0, rune::Color::BLACK.alpha(0.15))
        .children(items)
}

/// Owned popover, adapted from Rune-kit's overlay.rs. Nested menus stay above it.
pub fn popover<S: 'static>(
    key: &str,
    label: &str,
    trigger: &str,
    theme: &Theme,
    items: Vec<El>,
    dismiss: impl Fn(&mut S) + 'static,
) -> El {
    popover_sized(key, label, trigger, theme, items, dismiss, 280.0)
}

pub fn popover_wide<S: 'static>(
    key: &str,
    label: &str,
    trigger: &str,
    theme: &Theme,
    items: Vec<El>,
    dismiss: impl Fn(&mut S) + 'static,
) -> El {
    popover_sized(key, label, trigger, theme, items, dismiss, 320.0)
}

fn popover_sized<S: 'static>(
    key: &str,
    label: &str,
    trigger: &str,
    theme: &Theme,
    items: Vec<El>,
    dismiss: impl Fn(&mut S) + 'static,
    width: f32,
) -> El {
    col()
        .key(key)
        .role("dialog")
        .label(label)
        .focus_group()
        .focus_return(trigger)
        .modal(true, dismiss)
        .anchored_fit(trigger, rune::Side::Bottom, rune::Align::Start, 6.0)
        .w(width)
        .padding(8.0)
        .gap(6.0)
        .radius(theme.look.radius())
        .fill(theme.surface)
        .border(1.0, theme.border)
        .shadow(4.0, 12.0, rune::Color::BLACK.alpha(0.15))
        .child(text(label).font(CAPTION).color(theme.muted))
        .children(items)
}

/// Owned modal dialog, adapted from Rune-kit's dialog.rs. Escape and outside
/// dismissal restore the trigger; nested popovers dismiss first.
pub fn dialog<S: 'static>(
    key: &str,
    title: &str,
    description: &str,
    theme: &Theme,
    body: Vec<El>,
    dismiss: impl Fn(&mut S) + Clone + 'static,
) -> El {
    let close = dismiss.clone();
    col()
        .key(format!("{key}-layer"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(16.0)
        .center()
        .child(
            col()
                .key(key)
                .role("dialog")
                .label(title)
                .description(description)
                .w_full()
                .max_w(420.0)
                .padding(16.0)
                .gap(12.0)
                .radius(theme.look.radius())
                .fill(theme.surface)
                .border(1.0, theme.border)
                .shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.18))
                .modal(true, dismiss)
                .child(text(title).font(NAME).color(theme.text))
                .child(text(description).font(CAPTION).color(theme.muted))
                .children(body)
                .child(button("dialog-close", "Close", true, theme, move |s, _| {
                    close(s)
                })),
        )
}
