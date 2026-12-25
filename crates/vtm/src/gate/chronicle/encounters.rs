//! Campaign-specific roles. Original scene keys distinguish actors from scenery
//! and scripted civilians using the same model. XP is in the original scale.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub(in crate::gate) enum Resident {
    Hellhound,
    Vukodlak,
    Zulo,
    BoneWarden,
    VenPistol,
    VenShot,
    VenPipe,
    VenBat,
    VenSaw,
    VenFire,
    WarBeast,
    Sculpted,
    ModernOrsi,
    GioRevolver,
    GioRifle,
    GioAuto,
    GioPipe,
    GioBat,
    GioFist,
    GioSaw,
    GioStake,
    GioRocket,
    OldWraith,
    SewerGun,
    SewerLauncher,
    SewerSpider,
    Alligator,
    Underprince,
    DockSabbat,
    StowawayElder,
    Stowaway,
    Wraith,
    Entombed,
    Cobra,
    Viper,
    Cultist,
    SerpentBlade,
    SerpentFire,
    SerpentGun,
    Grenadier,
    Harpoon,
    Lucretia,
    ShockAide,
    Incinerator,
    LeopoldGuard,
    StakeAide,
    StakeHunter,
    HolyAide,
    Allatius,
    LeopoldAide,
    Wolf,
    Vozhd,
    RevenantGuard,
    TzimFledgling,
    TzimNeonate,
    TzimElder,
    VileHopper,
    BroodHopper,
    Virstania,
    Etrius,
    TeutonSword,
    TeutonHammer,
    TeutonMace,
    RedKnight,
    BlackKnight,
    Regent,
    Spider,
    SwordGhoul,
    GreatGhoul,
    BowGhoul,
    AxeGhoul,
    DarkHunter,
    WatchBlade,
    WatchPole,
    WatchBow,
    Hopper,
    Apprentice,
    Magus,
    Sorcerer,
    Gargoyle,
    Ardan,
    Whisper,
    Stalker,
    Cutpurse,
    Ravager,
    Hewer,
    Warden,
    Thrall,
    Vaclav,
    Archivist,
    Curator,
    Cantor,
    Buried,
    Adept,
    Corpse,
    BoneSword,
    BoneGreat,
    BoneBow,
    Mercurio,
    Maqqabah,
}
use Resident::*;

