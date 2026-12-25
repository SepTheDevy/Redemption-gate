# Offline Windows launcher

Run `python tools/package.py 1.1.0 --gate` at the repository root. The Windows ZIP in `dist` is the file to share. Its companion `.sha256` checks the whole archive. The existing local Play command and the generic release packages remain independent.

## Local Play button

Run `python tools/package.py 1.1.0 --gate-play` to build `dist/Launcher/Redemption Gate.exe` for the local game. It runs the engine in its parent folder with the Data and PragueSaves folders found there. Keep this button in place when updating the engine. Extract the shareable ZIP separately because its installer uses a different Windows profile.

For a save check, build with `--dist` pointing to an isolated copy. Run its local launcher with `--verify-slot 2` and inspect VerifySlot.log. The game reads the copied slot and stages the load in a disposable profile.

## Builder requirements

- Windows x64, Python 3.11 or newer, curl, the pinned Rust toolchain, Visual Studio C++ Build Tools, CMake and the .NET Framework 4.8 compiler.
- Set `VTM_DLSS_SDK` to the SDK pinned by `tools/dlss/dlss.lock`. The local graphics build cache in `target/render25/sdk/dlss` also works.
- Follow [the media rebuild notes](notices/REBUILD.txt) once for OpenAL Soft, FFmpeg and LAME. Keep the three corresponding source archives in that cache. The builder checks their digests.
- The builder downloads the pinned Windows Python embed archive, inflate64 wheel and source on the first build. Subsequent builds reuse `target/gate-portable`. The game installation and Neural Redemption are never build inputs.

## Finding the game

`finder.cs` looks for the game through the Steam library list, the GOG registry entries and the usual install folders. The launcher also takes a game folder, any file inside it or a Neural Redemption ZIP as a bare argument, which is what dragging onto the EXE does. After a successful setup it copies itself to `%LOCALAPPDATA%\Redemption Gate` and adds desktop and Start menu shortcuts unless the box is unticked or `--no-shortcut` is given.

## Acceptance

Run `python -m unittest discover -s tools/tests -p "test_gate*.py"`. Extract the ZIP to an empty folder and set up from an English installation into an isolated profile. `--prepare-only` waits for setup to finish without opening the launcher or the game.

```powershell
$qa = Join-Path $PWD 'Gate QA'
& '.\Redemption Gate.exe' --prepare-only --profile "$qa" --game "<game folder>" --original | Out-Null
if ($LASTEXITCODE) { throw 'Setup with original textures failed' }
& '.\Redemption Gate.exe' --prepare-only --profile "$qa" --game "<game folder>" --auto | Out-Null
if ($LASTEXITCODE) { throw 'Setup with automatic textures failed' }
```

Then render the first screen a new player sees. Write these lines to `hud.ui` in an empty folder, all of them before anything else, because a later `new-screen`, `settings` or `save` line starts the test over with empty settings:

```text
new-screen
settings <qa>/Campaign/PragueSaves
size 2560x1600
wait 6000
shot mine
```

From that folder run the installed engine, `<qa>/Runtime/<id>/RedemptionGate.exe`, with `silver-mines <qa>/Campaign/Data --prague-profile --main-menu --verify --new-screen --ui-script hud.ui`. Look at `target/ui-script/hud/mine.png`: the hotbar has four rows. Start the game once by hand as well and load a slot.

The launcher's own `--verify` still runs checks written for the old screen and fails on them, so it is not an acceptance step.

With a local Neural Redemption v1 pack beside Levels.nob, confirm the second log reports Neural Redemption. Check `Setup.log`, the menu backdrop, file counts and saves. Repeat with `--repair` and compare save hashes. Run it once without `--game`, from a folder that is not the game, to check that Steam or GOG is found. Diagnostic modes never write shortcuts. Never include a test profile or diagnostic log in the ZIP.

[Player instructions](README.txt) are included in the archive. The normal launcher uses the current Windows profile, a separate per-build engine directory and one shared Campaign folder for this mod.
