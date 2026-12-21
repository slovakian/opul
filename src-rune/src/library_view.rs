//! Library toolbar, grouped list/table composition, and empty results.
use crate::backend::DownloadAction;
use crate::components::{button, list, menu, search, table, table_row};
use crate::effects::status_slot;
use crate::library::{
    ListStyle, StatusFilter, grouped_downloads, grouping_name, is_filtered, layout_name, sort_name,
    source_name, visible_downloads,
};
use crate::model::State;
use crate::row::{CompletionPhase, description, row_view};
use crate::theme::{BODY, CAPTION, Look, NAME, Theme};
use opul_core::{
    MachineDownload, MachineDownloadState, MachineGrouping, MachineLayout, MachineSnapshot,
    MachineSort,
};
use rune::{Cx, El, col, row, text};
use std::borrow::Cow;

pub fn toolbar(state: &State, theme: &Theme, narrow: bool) -> El {
    let display = state.display();
    let mut bar = row().key("library-toolbar").w_full().gap(8.0).center_y();
    bar = bar.child(search(&state.query, theme));
    if crate::library::shows_status_filter(&state.location) {
        bar = bar.child(button(
            "filter-downloads",
            state.filter.trigger_label(),
            true,
            theme,
            |s: &mut State, _| {
                s.overlay = None;
                s.library_menu = Some(crate::model::LibraryMenu::Filter);
            },
        ));
    }
    bar = bar.child(button(
        "sort-group",
        if narrow { "View" } else { "Sort and group" },
        true,
        theme,
        |s: &mut State, _| {
            s.overlay = None;
            s.library_menu = Some(crate::model::LibraryMenu::View);
        },
    ));
    if !narrow {
        bar = bar
            .child(button(
                "layout-list",
                "List view",
                true,
                theme,
                |s: &mut State, _| s.set_layout(MachineLayout::List),
            ))
            .child(button(
                "layout-table",
                "Table view",
                true,
                theme,
                |s: &mut State, _| s.set_layout(MachineLayout::Table),
            ));
    }
    bar.child(button(
        "list-style",
        state.list_style.name(),
        true,
        theme,
        |s: &mut State, _| s.cycle_list_style(),
    ))
    .child(
        text(format!(
            "{} · {}",
            sort_name(display.sort),
            grouping_name(display.grouping)
        ))
        .key("display-summary")
        .font(CAPTION)
        .color(theme.muted),
    )
}

pub fn library_menu(state: &State, theme: &Theme, narrow: bool) -> Option<El> {
    match state.library_menu? {
        crate::model::LibraryMenu::Filter => Some(filter_menu(state, theme)),
        crate::model::LibraryMenu::View => Some(view_menu(state, theme, narrow)),
    }
}

fn filter_menu(state: &State, theme: &Theme) -> El {
    let items = [
        StatusFilter::All,
        StatusFilter::Active,
        StatusFilter::Finished,
        StatusFilter::Paused,
        StatusFilter::Failed,
    ]
    .into_iter()
    .map(|filter| {
        button(
            &format!("filter-{}", filter.label().to_lowercase().replace(' ', "-")),
            filter.label(),
            true,
            theme,
            move |s: &mut State, _| {
                s.filter = filter;
                s.library_menu = None;
            },
        )
        .role("menuitem")
        .w_full()
        .focus_selected(state.filter == filter)
    })
    .collect();
    menu(
        "filter-menu",
        "Filter downloads",
        "filter-downloads",
        theme,
        items,
        |s: &mut State| s.library_menu = None,
    )
}

