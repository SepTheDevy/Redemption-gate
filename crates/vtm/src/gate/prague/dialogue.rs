//! Run the dialogue nodes from the installed chapter. The game scripts supply
//! the words, order and branches. The tactical campaign owns their consequences.
use super::super::*;
use vtm_formats::{
    archive::request::Resource,
    conv::{Conversation, ConversationFile, Event, Node},
    text::read_lines_max,
    voice::VoiceTables,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::gate) enum Cue {
    WallWhisper,
    LastCry,
    OfferVuk,
    FightVuk,
    DrainVuk,
    FleshDrop,
    LibussaHelp,
    LibussaGo,
    FinalVuk,
    Memory1,
    Memory2,
    Memory5,
    Memory6,
    Memory7,
    Memory8,
    Memory10,
    Memory11,
    BrokenLibussa,
    Fred,
    FredBack,
    Palette,
    Alexandra,
    AlexandraBack,
    AfterGoons,
    WherePainting,
    NoInvite,
    EnterFactory,
    OrsiOffice,
    OrsiToss,
    TripletsBack,
    SistersNY,
    Smack,
    WarehouseEntry,
    ThorneGone,
    ThorneReturn,
    Thorne,
    PinkExposed,
    BigAl,
    AlSneak,
    AlSquat,
    AfterAlAttack,
    MeetDev,
    DevReturn,
    GetCodes,
    DevAfter,
    EnterSewers,
    Artwork,
    ThirdRail,
    Lake,
    Chamber,
    AttachTrans,
    MeetGeorge,
    GeorgeReturn,
    Homeless,
    Homeless1,
    Homeless2,
    Homeless3,
    Homeless4,
    SabbatAttack,
    SaveSamuel,
    Hank,
    MeetEmelia,
    MeetEmeliaNoPink,
    SecondEmelia,
    EmeliaGoodbye,
    Stowaways,
    InterpolDie,
    LilyIdent,
    Nightmare,
    TowerIntro,
    FindHeart,
    SetiteGuard,
    BarterHeart,
    HeartChoice,
    PinkExit,
    FreeLily,
    Proposition,
    MeetLily,
    LilyClue,
    Worship,
    Setites,
    Lucretia,
    NotDead,
    LondonIntro,
    ClubBar,
    MeetPink,
    Mugger,
    AfterCurio,
    BrothelLead,
    EastFeed,
    FirstOtto,
    MeetSumner,
    MeetSumnerAlone,
    OutsideTheatre,
    PinkModern,
    SecondSumner,
    SecondSumnerAlone,
    PinkUpdate,
    Basement,
    Father,
    ModernGun,
    Spill,
    Exposure,
    MeetMembers,
    Relics,
    FirstMember,
    Document(u8),
    MountainMob,
    Revenants,
    CastleFall,
    Homecoming,
    OrvusFirst,
    OrvusAmulet,
    ReturnJournal,
    HexDoor,
    Arcanulum,
    EtriusFirst,
    EtriusNext,
    EtriusEnd,
    Gargoyles,
    Virstania,
    HexLabs,
    HexLibrary,
    CellOrsi,
    SerenaCorpse,
    CellFreedom,
    AinkurnRoom,
    WarRoom,
    TeutonPatrol,
    Portraits,
    Shadows,
    DarkHunter,
    MeetLuther,
    LutherReturn,
    Captured,
    LutherDawn,
    FrogKeeper,
    Friedrich,
    Triplets,
    EnterParty,
    MeetOrsi,
    OrsiMission,
    OrsiReturn,
    KaziReturn,
    HausLook,
    HausGate,
    Commission,
    Leave,
    Farewell,
    ChantryIntro,
    LivingTree,
    Prisoners,
    ErikFreed,
    Ardan,
    ArdanDeath,
    TreeSecond,
    Laboratory,
    Derelict,
    Vaclav,
    AfterVaclav,
    PrinceReturn,
    ReturnArm,
    AnezkaLetter,
    SerenaHaven,
    MissingWindow,
    Missing,
    Missing2,
    Brandl,
    BrandlAgain,
    JosefFirst,
    JosefSecond,
    JosefAgain,
    Request,
    Exchange,
    WrongVitae,
    RequestReturn,
    Elder,
    Mendel,
    MendelAgain,
    MendelShem,
    Shem,
    GarinolShem,
    GarinolReturn,
    VisitAnezka,
    GolemCharge,
    Teacher,
    TeacherAgain,
    TeacherLater,
    TooLate,
    Petrin,
    Reliquary,
    Mural,
    Clan,
    FirstCapp,
    Catacombs,
    Earth,
    Study,
    Bone,
    BoneAgain,
    Skull,
    Mercurio,
    Confession,
    Fragment,
    GarinolBook,
    MercurioBook,
    Retreat,
    MercuryFight,
    Fealty,
    Pledge,
    CosmasReturns,
    EcaterinaReturns,
    OldTownWalk,
    HavenWalk,
    FirstFeed,
    AfterFeed,
    VisitBridge,
    Awaken,
    Reunion,
    Vigil,
    Raid,
    Cry,
    Siege,
    Witness,
    Locket,
    Collapse,
    Recovery,
    Prayer,
    Heal,
    Knights,
    Inn,
    OutsideShop,
    OutsideSmith,
    Guards,
    Returning,
    Geza,
    GezaAgain,
    Report,
    GateReturn,
    Smith,
    Stranger,
    Shop,
    Goodbye,
    Mine,
    Street,
    Ahzra,
    SaintJude,
    Ending,
}
impl Cue {
    pub fn file(self) -> &'static str {
        match self {
            Self::Document(n) => [
                "Society1_27_2_946",
                "Society1_27_2_947",
                "UnkSociety_27_3_952",
                "Maynard_27_3_953",
                "Leo_27_3_954",
                "Leo_27_3_955",
                "Leo_27_3_956",
                "Leo_27_3_957",
                "Leo_27_3_958",
                "Leo_27_3_959",
                "Leo_27_3_960",
                "Anezka_10_1_454",
                "Ardan_17_4_597",
                "Orsi_20_3_712",
                "Urdo_26_3_905",
                "Urdo_26_3_906",
                "Urdo_26_3_907",
                "Urdo_26_3_908",
                "Libussa_26_3_909",
                "Libussa_26_3_910",
                "Libussa_26_3_911",
                "Libussa_26_3_912",
            ]
            .get(n as usize)
            .copied()
            .unwrap_or(""),
            Self::Friedrich => "20_1_Friedrich",
            Self::Triplets => "20_1_Triplets",
            Self::EnterParty => "20_5_EnterParty",
            Self::MeetOrsi => "20_5_MeetOrsi",
            Self::OrsiMission => "20_5_OrsiMission",
            Self::OrsiReturn => "20_5_OrsiReturn",
            Self::KaziReturn => "20_5_KaziReturn",
            Self::HausLook => "20_1_HausLook",
            Self::HausGate => "20_1_HausGate",
            Self::Commission => "18_1_Ecat",
            Self::Leave => "18_1_Leave",
            Self::Farewell => "18_1_Leave2",
            Self::ChantryIntro => "17_1_EnterChantry",
            Self::LivingTree => "17_1_Tree1",
            Self::Prisoners => "17_1_Prisoners",
            Self::ErikFreed => "17_1_Erik",
            Self::Ardan => "17_1_Ardan",
            Self::ArdanDeath => "17_1_ArdanDeath",
            Self::TreeSecond => "17_1_Tree2",
            Self::Laboratory => "17_1_Lab",
            Self::Derelict => "15_1_Derelict",
            Self::Vaclav => "15_1_Vaclav",
            Self::AfterVaclav => "15_1_AfterVaclav",
            Self::PrinceReturn => "15_1_PrinceReturn",
            Self::ReturnArm => "15_1_ReturnArm",
            Self::WallWhisper => "MDVict1_40_4_1551",
            Self::LastCry => "Christof_39_1_1487",
            Self::OfferVuk => "40_1_MeetVukodlak",
            Self::FightVuk => "40_1_MeetVukodlakFight",
            Self::DrainVuk => "40_1_MeetVukodlakDiablerize",
            Self::FleshDrop => "40_1_Drop",
            Self::LibussaHelp => "40_1_LibussaHelp",
            Self::LibussaGo => "40_1_LibussaGo",
            Self::FinalVuk => "40_1_Zulu",
            Self::Memory1 => "40_1_Wall1",
            Self::Memory2 => "40_1_Wall2",
            Self::Memory5 => "40_1_Wall5",
            Self::Memory6 => "40_1_Wall6",
            Self::Memory7 => "40_1_Wall7",
            Self::Memory8 => "40_1_Wall8",
            Self::Memory10 => "40_1_Wall10",
            Self::Memory11 => "40_1_Wall11",
            Self::BrokenLibussa => "40_1_LibussaCrazed",
            Self::Fred => "37_4_MeetFred",
            Self::FredBack => "37_4_FredReturn",
            Self::Palette => "37_4_FindPalette",
            Self::Alexandra => "38_1_MeetAlexandra",
            Self::AlexandraBack => "38_1_AlexandraReturn",
            Self::AfterGoons => "38_1_AfterGoons",
            Self::WherePainting => "38_1_WherePainting",
            Self::NoInvite => "38_1_NoInvite",
            Self::EnterFactory => "38_1_EnterFactory",
            Self::OrsiOffice => "38_1_MeetOrsi",
            Self::OrsiToss => "38_1_OrsiToss",
            Self::TripletsBack => "38_1_TripletsReturn",
            Self::SistersNY => "38_1_Triplets",
            Self::Smack => "36_1_Smack",
            Self::WarehouseEntry => "36_1_Entry",
            Self::ThorneGone => "36_1_ThorneGone",
            Self::ThorneReturn => "36_1_GeorgeReturn",
            Self::Thorne => "36_1_Thorne",
            Self::PinkExposed => "36_1_PinkExposed",
            Self::BigAl => "36_1_BigAl",
            Self::AlSneak => "36_1_AlSneak",
            Self::AlSquat => "36_1_AlSquat",
            Self::AfterAlAttack => "36_1_AfterAlAttack",
            Self::MeetDev => "33_2_MeetDev",
            Self::DevReturn => "33_2_DevReturn",
            Self::GetCodes => "36_1_GetCodes",
            Self::DevAfter => "36_1_DevReturn",
            Self::EnterSewers => "35_1_EnterSewers",
            Self::Artwork => "35_1_Artwork",
            Self::ThirdRail => "35_1_ThirdRail",
            Self::Lake => "35_1_Lake",
            Self::Chamber => "35_1_Chamber",
            Self::AttachTrans => "35_1_AttachTrans",
            Self::MeetGeorge => "33_1_MeetGeorge",
            Self::GeorgeReturn => "33_1_GeorgeReturn",
            Self::Homeless => "33_1_Homeless",
            Self::Homeless1 => "33_1_Homeless1",
            Self::Homeless2 => "33_1_Homeless2",
            Self::Homeless3 => "33_1_Homeless3",
            Self::Homeless4 => "33_1_Homeless4",
            Self::SabbatAttack => "33_2_SabbatAttack",
            Self::SaveSamuel => "33_2_SaveSamuel",
            Self::Hank => "35_1_Hank",
            Self::MeetEmelia => "37_4_MeetEmelia",
            Self::MeetEmeliaNoPink => "37_4_MeetEmeliaNoPink",
            Self::SecondEmelia => "37_4_SecondEmelia",
            Self::EmeliaGoodbye => "37_4_EmeliaGoodbye",
            Self::Stowaways => "32_1_Stowaways",
            Self::InterpolDie => "32_1_InterpolDie",
            Self::LilyIdent => "32_1_LilyIdent",
            Self::Nightmare => "32_1_Nightmare",
            Self::TowerIntro => "30_1_TowerIntro",
            Self::FindHeart => "30_1_FindHeart",
            Self::SetiteGuard => "31_1_SetiteGuard",
            Self::BarterHeart => "31_1_Barter",
            Self::HeartChoice => "31_1_HeartChoice",
            Self::PinkExit => "31_1_AfterFight1",
            Self::FreeLily => "31_1_AfterFight",
            Self::Proposition => "29_1_Proposition",
            Self::MeetLily => "29_1_MeetLily",
            Self::LilyClue => "29_1_LilyClue",
            Self::Worship => "29_2_Worship",
            Self::Setites => "29_2_Setites",
            Self::Lucretia => "29_2_Lucretia",
            Self::NotDead => "29_2_NotDead",
            Self::LondonIntro => "28_1_LondonIntro",
            Self::ClubBar => "28_1_BartenderMenu",
            Self::MeetPink => "28_1_MeetPink1",
            Self::Mugger => "28_1_Mugger",
            Self::AfterCurio => "28_4_AfterFirstCurio",
            Self::BrothelLead => "28_4_BrothelLocation",
            Self::EastFeed => "28_4_Feeding",
            Self::FirstOtto => "28_4_FirstOtto",
            Self::MeetSumner => "28_4_MeetSumner",
            Self::MeetSumnerAlone => "28_4_MeetSumner2",
            Self::OutsideTheatre => "28_4_OutsideTheatre",
            Self::PinkModern => "28_4_PinkModern",
            Self::SecondSumner => "28_4_SecondSumner",
            Self::SecondSumnerAlone => "28_4_SecondSumner2",
            Self::PinkUpdate => "28_4_Update",
            Self::Basement => "27_2_Basement",
            Self::Father => "27_2_Father",
            Self::ModernGun => "27_2_Gun",
            Self::Spill => "27_2_Lap1",
            Self::Exposure => "27_2_Lap2",
            Self::MeetMembers => "27_2_MeetMembers",
            Self::Relics => "27_2_Relics",
            Self::FirstMember => "27_2_FirstMember",
            Self::MountainMob => "25_1_VysehradMob",
            Self::Revenants => "25_1_Revenants",
            Self::CastleFall => "25_1_Final",
            Self::Homecoming => "25_1_Ecaterina",
            Self::OrvusFirst => "20_1_Orvus",
            Self::OrvusAmulet => "22_5_Orvus",
            Self::ReturnJournal => "23_1_ReturnJournal",
            Self::HexDoor => "23_1_Entryway",
            Self::Arcanulum => "23_1_FindArcanulum",
            Self::EtriusFirst => "23_1_Etrius1",
            Self::EtriusNext => "23_1_Etrius2",
            Self::EtriusEnd => "23_1_Etrius3",
            Self::Gargoyles => "23_1_Gargoyles",
            Self::Virstania => "23_1_Virstania",
            Self::HexLabs => "23_1_Labs",
            Self::HexLibrary => "23_1_Library",
            Self::CellOrsi => "22_1_Orsi",
            Self::SerenaCorpse => "22_1_SerenaCorpse",
            Self::CellFreedom => "22_1_Freedom",
            Self::AinkurnRoom => "22_1_AinkurnRoom",
            Self::WarRoom => "22_1_WarRoom",
            Self::TeutonPatrol => "22_1_Teutonic",
            Self::Portraits => "21_1_Portraits",
            Self::Shadows => "21_1_Shadows",
            Self::DarkHunter => "21_1_DarkHunter",
            Self::MeetLuther => "21_1_MeetLuther",
            Self::LutherReturn => "21_1_LutherReturn",
            Self::Captured => "21_1_Captured",
            Self::LutherDawn => "Luther_21_1_776",
            Self::FrogKeeper => "DABart2_20_3_706",
            Self::AnezkaLetter => "Anezka_14_1_522",
            Self::SerenaHaven => "15_1_S&C",
            Self::MissingWindow => "14_1_MissingWindow",
            Self::Missing => "14_1_Missing",
            Self::Missing2 => "14_1_Missing2",
            Self::Brandl => "14_1_Brandl",
            Self::BrandlAgain => "14_1_BrandlReturn",
            Self::JosefFirst => "11_1_Josef1",
            Self::JosefSecond => "11_1_Josef2",
            Self::JosefAgain => "11_1_Josef3",
            Self::Request => "15_1_Josef1",
            Self::Exchange => "15_1_Josef2",
            Self::WrongVitae => "15_1_Josef3",
            Self::RequestReturn => "15_1_Josef4",
            Self::Elder => "15_1_EcatBlood",
            Self::Mendel => "11_1_Mendel1",
            Self::MendelAgain => "11_1_Mendel1Return",
            Self::MendelShem => "11_1_Mendel2",
            Self::Shem => "11_1_Shem",
            Self::GarinolShem => "15_1_Serena",
            Self::GarinolReturn => "11_1_GarinolReturn",
            Self::VisitAnezka => "8_4_Visit",
            Self::GolemCharge => "9_1_Golem",
            Self::Teacher => "8_1_Ecat",
            Self::TeacherAgain => "8_1_EcatReturn2",
            Self::TeacherLater => "8_1_EcatReturn3",
            Self::TooLate => "11_1_TooLate",
            Self::Petrin => "8_1_Mission1",
            Self::Reliquary => "8_1_Mission2",
            Self::Mural => "8_2_Cainite2",
            Self::Clan => "8_2_Strange",
            Self::FirstCapp => "8_2_Capp",
            Self::Catacombs => "8_2_Cainite1",
            Self::Earth => "8_2_Floor",
            Self::Study => "8_2_Study",
            Self::Bone => "8_2_Key1",
            Self::BoneAgain => "8_2_Key2",
            Self::Skull => "8_2_Skull",
            Self::Mercurio => "8_2_Mercurio",
            Self::Confession => "8_1_Apology",
            Self::Fragment => "8_2_Fragment",
            Self::GarinolBook => "8_2_Journal",
            Self::MercurioBook => "8_2_MercJournal",
            Self::Retreat => "8_2_Return",
            Self::MercuryFight => "8_2_Fight",
            Self::Fealty => "7_7_Fealty",
            Self::Pledge => "7_7_Fealty2",
            Self::CosmasReturns => "7_7_CosmasReturn",
            Self::EcaterinaReturns => "8_1_EcatReturn1",
            Self::OldTownWalk => "7_8_Converse",
            Self::HavenWalk => "7_8_Haven",
            Self::FirstFeed => "7_8_TrainFeed",
            Self::AfterFeed => "7_8_TrainFeedAfter",
            Self::VisitBridge => "7_8_Visit",
            Self::Awaken => "7_4_Awaken",
            Self::Reunion => "6_1_Anezka",
            Self::Vigil => "6_1_Geza2",
            Self::Raid => "7_1_Attack",
            Self::Cry => "7_1_HearAttack",
            Self::Siege => "7_1_ConventAttack",
            Self::Witness => "7_1_Ecaterina",
            Self::Locket => "7_4_Love",
            Self::Collapse => "3_1_Collapse",
            Self::Recovery => "3_3_C&A",
            Self::Prayer => "4_1_AnezkaPray",
            Self::Heal => "4_1_AnezkaHeal",
            Self::Knights => "4_1_Knights",
            Self::Inn => "4_1_Bartender",
            Self::OutsideShop => "4_1_OutsideUnorna",
            Self::OutsideSmith => "4_1_OutSmithy",
            Self::Guards => "4_1_GateKnights",
            Self::Returning => "5_1_GateKnights",
            Self::Geza => "4_1_Geza",
            Self::GezaAgain => "4_1_Geza2",
            Self::Report => "6_1_Geza1",
            Self::GateReturn => "6_1_GateKnights",
            Self::Smith => "4_1_Smithy",
            Self::Stranger => "4_1_Stranger",
            Self::Shop => "4_1_Unorna",
            Self::Goodbye => "4_1_UnornaFirstGoodbye",
            Self::Mine => "Christof_5_1_113",
            Self::Street => "Christof_4_1_52",
            Self::Ahzra => "5_1_Ahzra",
            Self::SaintJude => "5_1_Locket",
            Self::Ending => "5_1_AhzraDeath",
        }
    }

    fn load(self, install: &Install) -> Option<Conversation> {
        let name = self.file().as_bytes();
        if matches!(
            self,
            Self::Mine
                | Self::Street
                | Self::Document(_)
                | Self::AnezkaLetter
                | Self::LutherDawn
                | Self::FrogKeeper
                | Self::LastCry
                | Self::WallWhisper
        ) {
            return Some(Conversation {
                name: name.to_vec(),
                ctype: 0,
                events: vec![Event {
                    name: b"ev_0".to_vec(),
                    nodes: vec![Node::Line {
                        key: name.to_vec(),
                        speaker: if matches!(self, Self::Document(..)) {
                            b"Journal".to_vec()
                        } else if self == Self::WallWhisper {
                            b"MDVict1".to_vec()
                        } else if self == Self::LutherDawn {
                            b"Luther".to_vec()
                        } else if self == Self::FrogKeeper {
                            b"DABart2".to_vec()
                        } else if self == Self::AnezkaLetter {
                            b"Anezka".to_vec()
                        } else {
                            b"Christof".to_vec()
                        },
                        flags: 0,
                        extra_ms: 0,
                    }],
                }],
            });
        }
        let mut f = install
            .res
            .open_resource(&install.fs, &Resource::Conversation(name))?;
        let file = ConversationFile::parse(&read_lines_max(&mut f.stream, 1023));
        file.conversations
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }
}

