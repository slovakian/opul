use super::State;
use crate::library::{Display, ListStyle};
use crate::preferences::{DestinationPreferences, Startup};
use crate::settings::{AppSettings, SettingsDraft, SettingsSection};
use crate::theme::Look;
use opul_core::{MachineGrouping, MachineLayout, MachineSort};
use rune::TextEdit;

impl State {
    pub(in crate::model) fn apply_session_settings(&mut self) {
        self.look = self.settings.session.look;
        self.reduced_motion = self.settings.session.reduced_motion;
        self.appearance = self.settings.session.theme;
        self.list_style = self.settings.session.list_style;
    }

    pub(in crate::model) fn persist_live_settings(&mut self) {
        let mut next = self.settings.session.clone();
        next.look = self.look;
        next.reduced_motion = self.reduced_motion;
        next.theme = self.appearance;
        next.list_style = self.list_style;
        self.settings.replace(next);
        if let Some(draft) = &mut self.settings_draft {
            draft.settings.look = self.look;
            draft.settings.reduced_motion = self.reduced_motion;
            draft.settings.theme = self.appearance;
            draft.settings.list_style = self.list_style;
        }
        self.save_settings();
    }

    pub(in crate::model) fn save_settings(&mut self) {
        if let Some((generation, settings)) = self.settings.write()
            && let Err(error) = self.client.save_settings(generation, settings)
        {
            self.settings.saved(generation, Err(error));
        }
    }

    pub(in crate::model) fn accept_settings(&mut self, result: Result<AppSettings, String>) {
        self.settings.loaded(result);
        if self.settings.loaded {
            self.apply_session_settings();
            self.refresh_unedited_settings_draft();
            self.save_settings();
            let _ = self.client.apply_live_settings(
                self.settings.session.download_bps(),
                self.settings.session.upload_bps(),
                self.settings.session.concurrent_downloads,
            );
        }
    }

    pub(in crate::model) fn refresh_unedited_settings_draft(&mut self) {
        let Some(draft) = &mut self.settings_draft else {
            return;
        };
        let session = &self.settings.session;
        if draft.settings.look == draft.opened.look {
            draft.settings.look = session.look;
        }
        if draft.settings.reduced_motion == draft.opened.reduced_motion {
            draft.settings.reduced_motion = session.reduced_motion;
        }
        if draft.settings.theme == draft.opened.theme {
            draft.settings.theme = session.theme;
        }
        if draft.settings.list_style == draft.opened.list_style {
            draft.settings.list_style = session.list_style;
        }
        if draft.settings.max_download_kbps == draft.opened.max_download_kbps {
            draft.settings.max_download_kbps = session.max_download_kbps;
            draft.download_kbps = TextEdit::new(session.max_download_kbps.to_string());
        }
        if draft.settings.max_upload_kbps == draft.opened.max_upload_kbps {
            draft.settings.max_upload_kbps = session.max_upload_kbps;
            draft.upload_kbps = TextEdit::new(session.max_upload_kbps.to_string());
        }
        if draft.settings.concurrent_downloads == draft.opened.concurrent_downloads {
            draft.settings.concurrent_downloads = session.concurrent_downloads;
        }
        if draft.settings.listen_port == draft.opened.listen_port {
            draft.settings.listen_port = session.listen_port;
            draft.listen_port = TextEdit::new(session.listen_port.to_string());
        }
        if draft.settings.randomize_port == draft.opened.randomize_port {
            draft.settings.randomize_port = session.randomize_port;
        }
        if draft.settings.enable_dht == draft.opened.enable_dht {
            draft.settings.enable_dht = session.enable_dht;
        }
        if draft.settings.max_connections == draft.opened.max_connections {
            draft.settings.max_connections = session.max_connections;
            draft.max_connections = TextEdit::new(session.max_connections.to_string());
        }
        draft.opened = session.clone();
    }

