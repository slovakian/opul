use super::State;
use crate::tools::SetupPreference;
use opul_core::BuiltInToolVersions;
use opul_core::video_tools::{VideoToolsOperation, VideoToolsSnapshot, VideoToolsState};
use rune::Tx;

impl State {
    pub(in crate::model) fn accept_video_tools(
        &mut self,
        snapshot: VideoToolsSnapshot,
        built_in: BuiltInToolVersions,
    ) {
        if self
            .video_tools
            .as_ref()
            .is_some_and(|current| snapshot.sequence < current.sequence)
        {
            return;
        }
        let previous = self
            .video_tools
            .as_ref()
            .map(|current| current.state.clone());
        self.video_tools = Some(snapshot);
        self.built_in_tools = Some(built_in);
        self.tools_busy = false;
        if matches!(previous, Some(VideoToolsState::SettingUp { .. }))
            && matches!(
                self.video_tools.as_ref().map(|snapshot| &snapshot.state),
                Some(VideoToolsState::Ready { .. })
            )
            && !self.setup_open
        {
            self.error = None;
        }
        if !matches!(
            self.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready { .. } | VideoToolsState::NotWorking { .. })
        ) {
            self.removal_open = false;
            self.removal_turn_off = false;
        }
        if !matches!(
            self.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::NotWorking { .. })
        ) {
            self.tools_details_open = false;
            self.copied_tools_details = false;
        }
        self.maybe_offer_setup();
        self.maybe_refresh_published_size();
        self.maybe_claim_tools_update_notice();
    }

    pub(in crate::model) fn accept_setup_preference(
        &mut self,
        result: Result<SetupPreference, String>,
    ) {
        match result {
            Ok(preference) => {
                self.setup_preference = preference;
                self.setup_loaded = true;
                self.maybe_offer_setup();
            }
            Err(error) => {
                self.tools_error = Some(format!("Couldn't read Setup preference: {error}"));
            }
        }
    }

    pub(in crate::model) fn maybe_offer_setup(&mut self) {
        if self.offered_setup || !self.setup_loaded {
            return;
        }
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        if self.setup_preference.shown {
            self.offered_setup = true;
            return;
        }
        self.offered_setup = true;
        self.setup_preference.shown = true;
        if let Err(error) = self
            .client
            .save_setup_preference(self.setup_preference.clone())
        {
            self.tools_error = Some(error);
        }
        if !matches!(
            snapshot.state,
            VideoToolsState::Ready { .. } | VideoToolsState::TurnedOff
        ) {
            self.open_setup();
        }
    }

    pub(in crate::model) fn maybe_refresh_published_size(&mut self) {
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        if self.refreshed_published_size || snapshot.published_size.is_some() {
            return;
        }
        if matches!(
            snapshot.state,
            VideoToolsState::NotSetUp | VideoToolsState::TurnedOff
        ) && (self.setup_open
            || self.consent_open
            || (self.settings_open
                && self.settings_section == crate::settings::SettingsSection::Tools))
        {
            self.refreshed_published_size = true;
            self.execute_tools(VideoToolsOperation::RefreshPublishedSize);
        }
    }

    pub fn open_setup(&mut self) {
        self.close_details();
        self.settings_open = false;
        self.settings_draft = None;
        self.library_menu = None;
        self.overlay = None;
        self.setup_open = true;
        self.focus_request = Some("setup-download");
        self.maybe_refresh_published_size();
    }

    pub fn close_setup(&mut self) {
        self.setup_open = false;
        self.focus_request = Some("direct-url");
    }

    pub fn decline_setup(&mut self, turn_off: bool) {
        if turn_off {
            self.execute_tools(VideoToolsOperation::TurnOff);
        }
        self.close_setup();
    }

    pub fn execute_tools(&mut self, operation: VideoToolsOperation) {
        self.tools_error = None;
        self.tools_busy = !matches!(
            operation,
            VideoToolsOperation::SetKeepUpToDate { .. } | VideoToolsOperation::RefreshPublishedSize
        );
        if let Err(error) = self.client.execute_video_tools(operation) {
            self.tools_busy = false;
            self.tools_error = Some(error);
        }
    }

    pub fn open_removal(&mut self) {
        self.removal_open = true;
        self.removal_turn_off = false;
        self.tools_error = None;
        self.focus_request = Some("tools-remove-confirm");
    }

    pub fn cancel_removal(&mut self) {
        self.removal_open = false;
        self.removal_turn_off = false;
        self.focus_request = Some("settings-remove-tools");
    }

    pub fn remove_tools(&mut self, turn_off: bool) {
        self.tools_error = None;
        self.tools_busy = true;
        if let Err(error) = self.client.remove_video_tools(turn_off) {
            self.tools_busy = false;
            self.tools_error = Some(error);
        }
    }

    pub fn confirm_removal(&mut self) {
        self.remove_tools(self.removal_turn_off);
    }

    pub fn copy_tools_details(&mut self) {
        self.copied_tools_details = false;
        if let Err(error) = self.client.video_tools_details() {
            self.tools_error = Some(error);
        }
    }

    pub fn activate_tools_update_notice(&mut self) {
        self.tools_update_notice = None;
        self.execute_tools(VideoToolsOperation::Update);
        self.open_settings();
        self.settings_section = crate::settings::SettingsSection::Tools;
    }

    pub fn dismiss_tools_update_notice(&mut self) {
        self.tools_update_notice = None;
    }

    pub(in crate::model) fn maybe_claim_tools_update_notice(&mut self) {
        let Some(snapshot) = &self.video_tools else {
            return;
        };
        let available = !snapshot.keep_up_to_date
            && matches!(
                snapshot.state,
                VideoToolsState::Ready {
                    update_flag: opul_core::video_tools::UpdateFlag::Available { .. },
                    ..
                }
            );
        if !available {
            self.tools_update_notice = None;
            return;
        }
        if self.tools_update_notice.is_some() || self.tools_notice_requested {
            return;
        }
        self.tools_notice_requested = true;
        if let Err(error) = self.client.take_video_tools_update_notice() {
            self.tools_notice_requested = false;
            self.tools_error = Some(error);
        }
    }

    pub fn accept_consent(&mut self) {
        self.consent_open = false;
        self.setup_after_add = true;
        if let Some((workspace, folder)) = self.destination() {
            let workspace = workspace.id.clone();
            let folder = folder.id.clone();
            self.submit_to(workspace, folder);
        } else {
            self.dispatch_pending();
        }
    }

    pub fn decline_consent(&mut self) {
        if self.consent_turn_off {
            self.execute_tools(VideoToolsOperation::TurnOff);
        }
        self.consent_open = false;
        self.consent_turn_off = false;
        self.pending_submit = None;
        self.setup_after_add = false;
        self.focus_request = Some("direct-url");
    }

    pub fn recover_waiting_tools(&mut self, retry: bool) {
        self.execute_tools(if retry {
            VideoToolsOperation::Retry
        } else {
            VideoToolsOperation::SetUp
        });
    }

    pub(in crate::model) fn accept_video_tools_failed(&mut self, error: String) {
        self.tools_busy = false;
        self.tools_error = Some(error);
    }

    pub(in crate::model) fn accept_video_tools_details(
        &mut self,
        result: Result<String, String>,
        tx: &mut Tx,
    ) {
        match result {
            Ok(details) => {
                tx.copy(details);
                self.copied_tools_details = true;
            }
            Err(error) => {
                self.tools_error = Some(error);
            }
        }
    }

    pub(in crate::model) fn accept_video_tools_update_notice(
        &mut self,
        result: Result<Option<opul_core::video_tools::UpdateNotice>, String>,
    ) {
        self.tools_notice_requested = false;
        if let Ok(Some(notice)) = result {
            self.tools_update_notice = Some(notice.version);
        }
    }

    pub(in crate::model) fn accept_setup_preference_saved(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.tools_error = Some(format!("Couldn't remember Setup: {error}"));
        }
    }
}
