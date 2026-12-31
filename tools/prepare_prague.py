"""Prepare the user's loose Prague media for the local chapter. Do not distribute game data."""
import argparse
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
from zipfile import ZipFile
import zlib

DATA = Path(__file__).resolve().parents[1] / "dist" / "Data"
DIALOGUE = (
    "40_1_MeetVukodlak", "40_1_MeetVukodlakFight", "40_1_MeetVukodlakDiablerize", "40_1_Drop", "40_1_LibussaHelp", "40_1_LibussaGo", "40_1_Zulu", "40_1_Wall1", "40_1_Wall2", "40_1_Wall5", "40_1_Wall6", "40_1_Wall7", "40_1_Wall8", "40_1_Wall10", "40_1_Wall11",
    "40_1_LibussaCrazed",
    "37_4_MeetFred", "37_4_FredReturn", "37_4_FindPalette", "38_1_MeetAlexandra", "38_1_AlexandraReturn", "38_1_AfterGoons", "38_1_WherePainting", "38_1_NoInvite", "38_1_EnterFactory", "38_1_MeetOrsi", "38_1_OrsiToss", "38_1_TripletsReturn", "38_1_Triplets",
    "36_1_Smack", "36_1_Entry", "36_1_ThorneGone", "36_1_GeorgeReturn", "36_1_Thorne", "36_1_PinkExposed", "36_1_BigAl", "36_1_AlSneak", "36_1_AlSquat", "36_1_AfterAlAttack",
    "33_2_MeetDev", "33_2_DevReturn", "36_1_GetCodes", "36_1_DevReturn", "35_1_EnterSewers", "35_1_Artwork", "35_1_ThirdRail", "35_1_Lake", "35_1_Chamber", "35_1_AttachTrans",
    "33_1_MeetGeorge", "33_1_GeorgeReturn", "33_1_Homeless", "33_1_Homeless1", "33_1_Homeless2", "33_1_Homeless3", "33_1_Homeless4", "33_2_SabbatAttack", "33_2_SaveSamuel", "35_1_Hank", "37_4_MeetEmelia", "37_4_MeetEmeliaNoPink", "37_4_SecondEmelia", "37_4_EmeliaGoodbye",
    "32_1_Stowaways", "32_1_InterpolDie", "32_1_LilyIdent", "32_1_Nightmare",
    "30_1_TowerIntro", "30_1_FindHeart", "31_1_SetiteGuard", "31_1_Barter", "31_1_HeartChoice", "31_1_AfterFight1", "31_1_AfterFight",
    "29_1_Proposition", "29_1_MeetLily", "29_1_LilyClue", "29_2_Worship", "29_2_Setites", "29_2_Lucretia", "29_2_NotDead",
    "28_1_LondonIntro", "28_1_BartenderMenu", "28_1_MeetPink1", "28_1_Mugger", "28_4_AfterFirstCurio", "28_4_BrothelLocation", "28_4_Feeding", "28_4_FirstOtto", "28_4_MeetSumner", "28_4_MeetSumner2", "28_4_OutsideTheatre", "28_4_PinkModern", "28_4_SecondSumner", "28_4_SecondSumner2", "28_4_Update",
    "27_2_Basement", "27_2_Father", "27_2_Gun", "27_2_Lap1", "27_2_Lap2", "27_2_MeetMembers", "27_2_Relics",
    "27_2_FirstMember",
    "25_1_VysehradMob", "25_1_Revenants", "25_1_Final",
    "25_1_Ecaterina",
    "20_1_Orvus", "22_5_Orvus", "23_1_ReturnJournal", "23_1_Entryway", "23_1_FindArcanulum", "23_1_Etrius1", "23_1_Etrius2", "23_1_Etrius3", "23_1_Gargoyles", "23_1_Virstania", "23_1_Labs", "23_1_Library",
    "22_1_Orsi", "22_1_SerenaCorpse", "22_1_Freedom", "22_1_AinkurnRoom", "22_1_WarRoom", "22_1_Teutonic",
    "21_1_Portraits", "21_1_Shadows", "21_1_DarkHunter", "21_1_MeetLuther", "21_1_LutherReturn", "21_1_Captured",
    "20_1_Friedrich", "20_1_Triplets", "20_5_EnterParty", "20_5_MeetOrsi", "20_5_OrsiMission", "20_5_OrsiReturn", "20_5_KaziReturn", "20_1_HausLook", "20_1_HausGate",
    "18_1_Ecat", "18_1_Leave", "18_1_Leave2",
    "17_1_EnterChantry", "17_1_Tree1", "17_1_Prisoners", "17_1_Erik", "17_1_Ardan", "17_1_ArdanDeath", "17_1_Tree2", "17_1_Lab",
    "15_1_Derelict", "15_1_Vaclav", "15_1_AfterVaclav", "15_1_PrinceReturn", "15_1_ReturnArm",
    "15_1_S&C", "14_1_MissingWindow", "14_1_Missing", "14_1_Missing2", "14_1_Brandl", "14_1_BrandlReturn", "11_1_Josef1", "11_1_Josef2", "11_1_Josef3", "15_1_Josef1", "15_1_Josef2", "15_1_Josef3", "15_1_Josef4", "15_1_EcatBlood",
    "11_1_Mendel1", "11_1_Mendel1Return", "11_1_Mendel2", "11_1_Shem", "15_1_Serena", "11_1_GarinolReturn",
    "8_4_Visit", "9_1_Golem", "8_1_Ecat", "8_1_EcatReturn2", "8_1_EcatReturn3", "11_1_TooLate",
    "8_1_Mission1", "8_1_Mission2", "8_2_Cainite2", "8_2_Strange", "8_2_Capp", "8_2_Cainite1", "8_2_Floor", "8_2_Study", "8_2_Key1", "8_2_Key2", "8_2_Skull", "8_2_Mercurio", "8_1_Apology", "8_2_Fragment", "8_2_Journal", "8_2_MercJournal", "8_2_Return", "8_2_Fight",
    "7_7_Fealty", "7_7_Fealty2", "7_7_CosmasReturn", "8_1_EcatReturn1", "7_8_Converse", "7_8_Haven", "7_8_TrainFeed", "7_8_TrainFeedAfter", "7_8_Visit",
    "7_4_Awaken",
    "6_1_Anezka", "6_1_Geza2", "7_1_Attack", "7_1_HearAttack", "7_1_ConventAttack", "7_1_Ecaterina", "7_4_Love",
    "3_1_Collapse", "3_3_C&A", "4_1_AnezkaHeal", "4_1_AnezkaPray", "4_1_Knights",
    "4_1_Bartender", "4_1_OutsideUnorna", "4_1_OutSmithy", "4_1_GateKnights",
    "4_1_Geza", "4_1_Geza2", "4_1_Smithy", "4_1_Stranger",
    "4_1_Unorna", "4_1_UnornaFirstGoodbye", "5_1_GateKnights", "5_1_Ahzra", "5_1_AhzraDeath", "5_1_Locket",
    "6_1_Geza1", "6_1_GateKnights",
    "4_1_SmithyAfterUnorna", "5_1_RatAttack", "5_1_Shield", "6_1_Bartender", "6_1_Residents", "6_1_Smithy", "6_1_Unorna", "6_1_UnornaAsk", "7_1_Geza", "8_1_Unorna", "8_2_Wounds",
    "10_2_LibussaRant1", "10_2_LibussaRant2", "10_2_LibussaRant3", "10_2_LibussaRant4", "11_1_TooLate2", "11_1_UnornaLetter", "28_4_PinkFast",
)
MUSIC = "Prague_JosefTunnels DA_Boss_3 RedemptionTheme Prague_SilverMines Prague_Petrin Anezka_Theme DA_Conversation_1 DA_Conversation_2 DA_MagicStore_1 DA_PubTheme DA_WeaponStore Prague_Hub Prague_Hub2 Haven Prague_NQGolem Prague_ArdanChantry Vienna_Hub Vienna_Orsi Vienna_Stephansdom DA_Boss_1 Vienna_Teutonic DA_MagicStore_2 Vienna_Haus Prague_Vysehrad Christof_Theme MD_ChristofTheme2 London_Society London_Hub London_ClubTen_Outside London_ClubTen MD_MagicStore MD_Conversation_1 MD_Conversation_2 MD_WeaponStore_1 MD_Boss_2 London_Brothel London_Setite London_Tower MD_Hunter NYC_Hub_Rap NYC_Hub MD_NewAge NYC_Sewers MD_HipDaddy NYC_Giovanni MD_Boss_1 NYC_Factory MD_Boss_4 NYC_Cathedral RedemptionTheme_Modern DA_Boss_1_Modern DA_Boss_2 MD_BeterGit MD_Boss_3 MD_ChristofPrelude MD_TheFly"
AMBIENT = "wetCave_amb towerOfLondon_amb amb_night_crickets amb_roomTone_med crowd_fourStags_amb gentleBirds_amb smithy_amb stThomas_amb village_day_amb waterAndWind_amb magicalHum_amb village_night_amb wind_eerie_amb wind_whistly_amb amb_night_crickets_02 amb_snow_wind creakingBuilding_amb orsiParty_amb crowd_greenFrog_amb amb_roomTone_large amb_hausdehexe amb_pragueInFlames amb_cathedralCrumble bloodPump_amb amb_londonStreet harbor_city_amb clubTenebrae_amb amb_industrialRoom amb_rainfall_medium amb_setiteTemple snakePit_amb amb_cargoShip city_lightTraffic_amb crowd_timesSquare_amb city_heavyTraffic_amb unorna_amb sewer_amb nosferatu_amb factory_amb amb_heartbeat amb_emptyViennaHouse amb_laboratory amb_monastery amb_rainfall_heavy amb_silverMine cathedralOfFlesh_amb thunderstorm_amb wind_heavy_amb"


