#!/usr/bin/env python3
"""macOS package of the prototype, for local tests only

package.py build                 makes .build/package/FRCDesign prototype.app from the programs that run.sh built
package.py check [other OCCT]    tests a copy that cannot read the build directories; with a second OCCT installation it
                                 also replaces the libraries as a user would
"""

import hashlib
import json
import os
import platform
import plistlib
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(REPO / "tools/build"))
import guard as g  # noqa: E402
import notices  # noqa: E402
import occt  # noqa: E402

CONFIG = json.loads((HERE / "tauri.conf.json").read_text())
NAME = CONFIG["productName"]
SERIES = occt.VERSION.rsplit(".", 1)[0]
FIXTURES = REPO / "tests/fixtures/geometry"
RPATH = "@executable_path/../Frameworks"
BRIDGE = "occt-binding/target/release/with-bridge"
SYSTEM = ("/usr/lib/", "/System/")


def text(*command, **options):
    return subprocess.run([str(c) for c in command], check=True, stdout=subprocess.PIPE, universal_newlines=True, **options).stdout


def linked(program):
    return [line.split(" (")[0].strip() for line in text("otool", "-L", program).splitlines()[1:]]


def rpaths(program):
    return re.findall(r"cmd LC_RPATH\n.*\n +path (.*) \(offset", text("otool", "-l", program))


def sign(app):
    """Local signature without an identity. It lets the program start; it proves nothing about its origin."""
    subprocess.run(["codesign", "--force", "--deep", "--sign", "-", str(app)], check=True, stderr=subprocess.DEVNULL)


def libraries(directory):
    """Files of one installation by the name that programs use, for example libTKernel.8.0.dylib"""
    return {p.name: p.resolve() for p in sorted(Path(directory).glob(f"libTK*.{SERIES}.dylib"))}


def needed(program, available):
    """OCCT libraries that the program loads, directly or through another one"""
    found, queue = set(), [program]
    while queue:
        names = {Path(n).name for n in linked(queue.pop()) if n.startswith("@rpath/")} - found
        found |= names
        queue += [available[n] for n in names]
    return sorted(found)


def build(guard):
    source = Path(os.environ["OCCT_SHARED"])
    app = guard.directory("package") / f"{NAME}.app"
    guard.remove(app)
    programs, frameworks, resources = (app / "Contents" / d for d in ("MacOS", "Frameworks", "Resources"))
    licences = resources / "licences"
    for directory in (programs, frameworks, resources / "fixtures", licences / "OCCT"):
        directory.mkdir(parents=True)

    geometry = programs / "geometry"
    shutil.copy2(guard.root / "desktop/target/release/desktop", programs / "frcdesign")
    shutil.copy2(guard.root / BRIDGE, geometry)
    available = libraries(source / "lib")
    for name in needed(geometry, available):
        shutil.copy2(available[name], frameworks / name)
    (old,) = rpaths(geometry)
    subprocess.run(["install_name_tool", "-rpath", old, RPATH, str(geometry)], check=True, stderr=subprocess.DEVNULL)

    shutil.copy2(FIXTURES / "robot.json", resources / "fixtures")
    text("sips", "-s", "format", "icns", HERE / "icons/icon.png", "--out", resources / "icon.icns")
    info = {
        "CFBundleExecutable": "frcdesign", "CFBundleIdentifier": CONFIG["identifier"], "CFBundleName": NAME,
        "CFBundlePackageType": "APPL", "CFBundleShortVersionString": CONFIG["version"], "CFBundleVersion": CONFIG["version"],
        "CFBundleIconFile": "icon.icns", "LSMinimumSystemVersion": g.MACOS, "NSHighResolutionCapable": True,
    }
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))

    target = f"{platform.machine().replace('arm64', 'aarch64')}-apple-darwin"
    packages = [
        *notices.crates(HERE / "Cargo.toml", "desktop", target),
        *notices.crates(HERE / "../occt-binding/Cargo.toml", "with-bridge", target),
        *notices.modules(HERE / "ui"),
    ]
    unlicensed, without_text = notices.write(packages, licences / "THIRD_PARTY.txt")
    shutil.copy2(notices.rust_library(), licences / "RUST_LIBRARY.html")
    shutil.copy2(REPO / "LICENSE", licences / "LICENSE.txt")
    for file in (source / "share/doc/opencascade").iterdir():
        shutil.copy2(file, licences / "OCCT")
    notice = (HERE / "occt-notice.txt").read_text()
    values = {"version": occt.VERSION, "series": SERIES, "sha256": occt.SHA256, "tag": "V" + occt.VERSION.replace(".", "_")}
    (licences / "OCCT/README.txt").write_text(notice.format(**values))
    sign(app)
    size = sum(p.stat().st_size for p in app.rglob("*") if p.is_file())
    print(json.dumps({
        "package": str(app), "megabytes": round(size / 1e6, 1), "occt_libraries": len(list(frameworks.iterdir())),
        "packages": len(set(p[:2] for p in packages)), "without_licence_entry": unlicensed, "without_licence_text": without_text,
    }, indent=1))
    return 0