fn view_menu(state: &State, theme: &Theme, narrow: bool) -> El {
    let display = state.display();
    let mut items = Vec::new();
    if narrow {
        for layout in [MachineLayout::List, MachineLayout::Table] {
            items.push(
                button(
                    &format!("view-layout-{}", layout_name(layout).to_lowercase()),
                    &format!("{} view", layout_name(layout)),
                    true,
                    theme,
                    move |s: &mut State, _| {
                        s.set_layout(layout);
                        s.library_menu = None;
                    },
                )
                .role("menuitem")
                .w_full()
                .focus_selected(display.layout == layout),
            );
        }
    }
    for sort in [
        MachineSort::Order,
        MachineSort::Name,
        MachineSort::State,
        MachineSort::Source,
    ] {
        items.push(
            button(
                &format!(
                    "view-sort-{}",
                    sort_name(sort).to_lowercase().replace(' ', "-")
                ),
                sort_name(sort),
                true,
                theme,
                move |s: &mut State, _| {
                    s.set_sort(sort);
                    s.library_menu = None;
                },
            )
            .role("menuitem")
            .w_full()
            .focus_selected(display.sort == sort),
        );
    }
    for grouping in [
        MachineGrouping::None,
        MachineGrouping::State,
        MachineGrouping::Folder,
        MachineGrouping::Kind,
        MachineGrouping::Source,
    ] {
        items.push(
            button(
                &format!(
                    "view-group-{}",
                    grouping_name(grouping).to_lowercase().replace(' ', "-")
                ),
                grouping_name(grouping),
                true,
                theme,
                move |s: &mut State, _| {
                    s.set_grouping(grouping);
                    s.library_menu = None;
                },
            )
            .role("menuitem")
            .w_full()
            .focus_selected(display.grouping == grouping),
        );
    }
    menu(
        "view-menu",
        "Sort and group",
        "sort-group",
        theme,
        items,
        |s: &mut State| s.library_menu = None,
    )
}

pub fn downloads(
    state: &State,
    snapshot: &MachineSnapshot,
    theme: &Theme,
    busy: bool,
    narrow: bool,
    reduced: bool,
    cx: &mut Cx<State>,
) -> El {
    let display = state.display();
    let rows = if let Some(fixtures) = &state.fixtures {
        snapshot
            .workspaces
            .first()
            .map(|workspace| {
                fixtures
                    .iter()
                    .map(|download| (workspace, download))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        visible_downloads(
            snapshot,
            &state.location,
            state.query.text.trim(),
            state.filter,
            display.sort,
        )
    };
    if rows.is_empty() {
        let filtered = is_filtered(&state.location, &state.query.text, state.filter);
        let empty_library = state.library_count() == 0;
        let title = if filtered {
            "No matching downloads"
        } else if empty_library {
            "No downloads yet"
        } else {
            "No Downloads in this view."
        };
        let detail = if filtered {
            "Try a different search query or change your filters."
        } else {
            "Paste a direct download URL to get started."
        };
        return col()
            .key("downloads")
            .w_full()
            .gap(8.0)
            .child(
                text(title)
                    .key("empty-library")
                    .label(title)
                    .font(BODY)
                    .color(theme.muted),
            )
            .child(
                text(detail)
                    .key("empty-library-detail")
                    .font(CAPTION)
                    .color(theme.muted),
            );
    }
    let groups = grouped_downloads(snapshot, &rows, display.grouping);
    let mut children = Vec::new();
    for (index, (label, items)) in groups.into_iter().enumerate() {
        if !label.is_empty() {
            children.push(
                text(format!("{label} · {}", items.len()))
                    .key(format!("group-{index}-{label}"))
                    .role("heading")
                    .font(CAPTION)
                    .color(theme.muted),
            );
        }
        if display.layout == MachineLayout::Table {
            let header = table_row(
                &format!("table-header-{index}"),
                theme,
                table_cells(
                    theme,
                    narrow,
                    TableRowText {
                        name: "Name",
                        status: "Status",
                        source: "Source",
                        size: "Size",
                        speed: "Speed",
                    },
                    None,
                ),
            )
            .fill(theme.control);
            let body = items
                .iter()
                .map(|(_, download)| table_download(state, download, busy, theme, narrow))
                .collect();
            children.push(table(
                &format!("download-table-{index}"),
                header,
                body,
                theme,
            ));
        } else {
            let gap = if state.list_style == ListStyle::Minimal {
                0.0
            } else {
                state.look.gap()
            };
            children.push(list(
                &format!("download-list-{index}"),
                gap,
                items
                    .iter()
                    .map(|(_, download)| download_row(state, download, busy, theme, reduced, cx))
                    .collect(),
            ));
        }
    }
    col()
        .key("downloads")
        .w_full()
        .gap(if state.list_style == ListStyle::Minimal {
            4.0
        } else {
            12.0
        })
        .children(children)
}

struct TableRowText<'a> {
    name: &'a str,
    status: &'a str,
    source: &'a str,
    size: &'a str,
    speed: &'a str,
}

fn table_cells(
    theme: &Theme,
    narrow: bool,
    cells: TableRowText<'_>,
    actions: Option<El>,
) -> Vec<El> {
    let TableRowText {
        name,
        status,
        source,
        size,
        speed,
    } = cells;
    let mut cells = vec![
        text(name)
            .grow(1.0)
            .min_w(0.0)
            .font(NAME)
            .color(theme.text)
            .truncate(),
        text(status)
            .w(120.0)
            .font(CAPTION)
            .color(theme.muted)
            .truncate(),
    ];
    if !narrow {
        cells.push(
            text(source)
                .w(100.0)
                .font(CAPTION)
                .color(theme.muted)
                .truncate(),
        );
    }
    cells.push(
        text(size)
            .w(88.0)
            .font(CAPTION)
            .color(theme.muted)
            .truncate(),
    );
    if !narrow {
        cells.push(
            text(speed)
                .w(80.0)
                .font(CAPTION)
                .color(theme.muted)
                .truncate(),
        );
    }
    if let Some(actions) = actions {
        cells.push(actions);
    }
    cells
}

fn table_download(
    state: &State,
    download: &MachineDownload,
    busy: bool,
    theme: &Theme,
    narrow: bool,
) -> El {
    let id = &download.id;
    let looking = state.rows.looking_for_peers(download, state.clock);
    let status = description(download, looking);
    open_details(
        table_row(
            &format!("download-{id}"),
            theme,
            table_cells(
                theme,
                narrow,
                TableRowText {
                    name: &download.name,
                    status: &status,
                    source: source_name(download.source),
                    size: &size_label(download),
                    speed: &speed_label(download),
                },
                Some(actions(download, busy, theme)),
            ),
        ),
        download,
        theme,
    )
}

fn mapped_download(
    download: &MachineDownload,
    phase: CompletionPhase,
    from: Option<MachineDownloadState>,
) -> Cow<'_, MachineDownload> {
    if phase == CompletionPhase::Filling {
        let mut source = download.clone();
        if let Some(from) = from {
            source.state = from;
        }
        Cow::Owned(source)
    } else {
        Cow::Borrowed(download)
    }
}

