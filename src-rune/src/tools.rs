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

pub fn needs_consent(state: &VideoToolsState) -> bool {
    matches!(state, VideoToolsState::NotSetUp)
}

pub fn video_turned_off(state: &VideoToolsState) -> bool {
    matches!(state, VideoToolsState::TurnedOff)
}