type Group = (Kind, u32, &'static [usize]);
fn groups(room: u8) -> &'static [Group] {
    match room {
        106 => &[
            (Kind::Resident(TzimNeonate), 70, &[102, 104, 105, 121]),
            (Kind::Resident(TzimFledgling), 50, &[103]),
            (Kind::Resident(Sculpted), 30, &[106, 122, 127, 128]),
            (
                Kind::Resident(WarBeast),
                60,
                &[107, 119, 120, 124, 125, 126],
            ),
            (Kind::Resident(Vozhd), 750, &[116]),
            (Kind::Resident(Zulo), 2000, &[117]),
        ],
        107 => &[
            (
                Kind::Resident(Hellhound),
                75,
                &[73, 81, 84, 104, 106, 107, 117, 118],
            ),
            (Kind::Resident(Vozhd), 750, &[82]),
            (Kind::Resident(WarBeast), 60, &[83, 85, 91, 102, 105, 116]),
            (Kind::Resident(Sculpted), 30, &[86, 89, 90, 103, 113, 115]),
            (Kind::Resident(TzimElder), 500, &[87, 88]),
            (Kind::Resident(Vukodlak), 1000, &[96]),
            (Kind::Resident(BoneWarden), 45, &[111, 112, 114]),
        ],
        108 => &[
            (Kind::Resident(WarBeast), 60, &[29]),
            (Kind::Resident(BoneWarden), 45, &[30, 46]),
            (Kind::Resident(Hellhound), 75, &[43, 44, 45]),
        ],

        95 => &[
            (Kind::Resident(TzimNeonate), 100, &[87]),
            (Kind::Resident(VenSaw), 100, &[88]),
            (Kind::Resident(VenFire), 100, &[89, 94]),
            (Kind::Resident(WarBeast), 60, &[90, 103, 106]),
            (Kind::Resident(Sculpted), 30, &[91, 101, 104, 105]),
            (Kind::Resident(VenBat), 100, &[92, 109, 110]),
            (Kind::Resident(VenPistol), 100, &[93, 96, 97, 98, 100, 107]),
            (Kind::Resident(VenShot), 100, &[95, 102, 108]),
            (Kind::Resident(VenPipe), 100, &[99]),
        ],
        96 => &[
            (
                Kind::Resident(VenPistol),
                100,
                &[121, 125, 129, 134, 138, 142, 149, 150],
            ),
            (Kind::Resident(VenBat), 100, &[123, 130]),
            (Kind::Resident(VenPipe), 100, &[124, 132, 135]),
            (
                Kind::Resident(Sculpted),
                30,
                &[126, 131, 137, 143, 144, 145],
            ),
            (Kind::Resident(WarBeast), 60, &[127, 141, 146, 147, 148]),
            (Kind::Resident(VenShot), 100, &[128, 133, 136, 139, 140]),
        ],
        97 => &[
            (Kind::Resident(VenShot), 100, &[131, 139, 141, 146, 147]),
            (
                Kind::Resident(Sculpted),
                30,
                &[132, 136, 142, 145, 152, 153, 156],
            ),
            (Kind::Resident(VenPipe), 100, &[133, 134, 144, 148]),
            (Kind::Resident(VenPistol), 100, &[135, 138, 143, 150]),
            (Kind::Resident(VenFire), 100, &[137]),
            (Kind::Resident(VenBat), 100, &[140, 149]),
            (Kind::Resident(TzimNeonate), 100, &[151]),
            (Kind::Resident(WarBeast), 60, &[154, 157]),
            (Kind::Resident(TzimElder), 500, &[155, 158]),
        ],
        98 => &[(Kind::Resident(ModernOrsi), 1500, &[106])],
        114 => &[(Kind::Resident(VenBat), 100, &[14, 15])],

        103 => &[
            (Kind::Resident(GioAuto), 100, &[237, 258, 267]),
            (
                Kind::Resident(GioRevolver),
                100,
                &[239, 241, 242, 255, 256, 263],
            ),
            (Kind::Resident(GioSaw), 100, &[243, 261]),
            (Kind::Resident(GioPipe), 100, &[244, 245, 249]),
            (Kind::Resident(GioBat), 100, &[247, 254, 266]),
            (Kind::Resident(GioStake), 100, &[257, 262]),
            (Kind::Resident(GioRifle), 100, &[259, 264]),
            (Kind::Resident(GioFist), 100, &[260, 268]),
            (Kind::Resident(GioRocket), 100, &[265]),
        ],
        104 => &[
            (Kind::Resident(GioRevolver), 100, &[317, 324, 339]),
            (Kind::Resident(GioSaw), 100, &[318, 322, 335, 363, 364]),
            (
                Kind::Resident(GioRifle),
                100,
                &[319, 321, 326, 330, 336, 346, 352, 357, 358, 361],
            ),
            (
                Kind::Resident(GioBat),
                100,
                &[320, 331, 333, 338, 342, 347, 351, 359, 360],
            ),
            (Kind::Resident(GioStake), 100, &[325, 334, 354]),
            (Kind::Resident(GioRocket), 100, &[327, 345]),
            (Kind::Resident(OldWraith), 125, &[328, 337, 340, 356]),
            (Kind::Resident(GioFist), 100, &[329, 343]),
            (Kind::Resident(Wraith), 125, &[332, 344, 348, 353, 355, 362]),
            (Kind::Resident(GioAuto), 100, &[341, 350]),
            (Kind::Resident(GioPipe), 100, &[349]),
        ],
        105 => &[
            (Kind::Resident(GioStake), 100, &[82]),
            (Kind::Resident(GioRevolver), 100, &[83]),
            (Kind::Resident(GioSaw), 100, &[84]),
            (Kind::Resident(GioRocket), 100, &[86, 93]),
            (Kind::Resident(OldWraith), 125, &[87]),
            (Kind::Resident(GioRifle), 100, &[88, 92]),
            (Kind::Resident(GioAuto), 100, &[89]),
        ],

        99 => &[
            (
                Kind::Resident(SewerLauncher),
                70,
                &[154, 197, 202, 203, 213],
            ),
            (Kind::Resident(Spider), 20, &[155, 156, 209, 210, 211, 212]),
            (
                Kind::Resident(SewerGun),
                50,
                &[158, 168, 171, 173, 192, 193, 196, 201, 208],
            ),
            (Kind::Leader, 30, &[167, 175, 191, 194, 204]),
            (
                Kind::Resident(SewerSpider),
                75,
                &[169, 170, 174, 198, 199, 200],
            ),
            (Kind::Rat, 20, &[172, 195]),
        ],
        100 => &[
            (
                Kind::Resident(Stowaway),
                100,
                &[229, 252, 253, 255, 259, 280, 281, 284, 302, 303],
            ),
            (
                Kind::Resident(Spider),
                20,
                &[
                    235, 237, 238, 240, 241, 242, 243, 296, 297, 298, 299, 300, 301, 304, 305, 307,
                ],
            ),
            (Kind::Leader, 30, &[236, 239, 260, 273, 306]),
            (
                Kind::Resident(SewerSpider),
                75,
                &[251, 254, 256, 258, 261, 272, 276, 278, 279, 285],
            ),
            (Kind::Rat, 20, &[257, 277]),
            (
                Kind::Resident(SewerLauncher),
                70,
                &[274, 275, 282, 283, 308, 309],
            ),
        ],
        101 => &[
            (Kind::Resident(Alligator), 75, &[298, 312, 360, 361]),
            (
                Kind::Resident(Spider),
                20,
                &[299, 300, 302, 353, 354, 356, 357, 358, 359],
            ),
            (
                Kind::Resident(Stowaway),
                100,
                &[301, 332, 333, 337, 338, 355],
            ),
            (
                Kind::Resident(SewerSpider),
                75,
                &[303, 315, 320, 321, 323, 329, 334, 342],
            ),
            (
                Kind::Rat,
                20,
                &[313, 316, 318, 328, 344, 345, 346, 347, 348, 349, 350],
            ),
            (Kind::Resident(SewerLauncher), 70, &[314, 343]),
            (
                Kind::Resident(StowawayElder),
                500,
                &[317, 319, 322, 331, 335, 339],
            ),
            (Kind::Leader, 30, &[324, 325, 326, 327, 330, 336, 340, 341]),
        ],
        102 => &[(Kind::Resident(Underprince), 1200, &[50])],
        112 => &[],

        93 => &[(Kind::Resident(DockSabbat), 70, &[126, 130, 131])],
        94 => &[],
        109 => &[],
        111 => &[],

        92 => &[
            (Kind::Resident(StowawayElder), 500, &[40]),
            (Kind::Resident(Stowaway), 100, &[45]),
        ],

        80 => &[(
            Kind::Resident(Spider),
            75,
            &[
                211, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 250, 251, 252, 253,
                257, 258,
            ],
        )],
        81 => &[
            (Kind::Resident(Wraith), 125, &[194, 223, 232, 233, 234]),
            (
                Kind::Resident(Entombed),
                125,
                &[195, 221, 222, 224, 225, 227, 231],
            ),
            (
                Kind::Resident(Spider),
                75,
                &[200, 201, 202, 203, 204, 205, 230],
            ),
        ],
        82 => &[
            (
                Kind::Resident(Spider),
                75,
                &[150, 152, 154, 159, 160, 161, 162, 163, 164, 165, 193],
            ),
            (
                Kind::Resident(Wraith),
                125,
                &[151, 158, 166, 167, 168, 171, 172, 173, 177],
            ),
            (
                Kind::Resident(Entombed),
                125,
                &[155, 156, 157, 169, 170, 176],
            ),
        ],
        83 => &[(Kind::Resident(Viper), 20, &[21, 25, 26, 27, 28])],

        85 => &[],
        86 => &[
            (Kind::Resident(Viper), 20, &[239, 277]),
            (
                Kind::Resident(SerpentBlade),
                100,
                &[241, 242, 244, 245, 246, 247, 273, 274, 275],
            ),
            (Kind::Resident(SerpentFire), 100, &[243, 261, 266]),
            (
                Kind::Resident(Cultist),
                70,
                &[
                    248, 249, 251, 253, 254, 255, 256, 257, 258, 259, 260, 262, 263, 264, 265, 268,
                    269, 270, 271, 276,
                ],
            ),
            (Kind::Resident(Grenadier), 100, &[250]),
            (Kind::Resident(Harpoon), 500, &[267, 272]),
        ],
        87 => &[
            (
                Kind::Resident(Viper),
                20,
                &[
                    284, 287, 296, 300, 318, 355, 356, 367, 368, 369, 370, 371, 372, 373, 375,
                ],
            ),
            (
                Kind::Resident(Cultist),
                70,
                &[
                    290, 316, 339, 341, 348, 349, 351, 353, 354, 358, 361, 365, 374, 377,
                ],
            ),
            (Kind::Resident(Harpoon), 500, &[305, 360]),
            (Kind::Resident(SerpentGun), 100, &[306, 307, 308, 359]),
            (Kind::Resident(SerpentBlade), 100, &[309, 310, 376]),
            (Kind::Resident(Grenadier), 100, &[317, 352, 357]),
            (Kind::Resident(SerpentFire), 100, &[340, 350]),
        ],
        88 => &[
            (
                Kind::Resident(Viper),
                20,
                &[
                    217, 220, 224, 228, 229, 237, 256, 259, 260, 261, 262, 263, 264, 265, 266, 267,
                    279, 283,
                ],
            ),
            (
                Kind::Resident(SerpentBlade),
                100,
                &[225, 226, 234, 257, 258],
            ),
            (Kind::Resident(SerpentFire), 100, &[235, 274]),
            (Kind::Resident(SerpentGun), 100, &[236, 243, 248, 277]),
            (Kind::Resident(Harpoon), 500, &[238, 250, 253, 255]),
            (
                Kind::Resident(Cultist),
                70,
                &[
                    239, 240, 241, 244, 245, 246, 247, 251, 252, 254, 273, 275, 278, 280, 282, 284,
                ],
            ),
            (Kind::Resident(Grenadier), 100, &[242, 249, 276]),
        ],
        89 => &[
            (Kind::Resident(Grenadier), 100, &[162]),
            (
                Kind::Resident(Viper),
                20,
                &[163, 164, 169, 173, 177, 182, 183],
            ),
            (Kind::Resident(Harpoon), 500, &[172]),
            (Kind::Resident(Lucretia), 1000, &[176]),
            (Kind::Resident(SerpentGun), 100, &[178, 179]),
            (Kind::Resident(Cultist), 70, &[180, 184]),
        ],

        75 => &[
            (Kind::Resident(ShockAide), 70, &[203, 216, 234, 256]),
            (Kind::Resident(LeopoldAide), 70, &[210, 213, 219, 238]),
            (Kind::Resident(Incinerator), 75, &[211, 231, 249, 254]),
            (Kind::Resident(LeopoldGuard), 75, &[214, 237, 240, 248, 275]),
            (Kind::Resident(StakeAide), 70, &[215, 222, 242, 246, 250]),
            (
                Kind::Resident(StakeHunter),
                75,
                &[221, 229, 232, 233, 235, 236, 251, 252, 253, 255],
            ),
            (Kind::Resident(HolyAide), 70, &[228, 230, 239, 247]),
        ],
        76 => &[
            (
                Kind::Resident(LeopoldAide),
                70,
                &[162, 164, 174, 196, 212, 216],
            ),
            (
                Kind::Resident(LeopoldGuard),
                75,
                &[163, 170, 182, 194, 198, 201, 207, 217, 218, 220, 222],
            ),
            (
                Kind::Resident(Incinerator),
                75,
                &[165, 168, 185, 187, 190, 199],
            ),
            (
                Kind::Resident(StakeAide),
                70,
                &[166, 169, 171, 180, 184, 193, 195, 209],
            ),
            (
                Kind::Resident(ShockAide),
                70,
                &[175, 188, 189, 203, 204, 206],
            ),
            (
                Kind::Resident(StakeHunter),
                75,
                &[176, 179, 183, 186, 192, 202, 210, 213],
            ),
            (
                Kind::Resident(HolyAide),
                70,
                &[177, 178, 181, 191, 197, 200, 205, 208, 211, 214, 215, 219],
            ),
        ],
        77 => &[
            (
                Kind::Resident(StakeHunter),
                75,
                &[115, 130, 134, 135, 136, 138, 142, 143, 145, 146, 151, 152],
            ),
            (
                Kind::Resident(LeopoldGuard),
                75,
                &[116, 118, 128, 133, 137, 139, 140, 148, 153],
            ),
            (Kind::Resident(Incinerator), 75, &[120, 144, 147, 150]),
            (Kind::Resident(Allatius), 500, &[126]),
            (Kind::Resident(StakeAide), 70, &[127, 129, 131]),
            (Kind::Resident(ShockAide), 70, &[149]),
        ],

        70 => &[],
        71 => &[
            (Kind::Resident(Wolf), 20, &[183, 233, 234]),
            (Kind::Resident(TzimNeonate), 70, &[184, 185, 231, 232]),
            (Kind::Resident(TzimFledgling), 50, &[186, 187, 196]),
            (
                Kind::Resident(RevenantGuard),
                40,
                &[201, 217, 219, 220, 222, 223, 224],
            ),
            (
                Kind::Szlachta,
                20,
                &[203, 205, 206, 208, 216, 218, 221, 226, 227],
            ),
            (Kind::Resident(SwordGhoul), 40, &[204, 207, 228]),
            (Kind::Leader, 20, &[225]),
            (Kind::WarGhoul, 60, &[243, 244, 245]),
        ],
        72 => &[
            (
                Kind::Resident(Wolf),
                20,
                &[188, 189, 214, 244, 245, 253, 254],
            ),
            (Kind::WarGhoul, 60, &[199, 217, 230, 238, 242]),
            (Kind::Resident(TzimElder), 500, &[200, 211, 237]),
            (
                Kind::Szlachta,
                20,
                &[207, 208, 209, 212, 213, 231, 232, 236, 239, 240, 241, 243],
            ),
            (Kind::Leader, 20, &[210, 216, 235]),
            (Kind::Resident(RevenantGuard), 40, &[215, 234, 250]),
            (Kind::Resident(TzimNeonate), 70, &[233, 249, 252, 255, 256]),
        ],
        73 => &[
            (Kind::Resident(Wolf), 20, &[91, 92, 113, 114]),
            (Kind::Resident(TzimElder), 500, &[93, 100, 109, 111, 112]),
            (Kind::Resident(TzimNeonate), 70, &[94]),
            (Kind::Resident(Vozhd), 750, &[106]),
        ],
        74 => &[],

        47 => &[],
        59 => &[
            (Kind::Resident(Gargoyle), 90, &[53]),
            (Kind::Resident(Magus), 70, &[62, 64]),
            (Kind::Resident(Etrius), 1000, &[63]),
        ],
        60 => &[
            (
                Kind::Resident(Gargoyle),
                90,
                &[
                    138, 139, 148, 157, 158, 163, 164, 165, 166, 169, 170, 174, 175, 178, 180,
                ],
            ),
            (Kind::Resident(Magus), 70, &[145, 147, 171, 172, 173, 177]),
            (Kind::Resident(Sorcerer), 100, &[146, 176]),
            (Kind::Resident(Virstania), 300, &[162]),
        ],
        61 => &[
            (Kind::Resident(Regent), 500, &[299, 330, 379]),
            (
                Kind::Resident(Sorcerer),
                100,
                &[
                    329, 334, 335, 349, 350, 351, 352, 358, 359, 362, 369, 370, 371, 372,
                ],
            ),
            (Kind::Resident(Magus), 70, &[331, 336, 337, 338, 361, 373]),
            (Kind::Resident(Apprentice), 50, &[332, 357, 360]),
            (
                Kind::Resident(VileHopper),
                25,
                &[333, 353, 354, 355, 356, 363, 364, 365, 367],
            ),
            (Kind::Resident(BroodHopper), 30, &[366, 368]),
        ],
        62 => &[
            (
                Kind::Resident(Regent),
                500,
                &[268, 300, 301, 304, 309, 319, 321, 323, 336, 337],
            ),
            (
                Kind::Resident(VileHopper),
                25,
                &[274, 276, 278, 327, 329, 330, 331, 332, 333, 334],
            ),
            (Kind::Resident(BroodHopper), 30, &[275, 277, 326, 328]),
            (
                Kind::Resident(Sorcerer),
                100,
                &[298, 308, 311, 314, 318, 320, 322, 324],
            ),
            (
                Kind::Resident(Magus),
                70,
                &[299, 302, 303, 306, 307, 310, 312, 313],
            ),
            (Kind::Resident(Apprentice), 50, &[305, 317]),
        ],

        49 => &[
            (Kind::Resident(Hopper), 20, &[304]),
            (Kind::Resident(Sorcerer), 100, &[305]),
            (Kind::Resident(Regent), 500, &[306, 307]),
            (Kind::Resident(TeutonSword), 50, &[308, 326, 329, 332, 335]),
            (
                Kind::Resident(TeutonMace),
                50,
                &[309, 325, 327, 330, 334, 337, 338, 340],
            ),
            (
                Kind::Resident(TeutonHammer),
                50,
                &[310, 324, 328, 331, 333, 336, 339, 341],
            ),
            (Kind::Resident(BlackKnight), 50, &[342]),
        ],
        50 => &[
            (
                Kind::Resident(TeutonMace),
                50,
                &[215, 220, 228, 233, 239, 242, 245],
            ),
            (
                Kind::Resident(TeutonSword),
                50,
                &[216, 221, 229, 230, 231, 234, 236, 237, 238, 240, 243, 246],
            ),
            (Kind::Resident(Sorcerer), 100, &[217]),
            (
                Kind::Resident(TeutonHammer),
                50,
                &[218, 219, 227, 232, 235, 241, 244, 273, 274],
            ),
            (Kind::Resident(Magus), 70, &[222, 226]),
            (Kind::Resident(RedKnight), 50, &[272]),
        ],
        51 => &[
            (Kind::Resident(Sorcerer), 100, &[279]),
            (Kind::Resident(Hopper), 20, &[202]),
            (Kind::Resident(Hopper), 20, &[277]),
            (Kind::Resident(TeutonHammer), 50, &[212]),
            (Kind::Resident(TeutonHammer), 50, &[258]),
            (Kind::Rat, 10, &[259]),
            (Kind::Leader, 20, &[260]),
            (Kind::Leader, 20, &[186]),
            (Kind::Resident(Hopper), 20, &[192, 265, 269, 270, 283]),
            (
                Kind::Resident(TeutonSword),
                50,
                &[217, 218, 221, 222, 223, 227, 229, 234, 236, 275, 291],
            ),
            (
                Kind::Resident(TeutonMace),
                50,
                &[219, 224, 225, 228, 230, 232, 235, 237, 238],
            ),
            (Kind::Resident(TeutonHammer), 50, &[220, 226, 231, 233]),
            (Kind::Resident(Magus), 70, &[266, 267, 268, 282, 290]),
        ],
        52 => &[
            (Kind::Resident(TeutonHammer), 50, &[436]),
            (Kind::Resident(TeutonHammer), 50, &[380]),
            (Kind::Resident(TeutonMace), 50, &[435]),
            (Kind::Leader, 20, &[434]),
            (Kind::Leader, 20, &[379]),
            (Kind::Leader, 20, &[386, 388, 390, 392, 398, 402, 431]),
            (
                Kind::Resident(Spider),
                20,
                &[387, 395, 399, 401, 427, 429, 433],
            ),
            (
                Kind::Resident(TeutonHammer),
                50,
                &[393, 403, 404, 410, 411, 414, 417, 425, 430],
            ),
            (Kind::Rat, 10, &[397, 428]),
            (
                Kind::Resident(TeutonMace),
                50,
                &[400, 405, 415, 418, 420, 421, 426],
            ),
            (
                Kind::Resident(TeutonSword),
                50,
                &[406, 412, 413, 416, 419, 422, 423, 424],
            ),
        ],

        43 => &[
            (
                Kind::Resident(SwordGhoul),
                30,
                &[82, 83, 84, 86, 87, 88, 89, 90, 91, 122],
            ),
            (Kind::Resident(BowGhoul), 30, &[85, 92]),
            (Kind::Rat, 10, &[108, 109, 120, 121]),
            (Kind::Leader, 20, &[115, 116, 117]),
        ],
        44 => &[
            (
                Kind::Resident(GreatGhoul),
                30,
                &[73, 74, 75, 94, 96, 99, 100, 109, 112, 113, 115, 120, 121],
            ),
            (
                Kind::Resident(BowGhoul),
                30,
                &[76, 77, 79, 81, 114, 116, 122],
            ),
            (Kind::Resident(AxeGhoul), 30, &[78, 95, 117]),
            (Kind::Resident(SwordGhoul), 30, &[80, 119]),
            (Kind::Leader, 20, &[82, 97, 98, 111, 118]),
            (Kind::Rat, 10, &[110]),
        ],
        45 => &[
            (Kind::Resident(BowGhoul), 30, &[85, 131]),
            (Kind::Resident(AxeGhoul), 30, &[86, 87, 91, 92, 130, 133]),
            (
                Kind::Resident(DarkHunter),
                75,
                &[103, 104, 105, 120, 121, 122, 123, 124, 125, 126],
            ),
            (Kind::Resident(GreatGhoul), 30, &[129, 132]),
        ],

        41 => &[
            (Kind::Resident(WatchPole), 0, &[51]),
            (Kind::Resident(WatchBlade), 0, &[52, 53, 54, 55]),
        ],
        42 => &[
            (Kind::Resident(WatchBow), 0, &[76, 89]),
            (Kind::Resident(WatchBlade), 0, &[77, 78, 79, 88]),
            (Kind::Resident(WatchPole), 0, &[80, 87]),
        ],
        12 => &[(Kind::Knight, 0, &[114, 115, 116, 121])],
        15 => &[(Kind::Knight, 0, &[71, 75])],
        24 => &[(Kind::Knight, 0, &[49, 52, 53])],
        21 => &[(Kind::Resident(Maqqabah), 400, &[132])],
        29 => &[
            (
                Kind::Resident(Archivist),
                50,
                &[347, 359, 367, 369, 376, 377, 379, 381, 382, 409, 414],
            ),
            (Kind::Resident(Curator), 50, &[348, 360, 373, 415]),
            (Kind::Resident(BoneBow), 30, &[364, 375]),
            (
                Kind::Resident(Corpse),
                25,
                &[365, 366, 370, 371, 374, 380, 388, 389, 411, 413],
            ),
            (Kind::Resident(Cantor), 50, &[368]),
            (Kind::Rat, 10, &[372]),
            (Kind::Resident(BoneSword), 30, &[378, 410]),
            (Kind::Resident(BoneGreat), 30, &[412]),
        ],
        30 => &[
            (Kind::Resident(Adept), 70, &[187, 222]),
            (Kind::Resident(BoneGreat), 30, &[188, 271]),
            (Kind::Resident(BoneBow), 30, &[189, 191]),
            (Kind::Resident(BoneSword), 30, &[190, 232]),
            (Kind::Leader, 20, &[195, 210, 215, 264]),
            (
                Kind::Resident(Corpse),
                25,
                &[216, 220, 221, 226, 229, 262, 267, 268],
            ),
            (Kind::Resident(Curator), 50, &[217, 238, 239]),
            (Kind::Resident(Cantor), 50, &[218, 230]),
            (
                Kind::Resident(Buried),
                50,
                &[219, 235, 240, 260, 261, 265, 266],
            ),
            (Kind::Rat, 10, &[223, 243, 254, 263]),
            (
                Kind::Resident(Archivist),
                50,
                &[227, 228, 231, 236, 237, 241, 242, 259],
            ),
        ],
        31 => &[
            (Kind::Resident(Curator), 50, &[180, 208, 215, 219, 229, 247]),
            (Kind::Resident(Buried), 50, &[183, 222]),
            (Kind::Leader, 20, &[198, 248, 249]),
            (Kind::Resident(Archivist), 50, &[209, 218, 221]),
            (Kind::Resident(Corpse), 25, &[210, 212, 216, 223, 244, 246]),
            (Kind::Resident(Cantor), 50, &[211, 220]),
            (Kind::Resident(Adept), 70, &[213, 217, 228, 250, 252]),
            (Kind::Resident(BoneGreat), 30, &[214, 245]),
            (Kind::Resident(BoneSword), 30, &[224]),
            (Kind::Resident(BoneBow), 30, &[227, 251]),
            (Kind::Resident(Mercurio), 300, &[230]),
        ],

        22 => &[],
        23 => &[],
        36 => &[
            (Kind::Leader, 20, &[248, 249, 253, 256, 259, 261, 262, 264]),
            (
                Kind::Resident(Cutpurse),
                50,
                &[266, 269, 273, 292, 308, 320],
            ),
            (
                Kind::Resident(Stalker),
                70,
                &[
                    267, 270, 274, 275, 277, 293, 302, 312, 313, 314, 315, 316, 322,
                ],
            ),
            (
                Kind::Resident(Whisper),
                50,
                &[
                    268, 271, 279, 285, 295, 301, 303, 304, 309, 310, 311, 321, 337,
                ],
            ),
            (Kind::Resident(Ravager), 50, &[276, 299, 307, 318, 323]),
            (
                Kind::Resident(Hewer),
                50,
                &[278, 291, 294, 300, 305, 306, 317, 319, 324],
            ),
        ],
        37 => &[
            (Kind::Resident(Warden), 500, &[131]),
            (
                Kind::Resident(Whisper),
                50,
                &[132, 136, 141, 142, 143, 144, 151, 152, 153, 154],
            ),
            (
                Kind::Resident(Stalker),
                70,
                &[137, 138, 139, 140, 145, 146, 147, 148, 149, 150, 156, 157],
            ),
        ],
        38 => &[
            (Kind::Leader, 20, &[180, 183, 198]),
            (Kind::Rat, 10, &[181, 197]),
            (Kind::Resident(Stalker), 70, &[187, 215]),
            (Kind::Resident(Whisper), 50, &[196, 214]),
            (Kind::Resident(Thrall), 40, &[201, 213]),
            (Kind::Resident(Vaclav), 500, &[211]),
        ],
        32 => &[
            (
                Kind::Resident(Hopper),
                20,
                &[
                    401, 408, 409, 410, 411, 412, 413, 414, 423, 424, 425, 426, 430, 431, 432, 433,
                    436, 437, 438, 439, 440, 441, 442,
                ],
            ),
            (
                Kind::Resident(Magus),
                70,
                &[402, 415, 416, 417, 420, 421, 427],
            ),
            (
                Kind::Resident(Sorcerer),
                100,
                &[407, 418, 419, 422, 428, 429, 435, 443, 444, 445, 446, 478],
            ),
            (Kind::Resident(Apprentice), 50, &[434]),
        ],
        33 => &[
            (
                Kind::Resident(Hopper),
                20,
                &[
                    207, 211, 212, 213, 221, 222, 225, 229, 230, 231, 232, 236, 237,
                ],
            ),
            (Kind::Resident(Apprentice), 50, &[208, 219, 226]),
            (
                Kind::Resident(Sorcerer),
                100,
                &[209, 210, 220, 223, 227, 234],
            ),
            (Kind::Resident(Magus), 70, &[218, 224, 228, 233, 235]),
        ],
        34 => &[
            (Kind::Resident(Gargoyle), 90, &[34]),
            (
                Kind::Resident(Hopper),
                20,
                &[31, 39, 40, 41, 42, 43, 44, 45, 46, 47],
            ),
            (Kind::Resident(Sorcerer), 100, &[32, 38]),
        ],
        35 => &[(Kind::Resident(Ardan), 600, &[30])],
        _ => &[],
    }
}
pub(in crate::gate) fn occupant(room: u8, key: usize) -> Option<Kind> {
    groups(room)
        .iter()
        .find(|g| g.2.contains(&key))
        .map(|g| g.0)
}
pub(in crate::gate) fn population(room: u8) -> usize {
    groups(room).iter().map(|g| g.2.len()).sum()
}
pub(in crate::gate) fn reward(room: u8, key: usize) -> u32 {
    if (room, key) == (89, 161) {
        return 1000;
    }
    groups(room)
        .iter()
        .find(|g| g.2.contains(&key))
        .map_or(0, |g| g.1)
}

