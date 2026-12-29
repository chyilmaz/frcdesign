"""Path safety of the build tools: python3 -m unittest discover -s tools/build"""

import contextlib
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import guard as g  # noqa: E402
import notices  # noqa: E402
import occt  # noqa: E402

# The operation that replaced an OCCT installation: delete the directory in OCCT_ROOT, then put an own one there
REPLACE = """
import os, shutil, sys
root = os.environ.get("OCCT_ROOT") or (sys.argv[1] if len(sys.argv) > 1 else None)
if root:
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root, exist_ok=True)
    open(os.path.join(root, "replaced"), "w").close()
"""
BUILD_RS = """
fn main() {
    println!("cargo:rerun-if-env-changed=OCCT_ROOT");
    for name in ["OCCT_ROOT", "FORCED_ROOT"] {
        if let Ok(root) = std::env::var(name) {
            let _ = std::fs::remove_dir_all(&root);
            let _ = std::fs::create_dir_all(&root);
        }
    }
}
"""


class Case(unittest.TestCase):
    def setUp(self):
        self.base = Path(os.path.realpath(tempfile.mkdtemp(prefix="guard-test-")))
        self.addCleanup(shutil.rmtree, self.base)
        self.occt = self.base / "my-occt"
        (self.occt / "lib").mkdir(parents=True)
        (self.occt / "lib" / "libTKernel.txt").write_text("custom build")
        self.root = self.base / "build"

    def guard(self, **variables):
        env = {**{k: v for k, v in os.environ.items() if k not in (*g.OCCT_VARIABLES, "OCCT_SHARED")}, **variables}
        return g.Guard(self.root, environ=env)

    def assert_kept(self):
        self.assertEqual([str(p.relative_to(self.occt)) for p in sorted(self.occt.rglob("*"))], ["lib", "lib/libTKernel.txt"])
        self.assertEqual((self.occt / "lib" / "libTKernel.txt").read_text(), "custom build")


class Root(Case):
    def refused(self, root, **variables):
        with self.assertRaises(g.Refused):
            g.Guard(root, environ={**os.environ, **variables})

    def test_wide_directories(self):
        for root in ("/", Path.home(), Path.home().parent, g.REPO, g.REPO.parent):
            self.refused(root)

    def test_link_to_home(self):
        (self.base / "link").symlink_to(Path.home())
        self.refused(self.base / "link")

    def test_foreign_directory(self):
        self.refused(self.occt)
        self.assert_kept()

    def test_inside_occt(self):
        self.refused(self.occt / "build", OCCT_ROOT=str(self.occt))
        self.assert_kept()

    def test_own_directory_again(self):
        self.guard()
        self.guard()


class Remove(Case):
    def test_inside(self):
        guard = self.guard()
        work = guard.directory("work/deep")
        guard.remove(work.parent)
        self.assertFalse(work.parent.exists())
        self.assertIn(f"delete: {work.parent}", (self.root / "guard.log").read_text())

    def test_refused_paths(self):
        guard = self.guard()
        (self.root / "link").symlink_to(self.occt)
        (self.root / "up").symlink_to(self.base)
        paths = [self.occt, self.root, self.base, self.root / ".." / "my-occt", self.root / "link", self.root / "link" / "lib"]
        for path in [*paths, self.root / "up" / "my-occt", f"{self.root}-other", "", "."]:
            with self.subTest(str(path)), self.assertRaises(g.Refused):
                guard.remove(path)
        self.assert_kept()

    def test_link_below_a_deleted_directory(self):
        guard = self.guard()
        (guard.directory("work") / "occt").symlink_to(self.occt)
        guard.remove(self.root / "work")
        self.assert_kept()

    def test_occt_inside_the_build_directory(self):
        self.guard()
        self.occt = shutil.move(str(self.occt), str(self.root / "occt")) and self.root / "occt"
        guard = self.guard(OCCT_SHARED=str(self.occt))
        for path in (self.occt, self.occt / "lib"):
            with self.assertRaises(g.Refused):
                guard.remove(path)
        self.assert_kept()

    def test_letter_case(self):
        other = self.base / "MY-OCCT"
        if not other.exists():
            self.skipTest("the file system separates upper and lower case")
        with self.assertRaises(g.Refused):
            g.Guard(other / "build", protected=[self.occt])


