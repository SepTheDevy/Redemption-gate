"""Build the offline Gate launcher from a fresh allowlist, never from dist/Data."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from . import desktop, runtime

HERE = Path(__file__).parent
HOST = "x86_64-pc-windows-msvc"
NAME = "Redemption Gate.exe"
PYTHON = (
    "https://www.python.org/ftp/python/3.12.10/python-3.12.10-embed-amd64.zip",
    "4acbed6dd1c744b0376e3b1cf57ce906f9dc9e95e68824584c8099a63025a3c3",
)
DEFLATE = (
    "https://files.pythonhosted.org/packages/33/c4/c0de4e9bdf12e449360b710e9ab5b5248804610f382b538773cbd07b72bb/"
    "inflate64-1.0.4-cp312-cp312-win_amd64.whl",
    "2c6befdf83d088a6e0d10d0873a9d4bfde2ce00ad7a52c8189cf303306f98030",
)
DEFLATE_SOURCE = (
    "https://files.pythonhosted.org/packages/3e/f3/41bb2901543abe7aad0b0b0284ae5854bb75f848cf406bf8a046bf525f67/"
    "inflate64-1.0.4.tar.gz",
    "b398c686960c029777afc0ed281a86f66adb956cfc3fbf6667cc6453f7b407ce",
)


def build_engine(root, sdk, version, out):
    """Build the same Rust engine without including the build machine's absolute paths."""
    target = root / "target/gate-portable/cargo"
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = ["-Ctarget-feature=+crt-static", "-Clink-arg=/PDBALTPATH:%_PDB%"]
    for src, dst in [(Path.home(), "home"), (cargo, "cargo"), (root, "vtm"), (cargo / "registry/src", "registry")]:
        flags.extend("--remap-path-prefix=" + s + "=" + dst for s in (str(src), src.as_posix()))
    env = dict(os.environ, VTM_RELEASE_VERSION=version, VTM_DLSS_SDK=str(sdk),
               CARGO_TARGET_DIR=str(target), CARGO_ENCODED_RUSTFLAGS=chr(31).join(flags),
               CARGO_INCREMENTAL="0")
    # Players get the project's own release profile, whatever this shell has set.
    for name in ("RUSTFLAGS", "CARGO_PROFILE_RELEASE_LTO", "CARGO_PROFILE_RELEASE_OPT_LEVEL"):
        env.pop(name, None)
    if not shutil.which("cmake"):
        vs = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio"
        bins = sorted(vs.glob("*/*/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe"))
        if not bins:
            raise RuntimeError("Install Visual Studio Build Tools with CMake.")
        env["PATH"] = str(bins[-1].parent) + os.pathsep + env["PATH"]
    env["CMAKE_BUILD_PARALLEL_LEVEL"] = "1"
    env["MSBUILDDISABLENODEREUSE"] = "1"
    # Rust's --remap-path-prefix does not cover native SDL's __FILE__ strings.
    env["CL"] = f'/experimental:deterministic /pathmap:"{Path.home()}=build" /pathmap:"{cargo}=cargo" /pathmap:"{root}=vtm"'
    env["CMAKE_TOOLCHAIN_FILE_" + HOST.replace("-", "_")] = (root / "tools/cmake/msvc-static-runtime.cmake").as_posix()
    subprocess.run(["cargo", "build", "--locked", "--release", "--target", HOST, "-p", "vtm", "--bin", "vtm"],
                   cwd=root, env=env, check=True)
    out.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(target / HOST / "release/vtm.exe", out)


def stage_setup(stage, cache, fetch):
    py = stage / "python"
    for url, sha in (PYTHON, DEFLATE):
        with ZipFile(fetch(cache / url.split("/")[-1], url, sha)) as src:
            src.extractall(py)
    (py / "python312._pth").write_text("python312.zip\n.\n../setup\n", encoding="ascii")
    url, sha = DEFLATE_SOURCE
    source = fetch(cache / url.split("/")[-1], url, sha)
    licenses = stage / "licenses/inflate64"
    licenses.mkdir(parents=True)
    shutil.copyfile(source, licenses / source.name)
    shutil.copyfile(py / "inflate64-1.0.4.dist-info/licenses/COPYING", licenses / "COPYING")
    shutil.copyfile(py / "LICENSE.txt", stage / "licenses/PYTHON.txt")
    with (stage / "THIRD_PARTY.txt").open("a", encoding="utf-8") as file:
        file.write("\nPython 3.12.10 embedded Windows distribution\nSee licenses/PYTHON.txt and python/LICENSE.txt.\n"
                   "inflate64 1.0.4 decodes Deflate64 ZIP files. Its license and source are in licenses/inflate64.\n")
    scripts = stage / "setup/gate_setup"
    scripts.mkdir(parents=True)
    for name in ("__init__.py", "setup.py", "neural.py", "data.py"):
        shutil.copyfile(HERE / name, scripts / name)
    for name in ("prepare_prague.py", "install_neural_redemption.py"):
        shutil.copyfile(HERE.parent / name, stage / "setup" / name)
    subprocess.run([py / "python.exe", "-I", "-B", "-X", "utf8", "-c",
                    "from gate_setup import setup; from inflate64 import Inflater; Inflater()"],
                   check=True, cwd=stage)


def check_private(name, content):
    lower = content.lower().replace(b"\\", b"/")
    for marker in [Path.home().as_posix().lower(), runtime.ROOT.as_posix().lower()]:
        if any(marker.encode(fmt) in lower for fmt in ("utf-8", "utf-16le")):
            raise ValueError(f"Local path in {name}")
    if Path(name).suffix.lower() in {
        ".tga", ".bik", ".nob", ".nod", ".wav", ".mp3", ".rgv", ".nil", ".json", ".png", ".sav",
        ".lib", ".h", ".pdb", ".log", ".cmd", ".ps1", ".ini", ".cfg", ".key",
    }:
        raise ValueError(f"Unexpected file in launcher payload: {name}")