fn download_row(
    state: &State,
    download: &MachineDownload,
    busy: bool,
    theme: &Theme,
    reduced: bool,
    cx: &mut Cx<State>,
) -> El {
    let id = &download.id;
    let list_style = state.list_style;
    let looking = state.rows.looking_for_peers(download, state.clock);
    let completion = state.rows.completion(id);
    let mapped = mapped_download(download, completion.phase, completion.from);
    let view = row_view(mapped.as_ref(), looking);
    let status = description(download, looking);
    let mut details = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(if list_style == ListStyle::Minimal {
            3.0
        } else {
            4.0
        })
        .child(
            text(&download.name)
                .key(format!("name-{id}"))
                .font(NAME)
                .color(theme.text)
                .truncate(),
        )
        .child(
            text(&status)
                .key(format!("status-{id}"))
                .role("status")
                .label(&status)
                .font(CAPTION)
                .color(if download.error_message.is_some() {
                    theme.danger
                } else {
                    theme.muted
                })
                .truncate(),
        );
    if download.capabilities.can_update_video_tools {
        details = details.child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text("An update may fix this")
                        .key(format!("tools-update-advice-{id}"))
                        .font(CAPTION)
                        .color(theme.muted),
                )
                .child(button(
                    &format!("update-tools-{id}"),
                    "Update",
                    !busy,
                    theme,
                    |s: &mut State, _| {
                        s.execute_tools(opul_core::video_tools::VideoToolsOperation::Update);
                    },
                )),
        );
    }
    let height = if list_style == ListStyle::Minimal {
        50.0
    } else {
        theme.look.row_height()
    };
    let inset = if list_style == ListStyle::Minimal {
        12.0
    } else {
        16.0
    };
    let row_narrow = cx
        .layout_with(&format!("download-{id}"), |rect| rect[2] < 520.0)
        .unwrap_or(false);
    let circular = matches!(theme.look, Look::QuietLine) || row_narrow;
    let mut element = open_details(
        row()
            .key(format!("download-{id}"))
            .role("listitem")
            .w_full()
            .min_h(height)
            .motion(rune::Spring::new(0.25, 0.0))
            .px(inset)
            .gap(if list_style == ListStyle::Minimal {
                12.0
            } else {
                16.0
            })
            .center_y()
            .child(details)
            .child(status_slot(
                id,
                &view,
                completion.phase,
                circular,
                reduced,
                theme,
            ))
            .child(actions(download, busy, theme)),
        download,
        theme,
    );
    if list_style == ListStyle::Cards {
        element = element
            .radius(theme.look.radius())
            .fill(theme.surface)
            .border(1.0, theme.border);
        if matches!(theme.look, Look::SoftEdge) {
            element = element.shadow(
                1.0,
                2.0,
                rune::Color::BLACK.alpha(if theme.dark { 0.12 } else { 0.04 }),
            );
        }
    }
    element
}

