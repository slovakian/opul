use super::{State, UpdateNotice};
use crate::app_updates::Phase;
use rune::Tx;

impl State {
    pub fn refresh_updates(&mut self) -> bool {
        let snapshot = self.updates.snapshot();
        if snapshot == self.updates_snapshot {
            self.sync_update_notice();
            return false;
        }
        self.updates_snapshot = snapshot;
        self.sync_update_notice();
        true
    }

    pub(in crate::model) fn sync_update_notice(&mut self) {
        match &self.updates_snapshot.phase {
            Phase::Available { version } => {
                if self.update_notice.is_none()
                    && let Ok(Some(claimed)) = self.updates.take_notice()
                {
                    self.update_notice = Some(UpdateNotice::Available(claimed));
                } else if matches!(
                    &self.update_notice,
                    Some(UpdateNotice::Available(current)) if current != version
                ) {
                    self.update_notice = None;
                }
            }
            Phase::Ready { version } => {
                self.update_notice = Some(UpdateNotice::Ready(version.clone()));
            }
            Phase::DownloadFailed {
                version,
                automatic: false,
                message,
            } => {
                self.update_notice = Some(UpdateNotice::Failed {
                    version: version.clone(),
                    message: message.clone(),
                });
            }
            Phase::Downloading {
                automatic: false, ..
            } => {}
            _ => {
                if matches!(
                    self.update_notice,
                    Some(UpdateNotice::Ready(_) | UpdateNotice::Failed { .. })
                ) {
                    self.update_notice = None;
                }
            }
        }
    }

    pub fn check_for_updates(&mut self) {
        self.update_error = None;
        self.updates_snapshot = self.updates.check(crate::app_updates::Origin::Manual);
        self.sync_update_notice();
    }

    pub fn check_for_updates_from_menu(&mut self) {
        self.open_settings();
        self.settings_section = crate::settings::SettingsSection::Updates;
        self.focus_request = Some("settings-updates");
        self.check_for_updates();
    }

    pub fn download_update(&mut self) {
        match self.updates.download(false) {
            Ok(snapshot) => {
                self.update_error = None;
                self.updates_snapshot = snapshot;
            }
            Err(error) => self.update_error = Some(error),
        }
        self.sync_update_notice();
    }

    pub fn configure_updates(&mut self, check_automatically: bool, install_automatically: bool) {
        match self
            .updates
            .configure(check_automatically, install_automatically)
        {
            Ok(snapshot) => {
                self.update_error = None;
                self.updates_snapshot = snapshot;
            }
            Err(error) => self.update_error = Some(error),
        }
        self.sync_update_notice();
    }

    pub fn activate_update_notice(&mut self, tx: &mut Tx) {
        match self.update_notice.clone() {
            Some(UpdateNotice::Available(_) | UpdateNotice::Failed { .. }) => {
                self.download_update()
            }
            Some(UpdateNotice::Ready(_)) => self.request_update_restart(tx),
            None => {}
        }
    }

    pub fn dismiss_update_notice(&mut self) {
        self.update_notice = None;
    }

    pub fn active_download_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            snapshot
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.downloads.iter())
                .filter(|download| crate::library::is_active(download.state))
                .count()
        })
    }

    pub fn request_update_restart(&mut self, tx: &mut Tx) {
        if self.updates.ready_version().is_none() {
            self.update_error = Some("There's no update waiting to finish.".into());
            return;
        }
        if self.active_download_count() > 0 {
            self.update_restart_confirm = true;
            return;
        }
        self.confirm_update_restart(tx);
    }

    pub fn cancel_update_restart(&mut self) {
        self.update_restart_confirm = false;
    }

    pub fn confirm_update_restart(&mut self, tx: &mut Tx) {
        self.update_restart_confirm = false;
        if self.updates.ready_version().is_none() {
            self.update_error = Some("There's no update waiting to finish.".into());
            return;
        }
        self.shutdown();
        self.update_restart_requested = true;
        // Headless and unit tests stop at the core Stopped barrier. A packaged
        // process has to quit so Rune can start the replaced bundle again.
        if cfg!(test) || rune::is_headless() {
            return;
        }
        tx.relaunch();
    }

    pub fn open_release_notes(&mut self, url: &str) {
        self.last_release_notes = Some(url.to_string());
        if cfg!(test) || rune::is_headless() {
            return;
        }
        #[cfg(target_os = "macos")]
        let opener = "open";
        #[cfg(not(target_os = "macos"))]
        let opener = "xdg-open";
        if let Err(error) = std::process::Command::new(opener).arg(url).status() {
            self.update_error = Some(error.to_string());
        }
    }
}
