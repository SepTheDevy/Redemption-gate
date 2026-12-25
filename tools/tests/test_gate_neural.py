"""Synthetic friend-launcher checks. No game installation or texture pack required."""

import hashlib
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZIP_DEFLATED, ZipFile

from tools.gate_setup import neural


KEYS = ("3d/materials/a.tga", "materials/prague/b.tga")


def image(side):
    return struct.pack("<BBB9xHHBB", 0, 0, 2, side, side, 24, 0) + b"RGB" * side**2


class NeuralSetupTests(unittest.TestCase):
    def setUp(self):
        names = hashlib.sha256("\n".join(KEYS).encode()).hexdigest()
        self.enterContext(patch.multiple(neural, COUNT=len(KEYS), _NAMES=names))
        tmp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.game, self.data = tmp / "Original game", tmp / "Private"
        self.game.mkdir()
        self.data.mkdir()
        self.pack = self.game / "Neural Redemption.zip"
        with ZipFile(self.data / "Textures.nob", "w") as archive:
            for name in KEYS:
                archive.writestr(name.upper(), image(1))

    def zipped(self, *extra):
        with ZipFile(self.pack, "w", compression=ZIP_DEFLATED) as archive:
            for name in KEYS:
                archive.writestr("Wrapper/" + name.upper(), image(2))
            for name in extra:
                archive.writestr(name, b"unrelated")

    def unpacked(self, count=2):
        root = self.game / "HD"
        for name in KEYS[:count]:
            file = root / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(image(2))
        return root

    def test_bare_and_partial_are_not_auto_installed(self):
        self.assertIsNone(neural.discover(self.game))
        source = self.unpacked(1)
        self.assertIsNone(neural.discover(self.game))
        with self.assertRaisesRegex(ValueError, "complete"):
            neural.discover(self.game, source)

    def test_wrapped_zip_installs_only_tgas(self):
        self.zipped("masquerade.ini", "README.txt", "unwanted.exe")
        self.assertEqual(neural.discover(self.game), self.pack)
        self.assertEqual(neural.install(self.pack, self.data, lambda _: None), 2)
        out = self.data / "HD"
        self.assertEqual(sorted(f.relative_to(out).as_posix() for f in out.rglob("*") if f.is_file()), list(KEYS))
        self.assertTrue(all((out / k).read_bytes() == image(2) for k in KEYS))
        with self.assertRaisesRegex(ValueError, "empty"):
            neural.install(self.pack, self.data)

    def test_ambiguity_can_be_resolved_by_selecting_a_folder(self):
        source = self.unpacked()
        self.zipped()
        with self.assertRaisesRegex(ValueError, "Multiple"):
            neural.discover(self.game)
        self.assertEqual(neural.discover(self.game, source), source)
        dest = self.data / "staging"
        dest.mkdir()
        self.assertEqual(neural.install(source, self.data, lambda _: None, destination=dest), 2)
        self.assertFalse((self.data / "HD").exists())

    def test_bad_scale_leaves_no_partial_install(self):
        source = self.unpacked()
        (source / KEYS[1]).write_bytes(image(3))
        with self.assertRaisesRegex(ValueError, "scale"):
            neural.install(source, self.data, lambda _: None)
        self.assertEqual(list(self.data.iterdir()), [self.data / "Textures.nob"])

    def test_unsafe_or_duplicate_zip_member(self):
        for name in ("../../materials/prague/b.tga", "3D/Materials/a.TGA"):
            with self.subTest(name=name):
                self.zipped(name)
                with self.assertRaises(ValueError):
                    neural.discover(self.game, self.pack)


if __name__ == "__main__":
    unittest.main()
