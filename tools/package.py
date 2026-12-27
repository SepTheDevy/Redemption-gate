"""Build and smoke-test the release archive for this host. Requires Python 3.10+."""

import argparse
import hashlib
import io
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "tools"
WINDOWS = sys.platform == "win32"
MAC = sys.platform == "darwin"
EXE = ".exe" if WINDOWS else ""
JOBS = str(os.cpu_count() or 2)
HOSTS = {
    # Rust host -> archive suffix, Temurin build, libraries in load order
    "x86_64-unknown-linux-gnu": ("linux-x86_64", "linux-x64",
        ["libopenal.so.1", "libavutil.so.58", "libavcodec.so.60", "libavformat.so.60"]),
    "x86_64-pc-windows-msvc": ("windows-x86_64", "windows-x64",
        ["soft_oal.dll", "avutil-58.dll", "avcodec-60.dll", "avformat-60.dll"]),
    "aarch64-apple-darwin": ("macos-arm64", "mac-arm64",
        ["libopenal.1.dylib", "libavutil.58.dylib", "libavcodec.60.dylib", "libavformat.60.dylib"]),
}


def run(*cmd, **kwargs):
    subprocess.run(cmd, check=True, **kwargs)


def output(*cmd):
    return subprocess.check_output(cmd, text=True).strip()


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def lock(name):
    lines = (TOOLS / name).read_text().splitlines()
    return dict((key, fields) for key, *fields in (line.split("\t") for line in lines)
                if key and not key.startswith("#"))


def fetch(path, url, sha):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.is_file() or digest(path) != sha:
        part = path.with_suffix(path.suffix + ".part")
        run("curl", "-fsSL", "--retry", "3", "-o", part, url)
        require(digest(part) == sha, f"SHA-256 mismatch for {url}")
        part.replace(path)
    return path


def extract(tar, dest):
    tar.extractall(dest, **({"filter": "tar"} if hasattr(tarfile, "tar_filter") else {}))


def unpack(row, work, cache):
    _, name, sha, url = row
    archive = fetch(cache / "download" / name, url, sha)
    dest = work / name.split(".tar.")[0].removesuffix(".zip")
    dest.mkdir()
    if name.endswith(".zip"):
        with zipfile.ZipFile(archive) as z:
            z.extractall(dest)
    else:
        # Not the tar command: on Windows, System32's tar.exe hangs on these archives.
        with tarfile.open(archive) as tar:
            extract(tar, dest)
    root, = dest.iterdir()
    return root


def dlss(cache, stage):
    if MAC:
        return ""
    sdk = cache / "dlss"
    rows = lock("dlss/dlss.lock")
    commit, = rows.pop("commit")
    subdir = "Windows_x86_64" if WINDOWS else "Linux_x86_64"
    for name, (size, sha, blob) in rows.items():
        if name != "LICENSE.txt" and not name.startswith(f"lib/{subdir}/"):
            continue
        url = f"https://raw.githubusercontent.com/NVIDIA/DLSS/{commit}/{name}"
        path = fetch(sdk / name, url, sha)
        require(path.stat().st_size == int(size) and output("git", "hash-object", "--no-filters", path) == blob,
                f"Unexpected SDK file {name}")
        if "/rel/" in name:
            shutil.copy2(path, stage)
    license_dir = stage / "licenses/nvidia-dlss"
    license_dir.mkdir()
    shutil.copy2(sdk / "LICENSE.txt", license_dir)
    return str(sdk)