def voices(data=DATA):
    with ZipFile(data / "Resource.nob") as scripts, ZipFile(data / "Local_Eng.nob") as english:
        # These two action cues have no rows in the English table.
        table = {"christof_39_1_2502": "Christof_Grunt_11", "christof_39_1_2503": "Christof_Grunt_14"}
        for line in english.read("strings/game.nvo").decode("cp1252", "replace").splitlines():
            parts = line.split(None, 2)
            if len(parts) == 3:
                table[parts[0].lower()] = parts[1]
        keys = {"Christof_5_1_113", "Christof_4_1_52"}
        for conv in DIALOGUE:
            source = scripts.read("conversations/" + conv + ".nco").decode("cp1252", "replace")
            keys.update(re.findall(r"^\s*(?:LINE|ANSWERGOTO|ANSWERRETURN):\s+(\S+)", source, re.MULTILINE))
        # The smith's question about being honest was cut before anyone recorded it.
        return sorted({table[key.lower()] for key in keys if key.lower() != "jiri_4_2_59"})


def called(data=DATA):
    """Lines which the original scripts play without a conversation, such as a greeting or a shout.

    Not every one of them was recorded, so a missing file is no error.
    """
    names = set()
    with ZipFile(data / "Codex.nob") as scripts:
        for entry in scripts.namelist():
            if entry.lower().endswith(".class"):
                names.update(re.findall(rb"[A-Z][A-Za-z0-9]{1,20}_\d{1,2}_\d{1,2}_\d{1,4}(?![\w])", scripts.read(entry)))
    return {name.decode("ascii").casefold() for name in names}


