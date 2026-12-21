//! Signed local video-tools fixtures for isolated Rune journeys.
use crate::paths::ToolsFixture;
use ed25519_dalek::{Signer, SigningKey};
use flate2::{Compression, write::GzEncoder};
use pgp::composed::{
    ArmorOptions, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedPublicKey,
    SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::ser::Serialize as _;
use pgp::types::Password;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

type FixtureRoute = (Vec<u8>, Option<String>);
type FixtureRoutes = HashMap<String, FixtureRoute>;

pub struct Fixture {
    pub sources: ToolsFixture,
    pub nightly_available: bool,
    key: SignedSecretKey,
    routes: Arc<Mutex<FixtureRoutes>>,
    stop: Arc<AtomicBool>,
    server: Option<thread::JoinHandle<()>>,
}

impl Fixture {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let signing = SigningKey::from_bytes(&[9; 32]);
        let key = SecretKeyParamsBuilder::default()
            .key_type(KeyType::Ed25519Legacy)
            .can_sign(true)
            .can_certify(true)
            .primary_user_id("Opul fixture <fixture@example.test>".into())
            .build()
            .unwrap()
            .generate(rand::thread_rng())
            .unwrap()
            .sign(&mut rand::thread_rng(), &Password::empty())
            .unwrap();
        let public = SignedPublicKey::from(key.clone())
            .to_armored_string(ArmorOptions::default())
            .unwrap();
        let script = b"2026.10.26".to_vec();
        let sums = format!("{}  yt-dlp\n", hex::encode(Sha256::digest(&script))).into_bytes();
        let signature = DetachedSignature::sign_binary_data(
            rand::thread_rng(),
            &key.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            sums.as_slice(),
        )
        .unwrap()
        .to_bytes()
        .unwrap();
        let health = "[debug] yt-dlp version stable@2026.10.26 from fixture\n[debug] Python 3.13.18 (CPython)\n[debug] Request Handlers: urllib, curl_cffi\n[debug] JS runtimes: quickjs-2026-06-04";
        let interpreter = media_interpreter(health);
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, bytes) in [
            ("bin/python3", interpreter.as_bytes()),
            ("bin/qjs", b"#!/bin/sh\nexit 0\n".as_slice()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            archive.append_data(&mut header, path, bytes).unwrap();
        }
        let runtime = archive.into_inner().unwrap().finish().unwrap();
        let pointer = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "runtime": 1, "minimum_opul_version": "0.2.2",
            "architectures": (["arm64", "x64"].into_iter().map(|arch| (arch, serde_json::json!({
                "url": format!("{base}/runtime-1/runtime"),
                "signature_url": format!("{base}/runtime-1/runtime.sig"),
                "sha256": hex::encode(Sha256::digest(&runtime)),
                "size": runtime.len()
            }))).collect::<HashMap<_,_>>())
        }))
        .unwrap();
        let routes: FixtureRoutes = [
            ("/pointer".into(), (pointer.clone(), None)),
            (
                "/pointer.sig".into(),
                (signing.sign(&pointer).to_bytes().to_vec(), None),
            ),
            ("/runtime-1/runtime".into(), (runtime.clone(), None)),
            (
                "/runtime-1/runtime.sig".into(),
                (signing.sign(&runtime).to_bytes().to_vec(), None),
            ),
            (
                "/yt/releases/download/2026.10.26/yt-dlp".into(),
                (script, None),
            ),
            (
                "/yt/releases/download/2026.10.26/SHA2-256SUMS".into(),
                (sums, None),
            ),
            (
                "/yt/releases/download/2026.10.26/SHA2-256SUMS.sig".into(),
                (signature, None),
            ),
            (
                "/yt/releases/latest".into(),
                (vec![], Some(format!("{base}/yt/releases/tag/2026.10.26"))),
            ),
            ("/yt/releases/tag/2026.10.26".into(), (vec![], None)),
        ]
        .into_iter()
        .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let routes = Arc::new(Mutex::new(routes));
        let server = {
            let stop = stop.clone();
            let routes = routes.clone();
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buffer = Vec::new();
                    loop {
                        let mut chunk = [0; 4096];
                        let Ok(length) = stream.read(&mut chunk) else {
                            break;
                        };
                        if length == 0 {
                            break;
                        }
                        buffer.extend_from_slice(&chunk[..length]);
                        if buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    if buffer.is_empty() {
                        continue;
                    }
                    let request = String::from_utf8_lossy(&buffer);
                    let mut parts = request.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("").to_string();
                    let routes = routes.lock().unwrap();
                    if path.starts_with("/runtime-") && path.ends_with("/runtime") {
                        thread::sleep(Duration::from_millis(350));
                    }
                    if let Some((bytes, redirect)) = routes.get(&path) {
                        let status = if redirect.is_some() {
                            "302 Found"
                        } else {
                            "200 OK"
                        };
                        let location = redirect
                            .as_ref()
                            .map(|url| format!("Location: {url}\r\n"))
                            .unwrap_or_default();
                        let header = format!(
                            "HTTP/1.1 {status}\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n",
                            bytes.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        if method != "HEAD" {
                            let _ = stream.write_all(bytes);
                        }
                    } else {
                        let _ = stream
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    }
                }
            })
        };
        Self {
            sources: ToolsFixture {
                pointer: format!("{base}/pointer"),
                runtime_release_prefix: format!("{base}/runtime-"),
                repository: format!("{base}/yt"),
                nightly_repository: format!("{base}/nightly"),
                opul_key: signing.verifying_key().to_bytes(),
                yt_dlp_key: public,
            },
            nightly_available: false,
            key,
            routes,
            stop,
            server: Some(server),
        }
    }

    pub fn start_nightly() -> Self {
        let mut fixture = Self::start();
        fixture.nightly_available = true;
        fixture.publish_nightly("2026.11.04.232659");
        fixture
    }

    pub fn publish(&self, runtime: u64, version: &str) {
        let base = self
            .sources
            .pointer
            .strip_suffix("/pointer")
            .expect("fixture pointer");
        let script = version.as_bytes().to_vec();
        let sums = format!("{}  yt-dlp\n", hex::encode(Sha256::digest(&script))).into_bytes();
        let signature = DetachedSignature::sign_binary_data(
            rand::thread_rng(),
            &self.key.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            sums.as_slice(),
        )
        .unwrap()
        .to_bytes()
        .unwrap();
        let health = format!(
            "[debug] yt-dlp version stable@{version} from fixture\n[debug] Python 3.13.18 (CPython)\n[debug] Request Handlers: urllib, curl_cffi\n[debug] JS runtimes: quickjs-2026-06-04"
        );
        let interpreter = media_interpreter(&health);
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, bytes) in [
            ("bin/python3", interpreter.as_bytes()),
            ("bin/qjs", b"#!/bin/sh\nexit 0\n".as_slice()),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            archive.append_data(&mut header, path, bytes).unwrap();
        }
        let runtime_bytes = archive.into_inner().unwrap().finish().unwrap();
        let pointer = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1, "runtime": runtime, "minimum_opul_version": "0.2.2",
            "architectures": (["arm64", "x64"].into_iter().map(|arch| (arch, serde_json::json!({
                "url": format!("{base}/runtime-{runtime}/runtime"),
                "signature_url": format!("{base}/runtime-{runtime}/runtime.sig"),
                "sha256": hex::encode(Sha256::digest(&runtime_bytes)),
                "size": runtime_bytes.len()
            }))).collect::<HashMap<_,_>>())
        }))
        .unwrap();
        let signing = SigningKey::from_bytes(&[9; 32]);
        let mut routes = self.routes.lock().unwrap();
        for (path, bytes, redirect) in [
            ("/pointer".into(), pointer.clone(), None),
            (
                "/pointer.sig".into(),
                signing.sign(&pointer).to_bytes().to_vec(),
                None,
            ),
            (
                format!("/runtime-{runtime}/runtime"),
                runtime_bytes.clone(),
                None,
            ),
            (
                format!("/runtime-{runtime}/runtime.sig"),
                signing.sign(&runtime_bytes).to_bytes().to_vec(),
                None,
            ),
            (
                format!("/yt/releases/download/{version}/yt-dlp"),
                script,
                None,
            ),
            (
                format!("/yt/releases/download/{version}/SHA2-256SUMS"),
                sums,
                None,
            ),
            (
                format!("/yt/releases/download/{version}/SHA2-256SUMS.sig"),
                signature,
                None,
            ),
            (format!("/yt/releases/tag/{version}"), vec![], None),
            (
                "/yt/releases/latest".into(),
                vec![],
                Some(format!("{base}/yt/releases/tag/{version}")),
            ),
        ] {
            routes.insert(path, (bytes, redirect));
        }
    }

    pub fn tamper(&self, path: &str) {
        let mut routes = self.routes.lock().unwrap();
        if let Some((bytes, _)) = routes.get_mut(path) {
            bytes.extend_from_slice(b"tampered");
        }
    }

    pub fn publish_nightly(&self, version: &str) {
        let base = self
            .sources
            .pointer
            .strip_suffix("/pointer")
            .expect("fixture pointer");
        let script = version.as_bytes().to_vec();
        let sums = format!("{}  yt-dlp\n", hex::encode(Sha256::digest(&script))).into_bytes();
        let signature = DetachedSignature::sign_binary_data(
            rand::thread_rng(),
            &self.key.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            sums.as_slice(),
        )
        .unwrap()
        .to_bytes()
        .unwrap();
        let mut routes = self.routes.lock().unwrap();
        for (path, bytes, redirect) in [
            (
                format!("/nightly/releases/download/{version}/yt-dlp"),
                script,
                None,
            ),
            (
                format!("/nightly/releases/download/{version}/SHA2-256SUMS"),
                sums,
                None,
            ),
            (
                format!("/nightly/releases/download/{version}/SHA2-256SUMS.sig"),
                signature,
                None,
            ),
            (format!("/nightly/releases/tag/{version}"), vec![], None),
            (
                "/nightly/releases/latest".into(),
                vec![],
                Some(format!("{base}/nightly/releases/tag/{version}")),
            ),
        ] {
            routes.insert(path, (bytes, redirect));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

fn media_interpreter(health: &str) -> String {
    format!(
        r#"#!/usr/bin/python3
import json, os, shutil, subprocess, sys, time, urllib.request
from pathlib import Path

HEALTH = {health:?}
args = sys.argv[1:]
joined = " ".join(args)
if "--version" in args or "--list-impersonate-targets" in args:
    script = next((Path(arg) for arg in args if arg.endswith("yt-dlp") or Path(arg).name == "yt-dlp"), None)
    version = script.read_text().strip() if script and script.is_file() else "2026.10.26"
    print(version)
    print(HEALTH.replace("2026.10.26", version), file=sys.stderr)
    raise SystemExit(0)

def flag_value(name):
    if name in args:
        index = args.index(name)
        if index + 1 < len(args):
            return args[index + 1]
    return None

url = args[-1] if args else ""
ffmpeg_dir = flag_value("--ffmpeg-location")
output = flag_value("--output") or flag_value("-o")

def page_kind(value):
    lowered = value.lower()
    if "playlist" in lowered:
        return "playlist"
    if "merge" in lowered:
        return "merge"
    if "audio" in lowered:
        return "audio"
    if "slow" in lowered:
        return "slow"
    if "fail" in lowered:
        return "fail"
    return "video"

if "--dump-single-json" in args:
    kind = page_kind(url)
    if kind == "fail":
        raise SystemExit("ERROR: fixture media failed")
    if kind == "playlist":
        base = url.rsplit("/", 1)[0]
        print(json.dumps({{
            "title": "Fixture playlist",
            "webpage_url": url,
            "extractor_key": "Generic",
            "entries": [
                {{"title": "First clip", "webpage_url": url, "extractor_key": "HTML5MediaEmbed", "url": base + "/first.mp4", "playlist_index": 1}},
                {{"title": "Second clip", "webpage_url": url, "extractor_key": "HTML5MediaEmbed", "url": base + "/second.mp4", "playlist_index": 2}},
            ],
        }}))
    else:
        title = {{
            "merge": "Merged clip",
            "audio": "Audio clip",
            "slow": "Slow clip",
        }}.get(kind, "Fixture video")
        print(json.dumps({{
            "title": title,
            "webpage_url": url,
            "extractor_key": "Generic",
            "duration": 1,
        }}))
    raise SystemExit(0)

def ffmpeg_bin(name):
    if not ffmpeg_dir:
        raise SystemExit("built-in media tools are unavailable")
    path = Path(ffmpeg_dir) / name
    if not path.is_file():
        raise SystemExit("built-in media tools are unavailable")
    return str(path)

def fetch(source, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(source, timeout=30) as response, open(dest, "wb") as handle:
        total = int(response.headers.get("Content-Length") or 0)
        downloaded = 0
        while True:
            chunk = response.read(16 * 1024)
            if not chunk:
                break
            handle.write(chunk)
            downloaded += len(chunk)
            print(f"opul-progress\tdownloading\t{{downloaded}}\t{{total or downloaded}}\t1024\t1\t{{dest}}", flush=True)
            if "slow" in url:
                time.sleep(0.05)
    print(f"opul-progress\tfinished\t{{downloaded}}\t{{total or downloaded}}\t0\t0\t{{dest}}", flush=True)

def media_url(kind):
    if kind == "merge":
        return url.rsplit("/", 1)[0] + "/video.mp4", url.rsplit("/", 1)[0] + "/audio.m4a"
    if kind == "audio":
        return url.rsplit("/", 1)[0] + "/tone.wav", None
    if url.endswith(".mp4") or url.endswith(".wav") or url.endswith(".m4a"):
        return url, None
    return url.rsplit("/", 1)[0] + "/clip.mp4", None

if not (url.startswith("http://127.0.0.1") or url.startswith("http://localhost")):
    raise SystemExit("fixture yt-dlp only downloads local media")

kind = page_kind(url)
if kind == "fail":
    raise SystemExit("ERROR: fixture media failed")
fmt = flag_value("--format") or ""
extract = "--extract-audio" in args
audio_format = flag_value("--audio-format") or "mp3"
merge = kind == "merge"
workdir = Path(output).parent if output else Path(".")
workdir.mkdir(parents=True, exist_ok=True)
stem = "download"
if output:
    name = Path(output).name
    stem = name.split(".%(ext)s")[0].replace("%(title)s", "download").replace("%(title).180B [%(id)s]", "download")
    if "%(" in stem:
        stem = "download"

video_src, audio_src = media_url(kind)
if merge:
    video_path = workdir / f"{{stem}}.video.mp4"
    audio_path = workdir / f"{{stem}}.audio.m4a"
    fetch(video_src, video_path)
    fetch(audio_src, audio_path)
    final = workdir / f"{{stem}}.mp4"
    print(f"opul-postprocess\tstarted\t{{final}}", flush=True)
    subprocess.check_call([ffmpeg_bin("ffmpeg"), "-y", "-i", str(video_path), "-i", str(audio_path), "-map", "0:v", "-map", "1:a", "-c", "copy", str(final)])
elif extract:
    source = workdir / f"{{stem}}.source"
    fetch(video_src, source)
    final = workdir / f"{{stem}}.{{audio_format}}"
    print(f"opul-postprocess\tstarted\t{{final}}", flush=True)
    codec = "libmp3lame" if audio_format == "mp3" else "aac"
    subprocess.check_call([ffmpeg_bin("ffmpeg"), "-y", "-i", str(source), "-vn", "-c:a", codec, str(final)])
else:
    suffix = ".mp4"
    final = workdir / f"{{stem}}{{suffix}}"
    fetch(video_src, final)

print(f"opul-file\t{{final}}", flush=True)
"#
    )
}
