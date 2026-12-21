//! Offline emoji catalog, category rows, and accent-insensitive search.
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};
use unicode_normalization::UnicodeNormalization;

pub const EMOJI_COLUMNS: usize = 8;
pub const RECENT_CATEGORY: i32 = -1;

const TONE_ORDER: [(&str, char); 5] = [
    ("light", '\u{1f3fb}'),
    ("medium-light", '\u{1f3fc}'),
    ("medium", '\u{1f3fd}'),
    ("medium-dark", '\u{1f3fe}'),
    ("dark", '\u{1f3ff}'),
];

#[derive(Clone, Debug, Deserialize)]
pub struct EmojiCategory {
    pub index: i32,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct EmojiSkins {
    pub light: String,
    #[serde(rename = "medium-light")]
    pub medium_light: String,
    pub medium: String,
    #[serde(rename = "medium-dark")]
    pub medium_dark: String,
    pub dark: String,
}

impl EmojiSkins {
    fn sequences(&self) -> [&str; 5] {
        [
            &self.light,
            &self.medium_light,
            &self.medium,
            &self.medium_dark,
            &self.dark,
        ]
    }

    fn sequence(&self, tone: &str) -> &str {
        match tone {
            "light" => &self.light,
            "medium-light" => &self.medium_light,
            "medium" => &self.medium,
            "medium-dark" => &self.medium_dark,
            "dark" => &self.dark,
            _ => "",
        }
    }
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
    #[serde(default)]
    pub skins: Option<EmojiSkins>,
}

#[derive(Debug, Deserialize)]
struct EmojiFile {
    categories: Vec<EmojiCategory>,
    emojis: Vec<EmojiDetails>,
    #[serde(default, rename = "skinTones")]
    skin_tones: HashMap<String, String>,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinToneChoice {
    pub emoji: String,
    pub label: String,
    pub key: String,
}

struct Catalog {
    categories: Vec<EmojiCategory>,
    emojis: Vec<EmojiDetails>,
    index: Vec<(EmojiDetails, String)>,
    by_sequence: HashMap<String, usize>,
    skin_tones: HashMap<String, String>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let file: EmojiFile = serde_json::from_str(include_str!("../resources/emoji/data.json"))
        .expect("bundled emoji data must parse");
    let mut by_sequence = HashMap::new();
    let index = file
        .emojis
        .iter()
        .enumerate()
        .map(|(offset, emoji)| {
            by_sequence.insert(presentation_key(&emoji.emoji), offset);
            for alias in &emoji.aliases {
                by_sequence.insert(presentation_key(alias), offset);
            }
            if let Some(skins) = &emoji.skins {
                for sequence in skins.sequences() {
                    by_sequence.insert(presentation_key(sequence), offset);
                }
            }
            let skin_text = emoji
                .skins
                .as_ref()
                .map(|skins| skins.sequences().join(" "))
                .unwrap_or_default();
            let text = normalize(
                &[
                    emoji.emoji.as_str(),
                    emoji.label.as_str(),
                    &emoji.tags.join(" "),
                    &emoji.aliases.join(" "),
                    &skin_text,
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
        by_sequence,
        skin_tones: file.skin_tones,
    }
});

pub fn categories() -> &'static [EmojiCategory] {
    &CATALOG.categories
}

pub fn recent_category() -> EmojiCategory {
    EmojiCategory {
        index: RECENT_CATEGORY,
        label: "Recently used".into(),
    }
}

pub fn details(sequence: &str) -> Option<&'static EmojiDetails> {
    CATALOG
        .by_sequence
        .get(&presentation_key(sequence))
        .map(|offset| &CATALOG.emojis[*offset])
}

pub fn presentation_key(value: &str) -> String {
    value.replace(['\u{fe0e}', '\u{fe0f}'], "")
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

pub fn sequence_supported(sequence: &str) -> bool {
    details(sequence).is_some_and(supported) && font_has_sequence(sequence)
}

pub fn skin_tone_choices(emoji: &str) -> Vec<SkinToneChoice> {
    let Some(item) = details(emoji) else {
        return Vec::new();
    };
    let Some(skins) = &item.skins else {
        return Vec::new();
    };
    let mut choices = vec![SkinToneChoice {
        emoji: item.emoji.clone(),
        label: "Default skin tone".into(),
        key: "default".into(),
    }];
    for (tone, _) in TONE_ORDER {
        let sequence = skins.sequence(tone);
        if sequence.is_empty() {
            continue;
        }
        choices.push(SkinToneChoice {
            emoji: sequence.to_string(),
            label: tone_label(tone),
            key: tone.into(),
        });
    }
    choices.retain(|choice| sequence_supported(&choice.emoji));
    if choices.len() > 1 {
        choices
    } else {
        Vec::new()
    }
}

fn tone_label(tone: &str) -> String {
    let label = CATALOG
        .skin_tones
        .get(tone)
        .cloned()
        .unwrap_or_else(|| format!("{tone} skin tone"));
    let mut chars = label.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn tone_labels_in(sequence: &str) -> Vec<String> {
    sequence
        .chars()
        .filter_map(|character| {
            TONE_ORDER
                .iter()
                .find_map(|(tone, marker)| (*marker == character).then(|| tone_label(tone)))
        })
        .collect()
}

pub fn recent_entries(recent: &[String]) -> Vec<EmojiDetails> {
    let mut seen = HashSet::new();
    let mut saved = Vec::new();
    for emoji in recent {
        if !seen.insert(emoji.clone()) {
            continue;
        }
        let Some(item) = details(emoji) else {
            continue;
        };
        if !supported(item) || !sequence_supported(emoji) {
            continue;
        }
        let labels = tone_labels_in(emoji);
        let label = if presentation_key(emoji) == presentation_key(&item.emoji) {
            item.label.clone()
        } else {
            let mut parts = vec![item.label.clone()];
            parts.extend(labels);
            parts.push(emoji.clone());
            parts.join(", ")
        };
        saved.push(EmojiDetails {
            emoji: emoji.clone(),
            label,
            tags: item.tags.clone(),
            aliases: item.aliases.clone(),
            category: RECENT_CATEGORY,
            version: item.version,
            country_flag: item.country_flag,
            skins: None,
        });
    }
    saved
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

static FONT_CHARSET_CACHE: OnceLock<Mutex<HashMap<u32, bool>>> = OnceLock::new();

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
    let code = codepoint as u32;
    let cache = FONT_CHARSET_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(&cached) = guard.get(&code)
    {
        return cached;
    }
    let query = format!(":charset={code:X}");
    let present = match std::process::Command::new("fc-list")
        .args([&query, "file"])
        .output()
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .to_ascii_lowercase()
            .contains("emoji"),
        _ => true,
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert(code, present);
    }
    present
}

pub fn session_rows(query: &str, recent: &[String]) -> Vec<EmojiRow> {
    let terms: Vec<String> = normalize(query)
        .split_whitespace()
        .filter(|term| !term.is_empty())
        .map(str::to_string)
        .collect();
    let recents = recent_entries(recent);
    let recent_sequences: HashSet<String> = recents
        .iter()
        .map(|emoji| presentation_key(&emoji.emoji))
        .collect();
    let mut rows = Vec::new();
    let recent_matches: Vec<EmojiDetails> = recents
        .into_iter()
        .filter(|emoji| matches_terms(emoji, &terms))
        .collect();
    for chunk in recent_matches.chunks(EMOJI_COLUMNS) {
        rows.push(EmojiRow {
            category: RECENT_CATEGORY,
            emojis: chunk.to_vec(),
        });
    }
    let matches: Vec<&EmojiDetails> = CATALOG
        .index
        .iter()
        .filter(|(emoji, text)| {
            supported(emoji)
                && !recent_sequences.contains(&presentation_key(&emoji.emoji))
                && terms.iter().all(|term| text.contains(term))
        })
        .map(|(emoji, _)| emoji)
        .collect();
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

fn matches_terms(emoji: &EmojiDetails, terms: &[String]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let text = normalize(
        &[
            emoji.emoji.as_str(),
            emoji.label.as_str(),
            &emoji.tags.join(" "),
            &emoji.aliases.join(" "),
        ]
        .join(" "),
    );
    terms.iter().all(|term| text.contains(term))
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
    let base = details(sequence).map(|item| presentation_key(&item.emoji))?;
    for (row_index, row) in rows.iter().enumerate() {
        for (column, emoji) in row.emojis.iter().enumerate() {
            if emoji.category != RECENT_CATEGORY && presentation_key(&emoji.emoji) == base {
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

pub fn cell_chosen(cell: &str, selected: &str) -> bool {
    presentation_key(cell) == presentation_key(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_labels_and_keeps_complete_sequences() {
        let rows = session_rows("panda", &[]);
        assert!(
            rows.iter()
                .any(|row| row.emojis.iter().any(|emoji| emoji.emoji == "🐼"))
        );
        let family = session_rows("family man woman girl boy", &[]);
        assert!(family.iter().any(|row| {
            row.emojis.iter().any(|emoji| emoji.emoji == "👨‍👩‍👧‍👦")
        }));
        assert!(details("📁").is_some());
        assert!(!categories().is_empty());
        assert!(CATALOG.emojis.len() > 1000);
        assert!(
            session_rows("", &[])
                .iter()
                .any(|row| { row.emojis.iter().any(|emoji| emoji.emoji == "🐼") })
        );
    }

    #[test]
    fn keyboard_navigation_wraps_rows_and_jumps_categories() {
        let rows = session_rows("", &[]);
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

    #[test]
    fn skin_tones_and_frozen_recents_keep_exact_sequences() {
        let thumbs = skin_tone_choices("👍");
        assert_eq!(thumbs.len(), 6);
        assert_eq!(thumbs[0].label, "Default skin tone");
        assert_eq!(thumbs[3].emoji, "👍🏽");
        assert!(skin_tone_choices("🐼").is_empty());
        assert!(skin_tone_choices("👨‍👩‍👧‍👦").is_empty());
        assert_eq!(details("👩🏽‍💻").unwrap().label, "woman technologist");
        let recents = session_rows("", &["👩🏽‍💻".into(), "👍🏿".into()]);
        assert_eq!(recents[0].category, RECENT_CATEGORY);
        assert_eq!(recents[0].emojis[0].emoji, "👩🏽‍💻");
        assert_eq!(recents[0].emojis[1].emoji, "👍🏿");
        let searched = session_rows("handshake", &["🫱🏻‍🫲🏿".into()]);
        assert_eq!(searched[0].emojis[0].emoji, "🫱🏻‍🫲🏿");
        assert!(
            searched[0].emojis[0]
                .label
                .contains("Light skin tone, Dark skin tone")
        );
        let hidden = session_rows("", &["👍".into()]);
        assert!(
            hidden
                .iter()
                .filter(|row| row.category != RECENT_CATEGORY)
                .all(|row| row.emojis.iter().all(|emoji| emoji.emoji != "👍"))
        );
    }
}
