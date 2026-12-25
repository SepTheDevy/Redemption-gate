"""Install the local Neural Redemption TGA files in a separate HD folder."""
import argparse
from collections import Counter
import hashlib
from pathlib import Path
import struct
import zipfile


def texture_header(header):
    if len(header) != 18:
        raise ValueError("Missing TGA header")
    return struct.unpack("<HHBB", header[12:])


def validate(image, original, key):
    w, h, depth, _ = texture_header(image[:18])
    ow, oh, _, _ = texture_header(original)
    if (image[2], depth) not in ((2, 24), (2, 32), (3, 8)) or image[1]:
        raise ValueError(f"{key} has an unsupported TGA format")
    if len(image) < 18 + image[0] + w * h * (depth // 8):
        raise ValueError(f"{key} is truncated")
    if min(w, h, ow, oh) == 0 or max(w, h) > 2048:
        raise ValueError(f"{key} has invalid dimensions")
    if not any((w, h) == (ow * n, oh * n) for n in (2, 4, 8, 16)):
        raise ValueError(f"{key} does not match the original aspect ratio or scale")
    return w // ow


def digest(path):
    return hashlib.sha256(path.read_bytes()).digest()


def install(source, game, check):
    original = {}
    for archive in game.glob("*.nob"):
        with zipfile.ZipFile(archive) as z:
            for info in z.infolist():
                key = info.filename.lower().replace(chr(92), "/")
                if key.startswith(("3d/materials/", "materials/")) and key.endswith(".tga"):
                    with z.open(info) as reader:
                        original.setdefault(key, reader.read(18))
    files = {}
    scales = Counter()
    dest = game / "HD"
    for src in sorted(source.rglob("*")):
        if not src.is_file() or src.suffix.lower() != ".tga":
            continue
        key = src.relative_to(source).as_posix().lower()
        if key not in original or key in files or not src.resolve().is_relative_to(source):
            raise ValueError(f"Unknown, duplicate or external texture {key}")
        out = dest / key
        if not out.resolve().is_relative_to(game) or out.with_suffix(".png").exists():
            raise ValueError(f"Check the HD path or an existing PNG for {key}")
        image = src.read_bytes()
        scales[validate(image, original[key], key)] += 1
        sha = hashlib.sha256(image).digest()
        if out.exists() and digest(out) != sha:
            raise ValueError(f"Keeping a different existing texture at {out}")
        files[key] = (src, out, sha)
    if not files:
        raise ValueError("No matching texture files found")
    manifest = hashlib.sha256()
    for key, (src, out, sha) in files.items():
        if not check and not out.exists():
            out.parent.mkdir(parents=True, exist_ok=True)
            with out.open("xb") as stream:
                stream.write(src.read_bytes())
        if not out.is_file() or digest(out) != sha:
            raise ValueError(f"Missing or modified texture at {out}")
        manifest.update(key.encode("utf-8") + b"\0" + sha)
    print(f"Verified {len(files)} TGA files and their original dimensions.")
    print("Scale factors", sorted(scales.items()))
    print("Texture manifest SHA-256", manifest.hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Extracted pack containing 3d and materials")
    parser.add_argument("--game", type=Path, default=Path(__file__).resolve().parents[1] / "dist/Data")
    parser.add_argument("--check", action="store_true", help="Compare without writing any files")
    args = parser.parse_args()
    install(args.source.resolve(strict=True), args.game.resolve(strict=True), args.check)