impl Kind {
    pub(in crate::gate) fn neutral(self) -> bool {
        matches!(
            self,
            Self::Knight | Self::Resident(WatchBlade | WatchPole | WatchBow)
        )
    }
}
impl Resident {
    pub fn name(self) -> &'static str {
        match self {
            Whisper => "Nosferatu fledgling",
            Stalker => "Nosferatu stalker",
            Cutpurse => "Nosferatu cutpurse",
            Ravager => "Nosferatu guard",
            Hewer => "Nosferatu swordsman",
            Warden => "Nosferatu warden",
            Thrall => "Ghoul guard",
            Vaclav => "Václav",
            Hopper => "Hopper",
            Apprentice => "Tremere fledgling",
            Magus => "Tremere neonate",
            Sorcerer => "Tremere ancilla",
            Gargoyle => "Gargoyle",
            Ardan => "Ardan",
            WatchBlade => "Vienna watch",
            WatchPole => "Vienna polearm guard",
            WatchBow => "Vienna crossbowman",
            SwordGhoul => "Lasombra swordsman",
            GreatGhoul => "Lasombra greatsword",
            BowGhoul => "Lasombra crossbowman",
            AxeGhoul => "Lasombra axeman",
            DarkHunter => "Dark hunter",
            TeutonSword => "Teutonic swordsman",
            TeutonHammer => "Teutonic hammer guard",
            TeutonMace => "Teutonic mace guard",
            RedKnight => "Red knight",
            BlackKnight => "Black knight",
            Regent => "Tremere elder",
            Spider => "Ghoul spider",
            VileHopper => "Hopper packmate",
            BroodHopper => "Hopper matriarch",
            Virstania => "Virstania",
            Etrius => "Etrius",
            Wolf => "Wolf",
            Vozhd => "Vozhd",
            RevenantGuard => "Přemysl revenant",
            TzimFledgling => "Tzimisce fledgling",
            TzimNeonate => "Tzimisce neonate",
            TzimElder => "Tzimisce elder",
            LeopoldAide => "Leopold aide",
            ShockAide => "Leopold orderly",
            Incinerator => "Incinerator",
            LeopoldGuard => "Leopold gunner",
            StakeAide => "Leopold assistant",
            StakeHunter => "Leopold hunter",
            HolyAide => "Leopold acolyte",
            Allatius => "Father Allatius",
            Viper => "Viper",
            Cultist => "Setite initiate",
            SerpentBlade => "Temple guard",
            SerpentFire => "Temple burner",
            SerpentGun => "Setite rifleman",
            Grenadier => "Setite grenadier",
            Harpoon => "Setite elder",
            Lucretia => "Lucretia",
            Wraith => "Wraith",
            Entombed => "Entombed wraith",
            Cobra => "Lucretia / Cobra",
            StowawayElder => "Nosferatu elder",
            Stowaway => "Nosferatu ancilla",
            DockSabbat => "Sabbat Nosferatu",
            SewerGun => "Sabbat gunner",
            SewerLauncher => "Sabbat grenadier",
            SewerSpider => "Ghoul spider",
            Alligator => "Alligator",
            Underprince => "Underprince",
            GioRevolver => "Giovanni enforcer",
            GioRifle => "Giovanni rifleman",
            GioAuto => "Giovanni heavy",
            GioPipe => "Giovanni bruiser",
            GioBat => "Giovanni guard",
            GioFist => "Giovanni brawler",
            GioSaw => "Giovanni butcher",
            GioStake => "Giovanni hunter",
            GioRocket => "Giovanni demolisher",
            OldWraith => "Elder wraith",
            VenPistol => "Ventrue marksman",
            VenShot => "Ventrue sentry",
            VenPipe => "Ventrue thug",
            VenBat => "Ventrue guard",
            VenSaw => "Ventrue cutter",
            VenFire => "Ventrue burner",
            WarBeast => "Armoured war ghoul",
            Sculpted => "Szlachta",
            ModernOrsi => "Count Orsi",
            Hellhound => "Demon hound",
            Vukodlak => "Vukodlak",
            Zulo => "Vukodlak / Zulo",
            BoneWarden => "Szlachta warden",
            Archivist => "Cappadocian archivist",
            Curator => "Cappadocian keeper",
            Cantor => "Cappadocian cantor",
            Buried => "Buried Cappadocian",
            Adept => "Cappadocian adept",
            Corpse => "Walking dead",
            BoneSword => "Bone guard",
            BoneGreat => "Bone sentinel",
            BoneBow => "Bone archer",
            Mercurio => "Mercurio",
            Maqqabah => "Maqqabah",
        }
    }
    pub fn tip(self) -> (&'static str, &'static str) {
        match self {
            Whisper => ("Fists", "A new vampire. Keep out of reach."),
            Stalker => ("Ambush", "Agile. A close hit can knock you down."),
            Cutpurse => ("Dagger", "Quick blade. Parry or block."),
            Ravager => ("Halberd", "Two hands. Avoid the heavy blade."),
            Hewer => ("Sword", "A sharp edge. Keep your guard up."),
            Warden => ("War axe", "An experienced guard with a heavy axe."),
            Thrall => ("Flamberge", "Mortal ghoul. Two hands and a heavy blade."),
            Vaclav => ("Claws", "Strong grip. Dodge the grapple."),
            Hopper => ("Bite", "Fragile. Close quickly before it bites."),
            Apprentice => ("Fists", "A new vampire with little combat training."),
            Magus => ("Grapple", "Stay outside arm’s reach."),
            Sorcerer => (
                "Strength of the Earth",
                "One blood. Wait out the extra Stamina.",
            ),
            Gargoyle => ("Stone claws", "Fortitude and Potence. Keep your distance."),
            Ardan => (
                "Strength of the Earth",
                "Gains Strength and Stamina. Watch the timer.",
            ),
            WatchBlade => ("Falchion", "Mortal guard. Neutral until attacked."),
            WatchPole => ("Poleaxe", "Mortal guard. Neutral until attacked."),
            WatchBow => ("Crossbow", "Mortal guard. 90 m range, pierces 2 armor."),
            SwordGhoul => ("Falchion", "Mortal ghoul. Potence 1, one blood point."),
            GreatGhoul => ("Claymore", "Two-handed blade. Potence 1, one blood point."),
            BowGhoul => ("Crossbow", "Medium crossbow. Get close to force a punch."),
            AxeGhoul => ("Battle-ax", "Two-handed axe. Potence 1, one blood point."),
            DarkHunter => ("Shadow claws", "Shadow construct. No blood or corpse."),
            TeutonSword => ("Greatsword", "Mortal. Heavy blade and padded armor."),
            TeutonHammer => ("Warhammer", "Mortal. Two hands, bashing damage."),
            TeutonMace => ("Spiked mace", "Mortal. Spikes cut through flesh."),
            RedKnight => ("Battle-ax", "Cainite. Armored. Watch the second rank."),
            BlackKnight => ("Battle-ax", "Cainite. Armored and hard to wound."),
            Regent => ("Blood magic", "Cainite. Close in before the next spell."),
            Spider => ("Bite", "Small and frail. One point of vitae."),
            VileHopper => ("Bite", "Small, quick. No vitae."),
            BroodHopper => ("Bite", "A deeper bite. No vitae."),
            Virstania => (
                "Earth magic",
                "Gargoyle maker. Toughens her skin with vitae.",
            ),
            Etrius => ("Earth magic", "Tremere elder. Survive his first rush."),
            Wolf => ("Bite", "Living animal. Lethal bite, no armor."),
            Vozhd => (
                "Crushing blow",
                "Armored war ghoul. Bypass its plates or use fire.",
            ),
            RevenantGuard => (
                "Flamberge",
                "Revenant. Two-handed blade and inherited vitae.",
            ),
            TzimFledgling => ("Claws", "Young Cainite. Weak guard, lethal claws."),
            TzimNeonate => ("Claws", "Cainite. Bone claws and a quick counter."),
            TzimElder => ("Claws", "Cainite. Precise claws, strong defense."),
            LeopoldAide => ("Pistol", "Mortal. One magazine and a few spare rounds."),
            ShockAide => (
                "Stun baton",
                "Mortal. A contact shock deals bashing damage.",
            ),
            Incinerator => (
                "Short flame jet",
                "Fire ignores armor. Dodge before the fuel runs out.",
            ),
            LeopoldGuard => (
                "Pump shotgun",
                "Five shells and two spare. Dodge or use cover.",
            ),
            StakeAide => ("Wooden stake", "Mortal. A heart strike needs three wounds."),
            StakeHunter => ("Wooden stake", "Mortal. Defend against a heart strike."),
            HolyAide => (
                "Holy water",
                "Mortal. A vial of water needs faith to become a bane.",
            ),
            Allatius => ("Cane", "Mortal. Look for his supply of vitae."),
            Viper => (
                "Bite",
                "Two lethal dice. Ordinary venom has little effect on the undead.",
            ),
            Cultist => ("Fists", "A close-range brawler. Can be soaked by vampires."),
            SerpentBlade => ("Machete", "A short blade inflicts lethal wounds."),
            SerpentFire => ("Flame jet", "Short jet, once. Only Fortitude soaks fire."),
            SerpentGun => ("Assault rifle", "Watch the muzzle. Dodge or use cover."),
            Grenadier => ("Grenade launcher", "One round. Keep two metres apart."),
            Harpoon => (
                "Stake gun",
                "One heart shot. Three wounds paralyse a vampire.",
            ),
            Lucretia => (
                "Serpent staff",
                "Lily must resist the blood bond to strike her sire.",
            ),
            Wraith => ("Spectral claws", "Manifested spirit. No blood to drain."),
            Entombed => ("Spectral claws", "A slower apparition with no blood."),
            Cobra => (
                "Serpent bite",
                "Serpentis. Keep clear of the jaws. Lily is still bound.",
            ),
            StowawayElder => (
                "Raking claws",
                "Lethal claws and Potence. Keep your distance.",
            ),
            Stowaway => ("Raking claws", "Lethal claws. Potence adds a die."),
            DockSabbat => ("Raking claws", "Lethal claws. Potence adds a die."),
            SewerGun => ("Submachine gun", "Burst fire. Dodge or take cover."),
            SewerLauncher => ("Grenade launcher", "One round. Keep two metres apart."),
            SewerSpider => ("Bite", "Lethal bite with one die of Potence."),
            Alligator => (
                "Locking bite",
                "Seven lethal dice and a clinch. One die of hide.",
            ),
            Underprince => (
                "Raking claws",
                "Sabbat elder. Strong, quick and hard to wound.",
            ),
            GioRevolver => ("Revolver", "Six shots. Close in while he reloads."),
            GioRifle => (
                "Assault rifle",
                "Watch the firing lane. Cover reduces the pool.",
            ),
            GioAuto => ("Chain gun", "Automatic fire. Break line of sight."),
            GioPipe => ("Lead pipe", "Potence adds a die to his swing."),
            GioBat => ("Baseball bat", "Blunt swing. Dodge, block or parry."),
            GioFist => ("Brass knuckles", "Potence and a close punch."),
            GioSaw => ("Chainsaw", "Lethal teeth. Step back before the swing."),
            GioStake => ("Stake gun", "One heart shot. Dodge or use cover."),
            GioRocket => ("Rocket launcher", "One blast. Stay two metres apart."),
            OldWraith => (
                "Spectral claws",
                "Manifested spirit. No blood or wound penalties.",
            ),
            VenPistol => ("Pistol", "Single shots. Dodge or break the firing lane."),
            VenShot => ("Shotgun", "Watch close range. Cover spoils his aim."),
            VenPipe => ("Lead pipe", "Blunt swing. Armour and Stamina soak."),
            VenBat => ("Baseball bat", "Blunt swing. Dodge, block or parry."),
            VenSaw => ("Chainsaw", "Lethal teeth. Step back before the swing."),
            VenFire => ("Flamethrower", "One jet. Dodge clear of the flames."),
            WarBeast => ("Bone claws", "A living ghoul. Potence adds a die."),
            Sculpted => ("Bone blades", "A living ghoul. Close, lethal claws."),
            ModernOrsi => ("Pistol", "Fortitude protects him. Close during the reload."),
            Hellhound => ("Bite", "Living war hound. Lethal bite, no armor."),
            Vukodlak => ("Claws", "An elder. Lethal claws and Fortitude."),
            Zulo => ("Bite", "Horrid Form. Powerful bite and hardened flesh."),
            BoneWarden => ("Bone blades", "Potence and thickened skin. Lethal claws."),
            Maqqabah => (
                "Clay fist",
                "Heavy punch. Dodge or block. No blood or worn armour.",
            ),
            Mercurio => (
                "Staff sweep",
                "The low windup signals a sweep. Dodge or parry.",
            ),
            BoneBow => (
                "Longbow",
                "Keep cover. Arrows pierce four points of worn armour.",
            ),
            BoneGreat => ("Claymore", "Two hands. Parry or dodge the heavy blade."),
            BoneSword => ("Scimitar", "Keep clear of the blade."),
            Corpse => ("Reanimated", "Slow fists. No blood to draw."),
            _ => ("Scythe", "A two-handed blade. Parry or dodge it."),
        }
    }
    pub fn senses(self) -> (u8, u8) {
        match self {
            Corpse | BoneSword | BoneBow | BoneGreat => (1, 1),
            Vaclav | Warden | Stalker | Mercurio | Adept => (3, 2),
            Viper => (3, 3),
            OldWraith | Wraith | Entombed => (2, 3),
            Cobra => (4, 3),
            Wolf | Hellhound => (3, 2),
            Vozhd => (1, 4),
            Buried => (2, 3),
            _ => (2, 1),
        }
    }
    pub fn blood(self) -> u8 {
        match self {
            OldWraith | Wraith | Entombed | Wolf | WatchPole | WatchBlade | WatchBow | Maqqabah
            | Corpse | BoneSword | BoneGreat | BoneBow => 0,
            Stalker => 3,
            Warden => 5,
            SwordGhoul | GreatGhoul | BowGhoul | AxeGhoul | Thrall => 1,
            TeutonSword | TeutonHammer | TeutonMace | DarkHunter | LeopoldAide | ShockAide
            | Incinerator | LeopoldGuard | StakeAide | StakeHunter | HolyAide | Allatius => 0,
            Vaclav => 20,
            VileHopper | BroodHopper | Hopper => 0,
            Magus => 3,
            Sorcerer => 4,
            Gargoyle => 4,
            Ardan => 26,
            RedKnight => 4,
            BlackKnight => 5,
            Regent => 28,
            Spider => 1,
            Virstania => 28,
            Etrius => 30,
            Vozhd => 15,
            RevenantGuard => 2,
            TzimFledgling => 3,
            TzimNeonate => 4,
            TzimElder => 6,
            Viper => 1,
            Cultist => 3,
            SerpentBlade => 4,
            SerpentFire => 4,
            SerpentGun => 4,
            Grenadier => 4,
            Harpoon => 6,
            Lucretia => 20,
            Cobra => 20,
            StowawayElder => 16,
            Stowaway => 4,
            DockSabbat => 4,
            SewerGun => 3,
            SewerLauncher => 4,
            SewerSpider => 1,
            Alligator => 5,
            Underprince => 20,
            GioRevolver => 5,
            GioRifle => 4,
            GioAuto => 4,
            GioPipe => 5,
            GioBat => 4,
            GioFist => 4,
            GioSaw => 4,
            GioStake => 4,
            GioRocket => 4,
            VenPistol => 4,
            VenShot => 4,
            VenPipe => 4,
            VenBat => 4,
            VenSaw => 5,
            VenFire => 4,
            WarBeast => 2,
            Sculpted => 2,
            ModernOrsi => 24,
            Hellhound => 1,
            Vukodlak => 50,
            Zulo => 48,
            BoneWarden => 3,
            Mercurio => 20,
            _ => 2,
        }
    }
    // DA20 pp. 47, 280, 349. Local ratings for the named cast. A scythe
    // uses a local two-handed Strength + 3 lethal profile. Animated remains have no ghoul or vampire traits.
    pub fn fighter(self) -> Fighter {
        let (strength, dex, stamina, wits, skill, athletics, fortitude, weapon, damage) = match self
        {
            // Custom clay construct. Punch_Golem in NQTR_11_1, no mortal blood or pain.
            Whisper => (2, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            Stalker => (2, 3, 2, 3, 1, 2, 0, Weapon::Unarmed, 2),
            Cutpurse => (2, 3, 2, 2, 1, 1, 0, Weapon::Dagger, 3),
            Ravager => (3, 2, 2, 2, 1, 1, 0, Weapon::Halberd, 7),
            Hewer => (2, 2, 2, 2, 2, 1, 0, Weapon::Sword, 4),
            Warden => (3, 3, 3, 3, 2, 2, 0, Weapon::Greatsword, 6),
            Thrall => (4, 2, 2, 2, 1, 1, 0, Weapon::Greatsword, 8),
            Vaclav => (3, 4, 4, 4, 1, 3, 0, Weapon::Talons, 4),
            Hopper => (2, 3, 1, 1, 0, 1, 0, Weapon::Bite, 2),
            Apprentice => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            Magus => (2, 3, 2, 3, 0, 2, 0, Weapon::Unarmed, 2),
            Sorcerer => (2, 3, 3, 3, 0, 2, 0, Weapon::Unarmed, 2),
            Gargoyle => (3, 2, 4, 2, 0, 1, 2, Weapon::Talons, 4),
            Ardan => (3, 4, 4, 4, 0, 3, 0, Weapon::Unarmed, 3),
            WatchBlade => (3, 3, 3, 2, 2, 2, 0, Weapon::Sword, 5),
            WatchPole => (3, 2, 3, 2, 2, 2, 0, Weapon::Halberd, 7),
            WatchBow => (2, 3, 3, 2, 1, 1, 0, Weapon::Crossbow, 3),
            SwordGhoul => (2, 2, 2, 2, 1, 1, 0, Weapon::Sword, 4),
            GreatGhoul => (3, 2, 2, 2, 1, 1, 0, Weapon::Greatsword, 7),
            BowGhoul => (2, 2, 2, 2, 1, 1, 0, Weapon::Crossbow, 3),
            AxeGhoul => (3, 2, 2, 2, 1, 1, 0, Weapon::Battleaxe, 7),
            DarkHunter => (3, 3, 2, 2, 0, 1, 0, Weapon::Talons, 4),
            TeutonSword => (3, 2, 2, 2, 2, 1, 0, Weapon::Greatsword, 7),
            TeutonHammer => (4, 2, 3, 2, 1, 1, 0, Weapon::Hammer, 8),
            TeutonMace => (3, 2, 2, 2, 2, 1, 0, Weapon::Morningstar, 6),
            RedKnight => (4, 3, 3, 3, 3, 2, 0, Weapon::Battleaxe, 8),
            BlackKnight => (4, 3, 4, 4, 3, 2, 1, Weapon::Battleaxe, 8),
            Regent => (2, 3, 3, 4, 0, 2, 0, Weapon::Unarmed, 2),
            Spider => (1, 3, 1, 1, 0, 1, 0, Weapon::Bite, 1),
            VileHopper => (2, 4, 1, 1, 0, 2, 0, Weapon::Bite, 2),
            BroodHopper => (3, 3, 2, 2, 0, 2, 0, Weapon::Bite, 3),
            Virstania => (3, 3, 3, 4, 0, 2, 1, Weapon::Unarmed, 3),
            Etrius => (4, 4, 4, 5, 0, 3, 1, Weapon::Unarmed, 4),
            Wolf => (3, 3, 3, 3, 0, 1, 0, Weapon::Bite, 4),
            Vozhd => (8, 2, 6, 2, 0, 0, 4, Weapon::Unarmed, 8),
            RevenantGuard => (3, 2, 2, 2, 2, 1, 0, Weapon::Greatsword, 7),
            TzimFledgling => (2, 2, 2, 2, 0, 1, 0, Weapon::Talons, 3),
            TzimNeonate => (3, 3, 2, 3, 0, 2, 0, Weapon::Talons, 4),
            TzimElder => (4, 3, 3, 4, 0, 2, 0, Weapon::Talons, 5),
            LeopoldAide => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            ShockAide => (2, 2, 2, 2, 1, 1, 0, Weapon::Staff, 3),
            Incinerator => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            LeopoldGuard => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            StakeAide => (2, 2, 2, 2, 1, 1, 0, Weapon::Dagger, 3),
            StakeHunter => (3, 2, 2, 2, 2, 1, 0, Weapon::Dagger, 4),
            HolyAide => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            Allatius => (2, 3, 3, 4, 2, 2, 0, Weapon::Staff, 3),
            Viper => (1, 3, 3, 2, 0, 3, 0, Weapon::Bite, 2),
            Cultist => (2, 2, 2, 2, 0, 1, 0, Weapon::Unarmed, 2),
            SerpentBlade => (3, 2, 2, 2, 2, 2, 0, Weapon::Sword, 5),
            SerpentFire => (2, 2, 3, 2, 1, 1, 0, Weapon::Unarmed, 2),
            SerpentGun => (2, 2, 2, 3, 1, 2, 0, Weapon::Unarmed, 2),
            Grenadier => (2, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            Harpoon => (3, 3, 3, 3, 2, 2, 0, Weapon::Unarmed, 3),
            Lucretia => (4, 4, 4, 4, 4, 3, 1, Weapon::Staff, 7),
            Wraith => (3, 3, 4, 4, 2, 3, 0, Weapon::Talons, 4),
            Entombed => (3, 2, 4, 3, 2, 2, 0, Weapon::Talons, 4),
            Cobra => (6, 6, 6, 4, 4, 3, 1, Weapon::Bite, 9),
            StowawayElder => (4, 3, 3, 3, 2, 2, 1, Weapon::Talons, 5),
            Stowaway => (3, 2, 2, 2, 1, 1, 0, Weapon::Talons, 4),
            DockSabbat => (3, 3, 2, 2, 1, 2, 0, Weapon::Talons, 4),
            SewerGun => (2, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            SewerLauncher => (2, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            SewerSpider => (2, 3, 2, 2, 1, 2, 0, Weapon::Bite, 3),
            Alligator => (4, 2, 4, 3, 0, 2, 0, Weapon::Bite, 7),
            Underprince => (4, 4, 4, 4, 2, 3, 2, Weapon::Talons, 5),
            GioRevolver => (2, 3, 2, 3, 1, 1, 0, Weapon::Unarmed, 2),
            GioRifle => (2, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            GioAuto => (3, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 3),
            GioPipe => (3, 2, 3, 2, 2, 2, 0, Weapon::Staff, 4),
            GioBat => (2, 3, 2, 2, 2, 1, 0, Weapon::Staff, 3),
            GioFist => (3, 3, 2, 2, 1, 2, 0, Weapon::Unarmed, 4),
            GioSaw => (3, 2, 3, 2, 1, 1, 0, Weapon::Battleaxe, 6),
            GioStake => (2, 3, 2, 2, 1, 1, 0, Weapon::Unarmed, 2),
            GioRocket => (3, 2, 2, 2, 1, 1, 0, Weapon::Unarmed, 3),
            OldWraith => (3, 4, 4, 4, 2, 3, 0, Weapon::Talons, 4),
            VenPistol => (2, 3, 2, 2, 1, 1, 1, Weapon::Unarmed, 2),
            VenShot => (3, 2, 2, 2, 1, 1, 1, Weapon::Unarmed, 3),
            VenPipe => (3, 2, 2, 2, 2, 2, 1, Weapon::Staff, 4),
            VenBat => (2, 3, 2, 2, 2, 1, 1, Weapon::Staff, 3),
            VenSaw => (3, 2, 3, 2, 1, 1, 1, Weapon::Battleaxe, 6),
            VenFire => (2, 2, 3, 2, 1, 1, 1, Weapon::Unarmed, 2),
            WarBeast => (4, 2, 3, 2, 1, 1, 1, Weapon::Talons, 5),
            Sculpted => (3, 3, 2, 2, 1, 1, 0, Weapon::Talons, 4),
            ModernOrsi => (3, 3, 4, 4, 2, 3, 3, Weapon::Unarmed, 3),
            // Ghouls & Revenants p.175.
            Hellhound => (3, 3, 3, 3, 0, 3, 0, Weapon::Bite, 5),
            Vukodlak => (4, 3, 4, 4, 0, 2, 2, Weapon::Talons, 5),
            Zulo => (7, 6, 7, 4, 0, 2, 2, Weapon::Bite, 9),
            BoneWarden => (4, 3, 3, 2, 1, 2, 1, Weapon::Talons, 5),
            Maqqabah => (5, 2, 3, 1, 0, 0, 0, Weapon::Unarmed, 5),
            // Temple sentries gain one Melee die, with unchanged damage and soak.
            Archivist => (2, 2, 2, 2, 2, 1, 1, Weapon::Scythe, 5),
            Curator => (2, 3, 2, 2, 2, 2, 0, Weapon::Scythe, 5),
            Cantor => (2, 2, 3, 3, 1, 1, 0, Weapon::Scythe, 5),
            Buried => (3, 2, 2, 2, 2, 1, 0, Weapon::Scythe, 6),
            Adept => (2, 3, 3, 3, 2, 2, 1, Weapon::Scythe, 5),
            Corpse => (2, 1, 2, 1, 0, 0, 0, Weapon::Unarmed, 2),
            BoneSword => (2, 2, 2, 1, 2, 1, 0, Weapon::Sword, 4),
            BoneGreat => (3, 2, 2, 1, 1, 0, 0, Weapon::Greatsword, 7),
            BoneBow => (2, 2, 2, 2, 0, 1, 0, Weapon::Longbow, 4),
            Mercurio => (3, 4, 3, 4, 3, 3, 2, Weapon::Staff, 6),
        };
        let ghoul = matches!(
            self,
            RevenantGuard
                | WarBeast
                | Sculpted
                | BoneWarden
                | Hellhound
                | Vozhd
                | Spider
                | SewerSpider
                | Thrall
                | SwordGhoul
                | GreatGhoul
                | BowGhoul
                | AxeGhoul
        );
        let vampire = self.blood() != 0 && !ghoul && !matches!(self, Viper | Alligator);
        Fighter {
            strength,
            dex,
            stamina,
            wits,
            skill,
            athletics,
            fortitude,
            weapon,
            damage,
            vampire,
            ghoul,
            celerity: u8::from(matches!(self, RedKnight | Hellhound)),
            potence: if self == Vozhd {
                6
            } else {
                u8::from(matches!(
                    self,
                    Spider
                        | Hellhound
                        | Whisper
                        | TzimFledgling
                        | TzimNeonate
                        | TzimElder
                        | Stowaway
                        | StowawayElder
                        | DockSabbat
                        | Underprince
                        | WarBeast
                        | Sculpted
                        | BoneWarden
                        | GioBat
                        | GioPipe
                        | GioSaw
                        | GioFist
                        | GioRifle
                        | GioAuto
                        | GioRevolver
                        | GioStake
                        | GioRocket
                        | SewerGun
                        | SewerLauncher
                        | SewerSpider
                        | Gargoyle
                        | Stalker
                        | Warden
                        | Vaclav
                        | Thrall
                        | SwordGhoul
                        | GreatGhoul
                        | BowGhoul
                        | AxeGhoul
                        | RevenantGuard
                ))
            },
            archery: if self == BowGhoul {
                1
            } else if matches!(self, BoneBow | WatchBow) {
                2
            } else {
                0
            },
            bone_plates: self == Vozhd,
            armor: if self == Vozhd {
                5
            } else if matches!(self, RedKnight | BlackKnight) {
                3
            } else if Kind::Resident(self).neutral()
                || matches!(self, TeutonSword | TeutonHammer | TeutonMace)
            {
                2
            } else {
                0
            },
            shield: false,
            helmet: false,
            brawl: match self {
                Whisper => 1,
                Stalker => 2,
                Vaclav => 3,
                Hopper => 1,
                Apprentice => 1,
                Magus => 2,
                Sorcerer => 2,
                Gargoyle => 2,
                Ardan => 3,
                DarkHunter => 2,
                RedKnight => 2,
                BlackKnight => 2,
                Regent => 2,
                Spider => 1,
                VileHopper => 1,
                BroodHopper => 2,
                Virstania => 3,
                Etrius => 3,
                Wolf => 3,
                Vozhd => 2,
                RevenantGuard => 1,
                TzimFledgling => 1,
                TzimNeonate => 2,
                TzimElder => 3,
                LeopoldAide => 1,
                Allatius => 2,
                Viper => 3,
                Cultist => 1,
                SerpentBlade => 2,
                SerpentFire => 2,
                SerpentGun => 1,
                Grenadier => 2,
                Harpoon => 2,
                Lucretia => 3,
                Wraith => 4,
                Entombed => 3,
                Cobra => 3,
                StowawayElder => 3,
                Stowaway => 2,
                DockSabbat => 2,
                SewerGun => 1,
                SewerLauncher => 2,
                SewerSpider => 2,
                Alligator => 2,
                Underprince => 4,
                GioRevolver => 2,
                GioRifle => 1,
                GioAuto => 1,
                GioPipe => 2,
                GioBat => 2,
                GioFist => 3,
                GioSaw => 2,
                GioStake => 2,
                GioRocket => 1,
                OldWraith => 4,
                VenPistol => 1,
                VenShot => 1,
                VenPipe => 2,
                VenBat => 2,
                VenSaw => 2,
                VenFire => 2,
                WarBeast => 2,
                Sculpted => 2,
                ModernOrsi => 3,
                Hellhound => 4,
                Vukodlak => 3,
                Zulo => 3,
                BoneWarden => 2,
                Maqqabah => 3,
                Corpse => 2,
                _ => 1,
            },
            innate_soak: match self {
                Maqqabah => 3,
                Alligator => 1,
                _ => 0,
            },
            mods: {
                let mut m = KNIGHT.mods;
                m.firearms = match self {
                    Harpoon | GioStake => 3,
                    GioRocket | Grenadier | SewerLauncher => 2,
                    _ => self.gunner().map_or(0, |(_, n)| n),
                };
                m.ignore_pain =
                    matches!(self, Maqqabah | DarkHunter | OldWraith | Wraith | Entombed);
                m
            },
            // DA20 p.399 and Ghouls & Revenants p.180 have their own wound tracks.
            track: if self == Alligator {
                HealthTrack::Alligator
            } else if self == Viper {
                HealthTrack::Viper
            } else if matches!(self, Wolf | Hellhound) {
                HealthTrack::Wolf
            } else if self == Vozhd {
                HealthTrack::Vozhd
            } else if matches!(self, Hopper | VileHopper | BroodHopper | Spider) {
                HealthTrack::Rat
            } else if vampire
                || matches!(self, Maqqabah | Allatius)
                || Kind::Resident(self).neutral()
            {
                HealthTrack::Standard
            } else {
                HealthTrack::Extra
            },
            ..KNIGHT
        }
    }
}
