[![VTM Redemption open-source game engine](site/media/vtm-redemption.png)](#highlights)

# Vampire: The Masquerade – Redemption

**VTM Redemption** (VTMR) is an open-source Rust engine for the 2000 PC role-playing game. Play the original campaign or LAN multiplayer using your own installed game files. Native builds target Windows, Linux and macOS.

[Releases](https://github.com/Vampire-The-Masquerade/VTM-Redemption/releases) · [Install](#install) · [Features](#highlights) · [Build from source](#build-from-source) · [FAQ](#faq) · [Game on Wikipedia](https://en.wikipedia.org/wiki/Vampire:_The_Masquerade_%E2%80%93_Redemption) · [Report a bug](https://github.com/Vampire-The-Masquerade/VTM-Redemption/issues/new)

[Download the latest release](https://github.com/Vampire-The-Masquerade/VTM-Redemption/releases/latest) for Windows, Linux or Apple Silicon Macs.

## Graphics comparison

See the same scenes with graphics enhancements off and on. The final seven seconds compare native rendering and NVIDIA DLSS Quality. Both sides use Ultra ray tracing in that shot.

https://github.com/user-attachments/assets/20f1ce5d-06a2-4765-8c10-1268d08519b9

[Watch the full-quality video with optional captions](https://vampire-the-masquerade.github.io/VTM-Redemption/#video) · 1920 × 1440 · 35 seconds

| 640 × 480 · Original textures | 1600 × 1200 · HD textures |
|:---:|:---:|
| [<img src="site/media/monastery-classic.png" width="500" alt="Christof and an archer in the torchlit monastery with ray tracing off">](site/media/monastery-classic.png) | [<img src="site/media/monastery-enhanced.png" width="500" alt="The same view with Ultra ray tracing and sharper detail on Christof’s shield and the stone walls">](site/media/monastery-enhanced.png) |

The same frame in Monastery 3 on Linux, with the interface hidden. Compare Christof’s shield and the stonework by the flame. The enhanced view also uses 16× anisotropic filtering, sharpening and Ultra ray tracing.

### HD textures and interface

| Original | HD with Real-ESRGAN |
|:---:|:---:|
| [<img src="site/media/convent-original.jpg" width="500" alt="Christof in the convent with the original textures and a soft, blocky status bar">](site/media/convent-original.jpg) | [<img src="site/media/convent-hd.jpg" width="500" alt="The same view with sharper wood, stone and cloth and a crisp status bar">](site/media/convent-hd.jpg) |
| [<img src="site/media/inventory-original.jpg" width="500" alt="The inventory open with the original art and a jagged sword icon">](site/media/inventory-original.jpg) | [<img src="site/media/inventory-hd.jpg" width="500" alt="The same inventory with crisp frames and a smooth sword icon">](site/media/inventory-hd.jpg) |
| [<img src="site/media/weapons-original.png" width="500" alt="Three sword icons with jagged, blurry blades">](site/media/weapons-original.png) | [<img src="site/media/weapons-enhanced.png" width="500" alt="The same three sword icons with smooth, sharp blades">](site/media/weapons-enhanced.png) |

The same frame at 1920 × 1440 with ray tracing off, and three inventory icons enlarged four times. See [how to generate the HD images](#optional-hd-textures-and-interface).

## Highlights

- **Ardan’s Chantry** — Improved movement now handles the last step on level 2. Loading a save after the gate opens on level 3 keeps the way to level 4 clear in both movement modes.
- **Graphics** — Choose native resolution, classic 4:3, supersampling, sharpening and smoother lighting in **Options → Display → Advanced → Image Quality**. **F10** compares settings with enhancements off. **F12** shows frame rate.
- **HD interface** — Run `./vtm-hd` once to upscale the menus, status bar, item icons and cursor along with the world textures.
- **Ray tracing and NVIDIA DLSS** — On Windows and Linux, **F9** toggles ray tracing on supported Vulkan GPUs. **F11** toggles DLSS on compatible NVIDIA hardware.
- **Key bindings** — Rebind every shortcut in **Options → Controls → Key bindings**, with up to two keys or extra mouse buttons for each action.
- **Pathfinding** — Enable **Improved movement** in **Options → Controls** to steer around obstacles while keeping your destination.
- **Gameplay fixes** — Rotating doors update collision bounds. Closing a letter restores the status bar if previously open.
- **LAN multiplayer** — Host or join games, including Storyteller sessions, under **Multiplayer → LAN**.

## Install

1. Back up `SaveGames` and `Crypt`. The engine shares saves and multiplayer characters with the original PC game.
2. Download your platform archive from the release assets. Java and media libraries are included.
3. Extract the **contents** into a writable game folder beside `Resource.nob`, `Codex.nob` and `classes.zip`. Launch from there.

| Platform | Archive ending | Launch |
|---|---|---|
| Windows x64 | `windows-x86_64.zip` | Double-click `start-vtm.cmd` |
| Linux x64 | `linux-x86_64.tar.gz` | Run `./vtm` in a terminal |
| macOS on Apple Silicon | `macos-arm64.tar.gz` | Run `./vtm` in Terminal |

Each archive has a matching `.sha256` checksum. The Mac build has no Apple notarization. Each platform also has a `-source.tar.gz` with the complete source it was built from.

### Optional HD textures and interface

In the game folder, run `./vtm-hd` (`.\vtm-hd.exe` in Windows PowerShell). It upscales the world textures, menus, status bar and icons into `HD/` and preserves the original archives. The game uses them the next time it starts.

For the sharpest result, first download [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0) (`realesrgan-ncnn-vulkan-…` for your system) and unpack it into the game folder. `vtm-hd` finds it there and uses your GPU. This can take an hour or more. You can stop at any time and run `./vtm-hd` again to carry on. Without Real-ESRGAN, a built-in resize finishes in minutes.

- If macOS blocks the downloaded upscaler, run `xattr -dr com.apple.quarantine realesrgan*` in the game folder.
- To keep an original image, add its name from `HD/manifest.tsv` to `HD/exclude.txt` and run `./vtm-hd` again.
- `./vtm-hd review` builds a page that compares every image with its original. `./vtm-hd --help` lists the options.

## Build from source

Install [Rust through rustup](https://rustup.rs/), Python 3.10+, CMake, Git and curl. Rustup reads the pinned toolchain automatically.

- **Ubuntu** — Run `sudo apt update && sudo apt install $(cat tools/ubuntu-packages.txt)`.
- **Windows** — Install Visual Studio 2022 with Desktop development with C++ and MSYS2 in `C:\msys64`. In MSYS2 run `pacman -S --needed make diffutils`. Build from the **x64 Native Tools Command Prompt** with MSVC Rust. Use `python` in place of `python3`.
- **Mac** — Install Xcode Command Line Tools with `xcode-select --install`.

From the repository root, run `python3 tools/package.py 0.1.0`. Replace the version as needed. This downloads dependencies, builds for the current host, checks the package and writes the archive and checksum to `dist/`.

## FAQ

**Is this an official remaster?** No. This independent engine requires the original *Redemption* data. It cannot run *Bloodlines*.

**Can I play in a widescreen window?** Run `./vtm --res 1920x1080 -window` or `start-vtm.cmd --res 1920x1080 -window` on Windows.

**Do I need Wine or Proton on Linux?** No. The engine runs natively.

**Do I need an RTX card?** No. Ray tracing and DLSS are optional.

## Draft a GitHub release

Update **Highlights** and **Install** above for the release notes. Open [Draft release](https://github.com/Vampire-The-Masquerade/VTM-Redemption/actions/workflows/release.yml), select **Run workflow** and enter a version or leave it blank for the next patch (initially `0.0.1`).

After all three builds pass, check the draft and twelve assets under **Releases**. Follow the [release checklist](AGENTS.md#before-publishing) before publishing manually.

## Credits and license

Independent project unaffiliated with the game's owners. Engine licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Original game artwork shown in screenshots belongs to its respective owners. See [third-party notices](THIRD_PARTY.txt).
