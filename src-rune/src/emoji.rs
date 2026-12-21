//! Offline emoji catalog, category rows, and accent-insensitive search.
use serde::Deserialize;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub const EMOJI_COLUMNS: usize = 8;

#[derive(Clone, Debug, Deserialize)]
pub struct EmojiCategory {
    pub index: i32,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmojiDetails {
    pub emoji: String,
    pub label: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub category: i32,
    pub version: f32,
    #[serde(default)]
    pub country_flag: bool,
}

#[derive(Debug, Deserialize)]
struct EmojiFile {
    categories: Vec<EmojiCategory>,
    emojis: Vec<EmojiDetails>,
}

#[derive(Clone, Debug)]
pub struct EmojiRow {
    pub category: i32,
    pub emojis: Vec<EmojiDetails>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmojiPosition {
    pub row: usize,
    pub column: usize,
}

struct Catalog {
    categories: Vec<EmojiCategory>,
    emojis: Vec<EmojiDetails>,
    index: Vec<(EmojiDetails, String)>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let file: EmojiFile = serde_json::from_str(include_str!("../resources/emoji/data.json"))
        .expect("bundled emoji data must parse");
    let index = file
        .emojis
        .iter()
        .map(|emoji| {
            let text = normalize(
                &[
                    emoji.emoji.as_str(),
                    emoji.label.as_str(),
                    &emoji.tags.join(" "),
                    &emoji.aliases.join(" "),
                ]
                .join(" "),
            );
            (emoji.clone(), text)
        })
        .collect();
    Catalog {
        categories: file.categories,
        emojis: file.emojis,
        index,
    }
});

pub fn categories() -> &'static [EmojiCategory] {
    &CATALOG.categories
}

pub fn details(sequence: &str) -> Option<&'static EmojiDetails> {
    let key = presentation_key(sequence);
    CATALOG.emojis.iter().find(|item| {
        presentation_key(&item.emoji) == key
            || item
                .aliases
                .iter()
                .any(|alias| presentation_key(alias) == key)
    })
}

pub fn presentation_key(emoji: &str) -> String {
    emoji.replace(['\u{fe0e}', '\u{fe0f}'], "")
}

