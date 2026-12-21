#!/usr/bin/env python3
"""Packaged Rune signed-update demonstration with throwaway keys and isolated feeds."""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("rune_app", ROOT / "Scripts/check-rune-app.py")
journey = importlib.util.module_from_spec(spec)
spec.loader.exec_module(journey)


def evidence_dir():
    path = ROOT / ".build/rune/updates-evidence"
    path.mkdir(parents=True, exist_ok=True)
    return path


def set_version(bundle: Path, version: str):
    info = bundle / "Contents/Info.plist"
    subprocess.run(["plutil", "-replace", "CFBundleShortVersionString", "-string", version, str(info)], check=True)
    subprocess.run(["plutil", "-replace", "CFBundleVersion", "-string", version, str(info)], check=True)
    identity_path = bundle / "Contents/Resources/rune-update.json"
    identity = json.loads(identity_path.read_text())
    identity["version"] = version
    identity_path.write_text(json.dumps(identity, indent=2) + "\n")
    subprocess.run(["codesign", "--force", "--sign", "-", str(bundle)], check=True, capture_output=True)


def resign_nested(bundle: Path):
    for relative in (
        "Contents/Resources/media-tools/ffmpeg",
        "Contents/Resources/media-tools/ffprobe",
        "Contents/MacOS/opul-rune",
    ):
        subprocess.run(["codesign", "--force", "--sign", "-", str(bundle / relative)], check=True, capture_output=True)
    subprocess.run(["codesign", "--force", "--sign", "-", str(bundle)], check=True, capture_output=True)


class Feed:
    def __init__(self):
        self.files = {}
        feed = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                body = feed.files.get(self.path.split("?", 1)[0])
                if body is None:
                    self.send_response(404)
                    self.end_headers()
                    return
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def url(self, path):
        return f"http://127.0.0.1:{self.http.server_port}{path}"

    def close(self):
        self.http.shutdown()
        self.http.server_close()


def generate_keys(root: Path):
    public = root / "minisign.pub"
    secret = root / "minisign.key"
    subprocess.run(
        ["minisign", "-G", "-W", "-E", "-p", str(public), "-s", str(secret)],
        check=True,
        capture_output=True,
    )
    return public.read_text(), secret


def sign_archive(secret: Path, archive: Path):
    signature = Path(str(archive) + ".minisig")
    subprocess.run(
        ["minisign", "-S", "-s", str(secret), "-m", str(archive), "-x", str(signature)],
        check=True,
        capture_output=True,
    )
    return signature.read_text()


def open_updates(app):
    app.script('set frontmost to true\nkeystroke "," using {command down}')
    journey.wait(lambda: "Settings" in app.tree() and "Updates" in app.tree(), "settings")
    app.press("Updates")
    journey.wait(lambda: "Check for Updates" in app.tree() or "Updates" in app.tree(), "updates section")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("Packaged Rune update journeys need macOS.")
    if shutil.which("minisign") is None:
        raise SystemExit("minisign is required for the throwaway signed-update demonstration.")
    if not args.skip_build:
        subprocess.run([str(ROOT / "Scripts/package-rune.sh")], cwd=ROOT, check=True)
    evidence = evidence_dir()
    root = Path(tempfile.mkdtemp(prefix="opul-rune-updates-")).resolve()
    current = root / "Opul Rune.app"
    nxt = root / "next" / "Opul Rune.app"
    nxt.parent.mkdir()
    shutil.copytree(ROOT / ".build/rune/Opul Rune.app", current)
    shutil.copytree(ROOT / ".build/rune/Opul Rune.app", nxt)
    set_version(current, "0.1.0")
    set_version(nxt, "0.2.0")
    resign_nested(current)
    resign_nested(nxt)
    pubkey, secret = generate_keys(root)
    archive = root / "Opul-Rune.app.tar.gz"
    subprocess.run(["tar", "-czf", str(archive), "-C", str(nxt.parent), "Opul Rune.app"], check=True)
    signature = sign_archive(secret, archive)
    feed = Feed()
    (root / "Downloads").mkdir()
    app = None
    try:
        feed.files["/Opul-Rune.app.tar.gz"] = b"tampered"
        feed.files["/rune-latest.json"] = json.dumps({
            "version": "0.2.0",
            "platforms": {
                "darwin-aarch64": {"url": feed.url("/Opul-Rune.app.tar.gz"), "signature": signature},
                "darwin-x86_64": {"url": feed.url("/Opul-Rune.app.tar.gz"), "signature": signature},
            },
        }).encode()
        extra = {
            "OPUL_RUNE_UPDATE_FEED": feed.url("/rune-latest.json"),
            "OPUL_RUNE_UPDATE_PUBKEY": pubkey,
        }
        app = journey.App(current, root, "tampered", extra_env=extra)
        open_updates(app)
        app.press("Check for Updates")
        journey.wait(lambda: "0.2.0" in app.tree() and "button Download" in app.tree(), "update available", seconds=30)
        app.press("Download")
        journey.wait(
            lambda: "didn't pass signature verification" in app.tree(),
            "tampered archive rejected",
            seconds=30,
        )
        (evidence / "tampered.txt").write_text(app.tree())
        identity = json.loads((current / "Contents/Resources/rune-update.json").read_text())
        assert identity["version"] == "0.1.0", identity
        app.close()
        app = None

        feed.files["/Opul-Rune.app.tar.gz"] = archive.read_bytes()
        app = journey.App(current, root, "signed", extra_env=extra)
        open_updates(app)
        app.press("Check for Updates")
        journey.wait(lambda: "0.2.0" in app.tree() and "button Download" in app.tree(), "signed update available", seconds=30)
        app.press("Download")
        journey.wait(
            lambda: json.loads((current / "Contents/Resources/rune-update.json").read_text())["version"] == "0.2.0",
            "bundle replaced with 0.2.0",
            seconds=60,
        )
        tree = app.tree()
        (evidence / "ready.txt").write_text(tree)
        accessibility_after_replace = bool(tree)
        restarted_via_button = "button Restart" in tree or "is ready" in tree
        if restarted_via_button:
            app.press("Restart")
            app.process.wait(timeout=60)
            app.log.close()
        else:
            # In-place replacement can drop assistive access for the running process.
            app.process.terminate()
            app.process.wait(timeout=30)
            app.log.close()
        app = None
        relaunched = journey.App(current, root, "relaunched", extra_env=extra)
        open_updates(relaunched)
        tree = relaunched.tree()
        (evidence / "relaunched.txt").write_text(tree)
        assert "0.2.0" in tree, tree
        relaunched.close()
        (evidence / "result.json").write_text(json.dumps({
            "tampered_rejected": True,
            "signed_replace": True,
            "restarted_version": "0.2.0",
            "restart_button": restarted_via_button,
            "accessibility_after_replace": accessibility_after_replace,
            "isolated_root": str(root),
            "throwaway_keys": True,
        }, indent=2) + "\n")
        print(f"Packaged signed-update journey passed. Evidence: {evidence}. Isolated files: {root}")
    finally:
        if app and app.process.poll() is None:
            try:
                app.close()
            except Exception:
                app.process.kill()
        feed.close()


if __name__ == "__main__":
    main()
