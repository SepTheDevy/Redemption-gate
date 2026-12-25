"""Builder-only allowlist for the offline, x64 Windows Gate distribution."""

import hashlib
import os
import shutil
import struct
import tarfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target/qa-setup-runtime"
NOTICES = Path(__file__).with_name("notices")
OPENAL_DLL = "c5b7aa0c5237c4d202f798fe7825f59af5bb4b9a1ac1e654e7011908843fbb83"
SOURCES = {
    "openal-soft-1.25.1.tar.gz": "5f8efe8dfba5e9307a50251ba615ace857c7fa9dddfe34130b83e213d7f7cf24",
    "ffmpeg-6.1.1.tar.xz": "8684f4b00f94b85461884c3719382f1261f0d9eb3d59640a1f4ac0873616f968",
    "lame-3.100.tar.gz": "ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e",
}


def _read(source: Path, sha256: str | None = None) -> bytes:
    if not source.is_file():
        raise FileNotFoundError(f"Missing {source.name}. See tools/gate_setup/notices/REBUILD.txt")
    data = source.read_bytes()
    if sha256 and hashlib.sha256(data).hexdigest() != sha256.lower():
        raise ValueError(f"SHA-256 mismatch for {source.name}")
    return data


def _binary(stage: Path, name: str, source: Path, sha256: str | None = None) -> None:
    data = _read(source, sha256)
    if len(data) < 64 or data[:2] != b"MZ":
        raise ValueError(f"{name} is not a Windows binary")
    pe = struct.unpack_from("<I", data, 60)[0]
    if data[pe:pe + 6] != b"PE\0\0\x64\x86":
        raise ValueError(f"{name} must target Windows x64")
    normalized = data.lower().replace(b"\\", b"/")
    for path in [":/users/", ROOT.as_posix().lower(), Path.home().as_posix().lower()]:
        if path.encode() in normalized or path.encode("utf-16le") in normalized:
            raise ValueError(f"{name} includes a local build path. Rebuild with path remapping.")
    stage.mkdir(parents=True, exist_ok=True)
    (stage / name).write_bytes(data)


def _source(cache: Path, stage: Path, component: str, archive: str, files: dict[str, str]) -> None:
    """Keep the upstream tarball intact. Extract only explicitly named notices."""
    dest = stage / "licenses" / component
    dest.mkdir(parents=True, exist_ok=True)
    (dest / archive).write_bytes(_read(cache / archive, SOURCES[archive]))
    with tarfile.open(dest / archive) as tar:
        for src, name in files.items():
            member = tar.getmember(f"{archive.split('.tar.')[0]}/{src}")
            if not member.isfile():
                raise ValueError(f"Expected a regular license file for {component}")
            with tar.extractfile(member) as notice:
                (dest / name).write_bytes(notice.read())


def _dlss(stage: Path) -> None:
    # Only the release DLL and its license are eligible for redistribution.
    entries = {}
    for line in (ROOT / "tools/dlss/dlss.lock").read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) == 4:
            entries[fields[0]] = fields[2]
    dll = "lib/Windows_x86_64/rel/nvngx_dlss.dll"
    sdk = Path(os.environ.get("VTM_DLSS_SDK", ROOT / "target/render25/sdk/dlss"))
    binary = sdk / dll if (sdk / dll).is_file() else ROOT / "dist/nvngx_dlss.dll"
    terms = sdk / "LICENSE.txt"
    if not terms.is_file():
        terms = ROOT / "dist/licenses/nvidia-dlss/LICENSE.txt"
    _binary(stage, "nvngx_dlss.dll", binary, entries[dll])
    folder = stage / "licenses/nvidia-dlss"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "LICENSE.txt").write_bytes(_read(terms, entries["LICENSE.txt"]))


def stage_runtime(stage: Path, engine: Path, *, dlss: bool = True,
                  openal: Path | None = None, cache: Path | None = None) -> None:
    """Stage only the approved engine, replaceable audio DLL, optional DLSS and notices."""
    cache = cache or CACHE
    _binary(stage, "RedemptionGate.exe", engine)
    _binary(stage, "soft_oal.dll", openal or cache / "soft_oal.dll", OPENAL_DLL)
    _source(cache, stage, "openal-soft", "openal-soft-1.25.1.tar.gz", {
        "COPYING": "COPYING", "BSD-3Clause": "BSD-3Clause", "LICENSE-pffft": "LICENSE-pffft",
        "fmt-11.2.0/LICENSE": "fmt-LICENSE", "gsl/LICENSE": "gsl-LICENSE",
    })
    for rel in ["LICENSE-APACHE", "LICENSE-MIT", "licenses/CRATES.txt", "licenses/SDL3.txt"]:
        shutil.copyfile(ROOT / rel, stage / rel)
    notices = (NOTICES / "THIRD_PARTY.txt").read_text(encoding="utf-8")
    if dlss:
        _dlss(stage)
        notices += """
NVIDIA® DLSS™ 310.9.16

This software contains source code provided by NVIDIA Corporation.
NVIDIA NGX and the NVIDIA DLSS runtime are subject to the NVIDIA RTX
SDKs license in licenses/nvidia-dlss/LICENSE.txt.
https://github.com/NVIDIA/DLSS/releases/tag/v310.9.16
"""
    (stage / "THIRD_PARTY.txt").write_text(notices, encoding="utf-8")


def stage_ffmpeg(stage: Path, *, cache: Path | None = None) -> None:
    """Include the private setup's standalone Bink converter and its corresponding sources."""
    cache = cache or CACHE
    _binary(stage, "ffmpeg.exe", cache / "sanitized/ffmpeg-6.1.1/ffmpeg.exe")
    _binary(stage, "libmp3lame.dll", cache / "lame-3.100/output/libmp3lame.dll")
    _source(cache, stage, "ffmpeg", "ffmpeg-6.1.1.tar.xz", {
        "COPYING.LGPLv2.1": "COPYING.LGPLv2.1", "LICENSE.md": "LICENSE.md",
    })
    _source(cache, stage, "lame", "lame-3.100.tar.gz", {
        "COPYING": "COPYING", "LICENSE": "LICENSE",
    })
    shutil.copyfile(NOTICES / "REBUILD.txt", stage / "licenses/REBUILD.txt")
