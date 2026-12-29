#!/usr/bin/env python3
"""Collects the licence texts of the software in a program. Used by package scripts."""

import json
import os
import re
import subprocess
from pathlib import Path

TEXTS = re.compile(r"(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)


def texts(directory):
    """Licence files at the top of a package, and in a directory with such a name"""
    found = []
    for p in sorted(Path(directory).iterdir()):
        if TEXTS.match(p.name) and p.suffix not in (".rs", ".html"):
            found += [p] if p.is_file() else [q for q in sorted(p.rglob("*")) if q.is_file()]
    return [p.read_text(encoding="utf-8", errors="replace").strip() for p in found]


def crates(manifest, package, target):
    """Rust packages that are linked into `package`: name, version, licence, address, texts"""
    common = ["--locked", "--offline", "--manifest-path", str(manifest)]
    tree = ["cargo", "tree", *common, "-p", package, "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none",
            "--format", "{p}"]
    output = subprocess.run(tree, check=True, stdout=subprocess.PIPE, universal_newlines=True).stdout
    linked = {tuple(line.split()[:2]) for line in output.splitlines() if line}
    metadata = subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", target, *common], check=True, stdout=subprocess.PIPE).stdout
    for p in json.loads(metadata)["packages"]:
        if (p["name"], "v" + p["version"]) in linked and p["source"]:
            address = f"https://crates.io/crates/{p['name']}/{p['version']}"
            yield p["name"], p["version"], p["license"], address, texts(Path(p["manifest_path"]).parent)


def modules(directory):
    """npm packages that are not only for development"""
    lock = json.loads((Path(directory) / "package-lock.json").read_text(encoding="utf-8"))
    for place, p in lock["packages"].items():
        if place and not p.get("dev") and not p.get("optional"):
            name = place.split("node_modules/")[-1]
            address = f"https://www.npmjs.com/package/{name}/v/{p['version']}"
            yield name, p["version"], p.get("license"), address, texts(Path(directory) / place)


def fonts(directory):
    """Fonts whose outlines are in the program: each has its licence as <name>-OFL.txt"""
    for path in sorted(Path(directory).glob("*-OFL.txt")):
        name = path.name.removesuffix("-OFL.txt")
        yield f"{name} (outlines)", "1", "OFL-1.1", f"https://github.com/jpt/{name.lower()}", [path.read_text(encoding="utf-8")]


def write(packages, file):
    """One file with each text once. Returns the packages without a licence entry and those without a licence text."""
    packages = sorted(set((*p[:4], tuple(p[4])) for p in packages))
    users = {}
    for name, version, _, _, found in packages:
        for text in found:
            users.setdefault(text, []).append(f"{name} {version}")
    lines = ["Third-party software in this program", ""]
    lines += [f"{name} {version}: {licence}, {address}" for name, version, licence, address, _ in packages]
    for text, names in users.items():
        lines += ["", "-" * 100, "Used by: " + ", ".join(names), "", text]
    Path(file).write_text("\n".join(lines) + "\n", encoding="utf-8")
    return [p[0] for p in packages if not p[2]], [f"{p[0]} {p[1]}: {p[2]}" for p in packages if not p[4]]


def rust_library():
    """Texts of the Rust standard library, which is in every Rust program"""
    root = subprocess.run(["rustc", "--print", "sysroot"], check=True, stdout=subprocess.PIPE, universal_newlines=True).stdout
    return Path(os.path.join(root.strip(), "share/doc/rust/COPYRIGHT-library.html"))