pub(super) fn credits(install: &Install) -> Vec<(bool, String)> {
    let Some(mut file) = install.res.open_resource(&install.fs, &Resource::Credits) else {
        return vec![];
    };
    let mut credits: Vec<_> =
        vtm_formats::strings::parse_credits(&read_lines_max(&mut file.stream, 1023))
            .into_iter()
            .map(|e| {
                let text = caption(&e.text);
                (
                    e.key.starts_with(b"CREDITS_TITLE"),
                    if text == "<>" { String::new() } else { text },
                )
            })
            .collect();
    if render::DLSS_SDK && !credits.is_empty() {
        credits.splice(
            0..0,
            [
                (true, "NVIDIA RTX (TM)".into()),
                (false, "Uses the NVIDIA DLSS SDK".into()),
                (false, String::new()),
            ],
        );
    }
    credits
}
pub(super) fn voices(install: &Install) -> VoiceTables {
    let mut table = VoiceTables::new();
    table.request(b"game", |id| {
        let mut file = install
            .res
            .open_resource(&install.fs, &Resource::VoiceTable(id))?;
        Some(read_lines_max(&mut file.stream, 1023))
    });
    // The retail toss script references two deleted lines. Use Christof's
    // recorded efforts here, with sound captions that match those recordings.
    for (n, sound, text) in [
        (2502, "Christof_Grunt_11", "[Grunts]"),
        (2503, "Christof_Grunt_14", "[Strains]"),
    ] {
        table.add(&[vtm_formats::voice::Row {
            key: format!("Christof_39_1_{n}").into_bytes(),
            sound: sound.as_bytes().to_vec(),
            text: text.as_bytes().to_vec(),
        }]);
    }
    // Each episode restarts its document numbering. Match the file named
    // in the installed text header, keeping the recorded narration in sync.
    for file in [
        b"london.ntx".as_slice(),
        b"prague.ntx",
        b"prague2.ntx",
        b"vienna.ntx",
    ] {
        let Some(mut f) = install
            .res
            .open_resource(&install.fs, &Resource::EpisodeText(file))
        else {
            continue;
        };
        let lines = read_lines_max(&mut f.stream, 8192);
        for section in lines.split(|r| r.starts_with(b"</TEXT>")) {
            let mut body = section.iter().skip_while(|r| !r.starts_with(b"<TEXT "));
            let Some(header) = body.next() else { continue };
            let Some(sound) = header
                .split(|b| b.is_ascii_whitespace())
                .filter(|v| !v.is_empty())
                .nth(2)
                .and_then(|b| b.strip_suffix(b".mp3"))
            else {
                continue;
            };
            if !(0..=21).any(|n| {
                Cue::Document(n)
                    .file()
                    .as_bytes()
                    .eq_ignore_ascii_case(sound)
            }) && !Cue::AnezkaLetter
                .file()
                .as_bytes()
                .eq_ignore_ascii_case(sound)
            {
                continue;
            }
            let text = body
                .filter(|r| !r.starts_with(b"<"))
                .map(|r| r.as_slice())
                .collect::<Vec<_>>()
                .join(&b' ');
            if !text.is_empty() {
                table.add(&[vtm_formats::voice::Row {
                    key: sound.to_vec(),
                    sound: sound.to_vec(),
                    text,
                }]);
            }
        }
    }
    table
}

