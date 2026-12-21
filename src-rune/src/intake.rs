//! Baseline link classification for magnets, torrent files, and explicit type choices.
use opul_core::MachineFormat;
use url::Url;

pub const FORMAT_CHOICES: [(MachineFormat, &str); 7] = [
    (MachineFormat::Best, "Best available"),
    (MachineFormat::BestMp4, "Best MP4"),
    (MachineFormat::P1080, "1080p"),
    (MachineFormat::P720, "720p"),
    (MachineFormat::Original, "Original file"),
    (MachineFormat::AudioMp3, "MP3 audio"),
    (MachineFormat::AudioM4a, "M4A audio"),
];

pub fn format_name(format: MachineFormat) -> &'static str {
    FORMAT_CHOICES
        .iter()
        .find(|(choice, _)| *choice == format)
        .map(|(_, label)| *label)
        .unwrap_or("Best available")
}

pub fn format_key(format: MachineFormat) -> &'static str {
    match format {
        MachineFormat::Best => "intake-format-best",
        MachineFormat::BestMp4 => "intake-format-best-mp4",
        MachineFormat::P1080 => "intake-format-1080p",
        MachineFormat::P720 => "intake-format-720p",
        MachineFormat::Original => "intake-format-original",
        MachineFormat::AudioMp3 => "intake-format-mp3",
        MachineFormat::AudioM4a => "intake-format-m4a",
    }
}

const FILE_SUFFIXES: &[&str] = &[
    ".zip", ".gz", ".bz2", ".xz", ".7z", ".rar", ".tar", ".pdf", ".dmg", ".pkg", ".exe", ".msi",
    ".iso", ".bin", ".txt", ".csv", ".json", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg",
    ".mp4", ".mkv", ".webm", ".mov", ".mp3", ".m4a", ".wav", ".flac",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadMode {
    Direct,
    Page,
    Torrent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadType {
    Automatic,
    Direct,
    Page,
    Torrent,
}

impl DownloadType {
    pub const CHOICES: [(Self, &'static str); 4] = [
        (Self::Automatic, "Automatic"),
        (Self::Direct, "File"),
        (Self::Page, "Video or playlist"),
        (Self::Torrent, "Torrent"),
    ];

    pub fn mode(self) -> Option<DownloadMode> {
        match self {
            Self::Automatic => None,
            Self::Direct => Some(DownloadMode::Direct),
            Self::Page => Some(DownloadMode::Page),
            Self::Torrent => Some(DownloadMode::Torrent),
        }
    }
}

impl DownloadMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Direct => "File",
            Self::Page => "Video or playlist",
            Self::Torrent => "Torrent",
        }
    }
}

/// Only explicit file suffixes and torrent links bypass the uncertainty prompt.
pub fn download_mode(link: &str) -> Option<DownloadMode> {
    if link.to_ascii_lowercase().starts_with("magnet:") {
        return Some(DownloadMode::Torrent);
    }
    let url = Url::parse(link).ok()?;
    let pathname = url.path().to_ascii_lowercase();
    if pathname.ends_with(".torrent") {
        return Some(DownloadMode::Torrent);
    }
    if FILE_SUFFIXES
        .iter()
        .any(|suffix| pathname.ends_with(suffix))
    {
        return Some(DownloadMode::Direct);
    }
    None
}

pub fn valid_link(value: &str, mode: DownloadMode) -> Result<(), String> {
    if mode == DownloadMode::Torrent && value.to_ascii_lowercase().starts_with("magnet:") {
        return Ok(());
    }
    match Url::parse(value) {
        Ok(url)
            if matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none() =>
        {
            Ok(())
        }
        _ if mode == DownloadMode::Torrent => Err("Use an HTTP, HTTPS, or magnet link.".into()),
        _ => Err("Enter a complete URL, including https://.".into()),
    }
}

pub const TORRENT_FILE_LIMIT: u64 = 16 * 1024 * 1024;

pub fn torrent_file_error(path: &std::path::Path) -> Option<String> {
    match std::fs::metadata(path) {
        Ok(metadata)
            if metadata.is_file()
                && metadata.len() <= TORRENT_FILE_LIMIT
                && path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".torrent") =>
        {
            None
        }
        _ => Some("Choose a .torrent file smaller than 16 MB.".into()),
    }
}
