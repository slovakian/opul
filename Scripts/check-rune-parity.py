#!/usr/bin/env python3
"""Packaged Rune parity journeys for #118. Uses isolated filler libraries only."""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("rune_app", ROOT / "Scripts/check-rune-app.py")
journey = importlib.util.module_from_spec(spec)
spec.loader.exec_module(journey)

PAYLOAD = bytes(range(251)) * 1024
TORRENT_PAYLOAD = (b"Opul CC0 torrent parity\n") * 64


def evidence_dir():
    path = ROOT / ".build/rune/parity-evidence"
    path.mkdir(parents=True, exist_ok=True)
    return path


def copy_bundle(root):
    bundle = root / "Opul Rune.app"
    shutil.copytree(ROOT / ".build/rune/Opul Rune.app", bundle)
    return bundle


def snap(bundle, root, evidence, name, theme="light", size="1180x760", script=None, at=1.2, fixtures=False):
    env = os.environ.copy()
    env.update(
        OPUL_RUNE_DATA_DIR=str(root / "data"),
        OPUL_RUNE_DOWNLOAD_DIR=str(root / "Downloads"),
    )
    if fixtures:
        env["OPUL_RUNE_EFFECT_FIXTURES"] = "1"
    command = [
        str(bundle / "Contents/MacOS/opul-rune"),
        "--snap",
        str(evidence / f"{name}.png"),
        "--tree",
        str(evidence / f"{name}.json"),
        "--theme",
        theme,
        "--size",
        size,
        "--scale",
        "1",
        "--at",
        str(at),
    ]
    if script:
        command.extend(["--script", str(script)])
    subprocess.run(command, cwd=root, env=env, check=True, capture_output=True, text=True, timeout=90)
    return json.loads((evidence / f"{name}.json").read_text())


class FileHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(PAYLOAD)))
        self.end_headers()
        self.wfile.write(PAYLOAD)

    def log_message(self, *_):
        pass


def bencode(value):
    if isinstance(value, int):
        return f"i{value}e".encode()
    if isinstance(value, bytes):
        return str(len(value)).encode() + b":" + value
    if isinstance(value, str):
        return bencode(value.encode())
    if isinstance(value, list):
        return b"l" + b"".join(bencode(item) for item in value) + b"e"
    if isinstance(value, dict):
        items = []
        for key in sorted(value):
            encoded = key if isinstance(key, bytes) else str(key).encode()
            items.append(bencode(encoded) + bencode(value[key]))
        return b"d" + b"".join(items) + b"e"
    raise TypeError(type(value))


