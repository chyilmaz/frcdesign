#!/usr/bin/env python3
"""Runs builds so that they can change only approved directories. See README.md."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MARKER = ".frcdesign-build-root"
# Oldest macOS on which native code starts
MACOS = "13.3"
# Variables that make a dependency use, and in some cases replace, an OCCT installation
OCCT_VARIABLES = ("OCCT_ROOT", "CASROOT", "OpenCASCADE_DIR", "OpenCASCADE_ROOT", "CADRUM_PREBUILT_URL", "CADRUM_SOURCE_URL")
# Output directories that tools insist on writing inside the repository
PROJECT_OUTPUT = ("node_modules", "gen")
DELETES = re.compile(r"remove_dir|remove_file|fs::rename|REMOVE_RECURSE|\brm -|rmtree|rmdir|unlink|rmSync")


class Refused(Exception):
    pass


def within(path, parent):
    """True if `path` is `parent` or below it. Compares files, so letter case and links do not matter."""
    path, parent = Path(os.path.realpath(path)), Path(os.path.realpath(parent))
    if parent == path or parent in path.parents:
        return True
    if not parent.exists():
        return False
    return any(p.exists() and os.path.samefile(p, parent) for p in (path, *path.parents))


def fingerprint(directory):
    """Hash of names, sizes, modes and times of all files below a directory"""
    h = hashlib.sha256()
    for base, dirs, files in os.walk(directory):
        dirs.sort()
        for name in sorted(files + dirs):
            p = os.path.join(base, name)
            s = os.lstat(p)
            size = s.st_size if name in files else 0
            h.update(f"{os.path.relpath(p, directory)}\0{size}\0{s.st_mode}\0{s.st_mtime_ns}\n".encode())
    return h.hexdigest() if os.path.isdir(directory) else "missing"


def patient(action, *paths):
    """Moves or deletes. On Windows a virus scanner can hold a new file for a moment, so it tries again."""
    for wait in (1, 2, 4, 8, 16) if sys.platform == "win32" else ():
        try:
            return action(*paths)
        except PermissionError:
            time.sleep(wait)
    return action(*paths)


def compiler_settings(system=sys.platform):
    """Oldest system, and neutral names for the directories of this computer, which compilers write into programs"""
    # The last match is used, so the repository comes after the home directory
    names = [(Path.home(), "/home"), (REPO, "/frcdesign")]
    if system == "win32":
        # The Microsoft compiler reads options from CL. This one is not documented; it removes the start of source paths.
        return {"CL": f'"/d1trimfile:{REPO}\\\\"', "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(f"--remap-path-prefix={a}={b}" for a, b in names)}
    clang = " ".join(f"-ffile-prefix-map='{a}={b}'" for a, b in names)
    rust = "\x1f".join(f"--remap-path-prefix={a}={b}" for a, b in names)
    settings = {"CFLAGS": clang, "CXXFLAGS": clang, "CC_SHELL_ESCAPED_FLAGS": "1", "CARGO_ENCODED_RUSTFLAGS": rust}
    return {**settings, "MACOSX_DEPLOYMENT_TARGET": MACOS} if system == "darwin" else settings


class Guard:
    def __init__(self, root=None, protected=(), environ=os.environ):
        given = Path(root or environ.get("FRCDESIGN_BUILD_ROOT") or REPO / ".build")
        self.root = Path(os.path.realpath(given))
        named = [environ[v] for v in (*OCCT_VARIABLES, "OCCT_SHARED") if os.path.isabs(environ.get(v, ""))]
        self.protected = sorted({Path(os.path.realpath(p)) for p in (*protected, *named) if os.path.isdir(p)})
        self.environ = environ
        for name, directory in (("home", Path.home()), ("repository", REPO), ("current", Path.cwd())):
            if within(directory, self.root):
                raise Refused(f"{self.root} contains the {name} directory")
        for p in self.protected:
            if within(self.root, p):
                raise Refused(f"{self.root} is inside the protected directory {p}")
        marker = self.root / MARKER
        if self.root.exists() and any(self.root.iterdir()) and not marker.is_file():
            raise Refused(f"{self.root} is not empty and was not made by this tool")
        self.root.mkdir(parents=True, exist_ok=True)
        marker.touch()

    def log(self, action, path):
        line = f"{time.strftime('%Y-%m-%dT%H:%M:%S')} {action}: {path}"
        print(f"guard: {action}: {path}", file=sys.stderr, flush=True)
        with open(self.root / "guard.log", "a", encoding="utf-8") as f:
            f.write(line + "\n")

    def check(self, path):
        """Real path of a directory that a build may change, or an error"""
        real = Path(os.path.realpath(path))
        if not within(real, self.root) or within(self.root, real):
            raise Refused(f"{path} is {real}, which is not below {self.root}")
        for p in self.protected:
            if within(real, p) or within(p, real):
                raise Refused(f"{path} is {real}, which touches the protected directory {p}")
        return real

    def directory(self, name):
        real = self.check(self.root / name)
        real.mkdir(parents=True, exist_ok=True)
        return real

    def temporary(self, name):
        real = Path(tempfile.mkdtemp(prefix=f"{name}-", dir=self.directory("tmp")))
        self.log("temporary directory", real)
        return real

    def remove(self, path):
        if os.path.islink(path):
            raise Refused(f"{path} is a link")
        real = self.check(path)
        self.log("delete", real)
        if real.exists():
            patient(shutil.rmtree, real)

    def output(self, path):
        """One of the few output directories inside the repository"""
        real = Path(os.path.realpath(path))
        if os.path.islink(path) or real.name not in PROJECT_OUTPUT or not within(real.parent, REPO):
            raise Refused(f"{path} is not an output directory of this repository")
        return real

    def run(self, name, command, write=(), network=False, cwd=None, environ=None):
        target, temporary = self.directory(f"{name}/target"), self.temporary(Path(name).name)
        allowed = [self.directory(name), temporary, *(self.output(p) for p in write)]
        env = {k: v for k, v in self.environ.items() if k not in OCCT_VARIABLES}
        env.update(compiler_settings())
        env.update({k: str(temporary) for k in ("TMPDIR", "TMP", "TEMP")}, CARGO_TARGET_DIR=str(target), **(environ or {}))
        for p in allowed:
            self.log("can write", p)
        for p in self.protected:
            self.log("protected", p)
        before = {p: fingerprint(p) for p in self.protected}
        if sys.platform == "darwin":
            command = ["/usr/bin/sandbox-exec", "-p", self.profile(allowed, network), *command]
        else:
            self.log("note", "this system does not block writes; protected directories are compared after the build")
        try:
            status = subprocess.run(command, env=env, cwd=cwd).returncode
        finally:
            self.remove(temporary)
        changed = [str(p) for p in self.protected if fingerprint(p) != before[p]]
        if changed:
            raise Refused(f"the build changed protected directories: {', '.join(changed)}")
        return status

    def profile(self, allowed, network):
        def rules(paths):
            return " ".join(f"(subpath {json.dumps(str(p), ensure_ascii=False)})" for p in paths)

        lines = ["(version 1)", "(allow default)", "(deny file-write*)", f"(allow file-write* {rules(allowed)})"]
        lines.append('(allow file-write* (regex #"^/dev/(null|zero|tty|dtracehelper|fd/.*)$"))')
        if self.protected:
            lines.append(f"(deny file-write* {rules(self.protected)})")
        if not network:
            lines.append("(deny network*)")
        return "\n".join(lines)


def audit(manifest, reviewed_file=Path(__file__).with_name("reviewed-build-scripts.json")):
    """Build scripts of all Rust dependencies that delete something and were not reviewed"""
    reviewed = json.loads(reviewed_file.read_text())
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--manifest-path", str(manifest)]
    packages = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)["packages"]
    scripts, open_items = 0, []
    for p in packages:
        for t in (t for t in p["targets"] if "custom-build" in t["kind"]):
            scripts += 1
            main = Path(t["src_path"])
            own_directory = main.parent != Path(p["manifest_path"]).parent
            files = [main, *sorted((main.parent if own_directory else main.parent / "build").glob("**/*.rs"))]
            data = b"".join(f.read_bytes() for f in dict.fromkeys(files))
            if not DELETES.search(data.decode("utf-8", "replace")):
                continue
            name, digest = f"{p['name']} {p['version']}", hashlib.sha256(data).hexdigest()
            if reviewed.get(name, {}).get("sha256") != digest:
                open_items.append(f"{name} {digest}")
    return scripts, open_items


def main(arguments):
    split = arguments.index("--") if "--" in arguments else len(arguments)
    arguments, command = arguments[:split], arguments[split + 1:]
    parser = argparse.ArgumentParser(description=__doc__, epilog="run: put the build command after --")
    parser.add_argument("--root", help="approved build directory; default: FRCDESIGN_BUILD_ROOT or <repository>/.build")
    sub = parser.add_subparsers(dest="action", required=True)
    run = sub.add_parser("run", help="run a build command")
    run.add_argument("name", help="directory for this build below the root")
    run.add_argument("--write", action="append", default=[], help=f"output directory in the repository: {PROJECT_OUTPUT}")
    run.add_argument("--protect", action="append", default=[], help="directory that must not change")
    run.add_argument("--network", action="store_true")
    clean = sub.add_parser("clean", help="delete the directory of one build")
    clean.add_argument("name")
    check = sub.add_parser("audit", help="list build scripts of dependencies that delete and were not reviewed")
    check.add_argument("manifest")
    a = parser.parse_args(arguments)
    if (a.action == "run") != bool(command):
        parser.error("`run`, and only `run`, needs a command after --")
    try:
        if a.action == "audit":
            scripts, open_items = audit(a.manifest)
            print(f"{scripts} build scripts, {len(open_items)} to review")
            print("\n".join(open_items))
            return 1 if open_items else 0
        guard = Guard(a.root, getattr(a, "protect", ()))
        if a.action == "clean":
            guard.remove(guard.root / a.name)
            return 0
        return guard.run(a.name, command, a.write, a.network)
    except Refused as e:
        print(f"guard: refused: {e}", file=sys.stderr)
        return 3


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
