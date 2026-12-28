#!/usr/bin/env python3
"""Starts the application many times and measures it: measure.py [seconds of interaction] [number of starts]

The screen must be on and unlocked. macOS gives no frames to a window behind the lock screen. Then the frame rate, the
click times and the time to the first image on the screen are missing, and the exit code is 2.
"""

import base64
import json
import os
import platform
import re
import statistics
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
OUT = HERE / "out"
GEOMETRY = REPO / ".build/occt-binding/target/release/with-bridge"
APPLICATION = REPO / ".build/desktop/target/release/desktop"


def processes():
    """Process number: parent, name"""
    text = subprocess.run(["ps", "-axo", "pid=,ppid=,comm="], stdout=subprocess.PIPE, universal_newlines=True).stdout
    rows = (line.split(None, 2) for line in text.splitlines())
    return {int(r[0]): (int(r[1]), r[2]) for r in rows if len(r) == 3}


def memory(pids):
    """Physical footprint in MB, as in the Activity Monitor"""
    sizes = {}
    for name, pid in pids.items():
        text = subprocess.run(["footprint", "-p", str(pid), "-f", "bytes"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              universal_newlines=True).stdout
        found = re.search(r"Footprint: (\d+) B", text)
        if found:
            sizes[name] = round(int(found[1]) / 1e6, 1)
    return sizes


def start(seconds, limit):
    """One start; returns the result of the page and the memory samples"""
    result = OUT / "result.json"
    result.write_text("")
    before = {p for p, (_, name) in processes().items() if "com.apple.WebKit" in name}
    environ = {**os.environ, "FRC_GEOMETRY": str(GEOMETRY), "FRC_FIXTURES": str(REPO / "tests/fixtures/geometry"),
               "FRC_RESULT": str(result), "FRC_SECONDS": str(seconds), "FRC_LAUNCHED": str(time.time() * 1000)}
    app = subprocess.Popen([str(APPLICATION)], env=environ)
    began, samples = time.time(), []
    while app.poll() is None:
        if time.time() - began > limit:
            app.kill()
            sys.exit(f"no result after {limit} s")
        if seconds:
            pids = {"application": app.pid}
            for pid, (parent, name) in processes().items():
                if parent == app.pid:
                    pids["geometry"] = pid
                elif "com.apple.WebKit" in name and pid not in before:
                    pids[name.rsplit(".", 1)[-1]] = pid
            samples.append({"second": round(time.time() - began, 1), **memory(pids)})
        time.sleep(1 if seconds else 0.05)
    text = result.read_text()
    if app.returncode or not text:
        sys.exit(f"the application stopped with {app.returncode} and no result")
    return json.loads(text), samples


def main():
    given = [int(a) for a in sys.argv[1:]]
    seconds, starts = given + [120, 10][len(given):]
    OUT.mkdir(exist_ok=True)
    first = [start(0, 60)[0] for _ in range(starts)]
    long, samples = start(seconds, seconds + 180)
    if long.get("picture"):
        (OUT / "picture.png").write_bytes(base64.b64decode(long.pop("picture").split(",")[1]))
    complete = [s for s in samples if len(s) == max(map(len, samples))]
    totals = [sum(v for k, v in s.items() if k != "second") for s in samples]
    columns = {k: [f["start"][k] for f in first] for k in first[0]["start"]}
    report = {
        "system": {"macos": platform.mac_ver()[0], "machine": platform.machine()},
        "starts": {k: {"n": starts, "median": round(statistics.median(v), 1), "max": max(v)} for k, v in columns.items() if None not in v},
        "scenes_correct": sum(f["scene"]["ok"] and not f["errors"] for f in first),
        "long_run": long,
        "memory_mb": {"first": complete[0], "last": complete[-1], "highest_total": round(max(totals), 1), "samples": samples},
    }
    (OUT / "report.json").write_text(json.dumps(report, indent=1) + "\n")
    print(json.dumps({**report, "memory_mb": {**report["memory_mb"], "samples": len(samples)}}, indent=1))
    parts = [long.get(name, {}).get("ok") for name in ("scene", "scene_after", "clicks", "crash")]
    if not all(parts) or long["errors"] or report["scenes_correct"] != starts:
        sys.exit(1)
    sys.exit(0 if long["interaction"] else 2)


if __name__ == "__main__":
    main()