class Swarm:
    def __init__(self):
        self.payload = TORRENT_PAYLOAD
        piece_length = 16384
        pieces = b"".join(
            hashlib.sha1(self.payload[i : i + piece_length]).digest()
            for i in range(0, len(self.payload), piece_length)
        )
        info = {
            b"name": b"parity.bin",
            b"length": len(self.payload),
            b"piece length": piece_length,
            b"pieces": pieces,
        }
        self.info_bytes = bencode(info)
        self.info_hash = hashlib.sha1(self.info_bytes).digest()
        self.peer = socket.socket()
        self.peer.bind(("127.0.0.1", 0))
        self.peer.listen()
        self.peer_port = self.peer.getsockname()[1]
        tracker_body = bencode({b"interval": 1800, b"peers": socket.inet_aton("127.0.0.1") + struct.pack("!H", self.peer_port)})
        swarm = self

        class Tracker(BaseHTTPRequestHandler):
            def do_GET(self):
                parsed = urlparse(self.path)
                if parsed.path.endswith(".torrent"):
                    body = swarm.torrent
                    self.send_response(200)
                    self.send_header("Content-Type", "application/x-bittorrent")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                self.send_response(200)
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(tracker_body)))
                self.end_headers()
                self.wfile.write(tracker_body)

            def log_message(self, *_):
                pass

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Tracker)
        self.http_port = self.http.server_address[1]
        self.torrent = bencode(
            {
                b"announce": f"http://127.0.0.1:{self.http_port}/announce".encode(),
                b"info": info,
            }
        )
        tracker = f"http://127.0.0.1:{self.http_port}/announce"
        encoded = tracker.replace("%", "%25").replace(":", "%3A").replace("/", "%2F")
        self.torrent_url = f"http://127.0.0.1:{self.http_port}/parity.torrent"
        self.magnet = (
            f"magnet:?xt=urn:btih:{self.info_hash.hex()}&dn=parity.bin&tr={encoded}"
        )
        self.stop = threading.Event()
        threading.Thread(target=self.http.serve_forever, daemon=True).start()
        threading.Thread(target=self._serve_peers, daemon=True).start()

    def _serve_peers(self):
        self.peer.settimeout(0.5)
        while not self.stop.is_set():
            try:
                conn, _ = self.peer.accept()
            except TimeoutError:
                continue
            except OSError:
                break
            threading.Thread(target=self._peer, args=(conn,), daemon=True).start()

    def _extended(self, conn, extended_id, header, payload):
        body = bytes([20, extended_id]) + header + payload
        conn.sendall(struct.pack("!I", len(body)) + body)

    def _peer(self, conn):
        try:
            conn.settimeout(10)
            handshake = b""
            while len(handshake) < 68:
                chunk = conn.recv(68 - len(handshake))
                if not chunk:
                    return
                handshake += chunk
            if handshake[28:48] != self.info_hash:
                return
            reserved = bytearray(8)
            reserved[5] = 0x10
            conn.sendall(
                bytes([19])
                + b"BitTorrent protocol"
                + bytes(reserved)
                + self.info_hash
                + b"-OP0118-parityseed01"
            )
            self._extended(
                conn,
                0,
                bencode({
                    b"m": {b"ut_metadata": 1},
                    b"metadata_size": len(self.info_bytes),
                }),
                b"",
            )
            bitfield = bytes([0b10000000])
            conn.sendall(struct.pack("!IB", 1 + len(bitfield), 5) + bitfield)
            conn.sendall(struct.pack("!IB", 1, 1))
            client_metadata_id = 1
            while not self.stop.is_set():
                header = b""
                while len(header) < 4:
                    chunk = conn.recv(4 - len(header))
                    if not chunk:
                        return
                    header += chunk
                length = struct.unpack("!I", header)[0]
                if length == 0:
                    continue
                if length > 65536:
                    return
                body = b""
                while len(body) < length:
                    chunk = conn.recv(length - len(body))
                    if not chunk:
                        return
                    body += chunk
                if body[0] == 2:
                    conn.sendall(struct.pack("!IB", 1, 1))
                    continue
                if body[0] == 20 and len(body) >= 2:
                    if body[1] == 0:
                        text = body[2:].decode("utf-8", "replace")
                        marker = "ut_metadatai"
                        start = text.find(marker)
                        if start >= 0:
                            start += len(marker)
                            end = text.find("e", start)
                            if end > start:
                                client_metadata_id = int(text[start:end])
                    elif body[1] == 1:
                        text = body[2:].decode("utf-8", "replace")
                        marker = "5:piecei"
                        start = text.find(marker)
                        piece = 0
                        if start >= 0:
                            start += len(marker)
                            end = text.find("e", start)
                            if end > start:
                                piece = int(text[start:end])
                        meta_header = bencode({
                            b"msg_type": 1,
                            b"piece": piece,
                            b"total_size": len(self.info_bytes),
                        })
                        self._extended(conn, client_metadata_id, meta_header, self.info_bytes)
                    continue
                if body[0] == 6 and len(body) >= 13:
                    index, begin, requested = struct.unpack("!III", body[1:13])
                    block = self.payload[begin : begin + requested]
                    conn.sendall(struct.pack("!IBII", 9 + len(block), 7, index, begin) + block)
        except (OSError, ValueError):
            return
        finally:
            conn.close()

    def close(self):
        self.stop.set()
        self.http.shutdown()
        self.peer.close()


