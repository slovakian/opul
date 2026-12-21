//! App Settings persistence. Independent of navigation, library, and destination files.
use crate::library::ListStyle;
use crate::preferences::{AggregateDestination, Startup, read_json, write_json};
use crate::theme::Look;
use rune::TextEdit;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

impl Appearance {
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => system_dark,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub look: Look,
    pub reduced_motion: bool,
    pub theme: Appearance,
    pub list_style: ListStyle,
    pub max_download_kbps: u32,
    pub max_upload_kbps: u32,
    pub concurrent_downloads: u32,
    pub listen_port: u16,
    pub randomize_port: bool,
    pub enable_dht: bool,
    pub max_connections: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            look: Look::SoftEdge,
            reduced_motion: false,
            theme: Appearance::System,
            list_style: ListStyle::Cards,
            max_download_kbps: 0,
            max_upload_kbps: 0,
            concurrent_downloads: 3,
            listen_port: 6881,
            randomize_port: true,
            enable_dht: true,
            max_connections: 200,
        }
    }
}

impl AppSettings {
    pub fn read(path: &Path) -> Result<Self, String> {
        read_json(path)
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        write_json(path, self)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=32).contains(&self.concurrent_downloads)
            || self.max_connections == 0
            || self.max_connections > 10_000
            || (!self.randomize_port && self.listen_port == 0)
        {
            return Err("Check the connection limits and listen port.".into());
        }
        Ok(())
    }

    pub fn download_bps(&self) -> u64 {
        u64::from(self.max_download_kbps) * 1024
    }

    pub fn upload_bps(&self) -> u64 {
        u64::from(self.max_upload_kbps) * 1024
    }
}

#[derive(Default)]
pub struct SettingsStore {
    pub session: AppSettings,
    pub desired: AppSettings,
    pub loaded: bool,
    pub error: Option<String>,
    pub saving: bool,
    generation: u64,
    edited: bool,
}

impl SettingsStore {
    pub fn loaded(&mut self, result: Result<AppSettings, String>) {
        if self.loaded {
            return;
        }
        match result {
            Ok(saved) => {
                if !self.edited {
                    self.session = saved.clone();
                    self.desired = saved;
                } else {
                    self.desired = self.session.clone();
                }
                self.loaded = true;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Couldn't read settings: {error}"));
            }
        }
    }

    pub fn replace(&mut self, settings: AppSettings) {
        self.session = settings.clone();
        self.desired = settings;
        self.edited = true;
        self.generation += 1;
        self.error = None;
    }

    pub fn write(&mut self) -> Option<(u64, AppSettings)> {
        if !self.loaded || !self.edited {
            return None;
        }
        self.saving = true;
        self.error = None;
        Some((self.generation, self.desired.clone()))
    }

    pub fn saved(&mut self, generation: u64, result: Result<(), String>) {
        if generation != self.generation {
            return;
        }
        self.saving = false;
        match result {
            Ok(()) => {
                self.edited = false;
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Couldn't save settings: {error}")),
        }
    }

    pub fn retry(&mut self) -> bool {
        if !self.loaded {
            return false;
        }
        self.error = None;
        self.edited = true;
        true
    }
}

pub fn parse_u32(value: &str) -> Option<u32> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Some(0);
    }
    trimmed.parse().ok()
}

pub fn parse_u16(value: &str) -> Option<u16> {
    value.trim().parse().ok()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Downloads,
    Torrents,
    Workspaces,
    Tools,
    Updates,
    About,
}

impl SettingsSection {
    pub fn name(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Downloads => "Downloads",
            Self::Torrents => "Torrents",
            Self::Workspaces => "Workspaces",
            Self::Tools => "Tools",
            Self::Updates => "Updates",
            Self::About => "About",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Appearance => "settings-appearance",
            Self::Downloads => "settings-downloads",
            Self::Torrents => "settings-torrents",
            Self::Workspaces => "settings-workspaces",
            Self::Tools => "settings-tools",
            Self::Updates => "settings-updates",
            Self::About => "settings-about",
        }
    }

    pub fn all() -> [Self; 7] {
        [
            Self::Appearance,
            Self::Downloads,
            Self::Torrents,
            Self::Workspaces,
            Self::Tools,
            Self::Updates,
            Self::About,
        ]
    }

    pub fn immediate(self) -> bool {
        matches!(self, Self::Tools | Self::Updates)
    }
}

pub struct SettingsDraft {
    pub settings: AppSettings,
    pub opened: AppSettings,
    pub destination: AggregateDestination,
    pub startup: Startup,
    pub opened_destination: AggregateDestination,
    pub opened_startup: Startup,
    pub destination_edited: bool,
    pub startup_edited: bool,
    pub download_kbps: TextEdit,
    pub upload_kbps: TextEdit,
    pub listen_port: TextEdit,
    pub max_connections: TextEdit,
    pub error: Option<String>,
    pub saving: bool,
}

impl SettingsDraft {
    pub fn open(
        settings: AppSettings,
        destination: AggregateDestination,
        startup: Startup,
    ) -> Self {
        Self {
            download_kbps: TextEdit::new(settings.max_download_kbps.to_string()),
            upload_kbps: TextEdit::new(settings.max_upload_kbps.to_string()),
            listen_port: TextEdit::new(settings.listen_port.to_string()),
            max_connections: TextEdit::new(settings.max_connections.to_string()),
            opened: settings.clone(),
            settings,
            destination: destination.clone(),
            startup,
            opened_destination: destination,
            opened_startup: startup,
            destination_edited: false,
            startup_edited: false,
            error: None,
            saving: false,
        }
    }

    pub fn parsed(&self) -> Result<AppSettings, String> {
        let mut settings = self.settings.clone();
        settings.max_download_kbps = parse_u32(&self.download_kbps.text)
            .ok_or_else(|| "Check the connection limits and listen port.".to_string())?;
        settings.max_upload_kbps = parse_u32(&self.upload_kbps.text)
            .ok_or_else(|| "Check the connection limits and listen port.".to_string())?;
        settings.listen_port = parse_u16(&self.listen_port.text)
            .ok_or_else(|| "Check the connection limits and listen port.".to_string())?;
        settings.max_connections = parse_u32(&self.max_connections.text)
            .ok_or_else(|| "Check the connection limits and listen port.".to_string())?;
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(test)]
#[path = "settings_unit_tests.rs"]
mod tests;
