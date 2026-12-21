//! HTTP feed, minisign verification, and in-place bundle replacement for Rune.

use super::{Clock, InstallBlocker, Progress, ReleaseChannel, UpdateSource};
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SIGNATURE_ERROR: &str =
    "The update didn't pass signature verification, so Opul didn't install it.";
const NETWORK_ERROR: &str =
    "Couldn't reach the update server. Check your connection and try again.";

#[derive(Clone, Debug)]
pub struct Identity {
    pub version: String,
    pub channel: ReleaseChannel,
    pub feed: String,
    pub pubkey: String,
    pub bundle: Option<PathBuf>,
    pub install_blocker: Option<InstallBlocker>,
}

impl Identity {
    pub fn discover(resources: Option<&Path>) -> Self {
        let packaged = resources.and_then(read_packaged);
        let env_channel = std::env::var("OPUL_RUNE_CHANNEL").ok();
        let bundle_id = packaged
            .as_ref()
            .map(|packaged| packaged.identifier.as_str())
            .unwrap_or("com.opul.rune");
        let product = packaged
            .as_ref()
            .map(|packaged| packaged.application.as_str())
            .unwrap_or("Opul Rune");
        let channel = ReleaseChannel::detect(bundle_id, product, env_channel.as_deref());
        let version = std::env::var("OPUL_RUNE_VERSION")
            .ok()
            .or_else(|| packaged.as_ref().map(|packaged| packaged.version.clone()))
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
        let feed = std::env::var("OPUL_RUNE_UPDATE_FEED").unwrap_or_else(|_| match channel {
            ReleaseChannel::Nightly => packaged
                .as_ref()
                .map(|packaged| packaged.nightly_feed.clone())
                .unwrap_or_else(|| {
                    "https://github.com/slovakian/opul/releases/download/nightly/rune-nightly.json"
                        .into()
                }),
            ReleaseChannel::Stable => packaged
                .as_ref()
                .map(|packaged| packaged.feed.clone())
                .unwrap_or_else(|| {
                    "https://github.com/slovakian/opul/releases/latest/download/rune-latest.json"
                        .into()
                }),
        });
        let pubkey = std::env::var("OPUL_RUNE_UPDATE_PUBKEY")
            .ok()
            .or_else(|| packaged.as_ref().map(|packaged| packaged.pubkey.clone()))
            .unwrap_or_default();
        let executable = std::env::current_exe().ok();
        let bundle = executable.as_deref().and_then(bundle_from_executable);
        let install_blocker = executable
            .as_deref()
            .map_or(Some(InstallBlocker::Development), |executable| {
                detect_install_blocker(executable, folder_is_writable)
            });
        Self {
            version,
            channel,
            feed,
            pubkey,
            bundle,
            install_blocker,
        }
    }

    #[cfg(test)]
    pub fn for_bundle(
        version: impl Into<String>,
        channel: ReleaseChannel,
        feed: impl Into<String>,
        pubkey: impl Into<String>,
        bundle: PathBuf,
    ) -> Self {
        let executable = bundle.join("Contents/MacOS/opul-rune");
        Self {
            version: version.into(),
            channel,
            feed: feed.into(),
            pubkey: pubkey.into(),
            install_blocker: detect_install_blocker(&executable, folder_is_writable),
            bundle: Some(bundle),
        }
    }
}

#[derive(Deserialize)]
struct PackagedIdentity {
    application: String,
    #[serde(default = "default_identifier")]
    identifier: String,
    version: String,
    feed: String,
    #[serde(default = "default_nightly_feed")]
    nightly_feed: String,
    pubkey: String,
}

fn default_identifier() -> String {
    "com.opul.rune".into()
}

fn default_nightly_feed() -> String {
    "https://github.com/slovakian/opul/releases/download/nightly/rune-nightly.json".into()
}

