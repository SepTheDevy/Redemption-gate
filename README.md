# Redemption Gate

**Vampire: The Masquerade – Redemption**, rebuilt as a turn-based game on tabletop-style dice rules.

Redemption Gate is an unofficial fork of [VTM Redemption](https://github.com/Vampire-The-Masquerade/VTM-Redemption) (VTMR), an open-source Rust engine for the 2000 PC role-playing game. That project brought the game to modern computers. This fork adds a second way to play it: the whole story again, turn by turn, with dice you can read.

**[Download the latest release](https://github.com/SepTheDevy/Redemption-gate/releases/latest)** (Windows)

[Install](#install) · [What it does](#highlights) · [Controls](docs/CONTROLS.md) · [FAQ](#faq) · [Build from source](#build-from-source)

You need your own copy of the English game, from Steam or GOG. No game files are included.

## Highlights

### The story, turn by turn

- Redemption's campaign on its original maps, with its people and its story: Prague, the Silver Mines, Vienna, Prague again, London and New York.
- Three endings, and you can play through to any of them.
- Conversations, merchants, quests, traps, locked doors, havens, a map and a journal.
- Torches, the waterwheel, the grate puzzle and the other set pieces work as part of the turns.
- Walk about freely between fights, or switch to turn-based exploring at any time to creep, set an ambush or slip past.

### Dice and rules

- Pools of ten-sided dice against a difficulty, in the style of the tabletop game's Dark Ages rules.
- Initiative is rolled each round. You can delay your turn to act later.
- Attack, then the defender parries, dodges or blocks, then damage and soak. Bashing, lethal and aggravated wounds, wound penalties and fever.
- Aim at a body part (body, head, arm, leg, hand, eye or heart), or through a gap in the armour.
- Act more than once in a turn. **Combine** strings up to four moves together, each one costing dice.
- Hover a result to see every die, or open the full combat log.
- When you start a new game, choose whether every ten is rolled again (the default) or only specialties do, and normal or doubled health.

### A screen built for turns

- Party on the left, turn order at the top, a round map, a target plate with your chance to hit, the combat log and a hotbar.
- One click walks up and strikes. **Shift** only walks, **Ctrl** only attacks, and right-click lists each attack with its chance, or the reason you cannot.
- A hotbar you fill yourself. It starts with four rows (two to four), with sections you can resize and a lock.
- Every command can be rebound, two keys each, with presets for Baldur's Gate 3 habits or the older keys.
- Orders given while someone is still walking are kept. Other turns play at three speeds, and **Space** hurries them.
- The interface is drawn at your screen's real resolution and scales from 80% to 200%. Saving happens in the background.
- The bag, character sheet, map, journal and menus still use the older look.

### Disciplines, powers and firearms

- Potence, Celerity, Awe, Lure of Flames, Shambling Hordes (raise the fallen to fight for you) and more, paid for in blood and Willpower.
- Learn new ones from scrolls, and train at your haven with experience.
- In London and New York, firearms: aimed shots, reloading, bursts, automatic fire and strafing.

### Gear, gems and relics

- Weapons and five classes of armour, in five grades from Common to Relic, each with its own bonuses and sockets.
- Gems to fit, pair, recut and be cursed by. The **Armoury** compares a change over five rounds before you commit.
- Techniques and wonders: rare effects your gear sets off in the right conditions, and cursed links with a price.
- Eight named relics. Each exists once in a campaign and changes how one move works.
- Old finds and plain weapons have habits of their own. Weapons and armour do not stack, and you can drop things and come back for them.
- What you find differs from one campaign to the next.

### Enemies that think

- They flank, use doorways and cover, plan as a group and shout their orders.
- They lose their nerve: they run, give up or go wild.
- Factions fight in their own ways, and each boss has a rule to learn.
- **Settings → Enemies**: Story, Standard or Ruthless. This changes how cleverly they play, never their numbers.

### Looks and sound

- Weather and lighting set for fifteen places, with a lighting editor on **F7**.
- Blue night in the windows, and faces lit from their original painted shading.
- Optional HD textures from your own copy of the Neural Redemption pack.
- Ray tracing from Off to Ultra, and NVIDIA DLSS on RTX cards.
- Sound that comes from where things are, is muffled by walls and echoes underground.
- The original voices and animations, with lips that move in combat speech.

### The engine underneath

VTMR's real-time campaign and LAN multiplayer are still in the source. The Gate installer starts the turn-based game.

## Install

### What you need

| | |
|---|---|
| The game | Your own English copy of *Vampire: The Masquerade – Redemption* (Steam or GOG) |
| System | Windows 10 or 11, 64-bit, with .NET Framework 4.8 (part of current Windows) |
| Graphics | A current driver with Vulkan. An RTX card is only needed for DLSS |
| Disk | 3 GB free, or 5 GB with HD textures |

### Steps

1. Install the original game from Steam or GOG.
2. Download `Redemption-Gate-…-Windows-x64.zip` from the [latest release](https://github.com/SepTheDevy/Redemption-gate/releases/latest) and extract it anywhere.
3. Run **Redemption Gate.exe**. It looks for your game by itself.
4. If it does not find it, do any one of these:
   - press **Browse** and pick `Vampire.exe` in your game folder,
   - drag the game folder, or `Vampire.exe`, onto the window,
   - or drag either of them straight onto **Redemption Gate.exe**, and it installs at once.
5. Press **Set up & play**. The first setup takes a few minutes.

There is nothing else to install. The engine and the tools setup needs are inside the EXE, and setup works offline.

Setup keeps a copy of the launcher in your Windows profile and puts **Redemption Gate** on your desktop and in the Start menu, so you can delete the download afterwards. Untick the box if you would rather not. **Your original game is only read, never changed**, and its saves are left alone.

### HD textures (optional)

Get the *Neural Redemption* v1.0 ZIP yourself and leave it in your Downloads folder or in the game folder. Setup finds it. You can also press **Choose ZIP** or drag the ZIP onto the window.

### Updating, saves and uninstalling

- **Update:** close the game and run the EXE from the newer release. Your saves stay.
- **Repair:** the **Repair** button rebuilds the game files without touching your saves.
- **Saves:** press **Open saves**, or look in `%LOCALAPPDATA%\Redemption Gate\Campaign\PragueSaves`.
- **Uninstall:** back up your saves, delete the two shortcuts, then delete `%LOCALAPPDATA%\Redemption Gate`.

### If Windows warns you

The EXE is an unsigned fan build, so Windows SmartScreen may say it "protected your PC". Download it only from this repository's Releases page. To check your download, compare the result of this with the `.sha256` file published beside it:

```powershell
Get-FileHash .\Redemption-Gate-*-Windows-x64.zip
```

Then choose **More info → Run anyway**.

## FAQ

**Is this official?** No. It is a fan project.

**Which version of the game do I need?** The English one. Setup checks for `Levels.nob` and `Local_Eng.nob`.

**Does it run on Mac or Linux?** The Gate installer is for Windows. The turn-based game has only been played on Windows.

**Something went wrong.** Press **Repair** in the launcher to rebuild the game files, and **Setup log** to see which step failed. The log can contain folder names from your PC, so read it before you share it.

**Can I change the keys?** Yes, press **F11**. See the [controls guide](docs/CONTROLS.md).

## Build from source

**The Windows installer.** You need the pinned Rust toolchain, Python 3.11 or newer, CMake, the Visual Studio C++ Build Tools and the NVIDIA DLSS SDK. Run `python tools/package.py <version> --gate` from the repository root. The full list is in [tools/gate_setup/BUILD.md](tools/gate_setup/BUILD.md).

**The engine alone** (Windows, Linux or macOS). Run `python3 tools/package.py <version>`, with the tools listed in [VTMR's instructions](https://github.com/Vampire-The-Masquerade/VTM-Redemption#build-from-source).

## Credits and license

- The engine is [VTM Redemption](https://github.com/Vampire-The-Masquerade/VTM-Redemption) by its authors. This fork would not exist without their work.
- Licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as upstream. See [third-party notices](THIRD_PARTY.txt).
- NVIDIA RTX™. Uses the NVIDIA DLSS SDK.
- *Vampire: The Masquerade* and related names are trademarks of Paradox Interactive AB. *Redemption* was made by Nihilistic Software and published by Activision. This project is not affiliated with or endorsed by any of them, and contains none of the game's files.