def os_reduce_motion():
    result = subprocess.run(
        ["defaults", "read", "com.apple.universalaccess", "reduceMotion"],
        text=True,
        capture_output=True,
    )
    if result.returncode:
        return None
    return result.stdout.strip() in {"1", "true"}


def set_os_reduce_motion(enabled):
    if enabled is None:
        subprocess.run(
            ["defaults", "delete", "com.apple.universalaccess", "reduceMotion"],
            check=False,
            capture_output=True,
        )
        return
    subprocess.run(
        ["defaults", "write", "com.apple.universalaccess", "reduceMotion", "-bool", "true" if enabled else "false"],
        check=True,
    )


def prepare_library(root, fixtures=False):
    data = root / "data"
    data.mkdir(parents=True, exist_ok=True)
    (root / "Downloads").mkdir(parents=True, exist_ok=True)
    (data / "video-tools-setup.json").write_text(json.dumps({"shown": True}) + "\n")
    settings = data / "settings.json"
    if settings.exists():
        settings.unlink()
    return fixtures


def journey_looks(bundle_src, evidence):
    root = Path(tempfile.mkdtemp(prefix="opul-rune-looks-")).resolve()
    bundle = copy_bundle(root)
    (root / "Downloads").mkdir()
    app = journey.App(bundle, root, "looks")
    tree = app.tree()
    assert "Soft Edge" in tree, tree
    settings_path = root / "data/settings.json"
    if settings_path.exists():
        initial = json.loads(settings_path.read_text())
        assert initial.get("look", "soft_edge") == "soft_edge", initial
    app.press("Quiet Line") if "Quiet Line" in tree else app.press("Soft Edge")
    # The look button cycles Soft Edge -> Quiet Line -> Inset Panel.
    if "Soft Edge" in app.tree():
        app.press("Soft Edge")
    journey.wait(lambda: "Quiet Line" in app.tree(), "quiet line look")
    app.press("Quiet Line")
    journey.wait(lambda: "Inset Panel" in app.tree(), "inset panel look")
    app.press("Reduced motion: off")
    journey.wait(lambda: "Reduced motion: on" in app.tree(), "app reduced motion")
    settings = json.loads((root / "data/settings.json").read_text())
    assert settings["look"] == "inset_panel", settings
    assert settings["reduced_motion"] is True, settings
    app.close()
    app = journey.App(bundle, root, "looks-relaunch")
    tree = app.tree()
    assert "Inset Panel" in tree, tree
    assert "Reduced motion: on" in tree, tree
    (evidence / "looks-relaunch.txt").write_text(tree)
    app.close()
    return {"look_persistence": True, "isolated_root": str(root)}


def dismiss_local_network(app):
    subprocess.run(
        [
            "osascript",
            "-e",
            '''tell application "System Events"
tell process "UserNotificationCenter"
repeat with alertWindow in windows
try
click button "Don’t Allow" of alertWindow
end try
try
click button "Don't Allow" of alertWindow
end try
end repeat
end tell
end tell''',
        ],
        check=False,
        capture_output=True,
        text=True,
    )
    time.sleep(0.3)


def capture_window(app, path):
    app.script("set frontmost to true")
    time.sleep(0.3)
    position = app.script("return position of window 1")
    size = app.script("return size of window 1")
    x, y = [part.strip() for part in position.split(",")]
    width, height = [part.strip() for part in size.split(",")]
    subprocess.run(
        ["screencapture", "-x", "-R", f"{x},{y},{width},{height}", str(path)],
        check=True,
    )


