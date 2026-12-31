"""Lifecycle tests for the standalone launcher, with no commercial game files."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.gate_setup import setup


class GateSetupTests(unittest.TestCase):
    def setUp(self):
        here = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.game = here / "My game"
        self.game.mkdir()
        self.campaign = here / "Zoë/Campaign"
        self.cache = self.campaign / "Data"
        self.save = self.campaign / "PragueSaves/slot.json"
        self.save.parent.mkdir(parents=True)
        self.save.write_bytes(b"save")
        for arc in ("Local_Eng.nob", "Levels.nob"):
            (self.game / arc).write_bytes(b"sample")
        self.converter = self.enterContext(patch.object(setup.data, "prepare", side_effect=self.convert))
        self.enterContext(patch.object(setup.data, "validate_prepared"))
        self.detect = self.enterContext(patch.object(setup.neural, "discover", return_value=None))
        self.enterContext(patch.object(setup.neural, "COUNT", 1))
        self.install = self.enterContext(patch.object(setup.neural, "install", side_effect=self.texture))

    def tearDown(self):
        self.assertEqual(self.save.read_bytes(), b"save")
        self.assertEqual((self.game / "Levels.nob").read_bytes(), b"sample")

    def convert(self, source, dest, ffmpeg, progress):
        dest.mkdir()
        (dest / "film").write_bytes(b"converted")
        (dest / setup.data.INDEX).write_bytes(b"{}")

    def texture(self, source, data, progress, *, destination):
        output = destination / "materials/stone/a.tga"
        output.parent.mkdir(parents=True)
        output.write_bytes(b"HD")

    def run_setup(self, **kwargs):
        return setup.prepare(self.game, self.campaign, "unused", progress=lambda _: None, **kwargs)

    def test_new_player_gets_the_screen_once(self):
        setup.first_screen(self.campaign)
        target = self.campaign / "PragueSaves/interface.json"
        self.assertEqual(json.loads(target.read_text("utf-8")), setup.SCREEN)
        target.write_bytes(b'{"rows":2}')
        setup.first_screen(self.campaign)
        self.assertEqual(target.read_bytes(), b'{"rows":2}')

    def test_auto_original_cached_hd_and_repair(self):
        self.assertFalse(self.run_setup())
        self.detect.return_value = self.game / "pack.zip"
        self.detect.return_value.write_bytes(b"pack")
        self.assertTrue(self.run_setup())
        self.assertFalse(self.run_setup(original=True))
        self.assertFalse((self.cache / "HD").exists())
        self.detect.return_value = None
        self.assertTrue(self.run_setup())
        self.assertTrue(self.run_setup(repair=True))
        self.assertEqual(self.install.call_count, 1)
        self.assertEqual(self.converter.call_count, 2)
        self.assertEqual((self.cache / "HD/materials/stone/a.tga").read_bytes(), b"HD")

    def test_upgrade_refreshes_old_dialogue_once_and_keeps_hd(self):
        self.detect.return_value = self.game / "pack.zip"
        self.detect.return_value.write_bytes(b"pack")
        with patch.object(setup, "SETUP_VERSION", "1"):
            self.assertTrue(self.run_setup())
        self.assertTrue(self.run_setup())
        self.assertTrue(self.run_setup())
        self.assertEqual(self.converter.call_count, 2)
        self.assertEqual(self.install.call_count, 1)
        self.assertEqual((self.cache / "HD/materials/stone/a.tga").read_bytes(), b"HD")

    def test_update_adds_only_the_new_sounds(self):
        def add(source, root, progress):
            (root / "sound").write_bytes(b"new")

        with patch.object(setup, "SETUP_VERSION", setup.SOUNDS_ONLY):
            self.run_setup()
        with patch.object(setup.data, "refresh", side_effect=add) as refresh:
            self.run_setup()
            self.run_setup()
            refresh.assert_called_once()
        self.assertEqual(self.converter.call_count, 1)
        self.assertEqual((self.cache / "film").read_bytes(), b"converted")
        self.assertEqual((self.cache / "sound").read_bytes(), b"new")

    def test_failed_update_is_tried_again(self):
        with patch.object(setup, "SETUP_VERSION", setup.SOUNDS_ONLY):
            self.run_setup()
        with patch.object(setup.data, "refresh", side_effect=[OSError("No space"), None]) as refresh:
            with self.assertRaisesRegex(OSError, "No space"):
                self.run_setup()
            self.run_setup()
            self.assertEqual(refresh.call_count, 2)
        self.assertEqual(self.converter.call_count, 1)

    def test_transient_windows_file_lock(self):
        lock = PermissionError("locked")
        lock.winerror = 5
        with patch.object(Path, "rename", side_effect=[lock, lock, None]) as rename, patch("time.sleep"):
            setup.move_tree(self.cache, self.campaign / "staging")
            self.assertEqual(rename.call_count, 3)

    def test_other_permissions_are_not_retried(self):
        with patch.object(Path, "rename", side_effect=PermissionError("read-only")) as rename:
            with self.assertRaisesRegex(PermissionError, "read-only"):
                setup.move_tree(self.cache, self.campaign / "staging")
            rename.assert_called_once()

    def test_bad_optional_pack_leaves_previous_campaign(self):
        self.run_setup()
        self.detect.return_value = self.game / "broken.zip"
        self.detect.return_value.write_bytes(b"bad")
        self.install.side_effect = ValueError("Bad texture")
        with self.assertRaisesRegex(ValueError, "Bad texture"):
            self.run_setup(repair=True)
        self.assertEqual((self.cache / "film").read_bytes(), b"converted")
        self.assertFalse((self.cache / "HD").exists())

    def test_existing_unowned_data_is_never_replaced(self):
        self.cache.mkdir()
        with self.assertRaisesRegex(ValueError, "Unrecognized data"):
            self.run_setup(repair=True)
        self.converter.assert_not_called()

    def test_interrupted_swap_recovers_without_rebuilding(self):
        self.run_setup()
        self.cache.rename(self.campaign / "Data.previous")
        self.run_setup()
        self.assertEqual(self.converter.call_count, 1)
        self.assertTrue((self.cache / "film").is_file())

    def test_ignore_separate_saves_during_failed_media_conversion(self):
        self.run_setup()
        self.converter.side_effect = OSError("No space")
        with self.assertRaisesRegex(OSError, "No space"):
            self.run_setup(repair=True)
        self.assertEqual((self.cache / "film").read_bytes(), b"converted")
        self.assertFalse(list(self.campaign.glob("setup-*")))
