//! Signed local video-tools fixtures for isolated Rune journeys.
use crate::paths::ToolsFixture;
use ed25519_dalek::{Signer, SigningKey};
use flate2::{Compression, write::GzEncoder};
use pgp::composed::{
    ArmorOptions, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedPublicKey,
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

pub struct Fixture {
    pub sources: ToolsFixture,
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
        let interpreter = format!(
            "#!/bin/sh\ncase \"$*\" in\n *--version*|*--list-impersonate-targets*) printf '%s\\n' \"$(cat \"$2\")\"; cat >&2 <<HEALTH\n{health}\nHEALTH\n;;\n *) printf '%s\\n' '{{\"title\":\"Fixture video\",\"webpage_url\":\"https://example.test/video\"}}' ;;\nesac\n"
        );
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
        let routes: HashMap<String, (Vec<u8>, Option<String>)> = [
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
        let server = {
            let stop = stop.clone();
            let routes = Arc::new(Mutex::new(routes));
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
                    if path == "/runtime-1/runtime" {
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
                opul_key: signing.verifying_key().to_bytes(),
                yt_dlp_key: public,
            },
            stop,
            server: Some(server),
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