def journey_os_reduced_motion(bundle_src, evidence):
    original = os_reduce_motion()
    root = Path(tempfile.mkdtemp(prefix="opul-rune-os-motion-")).resolve()
    bundle = copy_bundle(root)
    prepare_library(root)
    app = None
    try:
        set_os_reduce_motion(True)
        time.sleep(0.8)
        app = journey.App(
            bundle,
            root,
            "os-motion",
            extra_env={"OPUL_RUNE_EFFECT_FIXTURES": "1"},
        )
        dismiss_local_network(app)
        tree = app.tree()
        assert "Couldn't open your library" not in tree, tree
        assert "Fetching sample" in tree, tree
        if "Reduced motion: on" in tree:
            app.press("Reduced motion: on")
            journey.wait(lambda: "Reduced motion: off" in app.tree(), "app reduce motion off")
        assert "Reduced motion: off" in app.tree()
        settings_path = root / "data/settings.json"
        settings = json.loads(settings_path.read_text()) if settings_path.exists() else {}
        assert settings.get("reduced_motion", False) is False, settings
        app.script('set frontmost to true\nkeystroke "," using {command down}')
        journey.wait(
            lambda: "The system currently requests reduced motion" in app.tree(),
            "settings OS reduced-motion note",
        )
        (evidence / "os-reduced-motion.txt").write_text(app.tree())
        app.script("key code 53")
        time.sleep(0.3)
        dismiss_local_network(app)
        capture_window(app, evidence / "os-reduced-motion.png")
        app.close()
        app = None
        return {
            "os_reduce_motion_requested": True,
            "app_preference_off": True,
            "library_opened": True,
            "settings_os_note": True,
            "headless_snap_reads_os_preference": False,
            "restored_os_preference": original,
        }
    finally:
        if app and app.process.poll() is None:
            app.script('set frontmost to true\nkeystroke "q" using {command down}', check=False)
            app.process.wait(timeout=30)
        set_os_reduce_motion(original)