def put(archive, name, content):
    entry = ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
    archive.writestr(entry, content, compress_type=ZIP_DEFLATED, compresslevel=4)


def payload(stage, work):
    manifest = []
    dst = work / "payload.zip"
    with ZipFile(dst, "w") as archive:
        for path in sorted(stage.rglob("*")):
            if path.is_file():
                name = path.relative_to(stage).as_posix()
                raw = path.read_bytes()
                check_private(name, raw)
                put(archive, name, raw)
                manifest.append(hashlib.sha256(raw).hexdigest() + "  " + name)
    (work / "files.txt").write_text("\n".join(manifest) + "\n", encoding="utf-8", newline="\n")
    return hashlib.sha256(dst.read_bytes()).hexdigest()


def compile_launcher(work, version, fetch, sha=None):
    csc = Path(os.environ["SystemRoot"]) / "Microsoft.NET/Framework64/v4.0.30319/csc.exe"
    front = desktop.bundle(work, version, fetch)
    src = work / "version.cs"
    numeric = ".".join(str(min(65534, int(p))) for p in version.split(".")) + ".0"
    manifest = work / "launcher.manifest"
    manifest.write_text((HERE / "launcher.manifest").read_text(encoding="utf-8").replace(
        "@VERSION@", numeric), encoding="utf-8")
    src.write_text(
        'using System.Reflection;\n[assembly:AssemblyTitle("Redemption Gate")]\n'
        '[assembly:System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]\n'
        '[assembly:AssemblyProduct("Redemption Gate")]\n'
        f'[assembly:AssemblyFileVersion("{numeric}")]\n'
        f'[assembly:AssemblyInformationalVersion("{version}")]\n'
        'internal static class GateBuild {\n'
        f'    internal const string Version = "{version}", Hash = "{sha or ""}";\n'
        f'    internal const string Front = "{front}";\n'
        '}\n', encoding="utf-8")
    exe = work / NAME

    sources = [HERE / name for name in ("launcher.cs", "window.cs", "finder.cs", "play.cs",
                                        "surface.cs", "presenter.cs", "updates.cs")]
    if sha:
        sources.extend(["/resource:payload.zip,Gate.Payload", "/resource:files.txt,Gate.Files"])
    subprocess.run([csc, "/nologo", "/target:winexe", "/platform:x64", "/optimize+", "/debug-",
                    "/codepage:65001", "/warnaserror+", "/reference:System.IO.Compression.dll",
                    "/reference:System.Drawing.dll", "/reference:System.Windows.Forms.dll",
                    "/reference:System.Web.Extensions.dll", "/reference:System.Net.Http.dll",
                    *["/reference:" + name for name in desktop.MANAGED],
                    "/resource:front.zip,Gate.Front", "/resource:front.txt,Gate.FrontFiles",
                    f"/win32manifest:{manifest}", f"/out:{exe}",
                    f"/win32icon:{HERE / 'launcher.ico'}", *sources, src], cwd=work, check=True)
    check_private(NAME, exe.read_bytes())
    return exe


def local_play(version, dist, fetch):
    """Build only the local direct launcher, without touching an installer or profile."""
    dest = dist / "Launcher" / NAME
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as temp:
        compile_launcher(Path(temp), version, fetch).replace(dest)
    # Keep local mode even if a future update installs the full release EXE.
    (dest.parent / "Gate.local").write_text("Redemption Gate\n", encoding="ascii")
    print(f"Built local Play launcher {dest}")


def package_gate(root, version, dist, fetch, checksum):
    cache = root / "target/gate-portable"
    cache.mkdir(parents=True, exist_ok=True)
    sdk = Path(os.environ.get("VTM_DLSS_SDK", root / "target/render25/sdk/dlss"))
    if not (sdk / "LICENSE.txt").is_file() or not (sdk / "lib/Windows_x86_64/x64/nvsdk_ngx_s.lib").is_file():
        raise FileNotFoundError("Set VTM_DLSS_SDK to the release SDK pinned in tools/dlss/dlss.lock.")
    engine = cache / "RedemptionGate.exe"
    build_engine(root, sdk, version, engine)
    dist.mkdir(parents=True, exist_ok=True)
    final = dist / f"Redemption-Gate-{version}-Windows-x64.zip"
    with tempfile.TemporaryDirectory(dir=cache, prefix="pack-") as temp:
        work = Path(temp)
        stage = work / "payload"
        stage.mkdir()
        runtime.stage_runtime(stage, engine)
        runtime.stage_ffmpeg(stage)
        stage_setup(stage, cache, fetch)
        sha = payload(stage, work)
        print(f"Verified offline payload {sha}", flush=True)
        launcher = compile_launcher(work, version, fetch, sha)
        readme = (HERE / "README.txt").read_text(encoding="utf-8").replace("@VERSION@", version)
        outer = work / final.name
        with ZipFile(outer, "w") as archive:
            put(archive, NAME, launcher.read_bytes())
            put(archive, "README.txt", readme.replace("\n", "\r\n").encode("utf-8-sig"))
        with ZipFile(outer) as archive:
            if archive.testzip() or archive.namelist() != [NAME, "README.txt"]:
                raise RuntimeError("Bad launcher ZIP")
        shutil.copyfile(launcher, cache / NAME)
        shutil.copyfile(work / "files.txt", cache / "files.txt")
        shutil.copyfile(outer, final.with_suffix(".zip.part"))
        final.with_suffix(".zip.part").replace(final)
        checksum(final)
