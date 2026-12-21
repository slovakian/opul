#!/usr/bin/env python3
"""Measure packaged Rune small/large library responsiveness and idle work."""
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
import time

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("rune_app", ROOT / "Scripts/check-rune-app.py")
journey = importlib.util.module_from_spec(spec)
spec.loader.exec_module(journey)


def seed(directory: Path, count: int):
    env = os.environ.copy()
    env["OPUL_SEED_DIR"] = str(directory)
    env["OPUL_SEED_COUNT"] = str(count)
    subprocess.run(
        ["cargo", "test", "--locked", "-p", "Opul", "library_feed::tests::seed_benchmark_library", "--", "--ignored", "--exact"],
        cwd=ROOT,
        env=env,
        check=True,
    )


def sample_cpu(pid: int, seconds: float):
    started = time.monotonic()
    samples = []
    while time.monotonic() - started < seconds:
        output = subprocess.check_output(["ps", "-p", str(pid), "-o", "%cpu=,rss="], text=True).split()
        if len(output) >= 2:
            samples.append({"cpu": float(output[0]), "rss_kb": int(output[1])})
        time.sleep(1)
    return samples


def measure(bundle: Path, label: str, count: int, evidence: Path):
    root = Path(tempfile.mkdtemp(prefix=f"opul-rune-perf-{label}-")).resolve()
    data = root / "data"
    downloads = root / "Downloads"
    data.mkdir()
    downloads.mkdir()
    seed(data, count)
    started = time.monotonic()
    app = journey.App(bundle, root, label)
    launched = time.monotonic() - started
    needle = f"video-{count - 1}-"
    try:
        time.sleep(3)
        idle = sample_cpu(app.process.pid, 8)
        search_started = time.monotonic()
        app.script('set frontmost to true\nkeystroke "f" using {command down}')
        time.sleep(0.3)
        subprocess.run(["pbcopy"], input=needle, text=True, check=True)
        app.script('keystroke "a" using {command down}\nkeystroke "v" using {command down}')
        journey.wait(lambda: needle in app.tree(), f"{label} search result", seconds=15)
        search_ms = (time.monotonic() - search_started) * 1000
        server = journey.ThreadingHTTPServer(("127.0.0.1", 0), journey.Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        update_started = time.monotonic()
        app.submit(f"http://127.0.0.1:{server.server_port}/parity.bin")
        update_ms = (time.monotonic() - update_started) * 1000
        server.shutdown()
        tree = app.tree()
        (evidence / f"{label}.txt").write_text(tree)
        app.close()
        report = {
            "label": label,
            "count": count,
            "launch_seconds": round(launched, 3),
            "search_ms": round(search_ms, 1),
            "update_latency_ms": round(update_ms, 1),
            "idle_cpu_avg": round(sum(sample["cpu"] for sample in idle) / max(len(idle), 1), 2),
            "idle_rss_kb_avg": int(sum(sample["rss_kb"] for sample in idle) / max(len(idle), 1)),
            "idle_samples": idle,
            "isolated_root": str(root),
        }
        (evidence / f"{label}.json").write_text(json.dumps(report, indent=2) + "\n")
        return report
    except Exception:
        if app.process.poll() is None:
            app.script('set frontmost to true\nkeystroke "q" using {command down}', check=False)
            app.process.wait(timeout=30)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--bundle", type=Path, default=ROOT / ".build/rune/Opul Rune.app")
    parser.add_argument("--evidence", type=Path, default=ROOT / ".build/rune/performance-evidence")
    args = parser.parse_args()
    if sys.platform != "darwin":
        raise SystemExit("Rune performance measurements need macOS.")
    if not args.skip_build:
        subprocess.run([str(ROOT / "Scripts/package-rune.sh")], cwd=ROOT, check=True)
    evidence = args.evidence
    evidence.mkdir(parents=True, exist_ok=True)
    bundle = args.bundle.resolve()
    results = {
        "small": measure(bundle, "small", 20, evidence),
        "large": measure(bundle, "large", 500, evidence),
    }
    (evidence / "result.json").write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