/// Match the English edition's punctuation to glyphs in the shipped bitmap fonts.
pub(super) fn caption(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            145 | 146 => '\'',
            147 | 148 => '"',
            150 | 151 => '-',
            160 | b'\t' | b'\n' | b'\r' => ' ',
            _ => char::from(b),
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[derive(Clone)]
pub(in crate::gate) struct Talk {
    pub cue: Cue,
    conversation: Conversation,
    pc: (usize, usize),
    pub speaker: String,
    pub text: String,
    pub choices: Vec<String>,
    pub result: i32,
    pub branch: Vec<u8>,
    pub timer: u32,
    pub line: usize,
    pub waiting: bool,
    pub delay: bool,
    pub pauses: usize,
    pub voiced: bool,
    pub pages: story::talk::Pages,
}

impl Talk {
    pub fn load(cue: Cue, install: &Install) -> Option<Self> {
        Some(Self {
            cue,
            conversation: cue.load(install)?,
            pc: (0, 0),
            speaker: String::new(),
            text: String::new(),
            choices: vec![],
            result: 0,
            branch: vec![],
            timer: 0,
            line: 0,
            waiting: false,
            delay: false,
            pauses: 0,
            voiced: false,
            pages: Default::default(),
        })
    }
    /// A line with its answers, for checks without the game files.
    #[cfg(test)]
    pub fn sample(speaker: &str, text: &str, choices: &[&str]) -> Self {
        Self {
            cue: Cue::LastCry,
            conversation: Conversation {
                name: vec![],
                ctype: 0,
                events: vec![],
            },
            pc: (0, 0),
            speaker: speaker.into(),
            text: text.into(),
            choices: choices.iter().map(|s| s.to_string()).collect(),
            result: 0,
            branch: vec![],
            timer: 60_000,
            line: 0,
            waiting: !choices.is_empty(),
            delay: false,
            pauses: 0,
            voiced: false,
            pages: Default::default(),
        }
    }
    /// A whole talk, for checks without the game files.
    #[cfg(test)]
    pub fn scripted(cue: Cue, events: Vec<Event>) -> Self {
        let mut talk = Self::sample("", "", &[]);
        talk.conversation.events = events;
        (talk.cue, talk.timer) = (cue, 0);
        talk
    }
    /// Conversation callbacks count nodes within each event, including delays.
    /// The cursor has already advanced past a delivered line or delay.
    pub(super) fn delivered_node(&self) -> Option<(usize, usize)> {
        if self.waiting {
            return None;
        }
        self.pc.1.checked_sub(1).map(|node| (self.pc.0, node))
    }

    fn node(&self) -> Option<&Node> {
        self.conversation
            .events
            .get(self.pc.0)?
            .nodes
            .get(self.pc.1)
    }
    /// Escape stops at each decision. Never consume a reply implicitly.
    pub fn next(&mut self, table: &VoiceTables, cmd: Action) -> Option<Vec<u8>> {
        let skip = cmd == Action::Skip;
        let mut answer = None;
        if self.waiting {
            let Action::Answer(i) = cmd else {
                return Some(vec![]);
            };
            if i >= self.choices.len() {
                return Some(vec![]);
            }
            self.pc.1 += i;
            self.choices.clear();
            self.waiting = false;
            if self.cue == Cue::MeetLily {
                self.result = i as i32;
            }
            answer = Some(i);
        }
        self.delay = false;
        self.timer = 0;
        self.voiced = false;
        // Bound jumps even if a locally edited conversation contains a cycle.
        for _ in 0..256 {
            let node = self.node()?.clone();
            if matches!(node, Node::AnswerGoto { .. } | Node::AnswerReturn { .. })
                && answer.is_none()
            {
                self.choices = self.conversation.events[self.pc.0].nodes[self.pc.1..]
                    .iter()
                    .take_while(|n| {
                        matches!(n, Node::AnswerGoto { .. } | Node::AnswerReturn { .. })
                    })
                    .filter_map(Node::key)
                    .map(|k| caption(&table.lookup(k).text))
                    .collect();
                let nodes = &self.conversation.events[self.pc.0].nodes[self.pc.1..];
                self.pages.offer(nodes, &self.branch, self.result);
                self.waiting = true;
                return Some(vec![]);
            }
            self.pc.1 += 1;
            let (key, speaker, extra) = match node {
                Node::Line {
                    key,
                    speaker,
                    extra_ms,
                    ..
                } => (key, speaker, extra_ms),
                Node::AnswerGoto {
                    key,
                    target_name,
                    target,
                    extra_ms,
                    ..
                } => {
                    self.branch = target_name.to_ascii_lowercase();
                    self.pc = (target.unwrap_or(usize::MAX), 0);
                    (key, b"Christof".to_vec(), extra_ms)
                }
                Node::AnswerReturn {
                    key,
                    result,
                    extra_ms,
                    ..
                } => {
                    self.result = result;
                    self.pc = (usize::MAX, 0);
                    (key, b"Christof".to_vec(), extra_ms)
                }
                Node::Jump { target, .. } => {
                    self.pc = (target?, 0);
                    continue;
                }
                Node::Delay { ms } => {
                    if skip {
                        continue;
                    }
                    self.delay = true;
                    self.pauses += 1;
                    self.timer = ms.max(1);
                    return Some(vec![]);
                }
            };
            if key.eq_ignore_ascii_case(b"Christof_16_1_2501")
                || key.eq_ignore_ascii_case(b"Christof_39_1_2551")
                || key.eq_ignore_ascii_case(b"Christof_39_1_2552")
            {
                answer = None;
                continue;
            }
            let voice = table.lookup(&key);
            self.line += 1;
            self.speaker = caption(&speaker);
            self.text = caption(&voice.text);
            self.pages.line(&self.speaker, &self.text);
            if skip {
                continue;
            }
            self.timer = extra.max(0) as u32;
            // The released English archive contains this caption without its recording.
            return Some(if key.eq_ignore_ascii_case(b"Orsi_39_1_2504") {
                b"Orsi_FallScream".to_vec()
            } else if key.eq_ignore_ascii_case(b"Christof_20_1_698") {
                vec![]
            } else {
                voice.sound
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_node_numbers_ignore_answers_and_restart_after_a_branch() {
        let mut t = Talk::scripted(
            Cue::Witness,
            vec![
                Event {
                    name: b"first".to_vec(),
                    nodes: vec![
                        Node::Delay { ms: 100 },
                        Node::AnswerGoto {
                            key: b"answer".to_vec(),
                            target_name: b"second".to_vec(),
                            target: Some(1),
                            flags: 0,
                            extra_ms: 0,
                        },
                    ],
                },
                Event {
                    name: b"second".to_vec(),
                    nodes: vec![Node::Delay { ms: 200 }, Node::Delay { ms: 400 }],
                },
            ],
        );
        let table = VoiceTables::default();
        assert!(t.delivered_node().is_none());
        t.next(&table, Action::Advance).unwrap();
        assert_eq!(t.delivered_node(), Some((0, 0)));
        t.next(&table, Action::Skip).unwrap();
        assert!(t.waiting && t.delivered_node().is_none());
        t.next(&table, Action::Answer(0)).unwrap();
        assert!(t.delivered_node().is_none());
        t.next(&table, Action::Advance).unwrap();
        assert_eq!(t.delivered_node(), Some((1, 0)));
        t.next(&table, Action::Advance).unwrap();
        assert_eq!(t.delivered_node(), Some((1, 1)));
        assert_eq!(t.timer, 400);
        assert!(t.next(&table, Action::Skip).is_none());
    }

    #[test]
    #[ignore = "requires local Prague data in VTM_DATA"]
    fn dialogue_branches_are_voiced_and_skip_respects_choices() {
        let dir = PathBuf::from(std::env::var_os("VTM_DATA").unwrap());
        let install = Install::open(&dir).unwrap();
        let table = voices(&install);
        let mut lines = std::collections::BTreeSet::new();
        let mut cameras = std::collections::BTreeSet::new();
        let mut answers = 0;
        use Cue::*;
        for cue in [
            WallWhisper,
            LastCry,
            OfferVuk,
            FightVuk,
            DrainVuk,
            FleshDrop,
            LibussaHelp,
            LibussaGo,
            FinalVuk,
            Memory1,
            Memory2,
            Memory5,
            Memory6,
            Memory7,
            Memory8,
            Memory10,
            Memory11,
            BrokenLibussa,
            Fred,
            FredBack,
            Palette,
            Alexandra,
            AlexandraBack,
            AfterGoons,
            WherePainting,
            NoInvite,
            EnterFactory,
            OrsiOffice,
            OrsiToss,
            TripletsBack,
            SistersNY,
            Smack,
            WarehouseEntry,
            ThorneGone,
            ThorneReturn,
            Thorne,
            PinkExposed,
            BigAl,
            AlSneak,
            AlSquat,
            AfterAlAttack,
            MeetDev,
            DevReturn,
            GetCodes,
            DevAfter,
            EnterSewers,
            Artwork,
            ThirdRail,
            Lake,
            Chamber,
            AttachTrans,
            MeetGeorge,
            GeorgeReturn,
            Homeless,
            Homeless1,
            Homeless2,
            Homeless3,
            Homeless4,
            SabbatAttack,
            SaveSamuel,
            Hank,
            MeetEmelia,
            MeetEmeliaNoPink,
            SecondEmelia,
            EmeliaGoodbye,
            Stowaways,
            InterpolDie,
            LilyIdent,
            Nightmare,
            TowerIntro,
            FindHeart,
            SetiteGuard,
            BarterHeart,
            HeartChoice,
            PinkExit,
            FreeLily,
            Proposition,
            MeetLily,
            LilyClue,
            Worship,
            Setites,
            Lucretia,
            NotDead,
            LondonIntro,
            ClubBar,
            MeetPink,
            Mugger,
            AfterCurio,
            BrothelLead,
            EastFeed,
            FirstOtto,
            MeetSumner,
            MeetSumnerAlone,
            OutsideTheatre,
            PinkModern,
            SecondSumner,
            SecondSumnerAlone,
            PinkUpdate,
            Basement,
            Father,
            ModernGun,
            Spill,
            Exposure,
            MeetMembers,
            Relics,
            Document(0),
            Document(1),
            Document(2),
            Document(3),
            Document(4),
            Document(5),
            Document(6),
            Document(7),
            Document(8),
            Document(9),
            Document(10),
            Document(11),
            Document(12),
            Document(13),
            Document(14),
            Document(15),
            Document(16),
            Document(17),
            Document(18),
            Document(19),
            Document(20),
            Document(21),
            FirstMember,
            MountainMob,
            Revenants,
            CastleFall,
            Homecoming,
            OrvusFirst,
            OrvusAmulet,
            ReturnJournal,
            HexDoor,
            Arcanulum,
            EtriusFirst,
            EtriusNext,
            EtriusEnd,
            Gargoyles,
            Virstania,
            HexLabs,
            HexLibrary,
            CellOrsi,
            SerenaCorpse,
            CellFreedom,
            AinkurnRoom,
            WarRoom,
            TeutonPatrol,
            Portraits,
            Shadows,
            DarkHunter,
            MeetLuther,
            LutherReturn,
            Captured,
            LutherDawn,
            FrogKeeper,
            Friedrich,
            Triplets,
            EnterParty,
            MeetOrsi,
            OrsiMission,
            OrsiReturn,
            KaziReturn,
            HausLook,
            HausGate,
            Commission,
            Leave,
            Farewell,
            ChantryIntro,
            LivingTree,
            Prisoners,
            ErikFreed,
            Ardan,
            ArdanDeath,
            TreeSecond,
            Laboratory,
            Derelict,
            Vaclav,
            AfterVaclav,
            PrinceReturn,
            ReturnArm,
            AnezkaLetter,
            SerenaHaven,
            MissingWindow,
            Missing,
            Missing2,
            Brandl,
            BrandlAgain,
            JosefFirst,
            JosefSecond,
            JosefAgain,
            Request,
            Exchange,
            WrongVitae,
            RequestReturn,
            Elder,
            Mendel,
            MendelAgain,
            MendelShem,
            Shem,
            GarinolShem,
            GarinolReturn,
            VisitAnezka,
            GolemCharge,
            Teacher,
            TeacherAgain,
            TeacherLater,
            TooLate,
            Petrin,
            Reliquary,
            Mural,
            Clan,
            FirstCapp,
            Catacombs,
            Earth,
            Study,
            Bone,
            BoneAgain,
            Skull,
            Mercurio,
            Confession,
            Fragment,
            GarinolBook,
            MercurioBook,
            Retreat,
            MercuryFight,
            Fealty,
            Pledge,
            CosmasReturns,
            EcaterinaReturns,
            OldTownWalk,
            HavenWalk,
            FirstFeed,
            AfterFeed,
            VisitBridge,
            Awaken,
            Reunion,
            Vigil,
            Raid,
            Cry,
            Siege,
            Witness,
            Locket,
            Collapse,
            Recovery,
            Prayer,
            Heal,
            Knights,
            Inn,
            OutsideShop,
            OutsideSmith,
            Guards,
            Returning,
            Geza,
            GezaAgain,
            Report,
            GateReturn,
            Smith,
            Stranger,
            Shop,
            Goodbye,
            Mine,
            Street,
            Ahzra,
            SaintJude,
            Ending,
        ] {
            let mut talk = Talk::load(cue, &install).unwrap_or_else(|| panic!("{cue:?}"));
            super::super::stage::check_cameras(&install, cue, &talk.conversation, &mut cameras);
            answers += story::talk::tests::walk(&talk, &table);
            for event in &talk.conversation.events {
                for key in event.nodes.iter().filter_map(Node::key) {
                    let v = table.lookup(key);
                    assert!(
                        v.resolved && !v.text.is_empty() && !v.sound.is_empty(),
                        "{cue:?} {key:?}"
                    );
                    lines.insert(v.sound);
                }
            }
            if matches!(
                cue,
                Recovery
                    | GolemCharge
                    | Commission
                    | Memory5
                    | Memory6
                    | OfferVuk
                    | LibussaHelp
                    | SistersNY
                    | BigAl
                    | Chamber
                    | HeartChoice
                    | MeetLily
                    | Lucretia
                    | MeetPink
                    | PinkModern
                    | PinkUpdate
                    | MeetLuther
                    | MeetOrsi
                    | ReturnArm
                    | Brandl
                    | Mercurio
                    | Fealty
                    | Vigil
                    | Smith
            ) {
                assert!(talk.next(&table, Action::Skip).is_some());
                assert_eq!(
                    talk.choices.len(),
                    if matches!(cue, Fealty | MeetLily | OfferVuk) {
                        3
                    } else {
                        2
                    }
                );
                assert!(talk.next(&table, Action::Skip).is_some());
                assert!(talk.waiting);
            } else {
                assert!(talk.next(&table, Action::Skip).is_none(), "{cue:?}");
            }
        }
        assert_eq!(lines.len(), 1370); // Includes eleven papers and the amulet on the way out.
        println!("{} dialogue camera tracks checked", cameras.len());
        assert!(cameras.len() >= 45, "Missing dialogue cameras: {cameras:?}");
        println!("{answers} answers tried");
        for (cue, answers, last, result) in [
            (Memory5, vec![0], "", 1),
            (Memory5, vec![1], "ev_1", 0),
            (Memory6, vec![0], "", 1),
            (Memory6, vec![1], "", 2),
            (OfferVuk, vec![0], "", 1),
            (OfferVuk, vec![1], "", 2),
            (OfferVuk, vec![2], "", 3),
            (LibussaHelp, vec![0], "", 1),
            (LibussaHelp, vec![1], "", 2),
            (SistersNY, vec![0], "ev_threaten", 0),
            (SistersNY, vec![1], "ev_pity", 0),
            (BigAl, vec![0], "", 1),
            (BigAl, vec![1], "", 2),
            (Chamber, vec![0], "ev_war", 0),
            (Chamber, vec![1], "ev_fight", 0),
            (Recovery, vec![0], "ev_brave", 0),
            (Recovery, vec![1], "ev_coward", 0),
            (Smith, vec![0], "ev_snotty", 0),
            (Smith, vec![1, 0, 0, 1], "ev_apology", 0),
            (Smith, vec![1, 2, 0, 0], "ev_refuse", 3),
            (Smith, vec![1, 2, 1], "ev_golden", 0),
        ] {
            let mut talk = Talk::load(cue, &install).unwrap();
            for choice in answers {
                assert!(talk.next(&table, Action::Skip).is_some() && talk.waiting);
                assert!(
                    !talk
                        .next(&table, Action::Answer(choice))
                        .unwrap()
                        .is_empty()
                );
                assert!(!talk.waiting);
            }
            assert!(talk.next(&table, Action::Skip).is_none(), "{cue:?}");
            assert_eq!(talk.branch, last.as_bytes());
            assert_eq!(talk.result, result);
        }
    }
}