    pub(in crate::model) fn settings_saved(&mut self, generation: u64, result: Result<(), String>) {
        let closing = self
            .settings_draft
            .as_ref()
            .is_some_and(|draft| draft.saving);
        self.settings.saved(generation, result.clone());
        if let Some(draft) = &mut self.settings_draft {
            draft.saving = false;
            match result {
                Ok(()) => {
                    draft.error = None;
                    if closing {
                        self.settings_draft = None;
                        self.settings_open = false;
                        self.focus_request = Some("open-settings");
                    }
                }
                Err(error) => {
                    draft.error = Some(format!("Couldn't write preferences. Try again. {error}"));
                }
            }
        }
    }

    pub fn retry_settings(&mut self) {
        if self.settings.loaded {
            if self.settings.retry() {
                self.save_settings();
            }
        } else if let Err(error) = self.client.read_settings() {
            self.settings.error = Some(error);
        }
    }

    pub fn set_look(&mut self, look: Look) {
        self.look = look;
        self.persist_live_settings();
    }

    pub fn cycle_look(&mut self) {
        self.set_look(self.look.next());
    }

    pub fn set_list_style(&mut self, list_style: ListStyle) {
        self.list_style = list_style;
        self.persist_live_settings();
    }

    pub fn cycle_list_style(&mut self) {
        self.set_list_style(self.list_style.next());
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        self.persist_live_settings();
    }

    pub fn toggle_reduced_motion(&mut self) {
        self.set_reduced_motion(!self.reduced_motion);
    }

    pub fn open_settings(&mut self) {
        self.close_details();
        self.library_menu = None;
        self.overlay = None;
        self.settings_open = true;
        self.settings_section = SettingsSection::Appearance;
        self.settings_draft = Some(SettingsDraft::open(
            self.settings.session.clone(),
            self.destination_preferences.aggregate_destination.clone(),
            self.expansion.desired.workspace_expansion_startup,
        ));
        self.focus_request = Some("settings-appearance");
    }

    pub fn close_settings(&mut self) {
        if self
            .settings_draft
            .as_ref()
            .is_some_and(|draft| draft.saving)
        {
            return;
        }
        self.settings_open = false;
        self.settings_draft = None;
        self.focus_request = Some("open-settings");
    }

    pub fn save_settings_draft(&mut self) {
        let Some(draft) = self.settings_draft.as_mut() else {
            return;
        };
        let parsed = match draft.parsed() {
            Ok(settings) => settings,
            Err(error) => {
                draft.error = Some(error);
                return;
            }
        };
        let destination = if draft.destination_edited {
            draft.destination.clone()
        } else {
            self.destination_preferences.aggregate_destination.clone()
        };
        let startup = if draft.startup_edited {
            draft.startup
        } else {
            self.expansion.desired.workspace_expansion_startup
        };
        draft.saving = true;
        draft.error = None;
        self.settings.replace(parsed.clone());
        self.apply_session_settings();
        self.save_settings();
        if destination != self.destination_preferences.aggregate_destination {
            self.destination_preferences.aggregate_destination = destination.clone();
            self.save_destination_preferences(DestinationPreferences {
                aggregate_destination: destination,
            });
            self.sync_destination();
        }
        if startup != self.expansion.desired.workspace_expansion_startup {
            self.set_startup(startup);
        }
        let _ = self.client.apply_live_settings(
            parsed.download_bps(),
            parsed.upload_bps(),
            parsed.concurrent_downloads,
        );
        if !self.settings.loaded {
            if let Some(draft) = &mut self.settings_draft {
                draft.saving = false;
                draft.error =
                    Some("Settings are unavailable until preferences can be read.".into());
            }
            return;
        }
        if !self.settings.saving && self.settings.error.is_none() {
            self.settings_draft = None;
            self.settings_open = false;
            self.focus_request = Some("open-settings");
        }
    }

    pub fn display(&self) -> Display {
        self.views.display(&self.location, self.snapshot.as_ref())
    }

