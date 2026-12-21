use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct ToolsFixture {
    pub pointer: String,
    pub runtime_release_prefix: String,
    pub repository: String,
    pub nightly_repository: String,
    pub opul_key: [u8; 32],
    pub yt_dlp_key: String,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
    pub downloads: PathBuf,
    pub resources: Option<PathBuf>,
    pub tools_fixture: Option<ToolsFixture>,
    /// Nightly Rune may opt into nightly yt-dlp. Stable rejects that command.
    pub nightly_available: bool,
}

impl Paths {
    pub fn discover() -> Result<Self, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or("HOME is unavailable")?;
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let resources = executable
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("Resources"))
            .filter(|p| p.join("rune-resources.json").is_file());
        let nightly_available = nightly_channel(resources.as_deref());
        Ok(Self {
            // Rune's library is deliberately separate from Stable/Nightly and the prototypes.
            // Nightly keeps its own Application Support folder so Tools state cannot mix.
            data: std::env::var_os("OPUL_RUNE_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    home.join("Library/Application Support")
                        .join(if nightly_available {
                            "Opul Rune Nightly"
                        } else {
                            "Opul Rune"
                        })
                }),
            downloads: std::env::var_os("OPUL_RUNE_DOWNLOAD_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("Downloads")),
            resources,
            tools_fixture: None,
            nightly_available,
        })
    }

    #[cfg(test)]
    pub fn open(&self) -> Result<std::sync::Arc<opul_core::OpulStateMachine>, String> {
        self.open_with(&crate::settings::AppSettings::default())
    }

    pub fn open_with(
        &self,
        settings: &crate::settings::AppSettings,
    ) -> Result<std::sync::Arc<opul_core::OpulStateMachine>, String> {
        use opul_core::{EngineConfig, MediaEngineConfig, OpulMachineConfig, OpulStateMachine};
        std::fs::create_dir_all(&self.data).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.downloads).map_err(|e| e.to_string())?;
        let config = opul_core::video_tools::VideoToolsConfig {
            root: self.data.join("Tools"),
            // Runtime 1 requires Opul 0.2.2, matching the current development default.
            opul_version: "0.2.2".into(),
            nightly_available: self.nightly_available,
        };
        let tools = if let Some(fixture) = &self.tools_fixture {
            opul_core::video_tools::VideoTools::open_with_sources(config, {
                let mut sources = opul_core::video_tools::Sources::local_http(
                    fixture.pointer.clone(),
                    fixture.runtime_release_prefix.clone(),
                    fixture.repository.clone(),
                    fixture.opul_key,
                    fixture.yt_dlp_key.clone(),
                );
                sources.nightly_repository = fixture.nightly_repository.clone();
                sources
            })?
        } else {
            opul_core::video_tools::VideoTools::open(config)?
        };
        OpulStateMachine::open(OpulMachineConfig {
            application_support_folder: self.data.to_string_lossy().into_owned(),
            downloads_folder: self.downloads.to_string_lossy().into_owned(),
            torrent: EngineConfig {
                session_folder: self
                    .data
                    .join("torrent-session")
                    .to_string_lossy()
                    .into_owned(),
                listen_port: settings.listen_port,
                randomize_port: settings.randomize_port,
                enable_dht: settings.enable_dht,
                max_connections: settings.max_connections,
                max_download_bps: settings.download_bps(),
                max_upload_bps: settings.upload_bps(),
            },
            media: MediaEngineConfig {
                session_folder: self
                    .data
                    .join("media-session")
                    .to_string_lossy()
                    .into_owned(),
                resources_folder: self
                    .resources
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                video_tools: tools,
                max_concurrent_downloads: settings.concurrent_downloads.max(1),
                max_download_bps: settings.download_bps(),
            },
        })
        .map_err(|e| e.to_string())
    }
}

fn nightly_channel(resources: Option<&std::path::Path>) -> bool {
    let env_channel = std::env::var("OPUL_RUNE_CHANNEL").ok();
    let packaged = resources.and_then(|resources| {
        std::fs::read(resources.join("rune-update.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    });
    let bundle_id = packaged
        .as_ref()
        .and_then(|value| value.get("identifier"))
        .and_then(|value| value.as_str())
        .unwrap_or("com.opul.rune");
    let product = packaged
        .as_ref()
        .and_then(|value| value.get("application"))
        .and_then(|value| value.as_str())
        .unwrap_or("Opul Rune");
    crate::app_updates::ReleaseChannel::detect(bundle_id, product, env_channel.as_deref())
        == crate::app_updates::ReleaseChannel::Nightly
}
