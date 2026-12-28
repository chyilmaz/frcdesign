#!/usr/bin/env python3
"""Builds OCCT as shared libraries in a new directory: occt.py <archive of tag V8_0_2>"""

import hashlib
import os
import platform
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


def main(archive):
    guard = g.Guard()
    final = guard.root / f"occt-{VERSION}-{platform.system().lower()}-{platform.machine().lower()}"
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
            ["ninja", "-C", str(work / "build")],
            ["cmake", "--install", str(work / "build"), "--prefix", str(work / "install")],
        ):
            if guard.run(str(name), command) != 0:
                raise g.Refused(f"{command[0]} failed")
        os.rename(work / "install", final)
        guard.log("installed", final)
    finally:
        guard.remove(work)
    return final


if __name__ == "__main__":
    try:
        print(main(sys.argv[1]))
    except g.Refused as e:
        sys.exit(f"occt: {e}")
