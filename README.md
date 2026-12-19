# vtm

A native Rust engine for **Vampire: The Masquerade – Redemption**. Bring your own installed copy of the game. The packages include the engine, HD texture tool, media libraries and Java runtime.

## Highlights

- **Graphics** — Choose native resolution, classic 4:3, supersampling, sharpening and smoother baked lighting in **Options → Display → Advanced → Image Quality**. Press **F10** to compare with the original settings and **F12** to see frame rate.
- **Lighting and upscaling** — On Windows and Linux, try ray tracing on supported Vulkan GPUs or DLSS/DLAA on compatible NVIDIA hardware. **F9** toggles ray tracing and **F11** toggles DLSS.
- **Movement** — Turn on **Improved movement** in **Options → Controls** to let characters steer around obstacles while keeping their destination.
- **Gameplay fixes** — Rotating doors now update their collision bounds. Closing a letter restores the status bar if it was open.
- **Multiplayer** — Host or join a LAN game, including Storyteller sessions, through **Multiplayer → LAN**.

## Install

1. Back up `SaveGames` and `Crypt`. vtm shares these folders with the original game.
2. Download the archive below for your system. Extract **its contents** into the writable game folder containing `Resource.nob`, `Codex.nob` and `classes.zip`.
3. Start the engine from that folder. No separate Java installation is needed.

| System | Archive ending | Start |
|---|---|---|
| Windows x64 | `windows-x86_64.zip` | Double-click `start-vtm.cmd` |
| Linux x64 | `linux-x86_64.tar.gz` | Run `./vtm` in a terminal |
| macOS on Apple Silicon | `macos-arm64.tar.gz` | Run `./vtm` in Terminal |

The Mac build is a command-line package without Apple notarization. Each archive has a matching `.sha256` file.

For optional HD textures, run `./vtm-hd generate --install . --upscaler builtin` in the game folder. On Windows use `.\vtm-hd.exe`. The tool writes to `HD/` and leaves the original archives intact.

## Build from source

Install [Rust through rustup](https://rustup.rs/), Python 3.10+, CMake, Git and curl. Rustup reads the pinned toolchain from this folder. Building needs internet access to fetch dependencies. Game files are only needed to play.

- **Ubuntu** — Run `sudo apt update && sudo apt install $(cat tools/ubuntu-packages.txt)`.
- **Windows** — Install Visual Studio 2022 with Desktop development with C++ and MSYS2 in `C:\msys64`. In MSYS2 run `pacman -S --needed make diffutils`. Build from the **x64 Native Tools Command Prompt** with MSVC Rust. Use `python` in place of `python3`.
- **Mac** — Install Xcode Command Line Tools with `xcode-select --install`.

From the repository root, run `python3 tools/package.py 0.1.0`. Replace the version as needed. This builds for the current host, checks the extracted package and writes the archive and checksum to `dist/`.

## Draft a GitHub release

1. Update **Highlights** above. The workflow copies **Highlights** and **Install** into the release notes.
2. Open **Actions → Draft release → Run workflow** and select the branch. Enter a version such as `0.1.0`, or leave it blank for the next patch after the highest numeric tag. With no tags it starts at `0.0.1`.
3. When all three native builds pass, open **Releases**. Check the draft, its three archives and their checksums. Test each package with a game install and review the redistribution checklist in [AGENTS.md](AGENTS.md) before publishing.

The workflow uses the repository token. Only the draft job requests write access. Publishing is manual.

## Credits and license

Independent project unaffiliated with the game's owners. No game assets are included. The engine is available under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). See [third-party notices](THIRD_PARTY.txt) for bundled components.