def tracks(dialogue, data=DATA):
    with ZipFile(data / "Local_Eng.nob") as english:
        embedded = {Path(p).stem.casefold() for p in english.namelist()
                    if p.lower().startswith("sounds/voice/") and p.lower().endswith(".wav") and english.getinfo(p).file_size > 44}
    # Silent choices, a caption-only line, and Orsi's embedded fall scream.
    external = [key for key in dialogue if key.casefold() not in embedded and key not in {"Christof_16_1_2501", "Christof_20_1_698", "Christof_39_1_2551", "Christof_39_1_2552", "Orsi_39_1_2504"}]
    papers = ["Anezka_10_1_454", "Ardan_17_4_597", "Orsi_20_3_712", "Garinol_8_2_369", "Mercurio_8_3_384"]
    papers.extend(f"Urdo_26_3_{i}" for i in range(905, 909))
    papers.extend(f"Libussa_26_3_{i}" for i in range(909, 913))
    return [("Dialog", external + papers + ["Society1_27_2_946", "Society1_27_2_947", "UnkSociety_27_3_952", "Maynard_27_3_953", "Leo_27_3_954", "Leo_27_3_955", "Leo_27_3_956", "Leo_27_3_957", "Leo_27_3_958", "Leo_27_3_959", "Leo_27_3_960", "Anezka_14_1_522", "DABart2_20_3_706", "Luther_21_1_776", "Christof_39_1_1487", "MDVict1_40_4_1551"]), ("Music", MUSIC.split()), ("StereoAmbient", AMBIENT.split())]


