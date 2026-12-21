use super::{Purpose, State};
use crate::backend::{Command, DownloadAction};
use opul_core::{MachineDownloadCommand, MachineSource, MachineWorkspace};
use rune::{TextEdit, Tx};
use uuid::Uuid;

impl State {
    pub fn download(&self, id: &str) -> Option<&opul_core::MachineDownload> {
        self.snapshot
            .as_ref()?
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .downloads
                    .iter()
                    .find(|download| download.id == id)
            })
    }

    pub fn download_workspace(
        &self,
        id: &str,
    ) -> Option<(&MachineWorkspace, &opul_core::MachineDownload)> {
        self.snapshot
            .as_ref()?
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .downloads
                    .iter()
                    .find(|download| download.id == id)
                    .map(|download| (workspace, download))
            })
    }

    pub fn details_focus_return(&self) -> String {
        if let Some(id) = &self.selected_download
            && self.download_row_visible(id)
        {
            return format!("download-{id}");
        }
        if self.navigation_open {
            "open-navigation".into()
        } else {
            "nav-all".into()
        }
    }

    pub(in crate::model) fn download_row_visible(&self, id: &str) -> bool {
        self.snapshot.as_ref().is_some_and(|snapshot| {
            crate::library::visible_downloads(
                snapshot,
                &self.location,
                self.query.text.trim(),
                self.filter,
                self.display().sort,
            )
            .iter()
            .any(|(_, download)| download.id == id)
        })
    }

    pub fn open_details(&mut self, download_id: String) {
        if self.download(&download_id).is_none() {
            return;
        }
        self.selected_download = Some(download_id);
        self.details_menu = false;
        self.copied_source = false;
        self.details_files_open = false;
        self.details_trackers_open = false;
        self.seed_ratio_error = None;
        self.overlay = None;
        self.library_menu = None;
        self.navigation_open = false;
        self.seed_ratio_seen.clear();
        self.sync_seed_ratio();
    }

    pub fn close_details(&mut self) {
        self.selected_download = None;
        self.details_menu = false;
        self.copied_source = false;
        self.details_files_open = false;
        self.details_trackers_open = false;
        self.seed_ratio = TextEdit::new("");
        self.seed_ratio_seen.clear();
        self.seed_ratio_error = None;
    }

    pub(in crate::model) fn sync_seed_ratio(&mut self) {
        let Some(id) = self.selected_download.clone() else {
            return;
        };
        let Some(download) = self.download(&id) else {
            return;
        };
        if download.source != MachineSource::Torrent {
            return;
        }
        let saved = download
            .seed_ratio_limit
            .map(|value| value.to_string())
            .unwrap_or_default();
        if self.seed_ratio_seen != saved {
            self.seed_ratio_seen = saved.clone();
            self.seed_ratio = TextEdit::new(&saved);
            self.seed_ratio_error = None;
        }
    }

    pub fn save_seed_ratio(&mut self) {
        if self.busy() {
            return;
        }
        let Some(download_id) = self.selected_download.clone() else {
            return;
        };
        let Some(download) = self.download(&download_id) else {
            self.close_details();
            return;
        };
        if download.source != MachineSource::Torrent {
            return;
        }
        let editable = download.capabilities.can_stop_seeding
            || download.capabilities.can_start_seeding
            || download.capabilities.can_pause
            || download.capabilities.can_resume;
        if !editable {
            return;
        }
        let trimmed = self.seed_ratio.text.trim().to_string();
        let limit = if trimmed.is_empty() {
            None
        } else {
            match trimmed.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                _ => {
                    self.seed_ratio_error = Some(
                        "Enter a positive ratio, or leave the field empty to keep seeding.".into(),
                    );
                    return;
                }
            }
        };
        self.seed_ratio_error = None;
        let request_id = Uuid::new_v4().to_string();
        self.send(
            request_id.clone(),
            Purpose::Control,
            Command::SetSeedRatio {
                request: MachineDownloadCommand {
                    request_id,
                    expected_revision: None,
                    download_id,
                },
                limit,
            },
        );
    }

    pub fn toggle_details_files(&mut self) {
        if self.selected_download.is_some() {
            self.details_files_open = !self.details_files_open;
        }
    }

    pub fn toggle_details_trackers(&mut self) {
        if self.selected_download.is_some() {
            self.details_trackers_open = !self.details_trackers_open;
        }
    }

    pub fn open_tracker(&mut self, download_id: &str, tracker: &str, tx: &mut Tx) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if self.selected_download.as_deref() != Some(download_id)
            || !download.trackers.iter().any(|item| item == tracker)
        {
            return;
        }
        self.last_opened_tracker = Some(tracker.to_string());
        let web_tracker = tracker.starts_with("http://") || tracker.starts_with("https://");
        if web_tracker && let Err(error) = tx.open_url(tracker) {
            self.error = Some(error.to_string());
        }
    }

    pub fn copy_source(&mut self, download_id: &str, tx: &mut Tx) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if download.source_url.is_empty() {
            return;
        }
        tx.copy(download.source_url.clone());
        self.copied_source = true;
    }

    pub fn reveal_output(&mut self, download_id: &str) {
        let Some(download) = self.download(download_id) else {
            self.close_details();
            return;
        };
        if !download.capabilities.can_reveal_output {
            return;
        }
        let Some(path) = download.output_path.clone() else {
            return;
        };
        self.last_reveal = Some(path.clone());
        if cfg!(test) || rune::is_headless() {
            return;
        }
        if let Err(error) = reveal_in_file_manager(&path) {
            self.error = Some(error);
        }
    }

    pub fn control(&mut self, download_id: String, action: DownloadAction) {
        if self.busy() {
            return;
        }
        let Some(download) = self.download(&download_id) else {
            if self.selected_download.as_deref() == Some(download_id.as_str()) {
                self.close_details();
            }
            return;
        };
        let allowed = match action {
            DownloadAction::Pause => download.capabilities.can_pause,
            DownloadAction::Resume => download.capabilities.can_resume,
            DownloadAction::Cancel => download.capabilities.can_cancel,
            DownloadAction::Retry => download.capabilities.can_retry,
            DownloadAction::Remove => download.capabilities.can_remove,
            DownloadAction::StartSeeding => download.capabilities.can_start_seeding,
            DownloadAction::StopSeeding => download.capabilities.can_stop_seeding,
        };
        if !allowed {
            return;
        }
        let id = Uuid::new_v4().to_string();
        let request = MachineDownloadCommand {
            request_id: id.clone(),
            expected_revision: None,
            download_id,
        };
        self.send(id, Purpose::Control, Command::Download(request, action));
    }
}

fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", path])
            .status()
            .map_err(|error| error.to_string())
            .and_then(|status| {
                status
                    .success()
                    .then_some(())
                    .ok_or_else(|| "Couldn't reveal this download.".into())
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let parent = std::path::Path::new(path)
            .parent()
            .unwrap_or_else(|| std::path::Path::new(path));
        std::process::Command::new("xdg-open")
            .arg(parent)
            .status()
            .map_err(|error| error.to_string())
            .and_then(|status| {
                status
                    .success()
                    .then_some(())
                    .ok_or_else(|| "Couldn't reveal this download.".into())
            })
    }
}
