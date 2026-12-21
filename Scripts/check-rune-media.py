#!/usr/bin/env python3
"""Packaged Rune Setup, tool maintenance, and media journeys with isolated filler data."""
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
    path = ROOT / ".build/rune/media-evidence"
    path.mkdir(parents=True, exist_ok=True)
    return path


def fixture_ffmpeg():
    for candidate in (
        os.environ.get("OPUL_RUNE_TEST_FFMPEG"),
        "/usr/bin/ffmpeg",
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        shutil.which("ffmpeg"),
    ):
        if candidate and Path(candidate).is_file() and "media-tools" not in str(candidate):
            return candidate
    raise SystemExit("A full FFmpeg is required to generate the loopback media fixture.")


def generate_clip(bundle, media):
    media.mkdir(parents=True, exist_ok=True)
    ffmpeg = fixture_ffmpeg()
    clip = media / "clip.mp4"
    subprocess.run(
        [
            str(ffmpeg), "-y",
            "-f", "lavfi", "-i", "color=c=blue:s=160x120:d=1",
            "-f", "lavfi", "-i", "sine=f=440:d=1",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest",
            str(clip),
        ],
        check=True,
        capture_output=True,
    )
    return clip


class MediaHandler(BaseHTTPRequestHandler):
    media = None

    def do_GET(self):
        if self.path.split("?", 1)[0] in {"/watch", "/"}:
            body = b'<html><head><title>Parity clip</title></head><body><video src="/clip.mp4" controls></video></body></html>'
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path.split("?", 1)[0] == "/clip.mp4":
            data = (self.media / "clip.mp4").read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "video/mp4")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        self.send_response(404)
        self.end_headers()

    def log_message(self, *_):
        pass


def probe(bundle, path):
    ffprobe = bundle / "Contents/Resources/media-tools/ffprobe"
    output = subprocess.check_output(
        [str(ffprobe), "-v", "error", "-show_streams", "-of", "json", str(path)],
        text=True,
    )
    streams = json.loads(output)["streams"]
    return [stream.get("codec_name") for stream in streams]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("Packaged Rune media journeys need macOS.")
    if not args.skip_build:
        subprocess.run([str(ROOT / "Scripts/package-rune.sh")], cwd=ROOT, check=True)
    evidence = evidence_dir()
    root = Path(tempfile.mkdtemp(prefix="opul-rune-media-")).resolve()
    bundle = root / "Opul Rune.app"
    shutil.copytree(ROOT / ".build/rune/Opul Rune.app", bundle)
    (root / "Downloads").mkdir()
    media = root / "media"
    generate_clip(bundle, media)
    MediaHandler.media = media
    server = ThreadingHTTPServer(("127.0.0.1", 0), MediaHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    app = None
    try:
        app = journey.App(bundle, root, "media", dismiss_setup=False)
        opened = app.tree()
        (evidence / "setup-open.txt").write_text(opened)
        assert "Set Up Video Tools" in opened, opened
        assert "Ready" not in opened or "Not set up" in opened or "Download video tools" in opened
        app.press_prefix("Download video tools")
        journey.wait(lambda: "Video tools are ready" in app.tree(), "setup finished", seconds=600)
        (evidence / "setup-ready.txt").write_text(app.tree())
        if "Continue to Opul" in app.tree():
            app.press("Continue to Opul")
            journey.wait(lambda: "Video tools are ready" not in app.tree(), "setup closed")
        app.script('set frontmost to true\nkeystroke "," using {command down}')
        journey.wait(lambda: "Settings" in app.tree() and "Tools" in app.tree(), "settings")
        app.press("Tools")
        journey.wait(lambda: "FFmpeg" in app.tree() and "ffprobe" in app.tree(), "built-in tools")
        tools_tree = app.tree()
        (evidence / "tools-ready.txt").write_text(tools_tree)
        assert "FFmpeg 9.0.2" in tools_tree and "ffprobe 9.0.2" in tools_tree, tools_tree
        if "Check for updates" in tools_tree:
            app.press("Check for updates")
            journey.wait(lambda: "Check for updates" in app.tree(), "tools check finished", seconds=60)
            (evidence / "tools-checked.txt").write_text(app.tree())
        if "Done" in app.tree():
            app.press("Done")
        else:
            app.script("key code 53")
        journey.wait(lambda: "window Settings" not in app.tree(), "settings closed")
        url = f"http://127.0.0.1:{server.server_port}/watch"
        app.press("Download options")
        journey.wait(lambda: "menu item Video or playlist" in app.tree(), "download options menu")
        # Automatic, File, then Video or playlist.
        app.choose_menu(2)
        journey.wait(lambda: "menu item Video or playlist" not in app.tree(), "video type chosen")
        app.submit(url)
        journey.wait(
            lambda: journey.transfer_finished(app.tree()) or "Failed ·" in app.tree(),
            "media finished",
            seconds=90,
        )
        tree = app.tree()
        (evidence / "media-finished.txt").write_text(tree)
        assert journey.transfer_finished(tree), tree
        app.script('set frontmost to true\nkeystroke "," using {command down}')
        journey.wait(lambda: "Settings" in app.tree() and "Tools" in app.tree(), "settings for removal")
        app.press("Tools")
        journey.wait(lambda: "Remove…" in app.tree(), "remove tools control")
        app.press("Remove…")
        journey.wait(lambda: "Remove video tools?" in app.tree(), "removal confirmation")
        (evidence / "tools-remove-confirm.txt").write_text(app.tree())
        app.press("Cancel")
        journey.wait(lambda: "Remove video tools?" not in app.tree(), "removal canceled")
        journey.wait(lambda: "Ready" in app.tree() or "FFmpeg 9.0.2" in app.tree(), "tools remain ready")
        (evidence / "tools-remove-canceled.txt").write_text(app.tree())
        if "Done" in app.tree():
            app.press("Done")
        else:
            app.script("key code 53")
        stopped = app.close()
        app = None
        download = stopped["workspaces"][0]["downloads"][0]
        output = Path(download["output_path"])
        assert output.is_file(), output
        codecs = probe(bundle, output)
        (evidence / "result.json").write_text(json.dumps({
            "setup_consented": True,
            "tools_check": True,
            "removal_canceled": True,
            "ffmpeg": "9.0.2",
            "output": str(output),
            "codecs": codecs,
            "isolated_root": str(root),
            "log_mentions_resources": "Resources" in (root / "media.log").read_text(),
        }, indent=2) + "\n")
        print(f"Packaged media journey passed. Evidence: {evidence}. Isolated files: {root}")
    finally:
        if app and app.process.poll() is None:
            app.close()
        server.shutdown()
        server.server_close()


if __name__ == "__main__":
    main()