def sound_files(root, data=DATA):
    """Resolve the loose tracks only. Never copy a player's full Sounds tree."""
    dialogue = voices(data)
    pairs = []
    for folder, names in tracks(dialogue, data):
        source = root / "Sounds" / folder
        files = {path.name.casefold(): path for path in source.iterdir() if path.is_file()}
        if folder == "Dialog":
            packed = {name.casefold() for name in names}
            names = names + [files[key + ".mp3"].stem for key in sorted(called(data) - packed) if key + ".mp3" in files]
        for name in dict.fromkeys(names):
            # Voice keys are read from game data. They may only name one file.
            if not re.fullmatch(r"[a-zA-Z0-9_ -]+", name):
                raise ValueError(f"Invalid track name in {folder}")
            for ext in ([".mp3", ".nlp"] if folder == "Dialog" else [".mp3"]):
                src = files.get(name.casefold() + ext)
                if src is None and name == "Brandl_15_1_2522":
                    # The original CD has a space inside one voice key.
                    src = files.get("brandl_15 _1_2522" + ext)
                if src is None and ext == ".nlp":
                    continue
                if src is None:
                    raise ValueError(f"Missing {folder} track {name}")
                pairs.append((src, Path("Sounds") / folder / (name + ext)))
    return len(dialogue), pairs


def ensure(src, dst, check):
    if dst.exists() and dst.stat().st_size == src.stat().st_size and dst.read_bytes() == src.read_bytes():
        return
    if check:
        raise SystemExit(f"Missing or different local media file {dst}")
    dst.parent.mkdir(exist_ok=True, parents=True)
    shutil.copyfile(src, dst)


FILMS = {"finale3": ("Finale3", "Finale3", 1132),
         "finale2": ("Finale2", "Finale2", 1077),
         "finale1": ("Finale1", "Finale1", 1454),
         "nyc": ("NYC", "NYC", 188),
         "awakening": ("Awakening", "Awakening", 501),
         "intro": ("Prague", "PragueOverture", 2343), "Sunset": ("Sunset", "Sunset", 177),
         "embrace": ("Embrace", "Embrace", 1972), "Sunrise": ("Sunrise", "Sunrise", 316)}