pub fn normalize(text: &str) -> String {
    text.nfkd()
        .filter(|character| !unicode_normalization::char::is_combining_mark(*character))
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn category_label(label: &str) -> String {
    label
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bundled sequences this host can present. Version and flag coverage follow the
/// installed color-emoji font when one is available; otherwise the catalog stays intact.
pub fn supported(emoji: &EmojiDetails) -> bool {
    let support = native_support();
    emoji.version <= support.version && (!emoji.country_flag || support.flags)
}

#[derive(Clone, Copy)]
struct NativeSupport {
    version: f32,
    flags: bool,
}

fn native_support() -> NativeSupport {
    static SUPPORT: LazyLock<NativeSupport> = LazyLock::new(|| {
        let versions = [
            (18.0, "🫫"),
            (17.0, "🫪"),
            (16.0, "🫩"),
            (15.1, "🙂‍↔️"),
            (15.0, "🫨"),
            (14.0, "🫠"),
            (13.0, "🥲"),
            (12.0, "🥱"),
            (11.0, "🥰"),
            (5.0, "🤩"),
            (4.0, "👱‍♀️"),
            (3.0, "🤣"),
            (2.0, "👁‍🗨"),
            (1.0, "😀"),
            (0.7, "😐"),
            (0.6, "😃"),
        ];
        let version = versions
            .iter()
            .find(|(_, sample)| font_has_sequence(sample))
            .map(|(version, _)| *version)
            .unwrap_or(18.0);
        NativeSupport {
            version,
            flags: font_has_sequence("🇪🇺") || version >= 1.0,
        }
    });
    *SUPPORT
}

fn font_has_sequence(sequence: &str) -> bool {
    // fontconfig is the Linux coverage probe. Missing tools keep the bundled catalog.
    let Some(codepoint) = sequence.chars().find(|character| {
        !matches!(
            *character,
            '\u{200d}' | '\u{fe0e}' | '\u{fe0f}' | '\u{20e3}'
        ) && !('\u{1f3fb}'..='\u{1f3ff}').contains(character)
    }) else {
        return true;
    };
    let query = format!(":charset={:X}", codepoint as u32);
    match std::process::Command::new("fc-list")
        .args([&query, "file"])
        .output()
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .to_ascii_lowercase()
            .contains("emoji"),
        _ => true,
    }
}

pub fn rows_for(query: &str) -> Vec<EmojiRow> {
    let terms: Vec<String> = normalize(query)
        .split_whitespace()
        .filter(|term| !term.is_empty())
        .map(str::to_string)
        .collect();
    let matches: Vec<&EmojiDetails> = CATALOG
        .index
        .iter()
        .filter(|(emoji, text)| supported(emoji) && terms.iter().all(|term| text.contains(term)))
        .map(|(emoji, _)| emoji)
        .collect();
    let mut rows = Vec::new();
    for category in categories() {
        let emojis: Vec<EmojiDetails> = matches
            .iter()
            .filter(|emoji| emoji.category == category.index)
            .map(|emoji| (*emoji).clone())
            .collect();
        for chunk in emojis.chunks(EMOJI_COLUMNS) {
            rows.push(EmojiRow {
                category: category.index,
                emojis: chunk.to_vec(),
            });
        }
    }
    rows
}

pub fn navigate(
    rows: &[EmojiRow],
    active: Option<EmojiPosition>,
    key: NavKey,
    control: bool,
) -> Option<EmojiPosition> {
    if rows.is_empty() {
        return None;
    }
    let Some(active) = active else {
        return Some(EmojiPosition { row: 0, column: 0 });
    };
    let mut row = active.row;
    let mut column = active.column;
    let current = &rows[row.min(rows.len() - 1)];
    match key {
        NavKey::Down => row += 1,
        NavKey::Up => row = row.saturating_sub(1),
        NavKey::Right => {
            column += 1;
            if column >= current.emojis.len() && row + 1 < rows.len() {
                row += 1;
                column = 0;
            }
        }
        NavKey::Left => {
            if column == 0 {
                if row > 0 {
                    row -= 1;
                    column = EMOJI_COLUMNS - 1;
                }
            } else {
                column -= 1;
            }
        }
        NavKey::Home => {
            if control {
                row = 0;
            }
            column = 0;
        }
        NavKey::End => {
            if control {
                row = rows.len() - 1;
            }
            column = EMOJI_COLUMNS - 1;
        }
        NavKey::PageDown => {
            let next = rows
                .iter()
                .enumerate()
                .find(|(index, candidate)| *index > row && candidate.category != current.category)
                .map(|(index, _)| index)
                .unwrap_or(rows.len() - 1);
            row = next;
            column = 0;
        }
        NavKey::PageUp => {
            let category = rows[row.saturating_sub(1)].category;
            row = rows
                .iter()
                .position(|candidate| candidate.category == category)
                .unwrap_or(0);
            column = 0;
        }
    }
    row = row.min(rows.len() - 1);
    column = column.min(rows[row].emojis.len().saturating_sub(1));
    Some(EmojiPosition { row, column })
}

#[derive(Clone, Copy, Debug)]
pub enum NavKey {
    Down,
    Up,
    Right,
    Left,
    Home,
    End,
    PageDown,
    PageUp,
}

pub fn cell_key(position: EmojiPosition) -> String {
    format!("emoji-cell-{}-{}", position.row, position.column)
}

pub fn find_sequence(rows: &[EmojiRow], sequence: &str) -> Option<(EmojiPosition, EmojiDetails)> {
    let key = presentation_key(sequence);
    for (row_index, row) in rows.iter().enumerate() {
        for (column, emoji) in row.emojis.iter().enumerate() {
            if presentation_key(&emoji.emoji) == key {
                return Some((
                    EmojiPosition {
                        row: row_index,
                        column,
                    },
                    emoji.clone(),
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_labels_and_keeps_complete_sequences() {
        let rows = rows_for("panda");
        assert!(
            rows.iter()
                .any(|row| row.emojis.iter().any(|emoji| emoji.emoji == "🐼"))
        );
        let family = rows_for("family man woman girl boy");
        assert!(family.iter().any(|row| {
            row.emojis.iter().any(|emoji| emoji.emoji == "👨‍👩‍👧‍👦")
        }));
        assert!(details("📁").is_some());
        assert!(!categories().is_empty());
        assert!(CATALOG.emojis.len() > 1000);
        assert!(
            rows_for("")
                .iter()
                .any(|row| { row.emojis.iter().any(|emoji| emoji.emoji == "🐼") })
        );
    }

    #[test]
    fn keyboard_navigation_wraps_rows_and_jumps_categories() {
        let rows = rows_for("");
        assert!(rows.len() > 2);
        let start = navigate(&rows, None, NavKey::Down, false).unwrap();
        assert_eq!(start, EmojiPosition { row: 0, column: 0 });
        let down = navigate(&rows, Some(start), NavKey::Down, false).unwrap();
        assert_eq!(down.row, 1);
        let end = navigate(&rows, Some(down), NavKey::End, false).unwrap();
        assert_eq!(end.column, rows[end.row].emojis.len() - 1);
        let wrapped = navigate(&rows, Some(end), NavKey::Right, false).unwrap();
        assert_eq!(wrapped.row, end.row + 1);
        assert_eq!(wrapped.column, 0);
    }
}
