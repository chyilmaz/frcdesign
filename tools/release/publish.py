#!/usr/bin/env python3
"""Files of one release from the packages of macos.py and windows.py

publish.py DIRECTORY NOTES.md

DIRECTORY has the packages of all systems. The script signs the ones that an installed application loads by itself, and adds
latest.json, which that application reads, and SHA256SUMS. It publishes nothing.

TAURI_CLI: tauri.js of @tauri-apps/cli. UPDATER_KEY: file with the private key. The key never goes into the repository; without
it, installed applications cannot take a new version.
"""

import datetime
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
VERSION = json.loads((REPO / "app/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["version"]
PAGE = f"https://github.com/chyilmaz/frcdesign/releases/download/v{VERSION}"
UPDATES = {"darwin-aarch64": f"FRCDesign-{VERSION}-macos-arm64.app.tar.gz", "windows-x86_64": f"FRCDesign-{VERSION}-windows-x64-setup.exe"}


def main(directory, notes):
    directory, platforms = Path(directory), {}
    for system, name in UPDATES.items():
        file = directory / name
        if not file.exists():
            print(f"{name} is missing: no update for {system}", file=sys.stderr)
            continue
        subprocess.run(["node", os.environ["TAURI_CLI"], "signer", "sign", "-f", os.environ["UPDATER_KEY"], "-p", "", str(file)],
                       check=True, stdout=subprocess.DEVNULL)
        signature = file.with_name(name + ".sig")
        platforms[system] = {"signature": signature.read_text().strip(), "url": f"{PAGE}/{name}"}
        signature.unlink()
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    latest = {"version": VERSION, "notes": Path(notes).read_text(encoding="utf-8"), "pub_date": now, "platforms": platforms}
    (directory / "latest.json").write_text(json.dumps(latest, indent=1, ensure_ascii=False), encoding="utf-8")
    files = sorted(p for p in directory.glob(f"FRCDesign-{VERSION}-*") if p.is_file())
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in files)
    (directory / "SHA256SUMS").write_text(sums)
    print(sums, end="")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
