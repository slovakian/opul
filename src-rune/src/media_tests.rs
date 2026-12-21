//! Isolated media, playlist, format, and built-in FFmpeg journeys through Rune.
use super::*;
use crate::intake::DownloadType;
use opul_core::video_tools::VideoToolsState;
use opul_core::{MachineDownloadState, MachineFormat, MachineSessionState, MachineSource};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

pub(super) struct MediaServer {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl MediaServer {
    pub(super) fn start(files: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let files = files.clone();
                        thread::spawn(move || {
                            let _ = serve_media(stream, &files);
                        });
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            address,
            stop,
            thread: Some(thread),
        }
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
}

impl Drop for MediaServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve_media(mut stream: TcpStream, files: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = Vec::new();
    loop {
        let mut chunk = [0; 1024];
        let length = stream.read(&mut chunk)?;
        if length == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..length]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8_lossy(&buffer);
    let path = request
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/");
    let file = match path {
        "/clip.mp4" | "/watch" | "/slow" | "/slow-cancel" => "clip.mp4",
        "/first.mp4" | "/watch-a" => "first.mp4",
        "/second.mp4" | "/watch-b" => "second.mp4",
        "/video.mp4" | "/merge" => "video.mp4",
        "/audio.m4a" => "audio.m4a",
        "/tone.wav" | "/audio" | "/audio-mp3" | "/audio-m4a" => "tone.wav",
        "/playlist" => {
            let body = b"playlist";
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes())?;
            stream.write_all(body)?;
            return Ok(());
        }
        _ => {
            stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")?;
            return Ok(());
        }
    };
    let bytes = fs::read(files.join(file))?;
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(header.as_bytes())?;
    if path == "/slow" || path == "/slow-cancel" {
        for chunk in bytes.chunks(2048) {
            stream.write_all(chunk)?;
            thread::sleep(Duration::from_millis(40));
        }
    } else {
        stream.write_all(&bytes)?;
    }
    Ok(())
}

const PATH_ISOLATED: &str = "OPUL_MEDIA_PATH_ISOLATED";

fn developer_ffmpeg_on_path() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path)
            .any(|dir| dir.join("ffmpeg").is_file() || dir.join("ffprobe").is_file())
    })
}

fn path_without_developer_ffmpeg() -> std::ffi::OsString {
    let filtered = std::env::var_os("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .filter(|dir| !dir.join("ffmpeg").is_file() && !dir.join("ffprobe").is_file())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    std::env::join_paths(filtered).unwrap_or_default()
}

pub(super) fn isolate_developer_ffmpeg() -> bool {
    if std::env::var_os(PATH_ISOLATED).is_some() {
        assert!(
            !developer_ffmpeg_on_path(),
            "developer FFmpeg is still on PATH"
        );
        return false;
    }
    true
}

pub(super) fn reexec_without_developer_ffmpeg() {
    let thread = std::thread::current();
    let test = thread.name().expect("media journeys run as named tests");
    // Resolve a full fixture encoder before developer FFmpeg leaves PATH.
    // The packaged pair has no lavfi or libx264, and GitHub macOS runners do
    // not ship Homebrew FFmpeg at the paths the child would search later.
    let ffmpeg = fixture_media_tool("ffmpeg");
    let ffprobe = fixture_media_tool("ffprobe");
    let status = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env("PATH", path_without_developer_ffmpeg())
        .env(PATH_ISOLATED, "1")
        .env("OPUL_RUNE_TEST_FFMPEG", ffmpeg)
        .env("OPUL_RUNE_TEST_FFPROBE", ffprobe)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "isolated PATH media journey failed: {test}"
    );
}

fn packaged_media_tool(name: &str) -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest
            .join("../src-tauri/resources/media-tools")
            .join(name),
        manifest
            .join("../.build/rune/Opul Rune.app/Contents/Resources/media-tools")
            .join(name),
        manifest
            .join("../.build/rune/Opul Rune Nightly.app/Contents/Resources/media-tools")
            .join(name),
    ];
    for candidate in candidates {
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "No packaged {name} is available. Fetch the architecture-matched pair with Scripts/fetch_ffmpeg.sh."
    );
}