class Check:
    def __init__(self, app, original, work):
        """Works on a copy whose path has a space and a letter that is not ASCII"""
        self.app, self.work, self.failed = work / "Şase test" / app.name, work, 0
        shutil.copytree(app, self.app, symlinks=True)
        shutil.copytree(FIXTURES, work / "fixtures")
        self.original = original
        self.geometry = self.app / "Contents/MacOS/geometry"
        self.frameworks = self.app / "Contents/Frameworks"
        # Only the copy and the files of the system can be read, not the build output, the sources or another OCCT
        hidden = " ".join(f"(subpath {json.dumps(str(p))})" for p in (Path.home(), REPO))
        seen = " ".join(f"(subpath {json.dumps(str(p), ensure_ascii=False)})" for p in (Path.home() / "Library", work))
        self.profile = f"(version 1)(allow default)(deny file-read-data {hidden})(allow file-read-data {seen})"

    def report(self, name, ok, detail=""):
        self.failed += not ok
        print(f"{'ok    ' if ok else 'FAILED'} {name}{': ' if detail else ''}{detail}", flush=True)

    def run(self, *command, limit=120, **variables):
        """As a user would start it: no variable of the build computer"""
        environment = {k: os.environ[k] for k in ("HOME", "TMPDIR", "USER") if k in os.environ}
        # macOS removes DYLD variables when it starts sandbox-exec, so env sets them after that
        values = [f"{k}={v}" for k, v in variables.items()]
        command = ["/usr/bin/sandbox-exec", "-p", self.profile, "/usr/bin/env", *values, *map(str, command)]
        return subprocess.run(command, env={**environment, "PATH": "/usr/bin:/bin"}, cwd="/", timeout=limit,
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, universal_newlines=True)

    def files(self):
        programs = [*self.geometry.parent.iterdir(), *self.frameworks.iterdir()]
        foreign = [f"{p.name} -> {n}" for p in programs for n in linked(p) if not n.startswith(("@rpath/libTK", *SYSTEM))]
        self.report("programs load only the package and the system", not foreign, ", ".join(foreign))
        paths = {r for p in programs for r in rpaths(p)}
        self.report("one relative search path", paths == {RPATH}, ", ".join(paths))
        versions = {re.search(r"minos (\S+)", text("otool", "-l", p))[1] for p in programs}
        number = [int(n) for n in g.MACOS.split(".")]
        self.report("all programs allow the oldest macOS", all([int(n) for n in v.split(".")] <= number for v in versions),
                    ", ".join(sorted(versions)))
        private = [str(p.relative_to(self.app)) for p in self.app.rglob("*") if p.is_file()
                   and any(str(d).encode() in p.read_bytes() for d in (Path.home(), REPO))]
        self.report("no directory of the build computer in a file", not private, ", ".join(private))

    def programs(self, name):
        """The geometry checks and one start of the window"""
        self.report(f"{name}: signature", subprocess.run(["codesign", "--verify", "--deep", "--strict", str(self.app)]).returncode == 0)
        out = self.work / f"out {name}"
        out.mkdir()
        done = self.run(self.geometry, "check", self.work / "fixtures", out, DYLD_PRINT_LIBRARIES="1")
        passed = len(re.findall(r"^pass\b", done.stdout, re.MULTILINE))
        self.report(f"{name}: geometry checks", done.returncode == 0, f"exit {done.returncode}, {passed} passed")
        loaded = {line.split("> ")[-1] for line in done.stderr.splitlines() if "libTK" in line}
        inside = all(p.startswith(str(self.frameworks)) for p in loaded)
        self.report(f"{name}: OCCT comes from the package", inside and len(loaded) == len(list(self.frameworks.iterdir())),
                    f"{len(loaded)} libraries")
        result = out / "window.json"
        self.window(f"{name}: window", result, self.run(self.app / "Contents/MacOS/frcdesign", FRC_RESULT=str(result)).stderr)

    def window(self, name, result, message=""):
        data = json.loads(result.read_text()) if result.exists() else {"errors": [message[-300:] or "no result"]}
        scene = data.get("scene", {})
        self.report(name, bool(scene.get("ok")) and not data["errors"], json.dumps(data["errors"] or scene))

    def all(self, other):
        self.files()
        original = self.run(self.original)
        self.report("control: the build directories cannot be read", original.returncode != 0 and "sandbox blocked" in original.stderr)
        self.programs("package")
        result = self.work / "opened.json"
        subprocess.run(["open", "-n", "-W", "--env", f"FRC_RESULT={result}", str(self.app)], timeout=120)
        self.window("window, started by the system", result)
        if other:
            hashes = {p: hashlib.sha256(p.read_bytes()).digest() for p in self.frameworks.iterdir()}
            available = libraries(Path(other) / "lib")
            for p in hashes:
                shutil.copy2(available[p.name], p)
            changed = sum(hashlib.sha256(p.read_bytes()).digest() != h for p, h in hashes.items())
            self.report("other OCCT libraries are different files", changed == len(hashes), f"{changed} of {len(hashes)}")
            sign(self.app)
            self.programs("other OCCT")
        library = next(self.frameworks.glob("libTKFillet*"))
        library.rename(self.work / library.name)
        missing = self.run(self.geometry, "worker", self.work / "fixtures")
        self.report("control: without a library it does not start", missing.returncode != 0 and "libTKFillet" in missing.stderr)
        return 1 if self.failed else 0


def main(arguments):
    guard = g.Guard()
    if arguments == ["build"]:
        return build(guard)
    if arguments[:1] == ["check"] and len(arguments) < 3:
        work = guard.temporary("package")
        try:
            return Check(guard.root / "package" / f"{NAME}.app", guard.root / BRIDGE, work).all(*arguments[1:] or [None])
        finally:
            guard.remove(work)
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