fn open_details(element: El, download: &MachineDownload, theme: &Theme) -> El {
    let open_id = download.id.clone();
    let keyboard_id = download.id.clone();
    element
        .label(format!("Open details for {}", download.name))
        .focusable(true)
        .focus_ring(2.0, 2.0, theme.focus)
        .on_press(move |s: &mut State| s.open_details(open_id.clone()))
        .on_key(move |s: &mut State, key, tx| {
            if key.mods != rune::Mods::default() {
                return false;
            }
            let activate = matches!(key.key, rune::Key::Enter)
                || matches!(&key.key, rune::Key::Text(text) if text == " ");
            if !activate {
                return false;
            }
            if !tx.key_repeat() {
                s.open_details(keyboard_id.clone());
            }
            true
        })
}

fn actions(download: &MachineDownload, busy: bool, theme: &Theme) -> El {
    let id = &download.id;
    let mut actions = row().gap(6.0).center_y();
    let capabilities = &download.capabilities;
    for (allowed, action, key, label) in [
        (
            capabilities.can_pause,
            DownloadAction::Pause,
            "pause",
            "Pause",
        ),
        (
            capabilities.can_resume,
            DownloadAction::Resume,
            "resume",
            "Resume",
        ),
        (
            capabilities.can_cancel,
            DownloadAction::Cancel,
            "cancel",
            "Cancel",
        ),
        (
            capabilities.can_retry,
            DownloadAction::Retry,
            "retry",
            "Retry",
        ),
        (
            capabilities.can_stop_seeding,
            DownloadAction::StopSeeding,
            "stop-seeding",
            "Stop seeding",
        ),
        (
            capabilities.can_start_seeding,
            DownloadAction::StartSeeding,
            "start-seeding",
            "Start seeding",
        ),
        (
            capabilities.can_remove,
            DownloadAction::Remove,
            "remove",
            "Remove from list",
        ),
    ] {
        if allowed {
            let id = id.clone();
            actions = actions.child(button(
                &format!("{key}-{id}"),
                label,
                !busy,
                theme,
                move |s: &mut State, _| s.control(id.clone(), action),
            ));
        }
    }
    if capabilities.can_retry_video_tools {
        actions = actions.child(button(
            &format!("retry-tools-{id}"),
            "Try again",
            !busy,
            theme,
            |s: &mut State, _| s.recover_waiting_tools(true),
        ));
    } else if capabilities.can_set_up_video_tools {
        actions = actions.child(button(
            &format!("setup-tools-{id}"),
            "Set up",
            !busy,
            theme,
            |s: &mut State, _| s.recover_waiting_tools(false),
        ));
    }
    actions
}

fn size_label(download: &MachineDownload) -> String {
    if download.total_size > 0 {
        format!("{} / {}", download.bytes_downloaded, download.total_size)
    } else {
        format!("{} bytes", download.bytes_downloaded)
    }
}

fn speed_label(download: &MachineDownload) -> String {
    if matches!(
        download.state,
        MachineDownloadState::Seeding | MachineDownloadState::CheckingFiles
    ) {
        format!("{} B/s", download.upload_rate)
    } else {
        format!("{} B/s", download.download_rate)
    }
}