fn read_packaged(resources: &Path) -> Option<PackagedIdentity> {
    let bytes = fs::read(resources.join("rune-update.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[derive(Clone)]
struct FoundUpdate {
    version: String,
    url: String,
    signature: String,
}

pub struct HttpSource {
    identity: Identity,
    found: Mutex<Option<FoundUpdate>>,
}

impl HttpSource {
    pub fn new(identity: Identity) -> Self {
        Self {
            identity,
            found: Mutex::new(None),
        }
    }
}

impl UpdateSource for HttpSource {
    fn check(&self) -> Result<Option<String>, String> {
        match fetch_manifest(&self.identity) {
            Ok(None) => {
                *self.found.lock().unwrap_or_else(|e| e.into_inner()) = None;
                Ok(None)
            }
            Ok(Some(found)) => {
                let version = found.version.clone();
                *self.found.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
                Ok(Some(version))
            }
            Err(error) => Err(error),
        }
    }

    fn install(&self, version: String, mut progress: Progress) -> Result<(), String> {
        let found = self
            .found
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .filter(|found| found.version == version)
            .ok_or("Check for updates again, then download.")?;
        let bundle = self
            .identity
            .bundle
            .clone()
            .ok_or_else(|| InstallBlocker::Development.message().to_string())?;
        let bytes = download(&found.url, &mut progress)?;
        verify_signature(&self.identity.pubkey, &bytes, &found.signature)?;
        replace_bundle(&bundle, &bytes)
    }
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    url: Option<String>,
    signature: Option<String>,
    platforms: Option<std::collections::BTreeMap<String, PlatformAsset>>,
}

#[derive(Deserialize)]
struct PlatformAsset {
    url: String,
    signature: String,
}

fn fetch_manifest(identity: &Identity) -> Result<Option<FoundUpdate>, String> {
    let client = http_client()?;
    let response = client
        .get(&identity.feed)
        .send()
        .map_err(|_| NETWORK_ERROR.to_string())?;
    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(NETWORK_ERROR.into());
    }
    let manifest: Manifest = response.json().map_err(|error| error.to_string())?;
    if !is_newer(&manifest.version, &identity.version) {
        return Ok(None);
    }
    let (url, signature) = select_asset(&manifest)?;
    Ok(Some(FoundUpdate {
        version: manifest.version,
        url,
        signature,
    }))
}

fn select_asset(manifest: &Manifest) -> Result<(String, String), String> {
    if let (Some(url), Some(signature)) = (&manifest.url, &manifest.signature) {
        return Ok((url.clone(), signature.clone()));
    }
    let platforms = manifest
        .platforms
        .as_ref()
        .ok_or("This update isn't available for your Mac yet.")?;
    let key = platform_key();
    platforms
        .get(key)
        .or_else(|| platforms.get("darwin-aarch64"))
        .map(|asset| (asset.url.clone(), asset.signature.clone()))
        .ok_or_else(|| "This update isn't available for your Mac yet.".into())
}

fn platform_key() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "darwin-aarch64"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "darwin-x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-aarch64"
    } else {
        "linux-x86_64"
    }
}

fn is_newer(candidate: &str, current: &str) -> bool {
    match (
        semver::Version::parse(candidate),
        semver::Version::parse(current),
    ) {
        (Ok(candidate), Ok(current)) => candidate > current,
        _ => candidate != current,
    }
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())
}

fn download(url: &str, progress: &mut Progress) -> Result<Vec<u8>, String> {
    let client = http_client()?;
    let mut response = client
        .get(url)
        .send()
        .map_err(|_| NETWORK_ERROR.to_string())?;
    if !response.status().is_success() {
        return Err(NETWORK_ERROR.into());
    }
    let total = response.content_length();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|_| NETWORK_ERROR.to_string())?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..read]);
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

pub fn verify_signature(pubkey: &str, bytes: &[u8], signature: &str) -> Result<(), String> {
    let public_key = decode_public_key(pubkey).map_err(|_| SIGNATURE_ERROR.to_string())?;
    let signature = decode_signature(signature).map_err(|_| SIGNATURE_ERROR.to_string())?;
    public_key
        .verify(bytes, &signature, false)
        .map_err(|_| SIGNATURE_ERROR.to_string())
}

fn decode_public_key(pubkey: &str) -> Result<minisign_verify::PublicKey, String> {
    let trimmed = pubkey.trim();
    if trimmed.contains("minisign public key") {
        minisign_verify::PublicKey::decode(trimmed).map_err(|error| error.to_string())
    } else if let Ok(decoded) =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, trimmed)
        && let Ok(text) = String::from_utf8(decoded)
        && text.contains("minisign public key")
    {
        minisign_verify::PublicKey::decode(&text).map_err(|error| error.to_string())
    } else {
        minisign_verify::PublicKey::from_base64(trimmed).map_err(|error| error.to_string())
    }
}

fn decode_signature(signature: &str) -> Result<minisign_verify::Signature, String> {
    let trimmed = signature.trim();
    if trimmed.contains("untrusted comment:") {
        minisign_verify::Signature::decode(trimmed).map_err(|error| error.to_string())
    } else if let Ok(decoded) =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, trimmed)
        && let Ok(text) = String::from_utf8(decoded)
    {
        minisign_verify::Signature::decode(&text).map_err(|error| error.to_string())
    } else {
        minisign_verify::Signature::decode(trimmed).map_err(|error| error.to_string())
    }
}

