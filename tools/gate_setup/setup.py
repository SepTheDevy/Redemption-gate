"""Build a per-user campaign cache. The original installation is read only."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import traceback

from . import data, move_tree, neural

# Version 2 added the amulet scene and the restored campaign papers. Version 3 adds the voices and music of the
# restored talks and scenes: a cache of version 2 only needs those files and keeps its films.
SETUP_VERSION = "3"
SOUNDS_ONLY = "2"
BASE_ID = ".gate-source"
HD_ID = ".gate-neural.json"
# Four rows of actions, the combat log, names over things and a map that turns with the camera.
SCREEN = {"rows": 4, "cuts": [7, 12], "zoom": 0, "map_turns": True, "names": True, "log": True}


def _private(path):
    if path.is_symlink() or (path.exists() and (
        not path.is_dir() or getattr(path.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )):
        raise ValueError(f"Expected a private folder without links: {path}")


def _identity(path):
    return hashlib.sha256(os.fsencode(os.path.normcase(path.resolve()))).hexdigest()


def _base_id(game, version=None):
    return (version or SETUP_VERSION) + "-" + _identity(game)


def _cached(root, game, version=None):
    try:
        if (root / BASE_ID).read_text("ascii") != _base_id(game, version):
            return False
        data.validate_prepared(root)
        return True
    except (OSError, ValueError):
        return False


def _fingerprint(pack):
    key = hashlib.sha256(_identity(pack).encode())
    entries = [("", pack)] if pack.is_file() else sorted(neural._folder(pack))
    for name, entry in entries:
        info = entry.stat()
        key.update(f"{name}/{info.st_size}/{info.st_mtime_ns}\n".encode())
    return key.hexdigest()


def _hd_sizes(folder):
    return {key: file.stat().st_size for key, file in neural._folder(folder)}


def _hd_valid(folder, fingerprint):
    try:
        info = json.loads((folder / HD_ID).read_text("utf-8"))
        return (
            (not fingerprint or info["source"] == fingerprint)
            and len(info["files"]) == neural.COUNT and info["files"] == _hd_sizes(folder)
        )
    except (OSError, ValueError, TypeError, KeyError):
        return False


def _recover(target):
    """If power failed between the two renames, the last good copy still exists."""
    old = target.with_name(target.name + ".previous")
    _private(old)
    if old.exists():
        if target.exists():
            raise ValueError(f"Two caches found. Keep the one you want and move {old} aside.")
        move_tree(old, target)


def _swap(new, target):
    """Move a complete tree into place, with no writes to the saves directory."""
    old = target.with_name(target.name + ".previous")
    if target.exists():
        move_tree(target, old)
    try:
        move_tree(new, target)
    except BaseException:
        if old.exists():
            move_tree(old, target)
        raise
    if old.exists():
        shutil.rmtree(old)


def prepare(game, campaign, ffmpeg, *, original=False, selected=None, repair=False, progress=print):
    game, campaign = Path(game).resolve(), Path(campaign)
    _private(campaign)
    campaign.mkdir(parents=True, exist_ok=True)
    root = campaign / "Data"
    active, parked = root / "HD", campaign / "Neural"
    if game.is_relative_to(campaign.resolve()):
        raise ValueError("Choose the folder containing the original Redemption installation.")
    for target in (root, active, parked):
        _private(target)
        _recover(target)
    if root.exists() and not (root / BASE_ID).is_file():
        raise ValueError(f"Unrecognized data in {root}. Move that folder aside before setup.")
    if active.exists() and parked.exists():
        raise ValueError(f"Two texture caches found. Move {parked} aside and try again.")
    existing = active if active.exists() else parked
    if existing.exists() and not (existing / HD_ID).is_file():
        raise ValueError(f"Unmanaged textures found. Move {existing} aside and select them in the launcher.")

    progress("Checking campaign files")
    refresh = not repair and _cached(root, game, SOUNDS_ONLY)
    rebuild = repair or not (refresh or _cached(root, game))
    if rebuild or refresh:
        if not (game / "Levels.nob").is_file() or not (game / "Local_Eng.nob").is_file():
            raise ValueError("Choose the English Redemption folder containing Levels.nob and Local_Eng.nob.")
    if rebuild:
        if shutil.disk_usage(campaign).free < 2_100_000_000:
            raise OSError("Free at least 2.1 GB on your Windows profile drive to prepare the campaign.")
    pack = None
    if not original and (selected or game.is_dir()):
        pack = neural.discover(game, selected)
    fingerprint = _fingerprint(pack) if pack else None
    use_hd = not original and bool(pack or existing.exists())
    install_hd = use_hd and (not _hd_valid(existing, fingerprint) or bool(repair and pack))
    if install_hd and not pack:
        raise ValueError("The texture cache is incomplete. Select the Neural Redemption pack or use Original.")

    if refresh:
        data.refresh(game, root, progress)
        (root / BASE_ID).write_text(_base_id(game), encoding="ascii")
    with tempfile.TemporaryDirectory(prefix="setup-", dir=campaign) as work:
        new_data = Path(work) / "Data"
        new_hd = Path(work) / "HD"
        if rebuild:
            data.prepare(game, new_data, ffmpeg, progress)
            (new_data / BASE_ID).write_text(_base_id(game), encoding="ascii")
        if install_hd:
            neural.install(pack, new_data if rebuild else root, progress, destination=new_hd)
            meta = {"source": fingerprint, "files": _hd_sizes(new_hd)}
            (new_hd / HD_ID).write_text(json.dumps(meta, separators=(",", ":")), encoding="utf-8")
            if not _hd_valid(new_hd, fingerprint):
                raise ValueError("Texture verification failed. Try the original Neural Redemption download.")

        # Keep the optional pack outside Data while repairing base media or
        # switching to original textures. Switching back requires no new copy.
        if active.exists() and (rebuild or not use_hd):
            move_tree(active, parked)
            existing = parked
        if rebuild:
            _swap(new_data, root)
        if use_hd:
            if install_hd:
                _swap(new_hd, existing)
            if existing == parked:
                move_tree(parked, active)
    progress("Ready with Neural Redemption" if use_hd else "Ready with original textures")
    return use_hd


def first_screen(campaign):
    """Start a new player with the screen the mod is played with. Their own choices are never touched."""
    folder = campaign / "PragueSaves"
    _private(folder)
    folder.mkdir(exist_ok=True)
    try:
        with (folder / "interface.json").open("x", encoding="utf-8") as file:
            json.dump(SCREEN, file)
    except FileExistsError:
        pass


def render_title(campaign, engine, hd, repair):
    """Render a single private Old Town view, never ship a game screenshot."""
    directory = campaign / "Preview/World"
    title = directory / "02-4-golden.png"
    if title.is_file() and not repair:
        return
    print("Rendering the Prague skyline")
    try:
        with tempfile.TemporaryDirectory(dir=campaign) as work:
            args = [engine, "silver-mines", campaign / "Data", "--verify", "--title-shot"]
            if hd:
                args.append("--hd-test")
            subprocess.run(args, cwd=work, stdout=sys.stderr, stderr=sys.stderr, check=True, timeout=120,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
            image = Path(work) / "target/mines-title.png"
            with image.open("rb") as file:
                if file.read(8) != b"\x89PNG\r\n\x1a\n":
                    raise ValueError("Invalid title render")
            directory.mkdir(parents=True, exist_ok=True)
            image.replace(title)
    except (OSError, ValueError, subprocess.SubprocessError):
        # The menu has an independent fallback if a driver rejects offscreen rendering.
        traceback.print_exc()
        print("Using the simple title background")


def downloaded(game):
    """A complete Neural Redemption ZIP left in Downloads, when the game folder has none."""
    if neural.discover(game) is not None:
        return None
    try:
        packs = [p for p in (Path.home() / "Downloads").iterdir()
                 if p.suffix.lower() == ".zip" and neural._named(p)]
        packs.sort(key=lambda p: p.stat().st_mtime, reverse=True)
    except OSError:
        return None
    for pack in packs:
        try:
            return neural.discover(pack, pack)
        except (OSError, ValueError):
            continue  # Another version or a half finished download.
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--game", type=Path, required=True)
    parser.add_argument("--campaign", type=Path, required=True)
    parser.add_argument("--repair", action="store_true")
    textures = parser.add_mutually_exclusive_group()
    textures.add_argument("--original", action="store_true")
    textures.add_argument("--neural", type=Path)
    args = parser.parse_args()
    try:
        tool = Path(__file__).resolve().parents[2] / "ffmpeg.exe"
        pack = args.neural
        if pack is None and not args.original and args.game.is_dir():
            pack = downloaded(args.game)
        hd = prepare(args.game, args.campaign, tool, original=args.original, selected=pack, repair=args.repair)
        first_screen(args.campaign)
        render_title(args.campaign, tool.with_name("RedemptionGate.exe"), hd, args.repair)
    except Exception as error:
        traceback.print_exc()
        print(f"ERROR|{error}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