    pub fn visible_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            crate::library::visible_downloads(
                snapshot,
                &self.location,
                self.query.text.trim(),
                self.filter,
                self.display().sort,
            )
            .len()
        })
    }

    pub fn count(&self, location: &crate::navigation::Location) -> usize {
        self.snapshot.as_ref().map_or(0, |s| {
            s.workspaces
                .iter()
                .map(|w| {
                    w.downloads
                        .iter()
                        .filter(|d| location.includes(w, d))
                        .count()
                })
                .sum()
        })
    }

    pub fn breadcrumb(&self) -> String {
        match &self.location {
            crate::navigation::Location::All => "All".into(),
            crate::navigation::Location::InProgress => "In progress".into(),
            crate::navigation::Location::Completed => "Completed".into(),
            crate::navigation::Location::Workspace(_) => self
                .workspace()
                .map_or_else(|| "All".into(), |w| w.name.clone()),
            crate::navigation::Location::Folder(_, id) => self.workspace().map_or_else(
                || "All".into(),
                |w| {
                    format!(
                        "{} › {}",
                        w.name,
                        w.folders
                            .iter()
                            .find(|f| &f.id == id)
                            .map_or("", |f| &f.name)
                    )
                },
            ),
        }
    }

    pub fn library_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |snapshot| {
            snapshot
                .workspaces
                .iter()
                .map(|workspace| workspace.downloads.len())
                .sum()
        })
    }

    pub fn set_layout(&mut self, layout: MachineLayout) {
        let mut display = self.display();
        display.layout = layout;
        self.apply_display(display);
    }

    pub fn set_sort(&mut self, sort: MachineSort) {
        let mut display = self.display();
        display.sort = sort;
        self.apply_display(display);
    }

    pub fn set_grouping(&mut self, grouping: MachineGrouping) {
        let mut display = self.display();
        display.grouping = grouping;
        self.apply_display(display);
    }

    pub(in crate::model) fn apply_display(&mut self, display: Display) {
        self.views.set_display(&self.location, display);
        self.save_views();
    }

    pub(in crate::model) fn save_views(&mut self) {
        if let Some((generation, preferences)) = self.views.write_aggregates()
            && let Err(error) = self
                .client
                .save_library_preferences(generation, preferences)
        {
            self.views.aggregates_saved(generation, Err(error));
        }
        for (generation, workspace_id, display) in self.views.pending_workspace_writes() {
            if let Err(error) =
                self.client
                    .set_workspace_view(generation, workspace_id.clone(), display)
            {
                self.views
                    .workspace_saved(generation, &workspace_id, Err(error));
            }
        }
    }
    pub fn retry_views(&mut self) {
        if self.views.loaded {
            if self.views.retry() {
                self.save_views();
            }
        } else if let Err(error) = self.client.read_library_preferences() {
            self.views.error = Some(error);
        }
    }
    pub fn toggle_expansion(&mut self, id: String) {
        self.expansion.toggle(id);
        self.save_expansion();
    }

    pub fn set_startup(&mut self, startup: Startup) {
        self.expansion.startup(startup);
        if let Some(draft) = &mut self.settings_draft
            && !draft.startup_edited
        {
            draft.startup = startup;
            draft.opened_startup = startup;
        }
        self.save_expansion();
    }

    pub(in crate::model) fn save_expansion(&mut self) {
        if let Some((generation, preferences)) = self.expansion.write()
            && let Err(error) = self.client.save_preferences(generation, preferences)
        {
            self.expansion.saved(generation, Err(error));
        }
    }

    pub fn retry_expansion(&mut self) {
        if self.expansion.loaded {
            self.save_expansion();
        } else if let Err(error) = self.client.read_preferences() {
            self.expansion.error = Some(error);
        }
    }

    pub(in crate::model) fn clean_expansion(&mut self) {
        if let Some(snapshot) = &self.snapshot {
            self.expansion
                .retain(&snapshot.workspaces.iter().map(|w| w.id.clone()).collect());
        }
    }
}
