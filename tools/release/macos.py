#!/usr/bin/env python3
"""macOS application and disk image, signed only for this computer (no Apple identity)

macos.py build     makes .build/release/FRCDesign.app, the .dmg and the .app.tar.gz for updates from the programs that build.sh made
macos.py check     installs a copy from the disk image, inspects it and starts it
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
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
APP = REPO / "app/src-tauri"
sys.path.insert(0, str(REPO / "tools/build"))
import guard as g  # noqa: E402
import notices  # noqa: E402
import occt  # noqa: E402

CONFIG = json.loads((APP / "tauri.conf.json").read_text())
NAME, VERSION = CONFIG["productName"], CONFIG["version"]
SERIES = occt.VERSION.rsplit(".", 1)[0]
RPATH = "@executable_path/../Frameworks"
ARCH = platform.machine()
SYSTEM = ("/usr/lib/", "/System/")


def text(*command, **options):
    return subprocess.run([str(c) for c in command], check=True, stdout=subprocess.PIPE, universal_newlines=True, **options).stdout


def linked(program):
    return [line.split(" (")[0].strip() for line in text("otool", "-L", program).splitlines()[1:]]


def rpaths(program):
    return re.findall(r"cmd LC_RPATH\n.*\n +path (.*) \(offset", text("otool", "-l", program))


def needed(program, available):
    """OCCT libraries that the program loads, directly or through another one"""
    found, queue = set(), [program]
    while queue:
        names = {Path(n).name for n in linked(queue.pop()) if n.startswith("@rpath/")} - found
        found |= names
        queue += [available[n] for n in names]
    return sorted(found)


def image(guard):
    return guard.root / "release" / f"{NAME}-{VERSION}-macos-{ARCH}.dmg"


def info():
    kind = "org.frcdesign.project"
    return {
        "CFBundleExecutable": "frcdesign", "CFBundleIdentifier": CONFIG["identifier"], "CFBundleName": NAME, "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": VERSION, "CFBundleVersion": VERSION, "CFBundleIconFile": "icon.icns",
        "LSMinimumSystemVersion": g.MACOS, "NSHighResolutionCapable": True, "LSApplicationCategoryType": "public.app-category.graphics-design",
        "CFBundleLocalizations": ["en", "tr"], "CFBundleDevelopmentRegion": "en",
        # A project is a directory; this makes the Finder and the file dialogs show it as one file
        "UTExportedTypeDeclarations": [{
            "UTTypeIdentifier": kind, "UTTypeDescription": "FRCDesign project", "UTTypeConformsTo": ["com.apple.package"],
            "UTTypeTagSpecification": {"public.filename-extension": ["frcdesign"]},
        }],
        "CFBundleDocumentTypes": [{
            "CFBundleTypeName": "FRCDesign project", "CFBundleTypeRole": "Editor", "LSHandlerRank": "Owner", "LSItemContentTypes": [kind],
            "LSTypeIsPackage": True, "CFBundleTypeIconFile": "icon.icns",
        }],
    }


def window(guard):
    """Stops if the program has an older window than the last build of it"""
    scripts = [p.name for p in (guard.root / "app/ui/assets").glob("index-*.js")]
    program = (guard.root / "app/target/release/frcdesign").read_bytes()
    if not scripts or any(name.encode() not in program for name in scripts):
        raise SystemExit("the program has an old window; run tools/release/build.sh first")


# Middle of the two icons in the window of the disk image, in points; the arrow of the picture lies between them
PLACES = {"app": (150, 226), "Applications": (510, 226)}
LAYOUT = """
on run {volume, x1, y1, x2, y2}
  tell application "Finder"
    tell disk volume
      open
      set w to container window
      set current view of w to icon view
      set toolbar visible of w to false
      set statusbar visible of w to false
      set the bounds of w to {200, 140, 860, 588}
      set o to icon view options of w
      set arrangement of o to not arranged
      set icon size of o to 112
      set text size of o to 13
      set background picture of o to file ".background:picture.png"
      set position of item "%s.app" to {x1 as integer, y1 as integer}
      set position of item "Applications" to {x2 as integer, y2 as integer}
      update without registering applications
      delay 1
      close
    end tell
  end tell