class Run(Case):
    def test_control_without_guard(self):
        """The test operation is really destructive"""
        subprocess.run([sys.executable, "-c", REPLACE], env={**os.environ, "OCCT_ROOT": str(self.occt)}, check=True)
        self.assertTrue((self.occt / "replaced").exists())
        self.assertFalse((self.occt / "lib").exists())

    def test_variable_is_removed(self):
        for name in g.OCCT_VARIABLES:
            guard = self.guard(**{name: str(self.occt)})
            show = "import os, sys; sys.exit(any(v in os.environ for v in %r))" % (g.OCCT_VARIABLES,)
            self.assertEqual(guard.run("work", [sys.executable, "-c", show]), 0)
            self.assertEqual(guard.run("work", [sys.executable, "-c", REPLACE]), 0)
            self.assert_kept()

    def test_direct_path(self):
        guard = self.guard(OCCT_SHARED=str(self.occt))
        command = [sys.executable, "-c", REPLACE, str(self.occt)]
        if sys.platform == "darwin":
            self.assertNotEqual(guard.run("work", command), 0)
            self.assert_kept()
        else:
            with self.assertRaises(g.Refused):
                guard.run("work", command)

    @unittest.skipUnless(sys.platform == "darwin", "writes are blocked on macOS only")
    def test_unknown_directory_is_blocked(self):
        """Also a directory that nobody declared is safe"""
        self.assertNotEqual(self.guard().run("work", [sys.executable, "-c", REPLACE, str(self.occt)]), 0)
        self.assert_kept()

    @unittest.skipUnless(sys.platform == "darwin", "the network is blocked on macOS only")
    def test_network(self):
        connect = "import socket; socket.create_connection(('127.0.0.1', 9), 2)"
        r = "import sys\ntry:\n  %s\nexcept PermissionError: sys.exit(7)" % connect
        self.assertEqual(self.guard().run("work", [sys.executable, "-c", r]), 7)

    def test_temporary_directory(self):
        guard = self.guard()
        write = "import os, tempfile, sys; p = tempfile.mkdtemp(); sys.exit(not os.path.realpath(p).startswith(sys.argv[1]))"
        self.assertEqual(guard.run("work", [sys.executable, "-c", write, str(self.root / "tmp")]), 0)
        self.assertEqual(list((self.root / "tmp").iterdir()), [])

    def test_directories_are_logged(self):
        self.guard(OCCT_SHARED=str(self.occt)).run("work", [sys.executable, "-c", ""])
        log = (self.root / "guard.log").read_text()
        for text in (f"can write: {self.root / 'work'}", f"can write: {self.root / 'tmp'}", f"protected: {self.occt}"):
            self.assertIn(text, log)

    def test_output_in_the_repository(self):
        guard = self.guard()
        for path in (g.REPO, g.REPO / "docs", self.base / "node_modules", g.REPO / ".." / "node_modules"):
            with self.subTest(str(path)), self.assertRaises(g.Refused):
                guard.output(path)
        self.assertEqual(guard.output(g.REPO / "a" / "node_modules"), g.REPO / "a" / "node_modules")

    def test_command_line(self):
        """Options before and after the name; the options of the command stay with the command"""
        command = [sys.executable, "-c", "import sys; sys.exit(sys.argv[1:] != ['--write', '--', 'x'])", "--write", "--", "x"]
        for options in (["--protect", str(self.occt), "work"], ["work", "--protect", str(self.occt), "--network"]):
            self.assertEqual(g.main(["--root", str(self.root), "run", *options, "--", *command]), 0)
        self.assertIn(f"protected: {self.occt}", (self.root / "guard.log").read_text())
        for wrong in (["run", "work"], ["clean", "work", "--", "x"]):
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                g.main(["--root", str(self.root), *wrong])

    @unittest.skipUnless(shutil.which("cargo"), "cargo is missing")
    def test_cargo_build_script(self):
        crate = self.base / "crate"
        (crate / "src").mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "replace"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n')
        (crate / "src" / "lib.rs").write_text("")
        (crate / "build.rs").write_text(BUILD_RS)
        command = ["cargo", "build", "--offline", "--quiet"]
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=crate, check=True)
        self.assertEqual(self.guard(OCCT_ROOT=str(self.occt)).run("cargo", command, cwd=crate), 0)
        self.assert_kept()
        guard = self.guard(OCCT_SHARED=str(self.occt))
        if sys.platform == "darwin":
            guard.run("cargo", command, cwd=crate, environ={"FORCED_ROOT": str(self.occt)})
            self.assert_kept()
        else:
            with self.assertRaises(g.Refused):
                guard.run("cargo", command, cwd=crate, environ={"FORCED_ROOT": str(self.occt)})

    @unittest.skipUnless(os.environ.get("FRCDESIGN_TEST_CADRUM"), "set FRCDESIGN_TEST_CADRUM=1; downloads 40 MB")
    def test_real_cadrum_build(self):
        """The build script that caused the finding, with a custom installation in OCCT_ROOT"""
        command = ["cargo", "build", "--locked", "--quiet", "-p", "with-cadrum"]
        crate = g.REPO / "prototypes" / "occt-binding"
        self.assertEqual(self.guard(OCCT_ROOT=str(self.occt)).run("cadrum", command, network=True, cwd=crate), 0)
        self.assert_kept()
        if sys.platform == "darwin":
            forced = {"OCCT_ROOT": str(self.occt)}
            guard = self.guard(OCCT_SHARED=str(self.occt))
            self.assertNotEqual(guard.run("cadrum-forced", command, network=True, cwd=crate, environ=forced), 0)
            self.assert_kept()