def journey_http_clipboard_finder(evidence):
    server = ThreadingHTTPServer(("127.0.0.1", 0), FileHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    root = Path(tempfile.mkdtemp(prefix="opul-rune-http-")).resolve()
    bundle = copy_bundle(root)
    folder = root / "Saved"
    folder.mkdir()
    previous_clipboard = subprocess.run(["pbpaste"], text=True, capture_output=True).stdout
    app = None
    try:
        app = journey.App(bundle, root, "http")
        app.choose_folder(folder)
        url = f"http://127.0.0.1:{server.server_port}/parity.bin"
        app.submit(url)
        journey.wait(lambda: journey.transfer_visible(app.tree()), "http started")
        journey.wait(lambda: journey.transfer_finished(app.tree(), "parity.bin"), "http finished", seconds=40)
        app.activate("Open details for parity.bin")
        journey.wait(lambda: "Copy source" in app.tree() or "Show in Finder" in app.tree(), "details sheet")
        if "Copy source" in app.tree():
            app.press("Copy source")
            copied = journey.wait(lambda: subprocess.run(["pbpaste"], text=True, capture_output=True).stdout == url, "clipboard source")
            assert copied
        if "Show in Finder" in app.tree():
            app.press("Show in Finder")
            time.sleep(1)
        (evidence / "http-details.txt").write_text(app.tree())
        stopped = app.close()
        app = None
        download = stopped["workspaces"][0]["downloads"][0]
        output = Path(download["output_path"])
        assert output.read_bytes() == PAYLOAD
        return {
            "http_bytes": len(PAYLOAD),
            "sha256": hashlib.sha256(PAYLOAD).hexdigest(),
            "output": str(output),
            "isolated_root": str(root),
        }
    finally:
        subprocess.run(["pbcopy"], input=previous_clipboard, text=True)
        if app and app.process.poll() is None:
            app.close()
        server.shutdown()
        server.server_close()


def journey_torrent(evidence):
    swarm = Swarm()
    root = Path(tempfile.mkdtemp(prefix="opul-rune-torrent-")).resolve()
    bundle = copy_bundle(root)
    (root / "Downloads").mkdir()
    app = None
    try:
        app = journey.App(bundle, root, "torrent")
        app.submit(swarm.magnet)
        journey.wait(lambda: journey.transfer_visible(app.tree()), "torrent started", seconds=40)
        journey.wait(lambda: journey.transfer_finished(app.tree()), "torrent finished", seconds=60)
        (evidence / "torrent.txt").write_text(app.tree())
        stopped = app.close()
        app = None
        downloads = stopped["workspaces"][0]["downloads"]
        torrent = next(item for item in downloads if item.get("source") == "Torrent" or "parity" in item.get("name", ""))
        output = Path(torrent["output_path"])
        assert output.read_bytes() == TORRENT_PAYLOAD
        return {"torrent_bytes": len(TORRENT_PAYLOAD), "output": str(output), "isolated_root": str(root)}
    finally:
        if app and app.process.poll() is None:
            app.close()
        swarm.close()


def journey_recovery(evidence):
    root = Path(tempfile.mkdtemp(prefix="opul-rune-recovery-")).resolve()
    bundle = copy_bundle(root)
    (root / "data").mkdir()
    (root / "Downloads").mkdir()
    lock = root / "data/application-state.lock"
    holder = open(lock, "w")
    try:
        import fcntl
        fcntl.flock(holder.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        env = {
            "HOME": os.environ["HOME"],
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "OPUL_RUNE_DATA_DIR": str(root / "data"),
            "OPUL_RUNE_DOWNLOAD_DIR": str(root / "Downloads"),
        }
        log = (root / "recovery.log").open("w")
        process = subprocess.Popen([str(bundle / "Contents/MacOS/opul-rune")], cwd=root, env=env, stdout=log, stderr=log)
        try:
            journey.wait(
                lambda: subprocess.run(
                    ["osascript", "-e", f'tell application "System Events" to exists window 1 of (first application process whose unix id is {process.pid})'],
                    text=True, capture_output=True,
                ).stdout.strip() == "true",
                "recovery window",
            )
            def tree():
                return subprocess.run(
                    ["osascript", "-e", f'''tell application "System Events"
tell (first application process whose unix id is {process.pid})
return entire contents of window 1
end tell
end tell'''],
                    text=True, capture_output=True,
                ).stdout
            journey.wait(
                lambda: "Couldn't open your library" in tree() or "Try again" in tree() or "already" in tree().lower(),
                "lock-held startup error",
                seconds=20,
            )
            opened = tree()
            (evidence / "recovery-lock.txt").write_text(opened)
            assert "Couldn't open your library" in opened or "already" in opened.lower() or "Try again" in opened, opened
        finally:
            subprocess.run(["osascript", "-e", f'tell application "System Events" to keystroke "q" using {{command down}}'], check=False)
            process.wait(timeout=30)
            log.close()
    finally:
        holder.close()
    return {"lock_held_startup": True, "isolated_root": str(root)}


def journey_setup_tools(evidence):
    root = Path(tempfile.mkdtemp(prefix="opul-rune-setup-")).resolve()
    bundle = copy_bundle(root)
    (root / "Downloads").mkdir()
    env = {
        "HOME": os.environ["HOME"],
        "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "OPUL_RUNE_DATA_DIR": str(root / "data"),
        "OPUL_RUNE_DOWNLOAD_DIR": str(root / "Downloads"),
        "OPUL_RUNE_STATE_OUTPUT": str(root / "setup-stopped.json"),
    }
    log = (root / "setup.log").open("w")
    process = subprocess.Popen([str(bundle / "Contents/MacOS/opul-rune")], cwd=root, env=env, stdout=log, stderr=log)
    try:
        journey.wait(
            lambda: subprocess.run(
                ["osascript", "-e", f'tell application "System Events" to exists window 1 of (first application process whose unix id is {process.pid})'],
                text=True, capture_output=True,
            ).stdout.strip() == "true",
            "setup window",
        )
        def tree():
            return subprocess.run(
                ["osascript", "-e", f'''tell application "System Events"
tell (first application process whose unix id is {process.pid})
return entire contents of window 1
end tell
end tell'''],
                text=True, capture_output=True,
            ).stdout
        journey.wait(lambda: "Set Up Video Tools" in tree(), "setup sheet", seconds=20)
        opened = tree()
        (evidence / "setup-open.txt").write_text(opened)
        assert "Set Up Video Tools" in opened, opened
        # Consent is required: opening Setup must not install.
        assert "Ready" not in opened or "Not set up" in opened or "Download video tools" in opened
        subprocess.run(
            ["osascript", "-e", f'''tell application "System Events"
tell (first application process whose unix id is {process.pid})
set frontmost to true
keystroke "q" using {{command down}}
end tell
end tell'''],
            check=False,
        )
        process.wait(timeout=30)
        return {"setup_opened_without_consent_install": True, "isolated_root": str(root)}
    finally:
        if process.poll() is None:
            process.kill()
        log.close()


def journey_menus(evidence):
    root = Path(tempfile.mkdtemp(prefix="opul-rune-menus-")).resolve()
    bundle = copy_bundle(root)
    (root / "Downloads").mkdir()
    app = journey.App(bundle, root, "menus")
    app.script('set frontmost to true\nkeystroke "n" using {command down}')
    time.sleep(0.4)
    app.script('set frontmost to true\nkeystroke "," using {command down}')
    journey.wait(lambda: "Settings" in app.tree() and "Appearance" in app.tree(), "settings menu")
    app.script('key code 53')  # Escape
    time.sleep(0.3)
    app.script('set frontmost to true\nkeystroke "f" using {command down}')
    time.sleep(0.3)
    (evidence / "menus.txt").write_text(app.tree())
    app.close()
    return {"menus_and_shortcuts": True, "isolated_root": str(root)}


def capture_design(bundle, evidence):
    root = Path(tempfile.mkdtemp(prefix="opul-rune-design-")).resolve()
    prepare_library(root)
    captures = []
    for theme in ("light", "dark"):
        for name, size in (("wide", "1180x760"), ("narrow", "680x650")):
            tree = snap(
                bundle, root, evidence, f"design-{name}-{theme}", theme=theme, size=size, fixtures=True
            )
            keys = {element.get("key") for element in tree.get("elements", [])}
            assert "video-setup-dialog" not in keys, name
            assert "progress-fx-fetching" in keys, name
            captures.append(f"design-{name}-{theme}.png")
    reduced = evidence / "reduced-input.json"
    reduced.write_text(json.dumps({"events": [{"t": 0.2, "type": "tap", "key": "reduced-motion"}]}))
    tree = snap(
        bundle, root, evidence, "design-reduced-light", theme="light", script=reduced, fixtures=True, size="1180x1100"
    )
    keys = {element.get("key") for element in tree.get("elements", [])}
    assert not any(key and "sheen" in key for key in keys)
    captures.append("design-reduced-light.png")
    return {"captures": captures, "isolated_root": str(root)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("Packaged Rune parity journeys need macOS.")
    if not args.skip_build:
        subprocess.run([str(ROOT / "Scripts/package-rune.sh")], cwd=ROOT, check=True)
    evidence = evidence_dir()
    bundle = ROOT / ".build/rune/Opul Rune.app"
    results = {
        "host": {
            "macos": subprocess.check_output(["sw_vers", "-productVersion"], text=True).strip(),
            "arch": subprocess.check_output(["uname", "-m"], text=True).strip(),
        }
    }
    results["looks"] = journey_looks(bundle, evidence)
    results["http"] = journey_http_clipboard_finder(evidence)
    results["torrent"] = journey_torrent(evidence)
    results["recovery"] = journey_recovery(evidence)
    results["setup"] = journey_setup_tools(evidence)
    results["menus"] = journey_menus(evidence)
    results["design"] = capture_design(bundle, evidence)
    results["os_reduced_motion"] = journey_os_reduced_motion(bundle, evidence)
    (evidence / "result.json").write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps(results, indent=2))
    print(f"Parity evidence: {evidence}")


if __name__ == "__main__":
    main()
