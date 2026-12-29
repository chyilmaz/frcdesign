#!/usr/bin/env python3
"""Windows application: a portable directory, the same as a zip file, and an installer for one user. Nothing is signed.

windows.py programs  makes the page and the programs. OCCT_SHARED: OCCT 8.0.2 installation with DLLs; it is only read
windows.py test      all tests of the core, with the real geometry process
windows.py window [app sim ...]   the tests of the window, in Edge
windows.py build     makes .build/release/FRCDesign, the .zip and the installer from these programs
windows.py check     inspects a copy from the zip file and starts it; installs, starts and removes the program

Run it in the x64 developer command prompt. The starts need a signed-in user. CARGO_BUILD_JOBS limits the parallel jobs.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
APP = REPO / "app/src-tauri"
sys.path.insert(0, str(REPO / "tools/build"))
import guard as g  # noqa: E402
import notices  # noqa: E402
import occt  # noqa: E402

CONFIG = json.loads((APP / "tauri.conf.json").read_text(encoding="utf-8"))
NAME, VERSION = CONFIG["productName"], CONFIG["version"]
TARGET = "x86_64-pc-windows-msvc"
FILE = f"{NAME}-{VERSION}-windows-x64"
PROGRAMS = ("frcdesign.exe", "frc-geometry.exe")
RUNTIME = """The files msvcp140*.dll and vcruntime140*.dll are the C++ runtime of Microsoft. They are not changed. They come from the directory
"{place}" of the Microsoft C++ Build Tools 2022 and have the licence terms of Microsoft Visual Studio:
https://visualstudio.microsoft.com/license-terms/
"""


def text(*command, **options):
    return subprocess.run([str(c) for c in command], check=True, stdout=subprocess.PIPE, encoding="utf-8", errors="replace", **options).stdout


def linked(program):
    return re.findall(r"^    (\S+\.dll)\s*$", text("dumpbin", "/nologo", "/dependents", program), re.MULTILINE | re.IGNORECASE)


def runtime():
    (place,) = (Path(os.environ["VCToolsRedistDir"]) / "x64").glob("Microsoft.VC*.CRT")
    return place


def needed(programs, available):
    """DLLs of OCCT and of the C++ runtime that the programs load, directly or through another one"""
    found, queue = {}, list(programs)
    while queue:
        new = {n.lower(): available[n.lower()] for n in linked(queue.pop()) if n.lower() in available and n.lower() not in found}
        found.update(new)
        queue += new.values()
    return sorted(found.values(), key=lambda p: p.name.lower())


def packages(guard):
    return guard.root / "release" / f"{FILE}.zip", guard.root / "release" / f"{FILE}-setup.exe"


def must(guard, name, command, **options):
    if guard.run(name, [str(c) for c in command], **options) != 0:
        raise g.Refused(f"{' '.join(map(str, command[:3]))} failed")


def programs(guard):
    ui, app = REPO / "app/ui", APP / "Cargo.toml"
    # Downloads only; these commands run no build script
    for manifest in (REPO / "Cargo.toml", app):
        text("cargo", "fetch", "--locked", "--target", TARGET, "--manifest-path", manifest)
    installed = ui / "node_modules/.package-lock.json"
    if not installed.exists() or installed.stat().st_mtime < (ui / "package-lock.json").stat().st_mtime:
        must(guard, "app", ["npm.cmd", "--prefix", ui, "--cache", guard.root / "app/npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"],
             write=[ui / "node_modules"], network=True)
    for script in ("check", "build"):
        must(guard, "app", ["npm.cmd", "--prefix", ui, "run", script], write=[ui / "node_modules"])
    release = ["cargo", "build", "--release", "--locked", "--offline", "--manifest-path"]
    must(guard, "core", [*release, REPO / "Cargo.toml", "-p", "frc-geometry-worker", "-p", "frc-devserver", "-p", "frc-server"])
    must(guard, "app", [*release, app], write=[APP / "gen"])
    return 0


def test(guard):
    path = os.pathsep.join([str(Path(os.environ["OCCT_SHARED"]) / "bin"), os.environ["PATH"]])
    # One test at a time: each one starts several geometry processes, and the largest gears then need more than their time limit
    environ = {"PATH": path, "FRC_GEOMETRY": str(guard.root / "core/target/release/frc-geometry.exe"), "RUST_TEST_THREADS": "1"}
    for command in (["build", "--release", "-p", "frc-geometry-worker"], ["test", "--workspace", "--no-fail-fast"]):
        must(guard, "core", ["cargo", *command, "--locked", "--offline", "--manifest-path", REPO / "Cargo.toml"], environ=environ)
    return 0


def window(guard, *names):
    """The page in Edge with the release programs, all tests or only these. The tests stop browsers and servers, so they run one after the other."""
    edge = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft/Edge/Application/msedge.exe"
    path = os.pathsep.join([str(Path(os.environ["OCCT_SHARED"]) / "bin"), os.environ["PATH"]])
    files = [REPO / f"tests/ui/{n}.test.mjs" for n in names] or sorted((REPO / "tests/ui").glob("*.test.mjs"))
    command = ["node", "--test", "--test-force-exit", "--test-concurrency=1", "--test-reporter=spec", *map(str, files)]
    return subprocess.run(command, env={**os.environ, "CHROME": str(edge), "PATH": path}).returncode


def installer(guard, app, target):
    """The Tauri bundler downloads NSIS into .build and makes the installer"""
    config = guard.directory("release") / "installer.json"
    files = {str(p): p.relative_to(app).as_posix() for p in sorted(app.rglob("*")) if p.is_file() and p.name != PROGRAMS[0]}
    config.write_text(json.dumps({"bundle": {
        "active": True, "targets": ["nsis"], "icon": [str(APP / "icons/icon.ico")], "resources": files, "useLocalToolsDir": True,
        "publisher": NAME, "copyright": "", "shortDescription": "Design and simulation of FRC robots",
        "windows": {"nsis": {"installMode": "currentUser", "languages": ["English", "Turkish"], "installerIcon": str(APP / "icons/icon.ico"),
                             "installerHooks": str(REPO / "tools/release/windows.nsh")}},
    }}), encoding="utf-8")
    out = guard.root / "app/target/release/bundle/nsis"
    guard.remove(out)
    command = ["node", REPO / "app/ui/node_modules/@tauri-apps/cli/tauri.js", "bundle", "--ci", "--bundles", "nsis", "--config", config]
    must(guard, "app", command, write=[APP / "gen"], network=True, cwd=REPO / "app")
    (made,) = out.glob("*-setup.exe")
    shutil.copy2(made, target)


def build(guard):
    source, crt = Path(os.environ["OCCT_SHARED"]), runtime()
    # Every file of the window must be older than the program that contains it
    program = guard.root / "app/target/release" / PROGRAMS[0]
    sources = [p for p in (APP.parent / "ui/src").iterdir() if p.is_file()]
    if not program.exists() or max(p.stat().st_mtime for p in sources) > program.stat().st_mtime:
        raise g.Refused("the program has an old window; run “programs” first")
    out = guard.directory("release")
    app = out / NAME
    guard.remove(app)
    licences = app / "licences"
    (licences / "OCCT").mkdir(parents=True)
    shutil.copy2(guard.root / "app/target/release" / PROGRAMS[0], app)
    shutil.copy2(guard.root / "core/target/release" / PROGRAMS[1], app)
    available = {p.name.lower(): p for p in [*crt.glob("*.dll"), *(source / "bin").glob("TK*.dll")]}
    libraries = needed([app / p for p in PROGRAMS], available)
    for library in libraries:
        shutil.copy2(library, app)

    found = [
        *notices.crates(APP / "Cargo.toml", "frcdesign", TARGET),
        *notices.crates(REPO / "Cargo.toml", "frc-geometry-worker", TARGET),
        *notices.modules(REPO / "app/ui"),
        *notices.fonts(REPO / "data/fonts"),
    ]
    unlicensed, without_text = notices.write(found, licences / "THIRD_PARTY.txt")
    shutil.copy2(notices.rust_library(), licences / "RUST_LIBRARY.html")
    shutil.copy2(REPO / "LICENSE", licences / "LICENSE.txt")
    (licences / "MICROSOFT_RUNTIME.txt").write_text(RUNTIME.format(place=f"VC/Redist/MSVC/{crt.parents[1].name}/x64/{crt.name}"), encoding="utf-8")
    for file in (source / "share/doc/opencascade").iterdir():
        shutil.copy2(file, licences / "OCCT")
    values = {"version": occt.VERSION, "series": occt.VERSION.rsplit(".", 1)[0], "sha256": occt.SHA256, "tag": "V" + occt.VERSION.replace(".", "_")}
    notice = (REPO / "tools/release/occt-notice.txt").read_text(encoding="utf-8").format(**values)
    (licences / "OCCT/README.txt").write_text(notice, encoding="utf-8")

    archive, setup = packages(guard)
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for p in sorted(app.rglob("*")):
            if p.is_file():
                z.write(p, Path(NAME) / p.relative_to(app))
    installer(guard, app, setup)
    size = sum(p.stat().st_size for p in app.rglob("*") if p.is_file())
    print(json.dumps({
        "application": str(app), "application_mb": round(size / 1e6, 1),
        "packages": {p.name: {"mb": round(p.stat().st_size / 1e6, 1), "sha256": hashlib.sha256(p.read_bytes()).hexdigest()} for p in (archive, setup)},
        "occt_libraries": sum(p.name.startswith("TK") for p in libraries), "runtime": [p.name for p in libraries if not p.name.startswith("TK")],
        "software": len(set(p[:2] for p in found)), "without_licence_entry": unlicensed, "without_licence_text": without_text,
    }, indent=1))
    return 0


def registry(key):
    """Values of a key below HKEY_CURRENT_USER, or None"""
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            return {name: value for name, value, _ in (winreg.EnumValue(k, n) for n in range(winreg.QueryInfoKey(k)[1]))}
    except FileNotFoundError:
        return None


class Check:
    def __init__(self, guard, work):
        self.guard, self.work, self.failed = guard, work, 0

    def report(self, name, ok, detail=""):
        self.failed += not ok
        print(f"{'ok    ' if ok else 'FAILED'} {name}{': ' if detail else ''}{detail}", flush=True)

    def running(self):
        """Process numbers of the programs below the work directory, by name"""
        script = "Get-CimInstance Win32_Process -Filter \"Name='frcdesign.exe' or Name='frc-geometry.exe'\" | % { \"$($_.Name)|$($_.ProcessId)|$($_.ExecutablePath)\" }"
        lines = [line.split("|", 2) for line in text("powershell", "-NoProfile", "-Command", script).splitlines()]
        found = {p: [] for p in PROGRAMS}
        for name, pid, path in lines:
            # The console can write letters that are not ASCII in another way, so only the name of the work directory is compared
            if self.work.name.lower() in path.lower():
                found[name.lower()].append(pid)
        return found

    def start(self, app, name, *arguments):
        """Starts the application, waits until its window has drawn, and closes the window"""
        data = self.work / f"data {name}"
        data.mkdir()
        began = time.time()
        subprocess.Popen([str(app / PROGRAMS[0]), *map(str, arguments)], env={**os.environ, "FRC_DATA": str(data)})
        file = data / "start.json"
        while not file.exists() and time.time() < began + 120:
            time.sleep(0.02)
        seconds = time.time() - began
        time.sleep(0.5)
        before = self.running()
        for pid in before[PROGRAMS[0]]:
            subprocess.run(["taskkill", "/PID", pid], stdout=subprocess.DEVNULL)
        end = time.time() + 20
        while any(self.running().values()) and time.time() < end:
            time.sleep(0.5)
        left = self.running()
        for pid in [p for pids in left.values() for p in pids]:
            subprocess.run(["taskkill", "/F", "/PID", pid], stdout=subprocess.DEVNULL)
        helpers = len(before[PROGRAMS[1]])
        self.report(f"{name}: one window, and no process after it is closed", len(before[PROGRAMS[0]]) == 1 and not any(left.values()), f"{helpers} helpers")
        return json.loads(file.read_text(encoding="utf-8")) if file.exists() else None, seconds, helpers

    def project(self, app, name):
        project = self.work / "Şase projesi" / "robot.frcdesign"
        if not project.exists():
            shutil.copytree(REPO / "tests/fixtures/robot.frcdesign", project)
        result, seconds, helpers = self.start(app, name, project)
        good = bool(result) and result["window"]["items"] > 0 and result["window"]["picture"]["triangles"] > 100 and helpers > 0
        self.report(f"{name}: opens a project with the geometry process of the package", good, f"{seconds:.1f} s, {json.dumps(result)}")

    def portable(self, archive):
        with zipfile.ZipFile(archive) as z:
            z.extractall(self.work / "Şase test")
        app = self.work / "Şase test" / NAME
        programs = [p for p in app.iterdir() if p.suffix.lower() in (".exe", ".dll")]
        here, system = {p.name.lower() for p in programs}, Path(os.environ["SystemRoot"]) / "System32"
        foreign = [f"{p.name} -> {n}" for p in programs for n in linked(p)
                   if n.lower() not in here and not n.lower().startswith("api-ms-win-") and not (system / n).is_file()]
        # Also a runtime that only this computer has in System32 must be in the package
        foreign += [f"{p.name} -> {n}" for p in programs for n in linked(p) if re.match(r"(msvcp|vcruntime|concrt)", n, re.I) and n.lower() not in here]
        self.report("programs load only the package and the system", not foreign, ", ".join(foreign))
        private = [str(p.relative_to(app)) for p in app.rglob("*") if p.is_file()
                   and any(str(d).lower().encode(c) in p.read_bytes().lower() for d in (Path.home(), REPO) for c in ("utf-8", "utf-16-le"))]
        self.report("no directory of the build computer in a file", not private, ", ".join(private))
        for n in range(3):
            result, seconds, _ = self.start(app, f"empty {n}")
            print(f"       start to first picture: {seconds:.1f} s")
        self.report("starts and draws the window", result is not None, json.dumps(result))
        self.project(app, "project")

    def installed(self, setup):
        entry, verb = rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}", r"Software\Classes\Directory\shell\FRCDesign"
        if registry(entry) is not None:
            return self.report("installer", False, f"{NAME} is installed for this user; remove it first")
        app = self.work / "Installed Şase"
        # /D must be last and without quotes
        status = subprocess.run(f'"{setup}" /S /D={app}').returncode
        same = [p.name for p in (app / PROGRAMS[1], app / "licences/OCCT/README.txt") if p.is_file()]
        self.report("the installer runs without administrator rights", status == 0 and registry(entry) is not None and len(same) == 2, f"status {status}")
        command = registry(verb + r"\command") or {}
        self.report("a directory with the name *.frcdesign has a menu entry", str(app).lower() in command.get("", "").lower(), json.dumps(registry(verb)))
        self.project(app, "installed")
        subprocess.run([str(app / "uninstall.exe"), "/S"], check=True)
        end = time.time() + 60
        while (app.exists() or registry(entry) is not None) and time.time() < end:
            time.sleep(0.5)
        left = [str(p.relative_to(app)) for p in app.rglob("*")] if app.exists() else []
        self.report("the program is removed completely", not app.exists() and registry(entry) is None and registry(verb) is None, ", ".join(left))

    def all(self):
        import ctypes
        self.report("the check runs without administrator rights", not ctypes.windll.shell32.IsUserAnAdmin())
        archive, setup = packages(self.guard)
        self.portable(archive)
        self.installed(setup)
        return 1 if self.failed else 0


def main(arguments):
    actions = {"programs": programs, "test": test, "window": window, "build": build}
    if sys.platform != "win32" or not arguments or arguments[0] not in (*actions, "check") or arguments[1:] and arguments[0] != "window":
        sys.exit(__doc__)
    sys.stdout.reconfigure(encoding="utf-8")
    guard = g.Guard()
    if arguments[0] in actions:
        return actions[arguments[0]](guard, *arguments[1:])
    work = guard.temporary("package")
    try:
        return Check(guard, work).all()
    finally:
        guard.remove(work)


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except g.Refused as e:
        sys.exit(f"windows: {e}")