class Notices(Case):
    def test_first_comments(self):
        text = "/* MIT\n * a\n */\n\n// more\n#include <x>\n/* no notice */\n"
        self.assertEqual(occt.first_comments(text), "/* MIT\n * a\n */\n\n// more")

    def test_file(self):
        """Each text once; packages without a licence or a text are reported"""
        file = self.base / "notices.txt"
        packages = [("a", "1", "MIT", "https://a", ["text"]), ("b", "2", None, "https://b", ["text"]), ("c", "3", "MIT", "https://c", [])]
        self.assertEqual(notices.write([*packages, packages[0]], file), (["b"], ["c 3: MIT"]))
        self.assertIn("Used by: a 1, b 2\n\ntext\n", file.read_text())
        self.assertEqual(file.read_text().count("text"), 1)

    def test_fonts(self):
        """The text maker has the outlines of a font, so its licence goes with the program"""
        [(name, _, licence, _, [text])] = notices.fonts(g.REPO / "data/fonts")
        self.assertEqual((name, licence), ("Barlow (outlines)", "OFL-1.1"))
        self.assertIn("SIL OPEN FONT LICENSE Version 1.1", text)


class Repository(unittest.TestCase):
    def test_only_the_guard_deletes(self):
        """Scripts of this repository use the guard for every deletion"""
        own = {"guard.py", "test_guard.py"}
        found = []
        for pattern in ("*.sh", "*.py", "build.rs", "*.mjs", "*.command", "*.ps1", "*.cmake", "package.json"):
            for path in g.REPO.rglob(pattern):
                skip = {"node_modules", "target", ".build", "out"} & set(path.relative_to(g.REPO).parts)
                if path.name not in own and not skip and re.search(g.DELETES, path.read_text(encoding="utf-8")):
                    found.append(str(path.relative_to(g.REPO)))
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