end run
""" % NAME


def disk(stage, dmg):
    """An image whose window shows where the application goes. Without a Finder that listens it is a plain image."""
    draft = dmg.with_suffix(".draft.dmg")
    folder = stage / ".background"
    folder.mkdir()
    shutil.copy2(REPO / "tools/release/disk-image.png", folder / "picture.png")
    shutil.copy2(stage / f"{NAME}.app/Contents/Resources/icon.icns", stage / ".VolumeIcon.icns")
    text("hdiutil", "create", "-ov", "-quiet", "-volname", NAME, "-srcfolder", stage, "-fs", "HFS+", "-format", "UDRW", draft)
    mount = Path(re.search(r"(/Volumes/.*)", text("hdiutil", "attach", "-readwrite", "-noverify", "-noautoopen", draft))[1])
    try:
        subprocess.run(["SetFile", "-a", "C", str(mount)], stderr=subprocess.DEVNULL)
        places = [str(v) for place in PLACES.values() for v in place]
        done = subprocess.run(["osascript", "-e", LAYOUT, mount.name, *places], stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, universal_newlines=True, timeout=60)
        if done.returncode:
            print("the window of the image has no layout:", done.stdout.strip())
        for _ in range(20):
            if done.returncode or (mount / ".DS_Store").exists():
                break
            time.sleep(0.5)
        subprocess.run(["sync"])
    finally:
        text("hdiutil", "detach", mount)
    text("hdiutil", "convert", draft, "-ov", "-quiet", "-format", "ULFO", "-o", dmg)
    draft.unlink()


def build(guard):
    source = Path(os.environ["OCCT_SHARED"])
    out = guard.directory("release")
    app = out / f"{NAME}.app"
    guard.remove(app)
    programs, frameworks, resources = (app / "Contents" / d for d in ("MacOS", "Frameworks", "Resources"))
    licences = resources / "licences"
    for directory in (programs, frameworks, licences / "OCCT"):
        directory.mkdir(parents=True)
    geometry = programs / "frc-geometry"
    window(guard)
    shutil.copy2(guard.root / "app/target/release/frcdesign", programs / "frcdesign")
    shutil.copy2(guard.root / "core/target/release/frc-geometry", geometry)
    subprocess.run(["strip", "-x", str(geometry)], check=True, stderr=subprocess.DEVNULL)
    available = {p.name: p.resolve() for p in sorted((source / "lib").glob(f"libTK*.{SERIES}.dylib"))}
    for name in needed(geometry, available):
        shutil.copy2(available[name], frameworks / name)
    (old,) = rpaths(geometry)
    subprocess.run(["install_name_tool", "-rpath", old, RPATH, str(geometry)], check=True, stderr=subprocess.DEVNULL)
    icons = guard.temporary("icon")
    try:
        (icons / "icon.iconset").mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale, end in ((1, ""), (2, "@2x")):
                file = icons / "icon.iconset" / f"icon_{size}x{size}{end}.png"
                text("sips", "-z", size * scale, size * scale, APP / "icons/icon.png", "--out", file)
        text("iconutil", "-c", "icns", icons / "icon.iconset", "-o", resources / "icon.icns")
    finally:
        guard.remove(icons)
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info()))

    target = f"{ARCH.replace('arm64', 'aarch64')}-apple-darwin"
    packages = [
        *notices.crates(APP / "Cargo.toml", "frcdesign", target),
        *notices.crates(REPO / "Cargo.toml", "frc-geometry-worker", target),
        *notices.modules(REPO / "app/ui"),
        *notices.fonts(REPO / "data/fonts"),
    ]
    unlicensed, without_text = notices.write(packages, licences / "THIRD_PARTY.txt")
    shutil.copy2(notices.rust_library(), licences / "RUST_LIBRARY.html")
    shutil.copy2(REPO / "LICENSE", licences / "LICENSE.txt")
    for file in (source / "share/doc/opencascade").iterdir():
        shutil.copy2(file, licences / "OCCT")
    values = {"version": occt.VERSION, "series": SERIES, "sha256": occt.SHA256, "tag": "V" + occt.VERSION.replace(".", "_")}
    (licences / "OCCT/README.txt").write_text((REPO / "tools/release/occt-notice.txt").read_text().format(**values))
    # Local signature without an identity. It lets the program start; it proves nothing about its origin.
    subprocess.run(["codesign", "--force", "--deep", "--sign", "-", str(app)], check=True, stderr=subprocess.DEVNULL)

    stage = guard.temporary("image")
    dmg = image(guard)
    try:
        shutil.copytree(app, stage / app.name, symlinks=True)
        (stage / "Applications").symlink_to("/Applications")
        disk(stage, dmg)
    finally:
        (stage / "Applications").unlink()
        guard.remove(stage)
    # What an installed application loads to update itself; the names of the Finder for extended data stay out
    text("tar", "--no-xattrs", "--no-mac-metadata", "-czf", dmg.with_suffix(".app.tar.gz"), "-C", out, app.name)
    size = sum(p.stat().st_size for p in app.rglob("*") if p.is_file())
    print(json.dumps({
        "application": str(app), "application_mb": round(size / 1e6, 1), "image": str(dmg), "image_mb": round(dmg.stat().st_size / 1e6, 1),
        "sha256": hashlib.sha256(dmg.read_bytes()).hexdigest(), "occt_libraries": len(list(frameworks.iterdir())),
        "packages": len(set(p[:2] for p in packages)), "without_licence_entry": unlicensed, "without_licence_text": without_text,
    }, indent=1))
    return 0


class Check:
    def __init__(self, guard, work):
        self.guard, self.work, self.failed = guard, work, 0

    def report(self, name, ok, detail=""):
        self.failed += not ok
        print(f"{'ok    ' if ok else 'FAILED'} {name}{': ' if detail else ''}{detail}", flush=True)

    def start(self, app, name, *arguments):
        """Starts the application as the system does, and waits until its window has drawn"""
        data = self.work / f"data {name}"
        data.mkdir()
        began = time.time()
        subprocess.run(["open", "-n", "-g", "--env", f"FRC_DATA={data}", str(app), *(["--args", *map(str, arguments)] if arguments else [])],
                       check=True)
        file = data / "start.json"
        while not file.exists() and time.time() < began + 60:
            time.sleep(0.02)
        seconds = time.time() - began
        time.sleep(0.5)

        def running(program):
            # ps can write letters that are not ASCII in another way, so only the name of the work directory is compared
            lines = [line.split(None, 1) for line in text("ps", "-axo", "pid,command").splitlines()]
            return [int(line[0]) for line in lines if len(line) == 2 and self.work.name in line[1] and f"/MacOS/{program}" in line[1]]

        windows, helpers = running("frcdesign"), running("frc-geometry")
        for pid in windows:
            os.kill(pid, 15)
        time.sleep(1)
        self.report(f"{name}: one window, and no process after its end", len(windows) == 1 and not running(""), f"{len(helpers)} helpers")
        return json.loads(file.read_text()) if file.exists() else None, seconds, len(helpers)

    def all(self):
        mount = self.work / "image"
        text("hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mount, image(self.guard))
        app = self.work / "Şase test" / f"{NAME}.app"
        try:
            self.report("the image has the application and the link", (mount / app.name).is_dir() and (mount / "Applications").is_symlink())
            self.report("the window of the image has its picture and its places", (mount / ".DS_Store").is_file() and (mount / ".background/picture.png").is_file())
            shutil.copytree(mount / app.name, app, symlinks=True)
        finally:
            text("hdiutil", "detach", mount)
        contents = app / "Contents"
        self.report("signature", subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)]).returncode == 0)
        programs = [*(contents / "MacOS").iterdir(), *(contents / "Frameworks").iterdir()]
        foreign = [f"{p.name} -> {n}" for p in programs for n in linked(p) if not n.startswith(("@rpath/libTK", *SYSTEM))]
        self.report("programs load only the package and the system", not foreign, ", ".join(foreign))
        paths = {r for p in programs for r in rpaths(p)}
        self.report("one relative search path", paths == {RPATH}, ", ".join(paths))
        versions = {re.search(r"minos (\S+)", text("otool", "-l", p))[1] for p in programs}
        number = [int(n) for n in g.MACOS.split(".")]
        self.report("all programs allow the oldest macOS", all([int(n) for n in v.split(".")] <= number for v in versions),
                    ", ".join(sorted(versions)))
        private = [str(p.relative_to(app)) for p in app.rglob("*") if p.is_file()
                   and any(str(d).encode() in p.read_bytes() for d in (Path.home(), REPO))]
        self.report("no directory of the build computer in a file", not private, ", ".join(private))

        times = []
        for n in range(5):
            result, seconds, _ = self.start(app, f"empty {n}")
            times.append(round(seconds, 2))
        self.report("starts and draws the window", result is not None, json.dumps(result))
        print(f"       start to first picture, 5 times: {times} s")
        result, seconds, helpers = self.start(app, "project", REPO / "tests/fixtures/robot.frcdesign")
        good = bool(result) and result["window"]["items"] > 0 and result["window"]["picture"]["triangles"] > 100 and helpers > 0
        self.report("opens a project with the geometry process of the package", good, f"{seconds:.2f} s, {json.dumps(result)}")
        return 1 if self.failed else 0


def main(arguments):
    guard = g.Guard()
    if arguments == ["build"]:
        return build(guard)
    if arguments == ["check"]:
        work = guard.temporary("package")
        try:
            return Check(guard, work).all()
        finally:
            guard.remove(work)
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