def intro(root, check, film="intro", *, data=DATA, ffmpeg="ffmpeg", progress=print):
    video, track, expected = FILMS[film]
    # The unmodified intro runs at 15 fps. Index individual 4:2:0 frames so playback
    # follows the audio clock even on a slow GPU. No video DLLs or shell needed in play.
    source = root / "Video" / f"{film}.bik"
    dest = data / "Video" / f"{video}.rgv"
    audio = data / "Sounds" / "Dialog" / f"{track}.mp3"
    frame_size = 640 * 346 * 3 // 2
    if not check:
        ff = [str(ffmpeg), "-v", "error", "-xerror", "-nostdin", "-protocol_whitelist",
              "file", "-f", "bink", "-i", str(source)]
        hidden = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        dest.parent.mkdir(exist_ok=True, parents=True)
        audio.parent.mkdir(exist_ok=True, parents=True)
        tmp = dest.with_suffix(".tmp")
        with tmp.open("wb") as out:
            out.write(b"RGV1" + struct.pack("<III", 640, 346, 15))
            with subprocess.Popen(ff + ["-an", "-vf", "fps=15", "-pix_fmt", "yuv420p",
                                        "-f", "rawvideo", "-"], stdout=subprocess.PIPE,
                                  creationflags=hidden) as decoder:
                while frame := decoder.stdout.read(frame_size):
                    if len(frame) != frame_size:
                        raise ValueError(f"Partial frame in {source.name}")
                    packed = zlib.compress(frame, level=1)
                    out.write(struct.pack("<I", len(packed)))
                    out.write(packed)
                if decoder.wait():
                    raise ValueError(f"Could not decode {source.name}")
        audio_tmp = audio.with_suffix(".tmp.mp3")
        # The engine's MP3 reader starts on an MPEG frame at byte zero.
        # FFmpeg writes an ID3 tag by default, which would silence the entire film.
        subprocess.run(ff + [
            "-vn", "-ar", "44100", "-b:a", "160k", "-id3v2_version", "0",
            "-write_xing", "0", "-y", str(audio_tmp),
        ], check=True, creationflags=hidden)
        os.replace(tmp, dest)
        os.replace(audio_tmp, audio)
    check_intro(dest, audio, expected, progress=progress)


def check_intro(dest, audio, expected, *, progress=print):
    frame_size = 640 * 346 * 3 // 2
    frames = 0
    with dest.open("rb") as f:
        if f.read(16) != b"RGV1" + struct.pack("<III", 640, 346, 15):
            raise ValueError("Incorrect intro format")
        while length := f.read(4):
            size = struct.unpack("<I", length)[0]
            if not (0 < size <= frame_size + 1024) or len(zlib.decompress(f.read(size))) != frame_size:
                raise ValueError(f"Bad frame {frames}")
            frames += 1
    # The English film has 2,343 frames. Each second of the prepared CBR track
    # takes 20,000 bytes. Allow for the audio tail and encoder padding.
    if not frames or (expected and frames != expected) or abs(audio.stat().st_size / 20_000 - frames / 15) > 0.2:
        raise ValueError("Incomplete intro or audio and video durations disagree")
    with audio.open("rb") as track:
        if track.read(2) != b"\xff\xfb":
            raise ValueError("The intro soundtrack must start with an MPEG-1 Layer III frame.")
    progress(f"Checked {frames} frames of {dest.stem} and its soundtrack.")


def check_installed(data=DATA, *, progress=print):
    """Check the playable copy without needing the original installation or FFmpeg."""
    dialogue = voices(data)
    for folder, names in tracks(dialogue, data):
        directory = data / "Sounds" / folder
        present = {p.stem.casefold() for p in directory.glob("*.mp3") if p.is_file() and p.stat().st_size}
        for name in names:
            if name.casefold() not in present:
                raise ValueError(f"Missing packaged {folder} track {name}")
    for video, track, expected in FILMS.values():
        check_intro(data / f"Video/{video}.rgv", data / f"Sounds/Dialog/{track}.mp3", expected, progress=progress)
    progress(f"Verified {len(dialogue)} spoken lines, music and ambience.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--sounds-only", action="store_true")
    parser.add_argument("--film", choices=FILMS)
    args = parser.parse_args()
    root = args.installation.resolve()
    if root == DATA.resolve():
        raise SystemExit("Pass your separate original installation")
    count, pairs = sound_files(root)
    for src, relative in pairs:
        ensure(src, DATA / relative, args.check)
    print(f"Checked {count} spoken lines, music and ambience.")
    if not args.sounds_only:
        for film in ([args.film] if args.film else FILMS):
            intro(root, args.check, film)


if __name__ == "__main__":
    main()