fn fixture_media_tool(name: &str) -> PathBuf {
    if let Ok(explicit) = std::env::var(format!("OPUL_RUNE_TEST_{}", name.to_ascii_uppercase())) {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return path;
        }
    }
    let system = PathBuf::from(format!("/usr/bin/{name}"));
    if system.is_file() {
        return system;
    }
    for candidate in [
        PathBuf::from(format!("/opt/homebrew/bin/{name}")),
        PathBuf::from(format!("/usr/local/bin/{name}")),
    ] {
        if candidate.is_file() {
            return candidate;
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.ends_with("media-tools") {
                continue;
            }
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    panic!(
        "No full {name} is available to generate isolated media fixtures. Install {name} or set OPUL_RUNE_TEST_{}.",
        name.to_ascii_uppercase()
    );
}

pub(super) fn generate_media(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let ffmpeg = fixture_media_tool("ffmpeg");
    let ffmpeg = ffmpeg.to_str().unwrap();
    run(
        ffmpeg,
        &[
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x120:d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            dir.join("clip.mp4").to_str().unwrap(),
        ],
    );
    fs::copy(dir.join("clip.mp4"), dir.join("first.mp4")).unwrap();
    fs::copy(dir.join("clip.mp4"), dir.join("second.mp4")).unwrap();
    run(
        ffmpeg,
        &[
            "-y",
            "-i",
            dir.join("clip.mp4").to_str().unwrap(),
            "-an",
            "-c:v",
            "copy",
            dir.join("video.mp4").to_str().unwrap(),
        ],
    );
    run(
        ffmpeg,
        &[
            "-y",
            "-i",
            dir.join("clip.mp4").to_str().unwrap(),
            "-vn",
            "-c:a",
            "aac",
            dir.join("audio.m4a").to_str().unwrap(),
        ],
    );
    run(
        ffmpeg,
        &[
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=1",
            dir.join("tone.wav").to_str().unwrap(),
        ],
    );
}

fn run(program: &str, args: &[&str]) {
    let status = Command::new(program).args(args).status().unwrap();
    assert!(status.success(), "{program} {args:?} failed");
}

pub(super) fn stage_resources(root: &Path, broken: bool) -> PathBuf {
    let resources = root.join("Resources");
    let tools = resources.join("media-tools");
    fs::create_dir_all(&tools).unwrap();
    fs::write(
        resources.join("rune-resources.json"),
        r#"{"application":"Opul Rune","version":1}"#,
    )
    .unwrap();
    if broken {
        fs::write(tools.join("ffmpeg"), "not-a-tool").unwrap();
        fs::write(tools.join("ffprobe"), "not-a-tool").unwrap();
    } else {
        fs::copy(packaged_media_tool("ffmpeg"), tools.join("ffmpeg")).unwrap();
        fs::copy(packaged_media_tool("ffprobe"), tools.join("ffprobe")).unwrap();
        fs::set_permissions(tools.join("ffmpeg"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(tools.join("ffprobe"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    resources
}

pub(super) fn setup_ready(app: &mut Harness) {
    let ready = |state: &crate::model::State| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::Ready { .. })
        )
    };
    if !ready(&app.rt.state) {
        let setting_up = matches!(
            app.rt
                .state
                .video_tools
                .as_ref()
                .map(|snapshot| &snapshot.state),
            Some(VideoToolsState::SettingUp { .. })
        );
        if !setting_up {
            if !app.rt.state.setup_open {
                app.rt.update(|state, _| state.open_setup());
                app.rt.frame(1.0 / 60.0);
            }
            app.wait(|state| {
                matches!(
                    state.video_tools.as_ref().map(|snapshot| &snapshot.state),
                    Some(VideoToolsState::SettingUp { .. } | VideoToolsState::Ready { .. })
                ) || state.setup_open
            });
            if !ready(&app.rt.state)
                && !matches!(
                    app.rt
                        .state
                        .video_tools
                        .as_ref()
                        .map(|snapshot| &snapshot.state),
                    Some(VideoToolsState::SettingUp { .. })
                )
            {
                app.click("setup-download");
            }
        }
        app.wait(ready);
    }
    if app.rt.state.setup_open {
        app.click("setup-continue");
        app.wait(|state| !state.setup_open);
    }
}

fn submit_video(app: &mut Harness, url: &str) {
    app.click("intake-options");
    app.click("intake-choice-video");
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(url);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    app.wait(|state| state.consent_open || state.error.is_some() || !state.busy());
}

pub(super) fn paste_video(app: &mut Harness, url: &str) {
    let count = downloads(app).len();
    submit_video(app, url);
    assert!(
        !app.rt.state.consent_open,
        "video submit asked for consent: {:?}",
        app.rt.state.error
    );
    app.wait(|state| {
        state.error.is_some()
            || state
                .workspace()
                .is_some_and(|workspace| workspace.downloads.len() > count)
    });
    assert!(
        app.rt
            .state
            .workspace()
            .is_some_and(|workspace| workspace.downloads.len() > count),
        "video submit did not add a Download: {:?}",
        app.rt.state.error
    );
}

fn choose_format(app: &mut Harness, key: &str) {
    app.click("intake-options");
    app.click(key);
}

pub(super) fn downloads(app: &Harness) -> Vec<opul_core::MachineDownload> {
    app.rt.state.workspace().unwrap().downloads.clone()
}

fn wait_finished_named(app: &mut Harness, count: usize) {
    app.wait(|state| {
        let items = &state.workspace().unwrap().downloads;
        items.len() >= count
            && items
                .iter()
                .filter(|download| download.state == MachineDownloadState::Finished)
                .count()
                >= count
    });
}

pub(super) fn output_path(download: &opul_core::MachineDownload) -> PathBuf {
    PathBuf::from(download.output_path.as_deref().expect("output path"))
}

fn probe_codecs(path: &Path) -> Vec<String> {
    let output = Command::new(fixture_media_tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_streams",
            "-of",
            "json",
            path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffprobe failed for {}",
        path.display()
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["streams"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|stream| stream["codec_name"].as_str().map(str::to_string))
        .collect()
}

pub(super) fn owned_processes(root: &Path) -> Vec<String> {
    let needle = root.to_string_lossy().into_owned();
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return found;
    };
    for entry in entries.flatten() {
        let pid = entry.file_name();
        let cmdline = fs::read_to_string(entry.path().join("cmdline")).unwrap_or_default();
        if cmdline.contains(&needle) {
            found.push(format!("{}:{cmdline}", pid.to_string_lossy()));
        }
    }
    found
}

#[test]
fn format_presets_workspace_defaults_and_ambiguity_match_baseline() {
    let root = tempfile::tempdir().unwrap();
    let fixture = tools_fixture::Fixture::start();
    let mut app = Harness::open_tools(root.path(), &fixture);
    app.dismiss_setup();
    app.click("intake-options");
    assert!(app.rt.find("intake-format-default").is_some());
    assert!(app.rt.find("intake-format-mp3").is_some());
    app.click("intake-format-mp3");
    assert_eq!(app.rt.state.selected_format(), MachineFormat::AudioMp3);
    app.click("intake-options");
    app.click("intake-format-save-default");
    app.wait(|state| {
        !state.busy()
            && state.workspace().unwrap().default_format == MachineFormat::AudioMp3
            && state.format_override.is_none()
    });
    app.click("nav-all");
    assert!(app.rt.state.format_override.is_none());
    app.click(&format!(
        "workspace-{}",
        app.rt.state.workspace().unwrap().id
    ));
    app.click("direct-url");
    app.rt.paste("https://example.test/watch");
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    assert!(app.rt.find("intake-type-dialog").is_some());
    app.click("uncertain-cancel");
    app.wait(|state| state.uncertain.is_none());
    assert_eq!(app.rt.state.url.text.trim(), "https://example.test/watch");
    let _ = DownloadType::Page;
    app.close();
}

#[test]
fn media_merge_audio_and_playlist_complete_without_developer_ffmpeg_on_path() {
    if isolate_developer_ffmpeg() {
        reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    generate_media(&root.path().join("media"));
    let resources = stage_resources(root.path(), false);
    let fixture = tools_fixture::Fixture::start();
    let server = MediaServer::start(root.path().join("media"));
    let files = Server::start();
    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    setup_ready(&mut app);
    app.click("open-settings");
    app.click("settings-tools");
    assert!(app.rt.find("settings-built-in-tools").is_some());
    assert!(
        app.rt
            .state
            .built_in_tools
            .as_ref()
            .is_some_and(|tools| tools.ffmpeg.is_some() && tools.ffprobe.is_some())
    );
    app.click("settings-done");

    choose_format(&mut app, "intake-format-best");
    paste_video(&mut app, &server.url("/merge"));
    wait_finished_named(&mut app, 1);
    let merged = downloads(&app)
        .into_iter()
        .find(|download| download.source == MachineSource::VideoPage)
        .unwrap();
    let merged_path = output_path(&merged);
    assert!(merged_path.is_file());
    let codecs = probe_codecs(&merged_path);
    assert!(codecs.iter().any(|codec| codec == "h264"), "{codecs:?}");
    assert!(codecs.iter().any(|codec| codec == "aac"), "{codecs:?}");

    choose_format(&mut app, "intake-format-mp3");
    paste_video(&mut app, &server.url("/audio-mp3"));
    wait_finished_named(&mut app, 2);
    let mp3 = downloads(&app)
        .into_iter()
        .find(|download| download.format == Some(MachineFormat::AudioMp3))
        .unwrap();
    let mp3_path = output_path(&mp3);
    assert_eq!(
        mp3_path.extension().and_then(|ext| ext.to_str()),
        Some("mp3")
    );
    assert!(probe_codecs(&mp3_path).iter().any(|codec| codec == "mp3"));

    choose_format(&mut app, "intake-format-m4a");
    paste_video(&mut app, &server.url("/audio-m4a"));
    wait_finished_named(&mut app, 3);
    let m4a = downloads(&app)
        .into_iter()
        .find(|download| download.format == Some(MachineFormat::AudioM4a))
        .unwrap();
    assert_eq!(
        output_path(&m4a).extension().and_then(|ext| ext.to_str()),
        Some("m4a")
    );

    choose_format(&mut app, "intake-format-best");
    paste_video(&mut app, &server.url("/playlist"));
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .filter(|download| download.source == MachineSource::VideoPage)
            .count()
            >= 5
    });
    wait_finished_named(&mut app, 5);
    let playlist: Vec<_> = downloads(&app)
        .into_iter()
        .filter(|download| {
            download.source_url.ends_with("first.mp4")
                || download.source_url.ends_with("second.mp4")
        })
        .collect();
    assert_eq!(playlist.len(), 2, "{playlist:?}");
    assert_eq!(playlist[0].playlist_index, Some(1));
    assert_eq!(playlist[1].playlist_index, Some(2));
    assert!(playlist[0].source_url.ends_with("first.mp4"));
    assert!(playlist[1].source_url.ends_with("second.mp4"));

    let before_repeat = downloads(&app).len();
    submit_video(&mut app, &server.url("/playlist"));
    app.wait(|state| !state.busy());
    let firsts = downloads(&app)
        .into_iter()
        .filter(|download| download.source_url.ends_with("first.mp4"))
        .count();
    let seconds = downloads(&app)
        .into_iter()
        .filter(|download| download.source_url.ends_with("second.mp4"))
        .count();
    assert_eq!(firsts, 1);
    assert_eq!(seconds, 1);
    assert!(downloads(&app).len() <= before_repeat + 1);

    let file_id = app.submit(&files.url("direct-during-media"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
    assert!(owned_processes(root.path()).is_empty());
}

#[test]
fn waiting_playlist_stays_one_row_until_tools_probe_then_expands() {
    if isolate_developer_ffmpeg() {
        reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    generate_media(&root.path().join("media"));
    let resources = stage_resources(root.path(), false);
    let fixture = tools_fixture::Fixture::start();
    let server = MediaServer::start(root.path().join("media"));
    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    app.dismiss_setup();
    submit_video(&mut app, &server.url("/playlist"));
    app.wait(|state| state.consent_open);
    app.click("consent-download");
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|download| download.state == MachineDownloadState::WaitingForVideoTools)
    });
    assert_eq!(downloads(&app).len(), 1);
    let waiting = downloads(&app)[0].clone();
    assert_eq!(waiting.source, MachineSource::VideoPage);
    app.wait(|state| {
        matches!(
            state.video_tools.as_ref().map(|snapshot| &snapshot.state),
            Some(VideoToolsState::SettingUp { .. } | VideoToolsState::Ready { .. })
        )
    });
    setup_ready(&mut app);
    app.wait(|state| state.workspace().unwrap().downloads.len() == 2);
    let expanded = downloads(&app);
    assert_eq!(expanded[0].id, waiting.id);
    assert_eq!(expanded[0].folder_id, waiting.folder_id);
    wait_finished_named(&mut app, 2);
    app.close();
}

#[test]
fn missing_built_in_tools_fail_media_post_processing_while_files_and_torrents_work() {
    if isolate_developer_ffmpeg() {
        reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    generate_media(&root.path().join("media"));
    let resources = stage_resources(root.path(), true);
    let fixture = tools_fixture::Fixture::start();
    let server = MediaServer::start(root.path().join("media"));
    let files = Server::start();
    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    setup_ready(&mut app);
    paste_video(&mut app, &server.url("/merge"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.state == MachineDownloadState::Failed
                && download.error_message.as_deref().is_some_and(|error| {
                    error.contains("built-in media tools") || error.contains("Reinstall Opul")
                })
        })
    });
    let failed = downloads(&app)
        .into_iter()
        .find(|download| download.state == MachineDownloadState::Failed)
        .unwrap();
    assert!(failed.capabilities.can_retry);
    app.click(&format!("retry-{}", failed.id));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.id == failed.id
                && matches!(
                    download.state,
                    MachineDownloadState::Queued
                        | MachineDownloadState::Fetching
                        | MachineDownloadState::Failed
                )
                && download.state != MachineDownloadState::Failed
        })
    });
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.id == failed.id && download.state == MachineDownloadState::Failed
        })
    });
    let file_id = app.submit(&files.url("still-works"));
    app.wait_state(&file_id, MachineDownloadState::Finished);
    let swarm = super::torrent_tests::Swarm::start("media-missing-tools", false);
    app.click("direct-url");
    app.rt.state.url = rune::TextEdit::new("");
    app.rt.paste(&swarm.magnet);
    app.rt.frame(1.0 / 60.0);
    app.click("submit-download");
    app.wait(|state| {
        state
            .workspace()
            .unwrap()
            .downloads
            .iter()
            .any(|download| download.source == MachineSource::Torrent)
    });
    app.close();
}

