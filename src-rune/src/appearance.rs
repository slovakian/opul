//! Workspace emoji eligibility, resolved treatments, frozen color suggestions, and shared artwork.
use crate::theme::{NAME, Theme};
use opul_core::{
    AppearancePreference, FolderTreatment, MachineWorkspace, MachineWorkspaceIconKind,
    WorkspaceAppearance,
};
use rune::{El, TextStyle, text};
use std::sync::LazyLock;

const FOLDER_EMOJI: &str = "📁";

static PALETTE: LazyLock<Vec<FolderTreatment>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/application/folder-treatments.json"))
        .expect("the bundled folder palette must contain twelve valid treatments")
});

const EXCLUDED: &[&str] = &[
    "⚪", "⚫", "⬜", "⬛", "◻", "◼", "◽", "◾", "▫", "▪", "🤍", "🖤", "🩶", "☠", "💀", "👻", "🕳",
    "🏴", "🏳", "♟", "🔲", "🔳", "➕", "➖", "➗", "✖", "✔", "☑", "➰", "➿", "〰", "❔", "❕",
    "🔘", "🔌",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Treatment {
    pub preset_id: Option<String>,
    pub hue: u16,
    pub saturation: u16,
    pub brightness: u16,
}

pub fn palette() -> &'static [FolderTreatment] {
    &PALETTE
}

pub fn presentation_key(emoji: &str) -> String {
    emoji.replace(['\u{fe0e}', '\u{fe0f}'], "")
}

pub fn is_folder_emoji(emoji: &str) -> bool {
    presentation_key(emoji) == FOLDER_EMOJI
}

pub fn can_treat_emoji(emoji: &str) -> bool {
    let key = presentation_key(emoji);
    !EXCLUDED.iter().any(|item| *item == key)
}

pub fn workspace_emoji(workspace: &MachineWorkspace) -> String {
    if workspace.icon.kind == MachineWorkspaceIconKind::Emoji
        && !workspace.icon.value.trim().is_empty()
    {
        workspace.icon.value.clone()
    } else {
        FOLDER_EMOJI.into()
    }
}

pub fn emoji_treatment(emoji: &str, appearance: &WorkspaceAppearance) -> Option<Treatment> {
    if !can_treat_emoji(emoji) {
        return None;
    }
    match &appearance.preference {
        AppearancePreference::Automatic => {
            if is_folder_emoji(emoji) {
                appearance.automatic_folder.as_ref().map(from_folder)
            } else {
                None
            }
        }
        AppearancePreference::Original => None,
        AppearancePreference::Preset { treatment } => Some(from_folder(treatment)),
        AppearancePreference::Custom {
            hue,
            saturation,
            brightness,
        } => Some(Treatment {
            preset_id: None,
            hue: *hue,
            saturation: *saturation,
            brightness: *brightness,
        }),
    }
}

fn from_folder(treatment: &FolderTreatment) -> Treatment {
    Treatment {
        preset_id: Some(treatment.preset_id.clone()),
        hue: treatment.hue,
        saturation: treatment.saturation,
        brightness: treatment.brightness,
    }
}

pub fn treatment_label(treatment: Option<&Treatment>) -> String {
    match treatment {
        Some(treatment) => format!(
            "hue {} saturation {} brightness {}{}",
            treatment.hue,
            treatment.saturation,
            treatment.brightness,
            treatment
                .preset_id
                .as_ref()
                .map(|id| format!(" preset {id}"))
                .unwrap_or_default()
        ),
        None => "original".into(),
    }
}

/// Shared artwork renderer. The pinned Rune revision has no CSS hue-rotate filter, so the
/// resolved treatment is recorded on the element for every surface that shows the emoji.
pub fn artwork(key: &str, emoji: &str, appearance: &WorkspaceAppearance, size: TextStyle) -> El {
    let treatment = emoji_treatment(emoji, appearance);
    text(emoji)
        .key(key)
        .font(size)
        .label(format!("{emoji} {}", treatment_label(treatment.as_ref())))
        .description(treatment_label(treatment.as_ref()))
        .a11y_hidden()
}

