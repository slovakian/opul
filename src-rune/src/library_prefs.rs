//! Per-view library display preferences. Look, list style, and reduced motion stay session-local
//! until #113 persists Settings.
use crate::library::{Display, LibraryPreferences};
use crate::navigation::Location;
use opul_core::MachineSnapshot;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct LibraryViews {
    pub session: LibraryPreferences,
    pub desired: LibraryPreferences,
    pub workspace: BTreeMap<String, Display>,
    pub loaded: bool,
    pub error: Option<String>,
    pub saving: bool,
    generation: u64,
    aggregate_edits: bool,
    workspace_edits: BTreeMap<String, Display>,
    workspace_saving: BTreeMap<String, u64>,
}

impl LibraryViews {
    pub fn display(&self, location: &Location, snapshot: Option<&MachineSnapshot>) -> Display {
        match location {
            Location::Workspace(id) | Location::Folder(id, _) => self
                .workspace
                .get(id)
                .copied()
                .or_else(|| {
                    snapshot.and_then(|snapshot| {
                        snapshot
                            .workspaces
                            .iter()
                            .find(|workspace| &workspace.id == id)
                            .map(Display::from_workspace)
                    })
                })
                .unwrap_or_default(),
            _ => self.session.view(location),
        }
    }

    pub fn set_display(&mut self, location: &Location, display: Display) {
        match location {
            Location::Workspace(id) | Location::Folder(id, _) => {
                self.workspace.insert(id.clone(), display);
                self.workspace_edits.insert(id.clone(), display);
                self.generation += 1;
            }
            _ => {
                self.session.set_aggregate(location, display);
                self.desired.set_aggregate(location, display);
                self.aggregate_edits = true;
                self.generation += 1;
            }
        }
        self.error = None;
    }

    pub fn loaded(&mut self, result: Result<LibraryPreferences, String>) {
        if self.loaded {
            return;
        }
        match result {
            Ok(saved) => {
                let mut session = saved.clone();
                if self.aggregate_edits {
                    session.aggregate_views.all = self.session.aggregate_views.all;
                    session.aggregate_views.active = self.session.aggregate_views.active;
                    session.aggregate_views.finished = self.session.aggregate_views.finished;
                }
                self.session = session.clone();
                self.desired = session;
                if self.aggregate_edits {
                    self.desired = self.session.clone();
                }
                self.loaded = true;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Couldn't read display preferences: {error}"));
            }
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &MachineSnapshot) {
        for workspace in &snapshot.workspaces {
            let saved = Display::from_workspace(workspace);
            if self.workspace_edits.get(&workspace.id) == Some(&saved) {
                self.workspace_edits.remove(&workspace.id);
                self.workspace_saving.remove(&workspace.id);
            }
            if !self.workspace_edits.contains_key(&workspace.id) {
                self.workspace.insert(workspace.id.clone(), saved);
            }
        }
        self.workspace.retain(|id, _| {
            snapshot
                .workspaces
                .iter()
                .any(|workspace| &workspace.id == id)
        });
        self.workspace_edits.retain(|id, _| {
            snapshot
                .workspaces
                .iter()
                .any(|workspace| &workspace.id == id)
        });
    }

    pub fn write_aggregates(&mut self) -> Option<(u64, LibraryPreferences)> {
        if !self.loaded || !self.aggregate_edits {
            return None;
        }
        self.saving = true;
        self.error = None;
        Some((self.generation, self.desired.clone()))
    }

    pub fn aggregates_saved(&mut self, generation: u64, result: Result<(), String>) {
        if generation != self.generation {
            return;
        }
        self.saving = false;
        match result {
            Ok(()) => {
                self.aggregate_edits = false;
                if self.workspace_edits.is_empty() {
                    self.error = None;
                }
            }
            Err(error) => {
                self.error = Some(format!("Couldn't save display preferences: {error}"));
            }
        }
    }

    pub fn pending_workspace_writes(&mut self) -> Vec<(u64, String, Display)> {
        let mut writes = Vec::new();
        for (id, display) in &self.workspace_edits {
            if self.workspace_saving.get(id) == Some(&self.generation) {
                continue;
            }
            self.workspace_saving.insert(id.clone(), self.generation);
            writes.push((self.generation, id.clone(), *display));
        }
        if !writes.is_empty() {
            self.saving = true;
            self.error = None;
        }
        writes
    }

    pub fn workspace_saved(
        &mut self,
        generation: u64,
        workspace_id: &str,
        result: Result<(), String>,
    ) {
        if self.workspace_saving.get(workspace_id) != Some(&generation) {
            return;
        }
        match result {
            Ok(()) => {
                // Keep the session overlay until the matching projection arrives.
            }
            Err(error) => {
                self.workspace_saving.remove(workspace_id);
                self.saving = false;
                self.error = Some(format!("Couldn't save display preferences: {error}"));
            }
        }
        if self.workspace_saving.is_empty() && !self.aggregate_edits {
            self.saving = false;
        }
    }

    pub fn retry(&mut self) -> bool {
        if !self.loaded {
            return false;
        }
        self.error = None;
        true
    }
}