#[test]
fn media_pause_quit_restart_keeps_holds_and_stops_owned_processes() {
    if isolate_developer_ffmpeg() {
        reexec_without_developer_ffmpeg();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    generate_media(&root.path().join("media"));
    let resources = stage_resources(root.path(), false);
    let fixture = tools_fixture::Fixture::start();
    let server = MediaServer::start(root.path().join("media"));
    let mut app =
        Harness::open_tools_with_resources(root.path(), &fixture, Some(resources.clone()));
    setup_ready(&mut app);
    paste_video(&mut app, &server.url("/slow"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.capabilities.can_pause
                && matches!(
                    download.state,
                    MachineDownloadState::Fetching | MachineDownloadState::Queued
                )
        })
    });
    let active = downloads(&app)
        .into_iter()
        .find(|download| download.source == MachineSource::VideoPage)
        .unwrap();
    assert!(
        active.progress_millionths > 0
            || active.bytes_downloaded > 0
            || active.state == MachineDownloadState::Queued
            || active.state == MachineDownloadState::Fetching
    );
    let id = active.id;
    app.click(&format!("pause-{id}"));
    app.wait_state(&id, MachineDownloadState::Paused);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
    assert!(owned_processes(root.path()).is_empty());

    let mut app = Harness::open_tools_with_resources(root.path(), &fixture, Some(resources));
    app.dismiss_setup();
    let restored = downloads(&app)
        .into_iter()
        .find(|download| download.id == id)
        .unwrap();
    assert_eq!(restored.state, MachineDownloadState::Paused);
    app.click(&format!("resume-{id}"));
    app.wait_state(&id, MachineDownloadState::Finished);
    let finished = download_by_id(&app, &id);
    assert!(output_path(&finished).is_file());
    assert!(finished.capabilities.can_remove);
    let output = output_path(&finished);
    app.click(&format!("remove-{id}"));
    app.wait(|state| {
        !state.busy()
            && state
                .workspace()
                .unwrap()
                .downloads
                .iter()
                .all(|download| download.id != id)
    });
    assert!(output.is_file(), "Remove from list must retain output");

    paste_video(&mut app, &server.url("/slow-cancel"));
    app.wait(|state| {
        state.workspace().unwrap().downloads.iter().any(|download| {
            download.capabilities.can_cancel
                && matches!(
                    download.state,
                    MachineDownloadState::Fetching | MachineDownloadState::Queued
                )
        })
    });
    let cancelled = downloads(&app)
        .into_iter()
        .find(|download| download.source == MachineSource::VideoPage)
        .unwrap()
        .id;
    app.click(&format!("cancel-{cancelled}"));
    app.wait_state(&cancelled, MachineDownloadState::Cancelled);
    let stopped = app.close();
    assert_eq!(stopped.session, MachineSessionState::Stopped);
    assert!(owned_processes(root.path()).is_empty());
}

fn download_by_id(app: &Harness, id: &str) -> opul_core::MachineDownload {
    app.rt
        .state
        .workspace()
        .unwrap()
        .downloads
        .iter()
        .find(|download| download.id == id)
        .unwrap()
        .clone()
}
