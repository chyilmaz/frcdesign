#!/usr/bin/env python3
"""Builds OCCT as shared libraries in a new directory: occt.py <archive of tag V8_0_2>"""

import hashlib
import os
import platform
import re
import subprocess
import sys
import tarfile

import guard as g

VERSION = "8.0.2"
SHA256 = "4b3ecaa559cd4f772a8a763668ca692bf79a36b05c41e8871139eb8d4625de9c"
OFF = """BUILD_MODULE_FoundationClasses BUILD_MODULE_ModelingData BUILD_MODULE_ModelingAlgorithms BUILD_MODULE_ApplicationFramework
BUILD_MODULE_DataExchange BUILD_MODULE_Visualization BUILD_MODULE_Draw BUILD_MODULE_DETools USE_FREETYPE USE_TK USE_TCL USE_OPENGL
USE_GLES2 USE_XLIB BUILD_DOC_Overview BUILD_SAMPLES_QT BUILD_GTEST""".split()
OPTIONS = {
    "CMAKE_BUILD_TYPE": "Release",
    "BUILD_LIBRARY_TYPE": "Shared",
    "INSTALL_DIR_LAYOUT": "Unix",
    "BUILD_ADDITIONAL_TOOLKITS": "TKDESTEP;TKFillet;TKBO;TKMesh;TKPrim;TKShHealing;TKOffset",
    **{name: "OFF" for name in OFF},
}
# Files from others with their own notice, which must go with the libraries
THIRD_PARTY = """FoundationClasses/TKernel/Standard/Standard_Strtod.cxx FoundationClasses/TKernel/FlexLexer/FlexLexer.h
ModelingAlgorithms/TKMesh/BRepMesh/delabella.pxx DataExchange/TKDESTEP/StepFile/step.tab.cxx""".split()


def first_comments(text):
    """All comments before the first line of code"""
    return re.match(r"(?:\s+|/\*.*?\*/|//[^\n]*\n)*", text, re.DOTALL)[0].strip()


def main(archive):
    guard = g.Guard()
    system = f"macos{g.MACOS}" if sys.platform == "darwin" else platform.system().lower()
    final = guard.root / f"occt-{VERSION}-{system}-{platform.machine().lower()}"
    if final.exists():
        raise g.Refused(f"{final} exists; an installation is never replaced")
    with open(archive, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    if digest != SHA256:
        raise g.Refused(f"{archive} has the wrong checksum {digest}")
    # A new directory for each build: old files cannot get into the result
    work = guard.temporary("occt")
    name = work.relative_to(guard.root)
    try:
        with tarfile.open(archive) as tar:
            tar.extractall(work / "source", **({"filter": "data"} if hasattr(tarfile, "data_filter") else {}))
        (source,) = (work / "source").iterdir()
        options = [f"-D{k}={v}" for k, v in OPTIONS.items()] + [f"-DCMAKE_INSTALL_PREFIX={final}"]
        for command in (
            ["cmake", "-G", "Ninja", "-S", str(source), "-B", str(work / "build"), *options],
            # Obeys CMAKE_BUILD_PARALLEL_LEVEL, the limit of parallel jobs
            ["cmake", "--build", str(work / "build")],
            ["cmake", "--install", str(work / "build"), "--prefix", str(work / "install")],
        ):
            if guard.run(str(name), command) != 0:
                raise g.Refused(f"{command[0]} failed")
        notices = [f"{name}\n\n{first_comments((source / 'src' / name).read_text(encoding='utf-8'))}\n" for name in THIRD_PARTY]
        (work / "install/share/doc/opencascade/THIRD_PARTY.txt").write_text("\n\n".join(notices), encoding="utf-8")
        g.patient(os.rename, work / "install", final)
        if sys.platform == "win32":
            # Windows moves the rights of the private temporary directory too: other users could not load the libraries
            subprocess.run(["icacls", str(final), "/reset", "/T", "/Q"], check=True, stdout=subprocess.DEVNULL)
        guard.log("installed", final)
    finally:
        guard.remove(work)
    return final


if __name__ == "__main__":
    try:
        print(main(sys.argv[1]))
    except g.Refused as e:
        sys.exit(f"occt: {e}")
