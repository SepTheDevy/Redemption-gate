"""Private conversion checks using only synthetic files."""

import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

from tools.gate_setup import data


class GameDataTests(unittest.TestCase):
    def setUp(self):
        tmp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.source = tmp / "Original game"
        self.cache = tmp / "Privé" / "Data"
        self.ffmpeg = tmp / "fake.exe"
        self.ffmpeg.write_bytes(b"fixture")
        for folder in data.MEDIA_FOLDERS:
            (self.source / folder).mkdir(parents=True)
        for name, marker in data.ARCHIVES.items():
            with ZipFile(self.source / name, "w") as archive:
                archive.writestr(marker, b"fixture")
        self.movie = self.source / "Video/intro.bik"
        self.movie.write_bytes(b"BIKi" + struct.pack("<I", 1) + b"x")
        self.dialogue = self.source / "Sounds/Dialog"
        (self.dialogue / "Voice.mp3").write_bytes(b"audio")
        self.tracks = [("Dialog", ["Voice"])]
        self.enterContext(patch.object(data.media, "FILMS", {"intro": ("Scene", "Track", 1)}))
        self.enterContext(patch.object(data.media, "voices", return_value=["Voice"]))
        self.enterContext(patch.object(data.media, "tracks", return_value=self.tracks))

    def test_isolated_cache(self):
        (self.source / "Player.sav").write_bytes(b"private")
        (self.dialogue / "Extra.mp3").write_bytes(b"unrelated")

        def fake_decode(root, cache, ffmpeg, film):
            (cache / "Video/Scene.rgv").write_bytes(b"RGV1" + struct.pack("<III", 640, 346, 15))

        messages = []
        with patch.object(data, "_decode", fake_decode):
            data.prepare(self.source, self.cache, self.ffmpeg, messages.append)
        self.assertTrue(messages and all(len(m.splitlines()) == 1 for m in messages))
        self.assertFalse((self.cache / "Player.sav").exists())
        self.assertFalse((self.cache / "Sounds/Dialog/Extra.mp3").exists())
        self.ffmpeg.unlink()
        self.source.rename(self.source.with_name("Moved"))
        data.validate_prepared(self.cache)
        (self.cache / "Sounds/Dialog/Voice.mp3").write_bytes(b"shorter")
        with self.assertRaises(ValueError):
            data.validate_prepared(self.cache)

    def test_refresh_copies_only_new_sounds(self):
        def fake_decode(root, cache, ffmpeg, film):
            (cache / "Video/Scene.rgv").write_bytes(b"RGV1" + struct.pack("<III", 640, 346, 15))

        with patch.object(data, "_decode", fake_decode):
            data.prepare(self.source, self.cache, self.ffmpeg, lambda _: None)
        voice = self.cache / "Sounds/Dialog/Voice.mp3"
        before = voice.stat().st_mtime_ns
        for name in ("Restored.mp3", "Restored.nlp", "Shout_0_0_12.mp3", "Unused_0_0_13.mp3"):
            (self.dialogue / name).write_bytes(b"restored")
        with ZipFile(self.source / "Codex.nob", "a") as archive:
            archive.writestr("Greeting.class", b"\x01\x00\x0cShout_0_0_12\x01\x00\x0dNobody_0_0_14")
        self.tracks[0][1].append("Restored")
        messages = []
        data.refresh(self.source, self.cache, messages.append)
        found = {p.name for p in (self.cache / "Sounds/Dialog").iterdir()}
        self.assertEqual(found, {"Voice.mp3", "Restored.mp3", "Restored.nlp", "Shout_0_0_12.mp3"})
        self.assertEqual(voice.stat().st_mtime_ns, before)
        self.assertEqual(len(messages), 1)
        self.assertFalse(list(self.cache.parent.glob("sounds-*")))
        data.validate_prepared(self.cache)
        data.refresh(self.source, self.cache, messages.append)
        self.assertEqual(len(messages), 1)
        voice.write_bytes(b"damaged")
        with self.assertRaises(ValueError):
            data.refresh(self.source, self.cache, messages.append)

    def test_rejects_bad_original_media(self):
        self.movie.write_bytes(b"BIKi" + struct.pack("<I", 100))
        with self.assertRaisesRegex(ValueError, "intro.bik"):
            data.validate_source(self.source)
        (self.source / "Levels.nob").write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "Levels.nob"):
            data.validate_source(self.source)

    def test_protects_existing_data_and_original(self):
        self.cache.mkdir(parents=True)
        with self.assertRaises(FileExistsError):
            data.prepare(self.source, self.cache, self.ffmpeg, lambda _: None)
        with self.assertRaises(ValueError):
            data.prepare(self.source, self.dialogue / "Cache", self.ffmpeg, lambda _: None)
        self.assertFalse((self.dialogue / "Cache").exists())

    def test_rejects_voice_paths_before_writing(self):
        self.tracks.append(("Dialog", ["../outside"]))
        with self.assertRaisesRegex(ValueError, "Invalid track name"):
            data.prepare(self.source, self.cache, self.ffmpeg, lambda _: None)
        self.assertFalse(self.cache.exists())
