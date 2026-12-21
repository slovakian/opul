//! Per-view library display preferences for aggregate locations and workspaces.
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
    aggregate_generation: u64,
    workspace_generation: u64,
    aggregate_edits: bool,
    edited_all: bool,
    edited_active: bool,
    edited_finished: bool,
    aggregate_saving: Option<u64>,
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
                self.workspace_generation += 1;
            }
            _ => {
                self.session.set_aggregate(location, display);
                self.desired.set_aggregate(location, display);
                self.mark_aggregate_edited(location);
                self.aggregate_edits = true;
                self.aggregate_generation += 1;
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
                let mut session = saved;
                if self.edited_all {
                    session.aggregate_views.all = self.session.aggregate_views.all;
                }
                if self.edited_active {
                    session.aggregate_views.active = self.session.aggregate_views.active;
                }
                if self.edited_finished {
                    session.aggregate_views.finished = self.session.aggregate_views.finished;
                }
                self.session = session.clone();
                self.desired = session;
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
        self.workspace_saving.retain(|id, _| {
            snapshot
                .workspaces
                .iter()
                .any(|workspace| &workspace.id == id)
        });
        self.refresh_saving();
    }

    pub fn write_aggregates(&mut self) -> Option<(u64, LibraryPreferences)> {
        if !self.loaded || !self.aggregate_edits {
            return None;
        }
        self.aggregate_saving = Some(self.aggregate_generation);
        self.refresh_saving();
        self.error = None;
        Some((self.aggregate_generation, self.desired.clone()))
    }

    pub fn aggregates_saved(&mut self, generation: u64, result: Result<(), String>) {
        if generation != self.aggregate_generation {
            return;
        }
        self.aggregate_saving = None;
        match result {
            Ok(()) => {
                self.aggregate_edits = false;
                self.edited_all = false;
                self.edited_active = false;
                self.edited_finished = false;
                if self.workspace_edits.is_empty() {
                    self.error = None;
                }
            }
            Err(error) => {
                self.error = Some(format!("Couldn't save display preferences: {error}"));
            }
        }
        self.refresh_saving();
    }

    pub fn pending_workspace_writes(&mut self) -> Vec<(u64, String, Display)> {
        let mut writes = Vec::new();
        for (id, display) in &self.workspace_edits {
            if self.workspace_saving.get(id) == Some(&self.workspace_generation) {
                continue;
            }
            self.workspace_saving
                .insert(id.clone(), self.workspace_generation);
            writes.push((self.workspace_generation, id.clone(), *display));
        }
        if !writes.is_empty() {
            self.error = None;
        }
        self.refresh_saving();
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
                self.error = Some(format!("Couldn't save display preferences: {error}"));
            }
        }
        self.refresh_saving();
    }

    pub fn retry(&mut self) -> bool {
        if !self.loaded {
            return false;
        }
        self.error = None;
        true
    }

    fn mark_aggregate_edited(&mut self, location: &Location) {
        match location {
            Location::All => self.edited_all = true,
            Location::InProgress => self.edited_active = true,
            Location::Completed => self.edited_finished = true,
            Location::Workspace(_) | Location::Folder(_, _) => {}
        }
    }

    fn refresh_saving(&mut self) {
        self.saving = self.aggregate_saving.is_some() || !self.workspace_saving.is_empty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opul_core::{
        MachineFileOrganization, MachineFormat, MachineGrouping, MachineLayout,
        MachineSessionState, MachineSort, MachineWorkspace, MachineWorkspaceIcon,
        MachineWorkspaceIconKind,
    };

    fn display(layout: MachineLayout, sort: MachineSort, grouping: MachineGrouping) -> Display {
        Display {
            layout,
            sort,
            grouping,
        }
    }

    fn workspace(id: &str, view: Display) -> MachineWorkspace {
        MachineWorkspace {
            id: id.into(),
            name: id.into(),
            icon: MachineWorkspaceIcon {
                kind: MachineWorkspaceIconKind::Symbol,
                value: "folder".into(),
            },
            appearance: Default::default(),
            folders: Vec::new(),
            default_format: MachineFormat::Original,
            file_organization: MachineFileOrganization::Automatic,
            layout: view.layout,
            sort: view.sort,
            grouping: view.grouping,
            downloads: Vec::new(),
        }
    }

    fn snapshot(workspaces: Vec<MachineWorkspace>) -> MachineSnapshot {
        MachineSnapshot {
            revision: 1,
            boot_id: Some("boot".into()),
            sequence: 1,
            session: MachineSessionState::Running,
            workspaces,
            recent_emoji: Vec::new(),
            recovery_notices: Vec::new(),
        }
    }

    #[test]
    fn interleaved_aggregate_save_and_workspace_edit_keeps_the_aggregate_ack() {
        let mut views = LibraryViews::default();
        views.loaded(Ok(LibraryPreferences::default()));
        let all = display(
            MachineLayout::Table,
            MachineSort::Name,
            MachineGrouping::State,
        );
        views.set_display(&Location::All, all);
        let (generation, written) = views.write_aggregates().expect("aggregate write");
        assert_eq!(written.aggregate_views.all, all);
        assert!(views.saving);
        assert!(views.aggregate_edits);

        let workspace_display = display(
            MachineLayout::List,
            MachineSort::State,
            MachineGrouping::Folder,
        );
        views.set_display(&Location::Workspace("ws".into()), workspace_display);
        let pending = views.pending_workspace_writes();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].1, "ws");
        assert_eq!(pending[0].2, workspace_display);

        views.aggregates_saved(generation, Ok(()));
        assert!(!views.aggregate_edits);
        assert!(views.write_aggregates().is_none());
        assert!(views.saving);

        views.workspace_saved(pending[0].0, "ws", Ok(()));
        views.observe_snapshot(&snapshot(vec![workspace("ws", workspace_display)]));
        assert!(!views.saving);
        assert!(views.workspace_edits.is_empty());
        assert!(views.workspace_saving.is_empty());
        assert_eq!(
            views.display(&Location::All, None),
            all,
            "aggregate display stays on the edited All view"
        );
    }

    #[test]
    fn preload_edit_to_all_preserves_restored_in_progress_and_completed() {
        let mut views = LibraryViews::default();
        let early_all = display(
            MachineLayout::Table,
            MachineSort::Name,
            MachineGrouping::Kind,
        );
        views.set_display(&Location::All, early_all);
        assert!(views.write_aggregates().is_none());

        let restored = LibraryPreferences {
            aggregate_views: crate::library::AggregateViews {
                all: display(
                    MachineLayout::List,
                    MachineSort::Order,
                    MachineGrouping::None,
                ),
                active: display(
                    MachineLayout::Table,
                    MachineSort::Source,
                    MachineGrouping::State,
                ),
                finished: display(
                    MachineLayout::List,
                    MachineSort::State,
                    MachineGrouping::Folder,
                ),
            },
        };
        views.loaded(Ok(restored.clone()));

        assert_eq!(views.display(&Location::All, None), early_all);
        assert_eq!(
            views.display(&Location::InProgress, None),
            restored.aggregate_views.active
        );
        assert_eq!(
            views.display(&Location::Completed, None),
            restored.aggregate_views.finished
        );

        let (_, written) = views.write_aggregates().expect("merged aggregate write");
        assert_eq!(written.aggregate_views.all, early_all);
        assert_eq!(
            written.aggregate_views.active,
            restored.aggregate_views.active
        );
        assert_eq!(
            written.aggregate_views.finished,
            restored.aggregate_views.finished
        );
    }

    #[test]
    fn removed_workspaces_are_pruned_from_workspace_saving() {
        let mut views = LibraryViews::default();
        views.loaded(Ok(LibraryPreferences::default()));
        let initial = Display::default();
        views.observe_snapshot(&snapshot(vec![workspace("gone", initial)]));

        let edited = display(
            MachineLayout::Table,
            MachineSort::Name,
            MachineGrouping::Source,
        );
        views.set_display(&Location::Workspace("gone".into()), edited);
        let pending = views.pending_workspace_writes();
        assert_eq!(pending.len(), 1);
        assert!(views.workspace_saving.contains_key("gone"));
        assert!(views.saving);

        views.observe_snapshot(&snapshot(Vec::new()));
        assert!(!views.workspace_saving.contains_key("gone"));
        assert!(!views.workspace.contains_key("gone"));
        assert!(!views.workspace_edits.contains_key("gone"));
        assert!(!views.saving);
        assert!(views.pending_workspace_writes().is_empty());
    }
}
