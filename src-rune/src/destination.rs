//! Contextual and temporary Download destinations over the library projection.
use crate::navigation::Location;
use crate::preferences::AggregateDestination;
use opul_core::{MachineFolder, MachineSnapshot, MachineWorkspace};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub workspace_id: String,
    pub folder_id: String,
}

pub fn folder_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string())
}

pub fn workspace_destination<'a>(
    workspace: &'a MachineWorkspace,
    folder_id: Option<&str>,
) -> Option<(&'a MachineWorkspace, &'a MachineFolder)> {
    let folder = folder_id
        .and_then(|id| workspace.folders.iter().find(|folder| folder.id == id))
        .or_else(|| workspace.folders.iter().find(|folder| folder.is_default))?;
    Some((workspace, folder))
}

pub fn natural_destination<'a>(
    snapshot: &'a MachineSnapshot,
    location: &Location,
    aggregate: &AggregateDestination,
) -> Option<(&'a MachineWorkspace, &'a MachineFolder)> {
    match location {
        Location::Workspace(id) | Location::Folder(id, _) => {
            let workspace = snapshot.workspaces.iter().find(|item| &item.id == id)?;
            let folder_id = match location {
                Location::Folder(_, folder) => Some(folder.as_str()),
                _ => None,
            };
            workspace_destination(workspace, folder_id)
        }
        Location::All | Location::InProgress | Location::Completed => {
            if snapshot.workspaces.len() == 1 {
                return workspace_destination(&snapshot.workspaces[0], None);
            }
            match aggregate {
                AggregateDestination::Workspace { workspace_id } => snapshot
                    .workspaces
                    .iter()
                    .find(|item| &item.id == workspace_id)
                    .and_then(|workspace| workspace_destination(workspace, None)),
                AggregateDestination::Prompt => None,
            }
        }
    }
}

pub fn recommended_workspace<'a>(
    snapshot: &'a MachineSnapshot,
    aggregate: &AggregateDestination,
    last_used: Option<&str>,
) -> Option<&'a MachineWorkspace> {
    if let AggregateDestination::Workspace { workspace_id } = aggregate
        && let Some(workspace) = snapshot
            .workspaces
            .iter()
            .find(|item| &item.id == workspace_id)
    {
        return Some(workspace);
    }
    last_used
        .and_then(|id| snapshot.workspaces.iter().find(|item| item.id == id))
        .or_else(|| snapshot.workspaces.first())
}

pub fn resolve<'a>(
    snapshot: &'a MachineSnapshot,
    location: &Location,
    aggregate: &AggregateDestination,
    temporary: Option<&Destination>,
) -> Option<(&'a MachineWorkspace, &'a MachineFolder)> {
    if let Some(temporary) = temporary
        && let Some(workspace) = snapshot
            .workspaces
            .iter()
            .find(|item| item.id == temporary.workspace_id)
        && let Some((_, folder)) = workspace_destination(workspace, Some(&temporary.folder_id))
        && folder.id == temporary.folder_id
    {
        return Some((workspace, folder));
    }
    natural_destination(snapshot, location, aggregate)
}

pub fn label(
    destination: Option<(&MachineWorkspace, &MachineFolder)>,
    location: &Location,
) -> String {
    let Some((workspace, folder)) = destination else {
        return "Choose…".into();
    };
    let folder_label = folder_name(&folder.path);
    match location {
        Location::All | Location::InProgress | Location::Completed => workspace.name.clone(),
        Location::Workspace(id) | Location::Folder(id, _) if id != &workspace.id => {
            format!("{} › {folder_label}", workspace.name)
        }
        _ => folder_label,
    }
}