def engine(host, version, stage, cache):
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = [f"--remap-path-prefix={ROOT}=vtm", f"--remap-path-prefix={cargo / 'registry/src'}=registry"]
    if WINDOWS:
        flags.append("-Ctarget-feature=+crt-static")
    elif not MAC:
        flags.append("-Clink-arg=-Wl,-rpath,$ORIGIN/lib")
    env = dict(os.environ, VTM_RELEASE_VERSION=version, VTM_DLSS_SDK=dlss(cache, stage),
               CARGO_TARGET_DIR=str(target), CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    if not WINDOWS and not any(" " in str(p) for p in (cargo, target)):
        env["CFLAGS"] = (env.get("CFLAGS", "") +
                         f" -ffile-prefix-map={cargo}/registry/src=registry -ffile-prefix-map={target}=target")
    if WINDOWS:
        # The cmake crate reads this toolchain file, so SDL uses the same static MSVC runtime as Rust.
        env["CMAKE_TOOLCHAIN_FILE_" + host.replace("-", "_")] = (TOOLS / "cmake/msvc-static-runtime.cmake").as_posix()
    # Keep MSVC's static CRT flag away from procedural macros built for the host.
    args = ["--target", host] if WINDOWS else []
    run("cargo", "build", "--release", "--locked", "-p", "vtm", "-p", "vtm-hd", "--bins", *args, env=env)
    for name in ("vtm", "vtm-hd"):
        shutil.copy2(target / (host if WINDOWS else "") / "release" / (name + EXE), stage)


def runtime(row, work, cache, stage):
    jdk = unpack(row, work, cache)
    if MAC:
        jdk /= "Contents/Home"
    jre = stage / "jre"
    run(jdk / "bin" / ("jlink" + EXE), "--add-modules", "java.base", "--strip-debug",
        "--no-man-pages", "--no-header-files", "--compress=zip-6", "--output", jre)
    src = TOOLS / "jre/patch/java.base"
    run(jdk / "bin" / ("javac" + EXE), "-nowarn", "--patch-module", f"java.base={src}",
        "-d", work / "classes", src / "java/lang/Math.java")
    # Only replace the nested holder. The enclosing Math class comes from the JDK.
    patch = stage / "jvm-patch"
    holder = Path("java/lang/Math$RandomNumberGeneratorHolder.class")
    dest = patch / "java.base" / holder
    dest.parent.mkdir(parents=True)
    shutil.copy2(work / "classes" / holder, dest)
    # The patch must match the runtime's fields, constructor and nest membership.
    def shape(*args):
        tool = jdk / "bin" / ("javap" + EXE)
        info = output(tool, "-p", *args).splitlines()
        details = output(tool, "-p", "-v", *args).splitlines()
        return [s for s in info if " native " not in s] + [
            s for s in details if s.startswith(("  flags:", "NestHost:"))
        ]
    original = shape("--module", "java.base", "java.lang.Math$RandomNumberGeneratorHolder")
    require(original == shape(dest), "Incompatible java.base patch")
    shutil.copy2(src / "java/lang/Math.java", patch)
    shutil.copy2(jre / "legal/java.base/LICENSE", patch)


def media(libs, work, cache, stage):
    rows = lock("deps/media.lock")
    lib = stage / "lib"
    lib.mkdir()
    src = unpack(rows["openal-soft"], work, cache)
    build = work / "al-build"
    prefix = work / "al-install"
    opts = ["UTILS", "EXAMPLES", "TESTS", "INSTALL_CONFIG", "INSTALL_HRTF_DATA",
            "INSTALL_AMBDEC_PRESETS", "INSTALL_EXAMPLES", "INSTALL_UTILS"]
    backend = "WASAPI" if WINDOWS else "COREAUDIO" if MAC else "ALSA"
    run("cmake", "-S", src, "-B", build, "-DCMAKE_BUILD_TYPE=Release",
        f"-DCMAKE_INSTALL_PREFIX={prefix}", "-DCMAKE_INSTALL_LIBDIR=lib",
        "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded", "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW",
        f"-DALSOFT_REQUIRE_{backend}=ON", *(f"-DALSOFT_{opt}=OFF" for opt in opts))
    run("cmake", "--build", build, "--config", "Release", "--parallel", JOBS)
    run("cmake", "--install", build, "--config", "Release")
    shutil.copy2(prefix / ("bin/OpenAL32.dll" if WINDOWS else "lib/" + libs[0]), lib / libs[0])

    ff = unpack(rows["ffmpeg"], work, cache)
    flags = [
        "--prefix=/usr/local", "--pkg-config=false", "--disable-everything", "--disable-programs",
        "--disable-doc", "--disable-network", "--disable-autodetect", "--disable-avdevice",
        "--disable-avfilter", "--disable-swscale", "--disable-swresample", "--disable-postproc",
        "--enable-protocol=file", "--enable-demuxer=bink", "--enable-decoder=bink,binkaudio_rdft,binkaudio_dct",
        "--enable-shared", "--disable-static", "--disable-gpl", "--disable-nonfree", "--disable-version3",
        "--disable-debug",
    ]
    if MAC:
        flags.append("--install-name-dir=@loader_path")
    if WINDOWS:
        # MSYS2 supplies sh and make. The compiler and linker are Visual Studio's.
        bash = Path(os.environ.get("MSYS2_ROOT", "C:/msys64")) / "usr/bin/bash.exe"
        flags += ["--toolchain=msvc", "--arch=x86_64", "--disable-x86asm", "--extra-cflags=-MT"]
        run(bash, "-c", 'export PATH=/usr/bin:$PATH; sh ./configure "$@" && make -j' + JOBS,
            "ffmpeg", *flags, cwd=ff)
    else:
        if not MAC and not shutil.which("nasm"):
            flags.append("--disable-x86asm")
        run("./configure", *flags, cwd=ff)
        run("make", "-j" + JOBS, cwd=ff)
    require("LGPL version 2.1 or later" in (ff / "config.h").read_text(), "Unexpected FFmpeg license")
    for folder, name in zip(("libavutil", "libavcodec", "libavformat"), libs[1:]):
        shutil.copy2(ff / folder / name, lib / name)


def verify(folder, version, libs):
    exe = folder / ("vtm" + EXE)
    require(output(exe, "--version") == f"vtm {version}", "Wrong packaged engine version")
    run(folder / ("vtm-hd" + EXE), "--help", stdout=subprocess.DEVNULL)
    run(folder / "jre/bin" / ("java" + EXE), "-Xshare:off",
        f"--patch-module=java.base={folder / 'jvm-patch/java.base'}", "-version")
    if not MAC:
        feature = "nvngx_dlss.dll" if WINDOWS else "libnvidia-ngx-dlss.so.310.9.16"
        require((folder / feature).is_file() and feature.encode() in exe.read_bytes(), "Missing DLSS support")
    if WINDOWS:
        imports = output("dumpbin", "/dependents", exe).lower()
        require(not re.search(r"vcruntime|msvcp14|api-ms-win-crt", imports), "Expected a static MSVC runtime")
    elif MAC:
        for binary in [exe, folder / "vtm-hd", *(folder / "lib").iterdir()]:
            run("lipo", binary, "-verify_arch", "arm64")
            for dep in output("otool", "-L", binary).splitlines()[1:]:
                require(dep.strip().startswith(("/usr/lib/", "/System/", "@loader_path/", "@rpath/")),
                        f"Non-portable dependency of {binary}: {dep}")
    else:
        require("[$ORIGIN/lib]" in output("readelf", "-d", exe), "Missing relative library path")
        for binary in [exe, folder / "vtm-hd"]:
            require("not found" not in output("ldd", binary), f"Missing dependencies for {binary}")
    # A separate process releases the DLLs before Windows removes the temporary tree.
    run(sys.executable, "-c", "import ctypes,sys; libs=[ctypes.CDLL(p) for p in sys.argv[1:]]",
        *(folder / "lib" / n for n in libs))


def portable_owner(entry):
    entry.uid = entry.gid = 0
    entry.uname = entry.gname = "root"
    entry.pax_headers.clear()
    return entry


def archive(stage, dist, name, version, libs):
    dist.mkdir(exist_ok=True, parents=True)
    suffix = ".zip" if WINDOWS else ".tar.gz"
    out = dist / (name + suffix)
    unpacked = stage.parent / "check"
    if WINDOWS:
        shutil.make_archive(str(out.with_suffix("")), "zip", stage)
        with zipfile.ZipFile(out) as z:
            z.extractall(unpacked)
    else:
        with tarfile.open(out, "w:gz") as tar:
            for item in sorted(stage.iterdir()):
                tar.add(item, arcname=item.name, filter=portable_owner)
        unpacked.mkdir()
        run("tar", "xzf", out, "-C", unpacked)
    verify(unpacked, version, libs)
    checksum(out)


def checksum(path):
    line = f"{digest(path)}  {path.name}\n"
    path.with_name(path.name + ".sha256").write_text(line, encoding="ascii", newline="\n")
    print(line, end="")


SOURCES_TXT = """Complete source of {name}

vtm/          The engine at the commit this package was built from, with its build script (tools/package.py) and
              pinned dependencies (Cargo.lock, tools/deps/media.lock, tools/jre/jre21.lock).
vendor/       Every Rust crate the build compiles, including the SDL 3 C sources. vtm/.cargo/config.toml points
              Cargo here, so Cargo needs no network for them.
third-party/  The unmodified upstream source archives of the shipped OpenAL Soft and FFmpeg libraries and of the
              Temurin JDK the bundled Java runtime is made from. Their SHA-256 sums are in the lock files above.

To rebuild the package, follow "Build from source" in vtm/README.md. tools/package.py reuses the archives in
third-party/ when they are copied to vtm/target/downloads/download/.
The NVIDIA DLSS runtime in the Windows and Linux packages is distributed by NVIDIA as a binary only.
"""


def sources(name, work, cache, dist):
    """Write the complete source of this build beside its archive: the repository at HEAD, the vendored Rust crates
    and the upstream source archives of OpenAL Soft, FFmpeg and the Temurin JDK."""
    if output("git", "status", "--porcelain"):
        print("warning: the source archive holds HEAD; uncommitted changes are not in it", flush=True)
    root = work / "src"  # A short path keeps the deepest vendored file below the Windows path limit.
    with tarfile.open(fileobj=io.BytesIO(subprocess.check_output(["git", "archive", "--prefix=vtm/", "HEAD"]))) as tar:
        extract(tar, root)
    config = root / "vtm/.cargo/config.toml"
    require(not config.exists(), "The repository has its own .cargo/config.toml")
    config.parent.mkdir(exist_ok=True)
    config.write_text('[source.crates-io]\nreplace-with = "vendored-sources"\n\n'
                      '[source.vendored-sources]\ndirectory = "../vendor"\n', encoding="utf-8", newline="\n")
    run("cargo", "vendor", "--quiet", "--locked", "--versioned-dirs", root / "vendor", stdout=subprocess.DEVNULL)
    third = root / "third-party"
    third.mkdir()
    for _, file, sha, url in [*lock("deps/media.lock").values(), lock("jre/jre21.lock")["sources"]]:
        shutil.copy2(fetch(cache / "download" / file, url, sha), third / file)
    (root / "SOURCES.txt").write_text(SOURCES_TXT.format(name=name), encoding="utf-8", newline="\n")
    out = dist / (name + "-source.tar.gz")
    with tarfile.open(out, "w:gz") as tar:
        tar.add(root, arcname=name + "-source", filter=portable_owner)
    checksum(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", help="release version, e.g. 0.1.0")
    parser.add_argument("--dist", type=Path, default=ROOT / "dist")
    gate = parser.add_mutually_exclusive_group()
    gate.add_argument("--gate", action="store_true", help="Build the offline Redemption Gate launcher for Windows x64")
    gate.add_argument("--gate-play", action="store_true", help="Build the direct Play button for the local Windows game")
    args = parser.parse_args()
    version = args.version
    part = r"(?:0|[1-9][0-9]{0,8})"
    require(re.fullmatch(rf"{part}\.{part}\.{part}", version) and version != "0.0.0", "Expected x.y.z >= 0.0.1")
    os.chdir(ROOT)
    if args.gate or args.gate_play:
        require(WINDOWS and platform.machine().lower() in {"amd64", "x86_64"}, "Gate packaging needs Windows x64")
        if args.gate_play:
            from gate_setup.build import local_play
            local_play(version, args.dist.resolve(), fetch)
            return
        from gate_setup.build import package_gate
        package_gate(ROOT, version, args.dist.resolve(), fetch, checksum)
        return
    if MAC:
        # Rust links for macOS 11.0. Build SDL, OpenAL Soft and FFmpeg for the same minimum, not the runner's version.
        os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0")
    host = output("rustc", "-vV").split("host: ")[1].splitlines()[0]
    require(host in HOSTS and host.split("-")[0] == platform.machine().lower().replace(
        "amd64", "x86_64").replace("arm64", "aarch64"), f"Unsupported native host {host}")
    require(not os.getenv("CARGO_BUILD_TARGET"), "Unset CARGO_BUILD_TARGET for native packaging")
    label, jdk, libs = HOSTS[host]
    name = f"vtm-{version}-{label}"
    cache = Path(os.environ.get("VTM_CACHE", ROOT / "target/downloads")).resolve()
    print(f"Building {name} on {host}", flush=True)
    with tempfile.TemporaryDirectory(prefix="vtm-") as tmp:
        work = Path(tmp)
        stage = work / "package"
        stage.mkdir()
        shutil.copytree(ROOT / "licenses", stage / "licenses")
        for path in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD_PARTY.txt"]:
            shutil.copy2(ROOT / path, stage)
        shutil.copy2(ROOT / "crates/vtm/about.txt", stage / "ABOUT.txt")
        if WINDOWS:
            shutil.copy2(TOOLS / "start-vtm.cmd", stage)
        usage = (TOOLS / "README.txt").read_text(encoding="utf-8").replace("@VERSION@", version)
        (stage / "README.txt").write_text(usage, encoding="utf-8")
        engine(host, version, stage, cache)
        runtime(lock("jre/jre21.lock")[jdk], work, cache, stage)
        media(libs, work, cache, stage)
        archive(stage, args.dist, name, version, libs)
        sources(name, work, cache, args.dist)


if __name__ == "__main__":
    main()
