//! Video-tools presentation helpers. Installation stays in the core module.
use opul_core::video_tools::{
    Component, FailureReason, SetupStep, StepStatus, VideoToolsSnapshot, VideoToolsState,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetupPreference {
    pub shown: bool,
}

impl SetupPreference {
    pub fn read(path: &Path) -> Result<Self, String> {
        crate::preferences::read_json(path)
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        crate::preferences::write_json(path, self)
    }
}

pub fn state_name(state: &VideoToolsState) -> &'static str {
    match state {
        VideoToolsState::NotSetUp => "Not set up",
        VideoToolsState::TurnedOff => "Turned off",
        VideoToolsState::SettingUp { .. } => "Setting up",
        VideoToolsState::Ready { .. } => "Ready",
        VideoToolsState::NotWorking { .. } => "Not working",
    }
}

pub fn download_size(bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
        None => "about 23 MB".into(),
    }
}

pub fn step_label(status: StepStatus) -> &'static str {
    match status {
        StepStatus::Pending => "Waiting",
        StepStatus::WaitingForInternet => "Waiting for an internet connection…",
        StepStatus::Downloading => "Downloading",
        StepStatus::Verifying => "Verifying",
        StepStatus::Installing => "Installing",
        StepStatus::Done => "Done",
        StepStatus::Failed => "Failed",
    }
}

pub fn component_name(component: Component) -> &'static str {
    match component {
        Component::Python => "Python",
        Component::YtDlp => "yt-dlp",
    }
}

pub fn failure_title(reason: FailureReason) -> &'static str {
    match reason {
        FailureReason::Download => "Download failed",
        FailureReason::Verification => "Couldn't verify",
        FailureReason::HealthCheck => "Health check failed",
        FailureReason::StoppedWorking => "Stopped working",
    }
}

pub fn failure_summary(reason: FailureReason) -> &'static str {
    match reason {
        FailureReason::Download => "The download couldn't finish",
        FailureReason::Verification => "The download couldn't be verified",
        FailureReason::HealthCheck => "The video tools didn't pass their health check",
        FailureReason::StoppedWorking => "The video tools stopped working",
    }
}

pub fn setup_fraction(steps: &[SetupStep]) -> f32 {
    if steps.is_empty() {
        return 0.0;
    }
    let mut progress = 0.0;
    for step in steps {
        progress += if step.status == StepStatus::Done {
            1.0
        } else if let Some(total) = step.total_bytes.filter(|total| *total > 0) {
            (step.downloaded_bytes as f32 / total as f32).min(1.0)
        } else {
            0.0
        };
    }
    progress / steps.len() as f32
}

pub fn setup_progress_label(snapshot: &VideoToolsSnapshot) -> Option<String> {
    match &snapshot.state {
        VideoToolsState::SettingUp { steps } => Some(format!(
            "Setting up video tools · {}%",
            (setup_fraction(steps) * 100.0).floor() as i32
        )),
        _ => None,
    }
}

pub fn failure_hint(reason: FailureReason) -> &'static str {
    match reason {
        FailureReason::Download => "The download couldn't finish.",
        FailureReason::Verification => "The download couldn't be verified.",
        FailureReason::HealthCheck => "The video tools didn't pass their health check.",
        FailureReason::StoppedWorking => "Files may be missing or blocked by macOS.",
    }
}

pub fn checked_ago(seconds: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(seconds);
    let elapsed = now.saturating_sub(seconds);
    const MINUTE: u64 = 60;
    const HOUR: u64 = 3_600;
    const DAY: u64 = 86_400;
    const WEEK: u64 = 604_800;
    const MONTH: u64 = 2_592_000;
    const YEAR: u64 = 31_536_000;
    if elapsed >= YEAR {
        format!("checked {} years ago", elapsed / YEAR)
    } else if elapsed >= MONTH {
        format!("checked {} months ago", elapsed / MONTH)
    } else if elapsed >= WEEK {
        format!("checked {} weeks ago", elapsed / WEEK)
    } else if elapsed >= DAY {
        format!("checked {} days ago", elapsed / DAY)
    } else if elapsed >= HOUR {
        format!("checked {} hours ago", elapsed / HOUR)
    } else if elapsed >= MINUTE {
        format!("checked {} minutes ago", elapsed / MINUTE)
    } else {
        "checked just now".into()
    }
}

pub fn relying_download_count(state: &crate::model::State) -> usize {
    state.snapshot.as_ref().map_or(0, |snapshot| {
        snapshot
            .workspaces
            .iter()
            .flat_map(|workspace| workspace.downloads.iter())
            .filter(|download| download.relies_on_video_tools)
            .count()
    })
}

pub fn needs_consent(state: &VideoToolsState) -> bool {
    matches!(state, VideoToolsState::NotSetUp)
}

pub fn video_turned_off(state: &VideoToolsState) -> bool {
    matches!(state, VideoToolsState::TurnedOff)
}