pub fn workspace_artwork_keyed(key: &str, workspace: &MachineWorkspace, theme: &Theme) -> El {
    let emoji = workspace_emoji(workspace);
    if workspace.icon.kind == MachineWorkspaceIconKind::Emoji
        || workspace.icon.kind == MachineWorkspaceIconKind::Symbol
    {
        artwork(key, &emoji, &workspace.appearance, NAME)
    } else {
        crate::components::folder_icon(theme)
    }
}

fn identity_seed_js(identity: &str) -> u32 {
    let mut hash = 2_166_136_261u32;
    for character in identity.chars() {
        hash ^= character as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn sample(seed: u32, saved: Option<&FolderTreatment>) -> Vec<FolderTreatment> {
    let mut remaining: Vec<FolderTreatment> = palette()
        .iter()
        .filter(|item| saved.is_none_or(|saved| item.preset_id != saved.preset_id))
        .cloned()
        .collect();
    let mut state = seed;
    for index in (1..remaining.len()).rev() {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let target = ((u64::from(state) * (index as u64 + 1)) / 4_294_967_296) as usize;
        remaining.swap(index, target);
    }
    if let Some(saved) = saved {
        let mut choices = vec![saved.clone()];
        choices.extend(remaining);
        choices
    } else {
        remaining
    }
}

fn saved_preset(appearance: &WorkspaceAppearance) -> Option<FolderTreatment> {
    match &appearance.preference {
        AppearancePreference::Preset { treatment }
            if palette()
                .iter()
                .any(|item| item.preset_id == treatment.preset_id) =>
        {
            Some(treatment.clone())
        }
        _ => None,
    }
}

pub fn color_suggestions(
    workspace_id: &str,
    appearance: &WorkspaceAppearance,
    other_seed: u32,
) -> (Vec<FolderTreatment>, Vec<FolderTreatment>) {
    let built_in = saved_preset(appearance);
    let automatic = appearance.automatic_folder.as_ref().filter(|automatic| {
        palette()
            .iter()
            .any(|item| item.preset_id == automatic.preset_id)
    });
    let folder = built_in.as_ref().or(automatic);
    (
        sample(identity_seed_js(workspace_id), folder),
        sample(other_seed, built_in.as_ref()),
    )
}

pub fn custom_from_preview(emoji: &str, appearance: &WorkspaceAppearance) -> AppearancePreference {
    let current = emoji_treatment(emoji, appearance);
    AppearancePreference::Custom {
        hue: current.as_ref().map(|item| item.hue).unwrap_or(0),
        saturation: current.as_ref().map(|item| item.saturation).unwrap_or(100),
        brightness: current.as_ref().map(|item| item.brightness).unwrap_or(100),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_and_exclusion_matching_ignores_presentation_selectors() {
        assert!(is_folder_emoji("📁"));
        assert!(is_folder_emoji("📁\u{fe0f}"));
        assert!(!can_treat_emoji("⚪"));
        assert!(!can_treat_emoji("⚪\u{fe0f}"));
        assert!(can_treat_emoji("🐼"));
        assert!(can_treat_emoji("📁"));
    }

    #[test]
    fn automatic_folder_treatment_suspends_for_other_emoji() {
        let appearance = WorkspaceAppearance {
            automatic_folder: Some(palette()[0].clone()),
            preference: AppearancePreference::Automatic,
        };
        assert_eq!(
            emoji_treatment("📁", &appearance)
                .unwrap()
                .preset_id
                .as_deref(),
            Some("gold")
        );
        assert!(emoji_treatment("🐼", &appearance).is_none());
        let original = WorkspaceAppearance {
            automatic_folder: appearance.automatic_folder.clone(),
            preference: AppearancePreference::Original,
        };
        assert!(emoji_treatment("📁", &original).is_none());
    }

    #[test]
    fn folder_suggestions_are_stable_for_a_workspace_id() {
        let appearance = WorkspaceAppearance {
            automatic_folder: Some(palette()[0].clone()),
            preference: AppearancePreference::Automatic,
        };
        let first = color_suggestions("workspace-1", &appearance, 7);
        let second = color_suggestions("workspace-1", &appearance, 99);
        assert_eq!(first.0, second.0);
        assert_eq!(first.0[0].preset_id, "gold");
        assert_eq!(first.0.len(), 12);
        assert_ne!(first.1, second.1);
    }
}