pub fn replace_bundle(bundle: &Path, archive: &[u8]) -> Result<(), String> {
    let parent = bundle
        .parent()
        .ok_or("The installed app has no parent folder.")?;
    let staging = parent.join(format!(".opul-update-staging-{}", std::process::id()));
    let backup = parent.join(format!(".opul-update-backup-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&backup);
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    if let Err(error) = extract_archive(archive, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    let extracted = find_extracted_bundle(&staging).ok_or_else(|| {
        let _ = fs::remove_dir_all(&staging);
        "The update archive did not contain an app bundle.".to_string()
    })?;
    if bundle.exists() {
        fs::rename(bundle, &backup).map_err(|error| {
            let _ = fs::remove_dir_all(&staging);
            error.to_string()
        })?;
    }
    match fs::rename(&extracted, bundle) {
        Ok(()) => {
            let _ = fs::remove_dir_all(&backup);
            let _ = fs::remove_dir_all(&staging);
            Ok(())
        }
        Err(error) => {
            if backup.exists() {
                let _ = fs::rename(&backup, bundle);
            }
            let _ = fs::remove_dir_all(&staging);
            Err(error.to_string())
        }
    }
}

fn extract_archive(archive: &[u8], destination: &Path) -> Result<(), String> {
    let decoder = flate2::read::GzDecoder::new(archive);
    let mut tar = tar::Archive::new(decoder);
    for entry in tar.entries().map_err(|error| error.to_string())? {
        let mut entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path().map_err(|error| error.to_string())?;
        if path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err("The update archive contained an unsafe path.".into());
        }
        let output = destination.join(&path);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        if entry.header().entry_type().is_dir() {
            fs::create_dir_all(&output).map_err(|error| error.to_string())?;
            continue;
        }
        let mut file = File::create(&output).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut file).map_err(|error| error.to_string())?;
        file.flush().map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn find_extracted_bundle(staging: &Path) -> Option<PathBuf> {
    if staging
        .extension()
        .is_some_and(|extension| extension == "app")
    {
        return Some(staging.to_path_buf());
    }
    let entries = fs::read_dir(staging).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "app") {
            return Some(path);
        }
    }
    None
}

pub fn bundle_from_executable(executable: &Path) -> Option<PathBuf> {
    executable
        .parent()
        .filter(|macos| macos.file_name().is_some_and(|name| name == "MacOS"))
        .and_then(Path::parent)
        .filter(|contents| contents.file_name().is_some_and(|name| name == "Contents"))
        .and_then(Path::parent)
        .filter(|bundle| {
            bundle
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .map(Path::to_path_buf)
}

/// The updater replaces the running `.app` in place, so it needs a real bundle on a
/// writable volume. A non-writable /Applications is left to the administrator prompt.
pub fn detect_install_blocker(
    executable: &Path,
    writable: impl Fn(&Path) -> bool,
) -> Option<InstallBlocker> {
    let Some(bundle) = bundle_from_executable(executable) else {
        return Some(InstallBlocker::Development);
    };
    if bundle
        .components()
        .any(|component| component.as_os_str() == "AppTranslocation")
    {
        return Some(InstallBlocker::Translocated);
    }
    let folder = bundle.parent()?;
    if folder.starts_with("/Volumes") && !writable(folder) {
        return Some(InstallBlocker::DiskImage);
    }
    None
}

/// Disk images mount read-only, so a probe file can't be created there.
pub fn folder_is_writable(folder: &Path) -> bool {
    let probe = folder.join(format!(".opul-update-probe-{}", std::process::id()));
    let created = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    if created {
        let _ = fs::remove_file(&probe);
    }
    created
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn unix_now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

pub fn relaunch(bundle: Option<&Path>) -> Result<(), String> {
    if cfg!(test) || rune::is_headless() {
        return Ok(());
    }
    if let Some(bundle) = bundle {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .args(["-n", &bundle.to_string_lossy()])
                .spawn()
                .map_err(|error| error.to_string())?;
            return Ok(());
        }
        #[cfg(not(target_os = "macos"))]
        {
            let executable = bundle.join("Contents/MacOS/opul-rune");
            std::process::Command::new(executable)
                .spawn()
                .map_err(|error| error.to_string())?;
            return Ok(());
        }
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(executable)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}
