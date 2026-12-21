//! Baseline link classification for magnets, torrent files, and explicit type choices.
use url::Url;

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
