#!/usr/bin/env python3
"""Timed production Rune captures for Download progress, shimmer, and completion effects."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
BINARY = ROOT / "target/debug/opul-rune"
TIMES = (0.6, 1.2, 2.0)


def keyed(tree):
    return {element["key"]: element for element in tree["elements"] if "key" in element}


def capture(binary, root, evidence, name, theme="light", size="1180x760", at=1.2, script=None):
    data = root / "data"
    data.mkdir(parents=True, exist_ok=True)
    (root / "Downloads").mkdir(parents=True, exist_ok=True)
    (data / "video-tools-setup.json").write_text('{"shown": true}\n')
    # Look and Reduce motion persist after #113. Each timed capture starts from the defaults.
    settings = data / "settings.json"
    if settings.exists():
        settings.unlink()
    env = os.environ.copy()
    env.update(
        OPUL_RUNE_DATA_DIR=str(root / "data"),
        OPUL_RUNE_DOWNLOAD_DIR=str(root / "Downloads"),
        OPUL_RUNE_EFFECT_FIXTURES="1",
    )
    command = [
        str(binary),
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
    subprocess.run(command, cwd=root, env=env, check=True, capture_output=True, text=True, timeout=60)
    tree = json.loads((evidence / f"{name}.json").read_text())
    assert not tree.get("warnings"), tree.get("warnings")
    return tree, keyed(tree)


def tap(key, t=0.2):
    return {"t": t, "type": "tap", "key": key}


def write_script(path, events):
    path.write_text(json.dumps({"events": events}, indent=2) + "\n")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--output", type=Path, default=ROOT / ".build/rune/effects-evidence")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if not args.skip_build and binary == BINARY:
        subprocess.run(["cargo", "build", "--locked", "-p", "opul-rune"], cwd=ROOT, check=True)
    evidence = args.output.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="opul-rune-effects-")).resolve()
    (root / "data").mkdir()
    (root / "Downloads").mkdir()
    samples = []
    try:
        for theme in ("light", "dark"):
            for at in TIMES:
                name = f"soft-{theme}-{at:.1f}"
                _, elements = capture(binary, root, evidence, name, theme=theme, at=at, size="1180x1100")
                fetching = elements["progress-fx-fetching-sheen"]
                starting = elements["progress-fx-starting-sheen"]
                fill = elements["progress-fx-fetching-fill"]
                samples.append(
                    {
                        "name": name,
                        "theme": theme,
                        "at": at,
                        "fetching_sheen": fetching["rect"],
                        "starting_sheen": starting["rect"],
                        "fetching_fill": fill["rect"],
                        "upload_mask": elements["upload-mask-fx-seeding"]["rect"],
                        "upload_copy": elements["upload-copy-fx-seeding"]["rect"],
                    }
                )
                assert fetching["rect"][0] + 1 >= fill["rect"][0] + fill["rect"][2] - 1
                assert "progress-fx-paused-sheen" not in elements
                assert "progress-fx-processing-sheen" not in elements
                assert "check-fx-finished" not in elements or elements["check-fx-finished"]["opacity"] < 0.5
                assert elements["status-fx-failed"]["role"] == "status"
                assert elements["progress-fx-fetching"]["role"] == "progressbar"

        light = [sample for sample in samples if sample["theme"] == "light"]
        dark = [sample for sample in samples if sample["theme"] == "dark"]
        for group in (light, dark):
            assert group[0]["fetching_sheen"][0] > group[-1]["fetching_sheen"][0]
            assert group[0]["starting_sheen"][0] < group[-1]["starting_sheen"][0]
            assert group[0]["fetching_fill"][2:] == group[-1]["fetching_fill"][2:]
            assert abs(group[0]["fetching_fill"][0] - group[-1]["fetching_fill"][0]) <= 1
            assert abs(group[0]["fetching_fill"][1] - group[-1]["fetching_fill"][1]) <= 1
            assert group[0]["upload_mask"][1] > group[-1]["upload_mask"][1]
            assert group[0]["upload_copy"][2:] == group[-1]["upload_copy"][2:]

        reduced = write_script(evidence / "reduced-input.json", [tap("reduced-motion", 0.1)])
        _, reduced_elements = capture(
            binary, root, evidence, "reduced-light", at=1.2, size="1180x1100", script=reduced
        )
        assert "progress-fx-fetching-sheen" not in reduced_elements
        assert "upload-mask-fx-seeding" not in reduced_elements
        assert "text-sheen-fx-checking" not in reduced_elements
        assert reduced_elements["progress-fx-fetching"]["rect"][2] > 0
        assert reduced_elements["status-fx-fetching"]["role"] == "status"

        look = write_script(
            evidence / "look-input.json",
            [tap("direct-url", 0.2), tap("look", 0.5), tap("look", 1.4)],
        )
        _, look_elements = capture(
            binary, root, evidence, "look-inset", at=2.0, size="1180x1100", script=look
        )
        look_name = look_elements["look"].get("label") or look_elements["look"].get("text") or ""
        assert "Inset" in look_name
        paused = look_elements["status-fx-paused"].get("label") or look_elements["status-fx-paused"].get("text") or ""
        assert "Paused" in paused
        assert look_elements["progress-fx-fetching"]["rect"][2] == 120.0
        quiet = write_script(evidence / "quiet-input.json", [tap("look", 0.3)])
        _, quiet_elements = capture(
            binary, root, evidence, "quiet-light", at=1.2, size="1180x1100", script=quiet
        )
        assert quiet_elements["progress-fx-fetching"]["rect"][2] == 20.0
        assert "progress-fx-fetching-track" in quiet_elements

        _, narrow = capture(binary, root, evidence, "narrow-light", size="600x900", at=1.2)
        row_width = narrow["download-fx-fetching"]["rect"][2]
        progress_width = narrow["progress-fx-fetching"]["rect"][2]
        if row_width < 520:
            assert progress_width == 20.0
        else:
            assert progress_width == 120.0

        _, looking = capture(binary, root, evidence, "looking-light", at=3.4, size="1180x1100")
        label = looking["status-fx-stalled"].get("label") or looking["status-fx-stalled"].get("text") or ""
        assert "Looking for peers" in label

        summary = {
            "samples": samples,
            "reduced_has_sheen": "progress-fx-fetching-sheen" in reduced_elements,
            "quiet_progress_width": quiet_elements["progress-fx-fetching"]["rect"][2],
            "looking_for_peers": label,
            "isolated_root": str(root),
        }
        (evidence / "motion-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(f"Captured timed effects evidence in {evidence}")
        print(f"Isolated library remains at {root}")
    except Exception:
        shutil.rmtree(root, ignore_errors=True)
        raise


if __name__ == "__main__":
    main()
