"""Launcher packaging and updater checks without a game, SDK download or network."""
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from zipfile import ZipFile

from tools.gate_setup import desktop


class GateDesktopTests(unittest.TestCase):
    def test_art_and_scripts_are_local(self):
        files = dict(desktop.site_files(desktop.SITE))
        self.assertTrue(set(desktop.REQUIRED).issubset(files))
        self.assertTrue(any(name.startswith("fight/") and name.endswith(".mp4") for name in files))
        self.assertTrue(all(name in files for name in ("js/world.js", "js/road.js", "js/play.js")))
        page = desktop.front_page(files["index.html"], "1.2.0").decode()
        self.assertIn("script-src 'self' 'sha256-", page)
        self.assertNotIn("script-src 'self' 'unsafe-inline'", page)
        self.assertNotIn("onerror=", page)
        self.assertLess(page.index('src="launcher.js"'), page.index('src="js/app.js'))
        for name in desktop.PREVIEWS:
            self.assertIn(f'src="media/{name}"', page)
            self.assertIn(f"media/{name}", files)

    def test_website_allowlist(self):
        site = Path(self.enterContext(tempfile.TemporaryDirectory()))
        allowed = set(desktop.REQUIRED) | {"media/shot-test.jpg"} | {f"media/{name}" for name in desktop.PREVIEWS}
        refused = {"art/secret.ini", "saves/save.json", "js/notes.txt", "media/profile.jpg", "secret.js"}
        for path in allowed | refused:
            (site / path).parent.mkdir(parents=True, exist_ok=True)
            (site / path).touch()
        self.assertEqual(set(dict(desktop.site_files(site))), allowed)
        (site / "js/.draft.js").touch()
        with self.assertRaises(ValueError):
            dict(desktop.site_files(site))

    def test_shared_roadmap_and_preview(self):
        files = dict(desktop.site_files(desktop.SITE))
        page = files["index.html"].decode()
        roadmap = files["roadmap.js"].decode()
        public = re.search(r'\bversion: "([\d.]+)"', roadmap)[1]
        self.assertEqual(set(re.findall(r'data-version>([\d.]+)<', page)), {public})
        self.assertIn('href="#roadmap/preview"', page)
        gallery = page.split('class="preview-plates"', 1)[1].split('</div>', 1)[0]
        self.assertCountEqual(re.findall(r'<img src="media/([^"]+)"', gallery), desktop.PREVIEWS)
        versions = re.findall(r'((?:css|js)/[\w-]+\.(?:css|js)|roadmap\.js)\?v=(\w+)', page)
        self.assertIn("roadmap.js", dict(versions))
        for path, version in versions:
            data = files[path].replace(b"\r\n", b"\n")
            self.assertEqual(hashlib.sha256(data).hexdigest()[:8], version, path)

    def test_launcher_version_labels_leave_the_screenshot_gallery_intact(self):
        # The launcher replaces the text of every [data-edition] on startup.
        # A figure with that attribute would lose its image and caption.
        page = desktop.front_page((desktop.SITE / "index.html").read_bytes(), "1.4.0")
        gallery = page.decode().split('class="preview-plates"', 1)[1].split('</div>', 1)[0]
        self.assertNotIn("data-edition", gallery)
        versions = re.findall(r'<figure [^>]*data-shot-version="([0-9.]+)"', gallery)
        expected = [Path(name).stem.rsplit("-", 1)[-1] for name in desktop.PREVIEWS]
        self.assertCountEqual(versions, expected)

    def test_offline_bindings(self):
        guide = (desktop.DOCS / "CONTROLS.md").read_text(encoding="utf-8")
        rows = desktop.controls(guide)
        self.assertTrue(any(action == "Help" and key == "F12" for _, action, key, _ in rows))
        self.assertTrue(any(row[1] == "Right-click an item" and row[-1] is None for row in rows))
        with self.assertRaises(ValueError):
            desktop.controls("## A missing guide")

    def test_changelog_is_text(self):
        sample = "## 2.0.0 · Today\n\n### <b>Title</b>\n\nA & B\n\n- **Gear** <img src=x>"
        (article,) = desktop.changelog(sample)
        self.assertIn('data-release-number="2.0.0"', article)
        self.assertIn("&lt;b&gt;Title", article)
        self.assertIn("A &amp; B", article)
        self.assertNotIn("<img", article)
        with self.assertRaises(ValueError):
            list(desktop.changelog(sample.replace("- **Gear**", "Missing label")))

    def test_desktop_manifest(self):
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        with ZipFile(work / "sample.nupkg", "w") as archive:
            for name in desktop.MANAGED:
                archive.writestr("lib/net462/" + name, b"binding")
            archive.writestr("runtimes/win-x64/native/WebView2Loader.dll", b"loader")
            for name in ("NOTICE.txt", "LICENSE.txt"):
                archive.writestr(name, b"notice")
        digest = desktop.bundle(work, "1.2.0", lambda *_: work / "sample.nupkg")
        index = (work / "front.txt").read_bytes()
        self.assertEqual(hashlib.sha256(index).hexdigest(), digest)
        with ZipFile(work / "front.zip") as archive:
            entries = index.decode().splitlines()
            self.assertEqual(len(archive.namelist()), len(entries))
            for line in entries:
                sha, name = line.split("  ", 1)
                self.assertEqual(hashlib.sha256(archive.read(name)).hexdigest(), sha)
            self.assertIn("site/controls.js", archive.namelist())
            self.assertIn("sdk/LICENSE.txt", archive.namelist())

    @unittest.skipUnless(os.name == "nt", "uses the Windows .NET Framework compiler")
    def test_updater(self):
        work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        csc = Path(os.environ["SystemRoot"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
        with ZipFile(work / "payload.zip", "w") as archive:
            archive.writestr("RedemptionGate.exe", b"new engine")
            archive.writestr("../never", b"do not unpack")
        refs = ["System.IO.Compression", "System.Web.Extensions", "System.Windows.Forms",
                "System.Net.Http", "System.Drawing"]
        subprocess.run([
            csc, "/nologo", "/target:exe", "/main:GateTests", "/platform:x64",
            "/codepage:65001", "/out:check.exe", "/resource:payload.zip,Gate.Payload",
            *["/r:" + ref + ".dll" for ref in refs],
            *[desktop.HERE / name for name in ("launcher.cs", "play.cs", "finder.cs", "updates.cs")],
            Path(__file__).with_name("gate_launcher_tests.cs").resolve(),
        ], check=True, cwd=work)
        subprocess.run([work / "check.exe"], check=True, cwd=work, timeout=30)
        self.assertEqual((work / "check.exe").read_bytes(), (work / "check.exe.gate-previous").read_bytes())
        self.assertFalse((work / "never").exists())


if __name__ == "__main__":
    unittest.main()
