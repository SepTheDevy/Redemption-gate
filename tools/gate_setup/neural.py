"""Find a local Neural Redemption v1 pack and stage only its TGA replacements."""

from __future__ import annotations

import copy
import hashlib
import shutil
import stat
import tempfile
import zipfile
import zlib
from pathlib import Path

from . import move_tree

if __package__ == "tools.gate_setup":
    from ..install_neural_redemption import validate
else:
    from install_neural_redemption import validate


# The v1 pack has two trees. Hashing their relative names lets us distinguish
# it from partial extractions, unrelated loose textures and the base game.
COUNT = 3139
_NAMES = "424405315097d3c621b0e965582db6b6f29e333dd4c0eee98ed9f8df6b31012c"
_PREFIXES = ("3d/materials/", "materials/")
_MAX_IMAGE = 2048 * 2048 * 4 + 4096


def _linked(path: Path) -> bool:
    meta = path.lstat()
    return stat.S_ISLNK(meta.st_mode) or bool(
        getattr(meta, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


def _folder(root: Path):
    """Only descend into the material trees. Never follow junctions."""
    for folder in root.iterdir():
        name = folder.name.lower()
        if name not in ("3d", "materials") or _linked(folder) or not folder.is_dir():
            continue
        for sub in folder.iterdir():
            if name == "3d" and sub.name.lower() != "materials":
                continue
            if _linked(sub) or not sub.is_dir():
                continue
            for path in sub.iterdir():
                if path.suffix.lower() == ".tga" and not _linked(path) and path.is_file():
                    yield path.relative_to(root).as_posix().lower(), path


def _members(archive: zipfile.ZipFile):
    """Allow a wrapping folder in the ZIP, without extracting any user path."""
    for entry in archive.infolist():
        name = entry.orig_filename.replace(chr(92), "/").lower()
        if not name.endswith(".tga"):
            continue
        parts = name.split("/")
        if any(p in ("", "..") or ":" in p or "\0" in p for p in parts):
            raise ValueError("Unsafe path in Neural Redemption ZIP.")
        if stat.S_ISLNK(entry.external_attr >> 16) or entry.flag_bits & 1:
            raise ValueError("Use an unencrypted Neural Redemption ZIP without links.")
        key = "/".join(parts[-3:])
        if key.startswith(_PREFIXES):
            yield key, entry


def _index(entries):
    files = {}
    for key, entry in entries:
        if key in files:
            raise ValueError(f"Duplicate Neural Redemption texture {key}")
        files[key] = entry
    if len(files) != COUNT:
        return {}
    names = "\n".join(sorted(files)).encode("utf-8")
    return files if hashlib.sha256(names).hexdigest() == _NAMES else {}


def _named(path: Path) -> bool:
    name = "".join(c for c in path.name.lower() if c.isalnum())
    return "neuralredemption" in name or name in ("hd", "neural", "neuralzip")


def discover(game: Path, extra: Path | None = None) -> Path | None:
    """Find one complete pack under the game, or use an explicit selection."""
    root = Path(extra if extra is not None else game)
    if not root.exists() or _linked(root):
        raise ValueError("Select an existing, unlinked Neural Redemption folder or ZIP.")
    candidates = [root]
    if root.is_dir():
        for path in root.iterdir():
            if not _named(path) or _linked(path):
                continue
            candidates.append(path)
            if path.is_dir():
                # Explorer can add a second folder while unpacking a ZIP.
                candidates.extend(
                    child for child in path.iterdir()
                    if _named(child) and not _linked(child)
                )
    found = []
    for path in candidates:
        if path.is_dir():
            if _index(_folder(path)):
                found.append(path)
        elif path.suffix.lower() == ".zip":
            try:
                with zipfile.ZipFile(path) as archive:
                    if _index(_members(archive)):
                        found.append(path)
            except zipfile.BadZipFile as error:
                raise ValueError(f"Unreadable Neural Redemption ZIP {path.name}") from error
    if len(found) > 1:
        raise ValueError("Multiple Neural Redemption packs found. Select one ZIP or extracted folder.")
    if not found and extra is not None:
        raise ValueError("Select the complete Neural Redemption v1 ZIP or folder containing 3d and materials.")
    return found[0] if found else None


def _read_zip(archive: zipfile.ZipFile, entry: zipfile.ZipInfo) -> bytes:
    if entry.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
        return archive.read(entry)
    if entry.compress_type != 9 or entry.compress_size > _MAX_IMAGE:
        raise ValueError("Extract the Neural Redemption ZIP first, then select its folder.")

    # The original download uses Deflate64. Python's ZipFile can locate and
    # bound the compressed member, but needs a separate decoder for method 9.
    try:
        from inflate64 import Inflater
    except ImportError as error:
        raise ValueError("Deflate64 unavailable. Extract the ZIP and select its folder.") from error
    raw = copy.copy(entry)
    raw.compress_type = zipfile.ZIP_STORED
    raw.file_size = entry.compress_size
    raw.CRC = None  # The ZIP's CRC covers decoded bytes. Check it below.
    decoder = Inflater()
    image = decoder.inflate(archive.read(raw), max_length=entry.file_size + 1)
    if not decoder.eof or len(image) != entry.file_size or zlib.crc32(image) != entry.CRC:
        raise ValueError(f"Corrupt Neural Redemption texture {entry.filename}")
    return image


def _originals(data: Path):
    originals = {}
    for path in data.iterdir():
        if path.suffix.lower() != ".nob":
            continue
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                key = entry.filename.replace(chr(92), "/").lower()
                if key.startswith(_PREFIXES) and key.endswith(".tga") and key not in originals:
                    with archive.open(entry) as stream:
                        originals[key] = stream.read(18)
    return originals


def install(source: Path, data: Path, progress=print, *, destination: Path | None = None) -> int:
    """Validate and stage all textures in a new or empty HD directory."""
    from contextlib import nullcontext

    source, data = Path(source), Path(data)
    target = data / "HD" if destination is None else Path(destination)
    if _linked(source) or target.is_symlink() or (
        target.exists() and (_linked(target) or not target.is_dir() or any(target.iterdir()))
    ):
        raise ValueError("Use an unlinked source and a new or empty private HD directory.")
    target.parent.mkdir(parents=True, exist_ok=True)
    progress("Checking Neural Redemption against your game textures…")
    with zipfile.ZipFile(source) if source.is_file() else nullcontext() as archive:
        files = _index(_members(archive) if archive else _folder(source))
        if not files:
            raise ValueError("The Neural Redemption v1 pack is incomplete.")
        sizes = [item.file_size if archive else item.stat().st_size for item in files.values()]
        if min(sizes) < 18 or max(sizes) > _MAX_IMAGE:
            raise ValueError("A Neural Redemption texture has an invalid size.")
        if shutil.disk_usage(target.parent).free < sum(sizes):
            raise OSError("Insufficient disk space for Neural Redemption.")
        originals = _originals(data)
        if not files.keys() <= originals.keys():
            raise ValueError("Neural Redemption does not match the game archives.")
        with tempfile.TemporaryDirectory(dir=target.parent) as temp:
            stage = Path(temp) / "HD"
            for n, (key, item) in enumerate(files.items(), 1):
                image = _read_zip(archive, item) if archive else item.read_bytes()
                validate(image, originals[key], key)
                out = stage / key
                out.parent.mkdir(parents=True, exist_ok=True)
                with out.open("xb") as stream:
                    stream.write(image)
                if n % 250 == 0 or n == COUNT:
                    progress(f"Neural Redemption textures {n:,} / {COUNT:,}")
            if target.exists():
                target.rmdir()  # Only an empty staging directory may be replaced.
            move_tree(stage, target)
    return len(files)
