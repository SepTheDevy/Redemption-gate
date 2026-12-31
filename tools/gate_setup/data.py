"""Prepare private Redemption Gate assets from an installed English game."""

from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tempfile
from zipfile import BadZipFile, ZipFile

if __package__ == "tools.gate_setup":
    from .. import prepare_prague as media
else:
    import prepare_prague as media


# Only these original archives are needed. Never copy a game's executable,
# injected DLLs, custom archives, player configuration or saved characters.
ARCHIVES = {
    "Codex.nob": "CodexPlayer.class",
    "Levels.nob": "levels/P1_CNVT.nil",
    "LMaterials.nob": "materials/General/ankhs.tga",
    "Local_Eng.nob": "strings/game.nvo",
    "Resource.nob": "3d/Models/christof.nod",
    "Sounds.nob": "sounds/actors/actionWhoosh_01.WAV",
}
INDEX = ".gate-media.json"
MEDIA_FOLDERS = ("Video", "Sounds/Dialog", "Sounds/Music", "Sounds/StereoAmbient")


def _check(path, *, folder=False):
    info = path.lstat()
    mode = stat.S_ISDIR if folder else stat.S_ISREG
    if not mode(info.st_mode) or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise ValueError(f"Expected an original folder or file, not a link: {path}")
    if not folder and not info.st_size:
        raise ValueError(f"Empty game file: {path}")
    return info.st_size


def _archives(root, *, full=False):
    for name, marker in ARCHIVES.items():
        file = root / name
        _check(file)
        try:
            with ZipFile(file) as archive:
                if not archive.getinfo(marker).file_size:
                    raise ValueError(f"Empty {marker} in {name}")
                if full and (bad := archive.testzip()):
                    raise ValueError(f"Damaged game archive {name} ({bad})")
        except (BadZipFile, KeyError, RuntimeError) as error:
            raise ValueError(f"Check the original English game archive {name}.") from error


def _folders(root):
    for folder in ("Sounds", *MEDIA_FOLDERS):
        _check(root / folder, folder=True)


def validate_source(source):
    """Cheap installation check suitable for the launcher's folder picker."""
    root = Path(source).resolve(strict=True)
    _archives(root)
    _folders(root)
    for film in media.FILMS:
        movie = root / "Video" / f"{film}.bik"
        size = _check(movie)
        with movie.open("rb") as stream:
            header = stream.read(8)
        if len(header) != 8 or header[:3] != b"BIK" or int.from_bytes(header[4:], "little") + 8 != size:
            raise ValueError(f"Missing or incomplete original movie: {movie.name}")


def _sound_files(root):
    try:
        count, pairs = media.sound_files(root, root)
    except (BadZipFile, KeyError) as error:
        raise ValueError("Check Resource.nob and Local_Eng.nob for missing English dialogue.") from error
    for src, _ in pairs:
        _check(src)
    return count, pairs


def _decode(root, data, ffmpeg, film):
    try:
        media.intro(root, False, film, data=data, ffmpeg=ffmpeg, progress=lambda _: None)
    except (subprocess.CalledProcessError, ValueError, struct.error) as error:
        raise ValueError(f"Failed to prepare {film}.bik. Check the original video and FFmpeg.") from error


def _sizes(data):
    # Keep only relative names and lengths. A cached launch does not need the
    # original installation, FFmpeg or a second full decode of the nine films.
    result = {name: _check(data / name) for name in ARCHIVES}
    for folder in MEDIA_FOLDERS:
        with os.scandir(data / folder) as files:
            for entry in files:
                info = entry.stat(follow_symlinks=False)
                if not stat.S_ISREG(info.st_mode) or not info.st_size:
                    raise ValueError(f"Incomplete prepared media: {entry.name}")
                result[f"{folder}/{entry.name}"] = info.st_size
    return result


def validate_prepared(data):
    """Fast local cache check. Never interpret stored names as filesystem paths."""
    data = Path(data)
    _check(data, folder=True)
    _folders(data)
    _check(data / INDEX)
    expected = json.loads((data / INDEX).read_text(encoding="utf-8"))
    if _sizes(data) != expected:
        raise ValueError("The private game cache changed. Prepare it again from the original game.")
    for name, _, _ in media.FILMS.values():
        with (data / "Video" / f"{name}.rgv").open("rb") as movie:
            if movie.read(16) != b"RGV1" + struct.pack("<III", 640, 346, 15):
                raise ValueError(f"Bad prepared movie: {name}")


def _write_index(data):
    note = data / (INDEX + ".new")
    note.write_text(json.dumps(_sizes(data), separators=(",", ":")), encoding="utf-8")
    os.replace(note, data / INDEX)


def refresh(source, data, progress=print):
    """Add the sounds a newer version of the mod also plays. The films stay as they are."""
    root, data = Path(source).resolve(strict=True), Path(data)
    validate_prepared(data)
    _, pairs = _sound_files(root)
    fresh = [(src, relative) for src, relative in pairs if not (data / relative).exists()]
    if fresh:
        progress(f"Adding {len(fresh):,} sound and lip-sync files for the restored scenes")
        # Copy everything first. The index is renewed last, so an interrupted move only means a full rebuild.
        with tempfile.TemporaryDirectory(prefix="sounds-", dir=data.parent) as work:
            for number, (src, _) in enumerate(fresh):
                shutil.copyfile(src, Path(work) / str(number))
            for number, (_, relative) in enumerate(fresh):
                os.replace(Path(work) / str(number), data / relative)
        _write_index(data)
    validate_prepared(data)


def prepare(source, destination, ffmpeg, progress=print):
    """Build a new private Data tree. The launcher owns staging and rollback."""
    root = Path(source).resolve(strict=True)
    data = Path(destination)
    ffmpeg = Path(ffmpeg).resolve(strict=True)
    _check(ffmpeg)
    progress("Checking the original English game")
    validate_source(root)
    count, pairs = _sound_files(root)
    if any(data.resolve().is_relative_to(root / d) for d in ("Sounds", "Video")):
        raise ValueError("Choose a private destination outside the original media folders.")
    data.mkdir(parents=True, exist_ok=False)
    for name in ARCHIVES:
        progress(f"Copying {name}")
        shutil.copyfile(root / name, data / name)
    progress("Verifying all six archives")
    _archives(data, full=True)
    progress(f"Preparing {count:,} dialogue cues, music and ambience")
    for folder in MEDIA_FOLDERS:
        (data / folder).mkdir(parents=True)
    for done, (src, relative) in enumerate(pairs, start=1):
        shutil.copyfile(src, data / relative)
        if done % 500 == 0:
            progress(f"Copied {done:,} of {len(pairs):,} sound and lip-sync files")
    progress("Preparing the nine campaign films and their soundtracks")
    with ThreadPoolExecutor(max_workers=min(3, os.cpu_count() or 1)) as workers:
        jobs = {workers.submit(_decode, root, data, ffmpeg, key): key for key in media.FILMS}
        try:
            for done, job in enumerate(as_completed(jobs), start=1):
                job.result()
                progress(f"Film {done} of {len(jobs)} ready: {media.FILMS[jobs[job]][0]}")
        finally:
            for job in jobs:
                job.cancel()
    _write_index(data)
    validate_prepared(data)
