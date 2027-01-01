//! Campaign indices follow the original NSC entries in chapter order. Links
//! use entrance groups, including the script's changes to the initial NSC map.
use super::*;
use prague::{
    CLICKED,
    Room::{self, Patrol, Place as P, Refuge, Thomas},
    Then,
    Visit::{self, *},
    dialogue::{Cue, pages},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// The Inner Stadt gates lead on to the Ringstrasse. Their reverse ends are different roads.
pub(super) const DIRECTED: &[(Room, i32, Room, i32)] = &[
    (P(108), 1, P(106), 2),
    (P(42), 0, P(41), 0),
    (P(42), 1, P(41), 1),
    (P(41), 0, P(46), 0),
    (P(41), 1, P(53), 1),
    // Geza still prays in St. Thomas on the night of the raid.
    (Patrol, 5, Thomas, 0),
];
pub(super) const ROADS: &[(Room, i32, Room, i32)] = &[
    (P(94), 5, P(106), 0),
    (P(106), 1, P(107), 0),
    (P(94), 1, P(102), 1),
    (P(99), 1, P(100), 0),
    (P(100), 1, P(101), 0),
    (P(101), 1, P(102), 0),
    (P(93), 1, P(109), 0),
    (P(93), 2, P(99), 0),
    (P(93), 3, P(94), 0),
    (P(93), 4, P(112), 0),
    (P(93), 5, P(103), 0),
    (P(103), 1, P(104), 0),
    (P(104), 1, P(105), 0),
    (P(105), 1, P(103), 2),
    (P(94), 4, P(111), 0),
    (P(94), 2, P(113), 0),
    (P(113), 1, P(110), 0),
    (P(94), 6, P(114), 0),
    (P(94), 3, P(98), 0),
    (P(98), 1, P(95), 0),
    (P(98), 2, P(95), 1),
    (P(98), 3, P(96), 0),
    (P(98), 4, P(96), 1),
    (P(98), 5, P(97), 0),
    (P(98), 6, P(97), 1),
    (P(75), 1, P(76), 0),
    (P(76), 1, P(77), 1),
    (P(77), 0, P(78), 0),
    (P(85), 1, P(86), 0),
    (P(86), 1, P(87), 0),
    (P(87), 1, P(88), 0),
    (P(88), 1, P(89), 0),
    (P(78), 1, P(90), 0),
    (P(78), 2, P(79), 0),
    (P(78), 3, P(91), 0),
    (P(79), 1, P(80), 0),
    (P(80), 1, P(81), 0),
    (P(81), 1, P(82), 0),
    (P(82), 1, P(83), 0),
    (P(79), 2, P(84), 0),
    (P(79), 3, P(92), 0),
    (P(79), 4, P(85), 0),
    (Refuge, 0, P(6), 0),
    (P(64), 1, P(65), 0),
    (P(64), 2, P(66), 0),
    (P(64), 3, P(63), 2),
    (P(64), 7, P(70), 0),
    (P(70), 1, P(71), 0),
    (P(71), 1, P(72), 0),
    (P(72), 1, P(73), 0),
    (P(73), 1, P(74), 0),
    (P(64), 4, P(67), 1),
    (P(64), 5, P(68), 0),
    (P(64), 10, P(69), 0),
    (P(46), 2, P(47), 0),
    (P(58), 1, P(59), 0),
    (P(59), 1, P(60), 0),
    (P(59), 2, P(62), 0),
    (P(59), 3, P(61), 0),
    (P(41), 3, P(49), 0),
    (P(49), 1, P(50), 0),
    (P(50), 1, P(51), 0),
    (P(51), 1, P(52), 0),
    (P(41), 2, P(57), 0),
    (P(41), 5, P(57), 1),
    (P(41), 4, P(43), 0),
    (P(43), 1, P(44), 0),
    (P(44), 1, P(45), 0),
    (P(40), 1, P(55), 0),
    (P(40), 2, P(42), 3),
    (P(42), 6, P(56), 0),
    (P(42), 2, P(53), 0),
    // Vienna.nsc names East 4 on the way out. East contains only 0..=2 and the reverse road uses 0.
    (P(42), 4, P(46), 0),
    (P(42), 5, P(58), 0),
    (P(46), 1, P(48), 0),
    (P(53), 1, P(54), 0),
    (P(12), 2, P(6), 0),
    (P(12), 11, P(21), 0),
    (P(15), 2, P(22), 0),
    (P(22), 1, P(23), 0),
    (P(24), 2, P(32), 0),
    (P(32), 1, P(33), 0),
    (P(33), 1, P(34), 0),
    (P(34), 1, P(35), 0),
    (P(21), 1, P(36), 0),
    (P(36), 1, P(37), 0),
    (P(24), 3, P(37), 2),
    // Both records for this threshold point to the same pair of landings.
    (P(37), 1, P(38), 0),
    (P(12), 1, P(17), 0),
    (P(12), 8, P(15), 0),
    (P(12), 9, P(13), 0),
    (P(12), 10, P(14), 0),
    (P(15), 1, P(24), 0),
    (P(24), 1, P(16), 0),
    (P(15), 3, P(18), 0),
    (P(18), 1, P(29), 0),
    (P(29), 1, P(30), 0),
    (P(30), 1, P(31), 0),
    (P(12), 3, P(11), 2),
    (P(12), 4, P(20), 0),
    (P(11), 1, P(28), 0),
    (P(28), 1, P(28), 2),
    (P(28), 2, P(28), 1),
    (P(28), 3, P(28), 4),
    (P(28), 4, P(28), 3),
];

pub(super) fn location(i: u8) -> (&'static str, &'static str, &'static str) {
    match i {
        6 => ("University", "p1_univ", "UNIV_7_7"),
        41 => ("Inner Stadt", "v1_innr", "INNR_20_1"),
        42 => ("Outer Stadt", "v1_outr", "OUTR_20_1"),
        46 => ("Eastern Ringstrasse", "v1_east", "VEST_20_1"),
        48 => ("Green Frog Inn", "v1_frog", "FROG_20_1"),
        53 => ("Western Ringstrasse", "v1_west", "WEST_20_5"),
        54 => ("Orsi’s mansion", "v1_orsi", "ORSI_20_5"),
        55 => ("Church haven", "v1_havn", "HAVN_20_1"),
        56 => ("Friedrich’s smithy", "v1_weap", "WEAP_20_2"),
        58 => ("Southern Ringstrasse", "v1_sout", "SOUT_20_1"),
        43 => ("Stephansdom I", "v1_ste1", "STE1_21_1"),
        44 => ("Stephansdom II", "v1_ste2", "STE2_21_1"),
        45 => ("Luther’s skylight", "v1_ste3", "STE3_21_1"),
        47 => ("Order of Hermes", "v1_ordr", "ORDR_20_1"),
        59 => ("Haus de Hexe", "v1_hhx1", "HHX1_23_1"),
        60 => ("Gargoyle hall", "v1_hhx2", "HHX2_23_1"),
        61 => ("Tremere laboratories", "v1_hhx3", "HHX3_23_1"),
        62 => ("Tremere library", "v1_hhx4", "HHX4_23_1"),
        49 => ("Teutonic base I", "v1_teu1", "TEU1_22_1"),
        50 => ("Teutonic base II", "v1_teu2", "TEU2_22_1"),
        51 => ("Teutonic base III", "v1_teu3", "TEU3_22_1"),
        52 => ("Teutonic cells", "v1_teu4", "TEU4_22_1"),
        57 => ("House in the Inner Stadt", "v1_roof", "ROOF_20_1"),
        64 => ("Old Town, uprising", "p2_oldt", "OLDT_25_1"),
        65 => ("Brujah haven, return", "p1_havn", "HAVN_25_1"),
        66 => ("University, return", "p1_univ", "UNIV_25_1"),
        67 => ("Convent", "p1_cnvt", ""),
        68 => ("St. Thomas", "p1_sthm", ""),
        69 => ("Four Stags", "p1_inn4", ""),
        71 => ("Vyšehrad, courtyard", "p2_vyc1", "VYC1_25_1"),
        72 => ("Vyšehrad, keep", "p2_vyc2", "VYC2_25_1"),
        73 => ("Vyšehrad, vaults", "p2_vyc3", "VYC3_25_1"),
        74 => ("Vyšehrad, sepulchre", "p2_vyc4", "VYC4_25_1"),
        76 => ("Society of Leopold, archives", "l1_soc2", "SOC2_27_2"),
        77 => ("Society of Leopold, main hall", "l1_soc1", "SOC1_27_2"),
        86 => ("Setite temple, shrine", "l1_set1", "SET1_29_2"),
        87 => ("Setite temple, labyrinth", "l1_set2", "SET2_29_2"),
        88 => ("Setite temple, galleries", "l1_set3", "SET3_29_2"),
        89 => ("Lucretia’s chamber", "l1_set4", "SET4_29_2"),
        78 => ("West London", "l1_west", "WEST_28_1"),
        79 => ("East London", "l1_east", "EAST_28_1"),
        80 => ("Tower of London, gatehouse", "l1_tol1", "TOL1_30_1"),
        81 => ("Tower of London, cells", "l1_tol2", "TOL2_30_1"),
        82 => ("Tower of London, gallery", "l1_tol3", "TOL3_30_1"),
        83 => ("Tower of London, vault", "l1_tol4", "TOL4_30_1"),
        84 => ("Bridge haven", "l1_havn", "HAVN_28_1"),
        85 => ("Soho theatre", "l1_brot", "BROT_29_1"),
        90 => ("Curio shop", "l1_curi", "CURI_28_4"),
        91 => ("Club Tenebrae", "l1_ten1", "TEN1_28_1"),
        92 => ("St. Magdelena", "l1_carg", "CARG_32_1"),
        93 => ("New York docks", "n1_dock", "DOCK_33_1"),
        106 => ("Cathedral of Flesh I", "n1_fls1", "FLS1_40_1"),
        107 => ("Cathedral of Flesh II", "n1_fls2", "FLS2_40_1"),
        108 => ("Cathedral of Flesh III", "n1_fls3", "FLS3_40_1"),
        94 => ("Uptown", "n1_utwn", "UTWN_33_1"),
        95 => ("Factory I", "n1_fac1", "FAC1_37_4"),
        96 => ("Factory II", "n1_fac2", "FAC2_37_4"),
        97 => ("Factory III", "n1_fac3", "FAC3_37_4"),
        98 => ("Orsi’s factory", "n1_fac4", "FAC4_37_4"),
        110 => ("Orsi’s penthouse", "n1_orsi", "ORSI_37_4"),
        113 => ("Barclay lobby", "n1_loby", "LOBY_33_1"),
        114 => ("Barclay storage", "n1_stor", "STOR_38_1"),
        109 => ("Gun Haven", "n1_gunh", "GUNH_35_1"),
        111 => ("New Moon", "n1_newm", "NEWM_37_4"),
        112 => ("Dev Null’s apartment", "n1_devn", "DEVN_33_2"),
        100 => ("Sewers II", "n1_sew2", "SEW2_35_1"),
        101 => ("Sewers III", "n1_sew3", "SEW3_35_1"),
        102 => ("Underprince’s chamber", "n1_sew4", "SEW4_35_1"),
        99 => ("Sewers I", "n1_sew1", "SEW1_35_1"),
        103 => ("Giovanni warehouse I", "n1_war1", "WAR1_36_1"),
        104 => ("Giovanni warehouse II", "n1_war2", "WAR2_36_1"),
        105 => ("Giovanni warehouse III", "n1_war3", "WAR3_36_1"),
        75 => ("Society of Leopold, laboratory", "l1_soc3", "SOC3_27_2"),
        70 => ("Vyšehrad mountain", "p2_vysm", "VYSM_25_1"),
        63 => ("East Gate, return", "p1_egnt", "EGNT_25_1"),
        40 => ("Northern Ringstrasse", "v1_nrth", "NRTH_23_1"),
        12 => ("Old Town", "p1_oldt", "OLDT_7_7"),
        13 => ("Smithy", "p1_smty", "SMTY_7_1"),
        14 => ("Four Stags Inn", "p1_inn4", "INN4_7_7"),
        15 => ("Judith Bridge", "p1_judb", "JUDB_7_8"),
        16 => ("Unorna’s shop", "p1_unor", "UNOR_7_1"),
        17 => ("Brujah haven", "p1_havn", "HAVN_7_7"),
        24 => ("Golden Lane", "p1_gold", "GOLD_8_1"),
        18 => ("Petrin Hill", "p1_hill", "HILL_8_1"),
        29 => ("Monastery I", "p1_mon1", "MON1_8_2"),
        30 => ("Monastery II", "p1_mon2", "MON2_8_2"),
        31 => ("Monastery III", "p1_mon3", "MON3_8_3"),
        11 => ("East Gate", "p1_egnt", "EGNT_7_1"),
        20 => ("Anezka’s room", "p1_anzk", "ANZK_8_4"),
        21 => ("Northern Quarter", "p1_nqtr", "NQTR_11_1"),
        22 => ("Prague Castle", "p1_cast", "CAST_15_1"),
        23 => ("Prince Brandl", "p1_prin", "PRIN_14_1"),
        28 => ("Silver Mines at night", "p1_simn", "SIMN_7_1"),
        36 => ("Josef’s tunnels I", "p1_jos1", "JOS1_15_1"),
        37 => ("Josef’s tunnels II", "p1_jos2", "JOS2_15_1"),
        38 => ("Václav’s labyrinth", "p1_jos3", "JOS3_15_1"),
        32 => ("Tremere chantry I", "p1_arc1", "ARC1_17_1"),
        33 => ("Tremere chantry II", "p1_arc2", "ARC2_17_1"),
        34 => ("Tremere chantry III", "p1_arc3", "ARC3_17_1"),
        35 => ("Ardan’s sanctum", "p1_arc4", "ARC4_17_1"),
        _ => ("Unknown", "", ""),
    }
}
pub(super) fn name(i: u8) -> &'static str {
    location(i).0
}
pub(super) fn scene(i: u8) -> (String, String) {
    let (_, level, scene) = location(i);
    (
        format!("{level}.nil"),
        if scene.is_empty() {
            String::new()
        } else {
            format!("{scene}.nsd")
        },
    )
}
type Marker = (usize, &'static str, Visit, &'static str);
pub(super) fn visits(i: u8) -> &'static [Marker] {
    match i {
        78 => &[(53, "mugger", Event(53), "Mugger")],
        80 => &[
            (205, "tomepotence", Event(205), "Potence"),
            (206, "container_fancychest", Event(206), "Chest"),
            (207, "container_chest2", Event(207), "Chest"),
            (208, "container_chest1", Event(208), "Chest"),
            (210, "container_barrel1", Event(210), "Chest"),
            (224, "container_barrel1", Event(224), "Chest"),
            (225, "container_barrel1", Event(225), "Chest"),
            (226, "container_barrel1", Event(226), "Chest"),
            (227, "container_barrel1", Event(227), "Chest"),
            (228, "container_barrel1", Event(228), "Chest"),
            (229, "container_barrel1", Event(229), "Chest"),
            (230, "container_barrel1", Event(230), "Chest"),
            (231, "container_barrel1", Event(231), "Chest"),
            (232, "container_barrel1", Event(232), "Chest"),
            (234, "container_chest1", Event(234), "Chest"),
            (235, "container_chest1", Event(235), "Chest"),
            (236, "container_chest1", Event(236), "Chest"),
            (237, "container_chest1", Event(237), "Chest"),
            (238, "container_barrel1", Event(238), "Chest"),
            (239, "container_barrel1", Event(239), "Chest"),
            (240, "container_chest2", Event(240), "Chest"),
            (241, "container_fancychest", Event(241), "Chest"),
            (242, "container_fancychest", Event(242), "Chest"),
            (243, "container_barrel1", Event(243), "Chest"),
            (244, "container_barrel1", Event(244), "Chest"),
            (245, "container_barrel1", Event(245), "Chest"),
        ],
        81 => &[
            (196, "container_chest2", Event(196), "Chest"),
            (197, "container_barrel1", Event(197), "Chest"),
            (206, "container_barrel1", Event(206), "Chest"),
            (207, "container_barrel1", Event(207), "Chest"),
            (208, "container_barrel1", Event(208), "Chest"),
            (209, "container_barrel1", Event(209), "Chest"),
            (213, "container_barrel1", Event(213), "Chest"),
            (214, "container_barrel1", Event(214), "Chest"),
            (215, "container_chest2", Event(215), "Chest"),
            (216, "container_barrel1", Event(216), "Chest"),
            (217, "container_barrel1", Event(217), "Chest"),
        ],
        82 => &[
            (148, "container_chest1", Event(148), "Chest"),
            (180, "container_barrel2", Event(180), "Chest"),
            (181, "container_barrel1", Event(181), "Chest"),
            (185, "container_barrel1", Event(185), "Chest"),
            (186, "container_barrel1", Event(186), "Chest"),
            (189, "container_barrel1", Event(189), "Chest"),
            (190, "container_barrel1", Event(190), "Chest"),
        ],
        83 => &[(23, "heartlucretia", Event(23), "Lucretia’s heart")],
        92 => &[
            (42, "trigger_region", Event(42), "Cargo hold"),
            (39, "interpolagent", Event(39), "Interpol"),
        ],
        106 => &[
            (90, "chestfootlocker1", Event(90), "Footlocker"),
            (91, "chestfootlocker1", Event(91), "Blood reserve"),
            (92, "chestsuitcase1", Event(92), "Suitcase"),
            (129, "trigger_region", Event(129), "Vukodlak"),
        ],
        107 => &[
            (71, "fleshchest_md", Event(71), "Flesh coffer"),
            (72, "container_fancychest", Event(72), "Chest"),
            (95, "trigger_region", Event(95), "Finale"),
            (97, "libussa", Event(97), "Libussa"),
            (119, "fleshchest_md", Event(119), "Flesh coffer"),
            (120, "container_fancychest", Event(120), "Chest"),
        ],
        108 => &[
            (21, "trigger_region", Event(21), "Wall of Memory"),
            (22, "chestsuitcase2", Event(22), "Suitcase"),
            (23, "chestfootlocker2", Event(23), "Footlocker"),
            (24, "chestsuitcase2", Event(24), "Suitcase"),
            (25, "chestsuitcase1", Event(25), "Suitcase"),
            (26, "fleshchest_md", Event(26), "Flesh coffer"),
            (27, "anezkahead", Event(27), "Memory"),
            (33, "libussa", Event(33), "Libussa"),
            (47, "anezkahead", Event(47), "Memory"),
            (48, "anezkahead", Event(48), "Memory"),
            (49, "anezkahead", Event(49), "Memory"),
            (50, "anezkahead", Event(50), "Memory"),
            (51, "anezkahead", Event(51), "Memory"),
            (52, "anezkahead", Event(52), "Memory"),
            (53, "anezkahead", Event(53), "Memory"),
            (55, "fleshchest_md", Event(55), "Flesh coffer"),
        ],
        95 => &[
            (86, "chestfootlocker1", Event(86), "Footlocker"),
            (113, "chestfootlocker2", Event(113), "Medical case"),
            (120, "chestfootlocker2", Event(120), "Footlocker"),
            (124, "chestfootlocker1", Event(124), "Supplies"),
        ],
        96 => &[
            (151, "chestfootlocker2", Event(151), "Medical case"),
            (154, "chestfootlocker1", Event(154), "Footlocker"),
            (158, "chestfootlocker1", Event(158), "Footlocker"),
            (163, "chestfootlocker1", Event(163), "Supplies"),
        ],
        97 => &[
            (108, "chestfootlocker1", Event(108), "Medical case"),
            (114, "chestfootlocker1", Event(114), "Footlocker"),
            (123, "chestfootlocker1", Event(123), "Supplies"),
            (129, "chestfootlocker1", Event(129), "Footlocker"),
        ],
        98 => &[
            (104, "trigger_region", Event(104), "Triplets"),
            (106, "orsimod", Event(106), "Orsi"),
        ],
        94 => &[
            (137, "trigger_region", Event(137), "Painting"),
            (147, "ventrue_guard", Event(147), "Factory guards"),
        ],
        110 => &[(15, "bloodpalette", Event(15), "Blood palette")],
        113 => &[(43, "fredvarney", Event(43), "Fred Varney")],
        114 => &[
            (11, "trigger_region", Event(11), "Artist’s studio"),
            (12, "alexandra", Event(12), "Alexandra"),
            (9, "easel", Event(9), "Painting"),
        ],
        103 => &[
            (230, "chestsuitcase2", Event(230), "Supplies"),
            (232, "pistol_clip", Event(232), "Pistol clip"),
            (233, "treasurecrate2", Event(233), "Supply crate"),
            (234, "chestfootlocker2", Event(234), "Footlocker"),
            (236, "cashus", Event(236), "Cash"),
            (238, "chestsuitcase1", Event(238), "Medical case"),
            (246, "trigger_region", Event(246), "Loading bay"),
            (248, "trigger_region", Event(248), "Shipment"),
            (250, "trigger_region", Event(250), "Gunfire"),
            (252, "georgethorne", Event(252), "George"),
        ],
        104 => &[
            (307, "cashus", Event(307), "Cash"),
            (308, "treasurecrate1", Event(308), "Supply crate"),
            (309, "tomemortis", Event(309), "Mortis"),
            (311, "chestsuitcase2", Event(311), "Medical case"),
            (315, "submachinegun_clip_16", Event(315), "Magazine"),
            (316, "submachinegun", Event(316), "Submachine gun"),
            (366, "cashus", Event(366), "Cash"),
        ],
        105 => &[
            (76, "chestsuitcase1", Event(76), "Medical case"),
            (77, "trigger_region", Event(77), "Allesandro"),
            (85, "ledger", Event(85), "Ledger"),
        ],
        99 => &[
            (148, "vitaefae", Event(148), "Vitae"),
            (177, "trigger_region", Event(177), "Sewer entrance"),
            (182, "metallight_on_metal", Event(182), "Right switch"),
            (183, "metallight_on_metal", Event(183), "Left switch"),
            (216, "vitaefae", Event(216), "Vitae"),
        ],
        100 => &[
            (233, "vitaekindred", Event(233), "Vitae"),
            (250, "trigger_region", Event(250), "Mural"),
            (268, "metallight_on_metal", Event(268), "Rail breaker"),
            (269, "metallight_on_metal", Event(269), "Floor breaker"),
            (270, "metallight_on_metal", Event(270), "Remote feed"),
        ],
        101 => &[
            (295, "vitaefae", Event(295), "Vitae"),
            (296, "vitaeelder", Event(296), "Vitae"),
            (362, "skiff", Event(362), "Skiff"),
        ],
        102 => &[
            (52, "tracker_thing", Event(52), "FBI CC line 204"),
            (54, "trigger_region", Event(54), "Chamber"),
        ],
        112 => &[
            (33, "devnull", Event(33), "Dev Null"),
            (28, "vault", Event(28), "Storage"),
            (29, "saveankh", Event(29), "Save"),
            (30, "restcoffin", Coffin, "Training"),
        ],
        93 => &[
            (120, "homelesslady", Event(120), "Woman"),
            (127, "samuel", Event(127), "Samuel"),
            (128, "georgethorne", Event(128), "George Thorne"),
        ],
        109 => &[(55, "hank", Event(55), "Hank")],
        111 => &[(33, "emeliagerard", Event(33), "Emelia")],
        79 => &[(65, "otto", Event(65), "Otto")],
        84 => &[(13, "sarcophagus_vienna", Coffin, "Sarcophagus")],
        90 => &[(53, "sumner", Event(53), "Sumner")],
        91 => &[
            (45, "bartender", Event(45), "Bartender"),
            (48, "pink", Event(48), "Pink"),
        ],
        85 => &[
            (97, "prost1", Event(97), "Woman"),
            (108, "lily", Event(108), "Lily"),
            (19, "small_lever2", Event(19), "Hidden passage"),
        ],
        86 => &[
            (6, "small_lever1", Event(6), "Lever"),
            (11, "large_lever2", Event(11), "Stone gate"),
            (14, "large_lever2", Event(14), "Stone gate"),
            (234, "vitaered2", Event(234), "Vitae"),
            (236, "bloodpouch", Event(236), "Vitae"),
            (238, "vitaered2", Event(238), "Vitae"),
            (278, "vitaered2", Event(278), "Vitae"),
            (281, "bloodpouch", Event(281), "Vitae"),
        ],
        87 => &[
            (297, "small_lever1", Event(297), "Lever"),
            (311, "button_switch_medium2", Event(311), "Switch"),
            (315, "large_lever2", Event(315), "Stone gate"),
            (362, "large_lever2", Event(362), "Stone gate"),
        ],
        88 => &[
            (6, "large_lever1", Event(6), "Stone gate"),
            (215, "vitae", Event(215), "Vitae"),
        ],
        89 => &[
            (174, "trigger_region", Event(174), "Audience"),
            (176, "lucretia", Event(176), "Lucretia"),
        ],
        75 => &[
            (9, "plasmabag", Event(9), "Plasma"),
            (36, "plasmabag", Event(36), "Plasma"),
            (56, "revolver_rounds", Event(56), "Revolver rounds"),
            (57, "pistol_clip", Event(57), "9 mm clip"),
            (197, "plasmabag", Event(197), "Plasma"),
            (201, "pistol_clip", Event(201), "9 mm clip"),
            (202, "socdoc4", Event(202), "Research journal"),
            (204, "pc2_highlight", Event(204), "Worker journal"),
            (209, "ghost", Event(209), "Relic"),
            (212, "plasmabag", Event(212), "Plasma"),
            (223, "leoworker_first", Event(223), "Worker's pistol"),
            (226, "plasmabag", Event(226), "Plasma"),
            (258, "ghost", Event(258), "Relic"),
            (259, "ghost", Event(259), "Relic"),
            (260, "ghost", Event(260), "Relic"),
            (261, "ghost", Event(261), "Relic"),
            (262, "ghost", Event(262), "Relic"),
            (264, "ghost", Event(264), "Relic"),
            (265, "ghost", Event(265), "Relic"),
            (266, "ghost", Event(266), "Relic"),
            (267, "ghost", Event(267), "Relic"),
            (268, "ghost", Event(268), "Relic"),
            (269, "ghost", Event(269), "Relic"),
            (270, "ghost", Event(270), "Relic"),
            (271, "ghost", Event(271), "Relic"),
            (272, "ghost", Event(272), "Relic"),
            (273, "ghost", Event(273), "Relic"),
            (274, "pc2_highlight", Event(274), "Worker log"),
            (276, "pistol_clip", Event(276), "9 mm clip"),
            (277, "pistol_clip", Event(277), "9 mm clip"),
        ],
        76 => &[
            (37, "pistol_clip", Event(37), "9 mm clip"),
            (38, "pistol", Event(38), "Pistol"),
            (121, "pistol_clip", Event(121), "9 mm clip"),
            (148, "plasmabag", Event(148), "Plasma"),
            (153, "socdoc6", Event(153), "Research journal"),
            (154, "socdoc5", Event(154), "Laboratory notes"),
            (155, "pc2_highlight", Event(155), "Printout III"),
            (156, "pc2_highlight", Event(156), "Printout II"),
            (157, "pc2_highlight", Event(157), "Printout I"),
            (161, "plasmabag", Event(161), "Plasma"),
            (172, "plasmabag", Event(172), "Plasma"),
            (223, "plasmabag", Event(223), "Plasma"),
            (229, "plasmabag", Event(229), "Plasma"),
        ],
        77 => &[
            (102, "socdoc9", Event(102), "Final journal"),
            (103, "socdoc8", Event(103), "Research journal"),
            (104, "socdoc7", Event(104), "Laboratory notes"),
            (105, "bloodvats", Event(105), "Break blood vats"),
            (126, "fatherleopold", Event(126), "Confront Allatius"),
            (141, "trigger_region", Event(141), "Father Allatius"),
        ],
        70 => &[(17, "civ08ragwick_riot", Event(17), "Rebels")],
        71 => &[
            (202, "trigger_region", Event(202), "Revenant guard"),
            (212, "vitae", Event(212), "Vitae"),
            (214, "vitae", Event(214), "Vitae"),
            (215, "vitae", Event(215), "Vitae"),
        ],
        72 => &[
            (
                190,
                "tomehandsofdestruction",
                Event(190),
                "Hands of Destruction",
            ),
            (219, "vitae", Event(219), "Vitae"),
            (229, "vitae", Event(229), "Vitae"),
        ],
        73 => &[
            (102, "vitae", Event(102), "Vitae"),
            (104, "tracker_thing", Event(104), "Iron doors"),
            (107, "vitae", Event(107), "Vitae"),
        ],
        74 => &[(45, "trigger_region", Event(45), "Anezka")],
        65 => &[(27, "sarcophagus_prague", Coffin, "Sarcophagus")],
        66 => &[(34, "ecaterina", Event(34), "Ecaterina")],
        40 => &[(42, "tracker_thing_big", Event(42), "Road to Prague")],
        49 => &[(302, "large_lever1", Event(302), "Gate lever")],
        50 => &[
            (211, "ainkurnsword", Event(211), "Ainkurn"),
            (223, "trigger_region", Event(223), "Armory"),
            (225, "trigger_region", Event(225), "War room"),
        ],
        51 => &[
            (180, "vitae", Event(180), "Vitae"),
            (181, "vitae", Event(181), "Vitae"),
            (183, "vitae", Event(183), "Vitae"),
            (185, "metallight_on_stone", Event(185), "Amulet seal"),
            (203, "trigger_region", Event(203), "The Tremere workshop"),
            (292, "vitae", Event(292), "Vitae"),
            (293, "vitae", Event(293), "Vitae"),
            (294, "vitae", Event(294), "Vitae"),
        ],
        47 => &[
            (35, "tomelureofflames", Event(35), "Lure of Flames"),
            (37, "orvus", Event(37), "Orvus"),
        ],
        59 => &[
            (54, "trigger_region", Event(54), "Upper seal"),
            (55, "ghost", Event(55), "Erik’s things"),
            (56, "etriusjournal", Event(56), "Etrius’s journal"),
            (58, "tracker_thing", Event(58), "Arcanulum"),
        ],
        60 => &[
            (156, "arcanulumred", Event(156), "Ruby, for the diamond"),
            (159, "trigger_region", Event(159), "Return portal"),
        ],
        61 => &[
            (311, "arcanulumblue", Event(311), "Sapphire, for the square"),
            (339, "trigger_region", Event(339), "Return portal"),
            (381, "vitae", Event(381), "Vitae"),
        ],
        62 => &[
            (
                296,
                "arcanulumgreen",
                Event(296),
                "Emerald, for the triangle",
            ),
            (315, "trigger_region", Event(315), "Return portal"),
            (339, "vitae", Event(339), "Vitae"),
            (340, "vitae", Event(340), "Vitae"),
            (341, "vitae", Event(341), "Vitae"),
        ],
        52 => &[
            (363, "zombu_headless_conv", Event(363), "Serena, the fallen"),
            (364, "trigger_region", Event(364), "Gallery"),
            (367, "vitae", Event(367), "Vitae"),
            (377, "vitae", Event(377), "Vitae"),
            (437, "vitae", Event(437), "Vitae"),
            (440, "vitae", Event(440), "Vitae"),
        ],
        41 => &[(9, "tracker_thing", Event(9), "Main gate")],
        43 => &[
            (110, "tracker_thing", Event(110), "Pendulum brake"),
            (111, "wood_swing_small1", Event(111), "West lever"),
            (112, "wood_swing_small1", Event(112), "Centre lever"),
            (113, "wood_swing_small1", Event(113), "East lever"),
        ],
        44 => &[
            (102, "stonelight_on_stone", Event(102), "Stone I"),
            (103, "stonelight_on_stone", Event(103), "Stone II"),
            (104, "stonelight_on_stone", Event(104), "Stone III"),
            (105, "stonelight_on_stone", Event(105), "Stone IV"),
            (106, "stonelight_on_stone", Event(106), "Stone V"),
        ],
        45 => &[
            (116, "lutherblack", Event(116), "Luther Black"),
            (107, "door_raise2", Event(107), "Skylight door"),
            (113, "tracker_thing", Event(113), "West shutter"),
            (114, "tracker_thing", Event(114), "East shutter"),
            (111, "trigger_region", Event(111), "Nave"),
            (134, "vitaeelder", Event(134), "Vitae"),
            (136, "vitae", Event(136), "Vitae"),
        ],
        55 => &[(39, "sarcophagus_vienna", Coffin, "Sarcophagus")],
        56 => &[(61, "viennasmithy", Smith, "Friedrich")],
        48 => &[
            (58, "barkeep_vienna", Keeper, "Innkeeper"),
            (56, "kazi", Event(56), "Kazi and her sisters"),
        ],
        54 => &[
            (40, "countorsi", Event(40), "Count Orsi"),
            (43, "kazi", Event(43), "Kazi"),
        ],
        58 => &[(53, "tracker_thing", Event(53), "Haus de Hexe")],
        6 => &[
            (36, "ecaterina", Mentor, "Ecaterina"),
            (35, "cosmas", Scholar, "Cosmas"),
        ],
        17 => &[(28, "sarcophagus_prague", Coffin, "Sarcophagus")],
        13 => &[(36, "praguesmithy", Smith, "Jiri")],
        14 => &[(51, "barkeep_prague", Keeper, "Innkeeper")],
        16 => &[(56, "unorna", Unorna, "Unorna")],
        15 => &[(72, "civ01oldman", Vessel, "Passerby")],
        21 => &[
            (130, "mendel", Event(130), "Mendel"),
            (132, "maqqabah", Event(132), "Maqqabah"),
            (133, "josef", Event(133), "Josef"),
        ],
        23 => &[(30, "princerudolf", Event(30), "Prince Brandl")],
        35 => &[(30, "ardan", Event(30), "Ardan")],
        33 => &[(217, "civ05prisonerlady", Event(217), "Free the prisoners")],
        34 => &[(37, "erik", Event(37), "Erik")],
        36 => &[
            (260, "vitae", Event(260), "Vitae"),
            (280, "vitaered", Event(280), "Vitae"),
            (281, "vitaered", Event(281), "Vitae"),
        ],
        37 => &[
            (85, "vitaered", Event(85), "Vitae"),
            (135, "ilig", Event(135), "Ilig"),
        ],
        38 => &[
            (176, "vitae", Event(176), "Vitae"),
            (178, "vitae", Event(178), "Vitae"),
            (184, "vitae", Event(184), "Vitae"),
            (194, "vitae", Event(194), "Vitae"),
            (195, "vitae", Event(195), "Vitae"),
            (200, "vitae", Event(200), "Vitae"),
            (217, "vitae", Event(217), "Vitae"),
            (209, "reliquary", Event(209), "Reliquary"),
            (202, "tracker_thing", Event(202), "Tablet"),
            (203, "tracker_thing", Event(203), "Tablet"),
            (204, "tracker_thing", Event(204), "Tablet"),
            (205, "tracker_thing", Event(205), "Tablet"),
            (206, "tracker_thing", Event(206), "Tablet"),
            (31, "trigger_region", Event(31), "Labyrinth passage"),
            (32, "trigger_region", Event(32), "Labyrinth passage"),
            (33, "trigger_region", Event(33), "Labyrinth passage"),
            (34, "trigger_region", Event(34), "Labyrinth passage"),
            (35, "trigger_region", Event(35), "Labyrinth passage"),
            (36, "trigger_region", Event(36), "Labyrinth passage"),
            (37, "trigger_region", Event(37), "Labyrinth passage"),
            (38, "trigger_region", Event(38), "Labyrinth passage"),
            (39, "trigger_region", Event(39), "Labyrinth passage"),
            (40, "trigger_region", Event(40), "Labyrinth passage"),
            (41, "trigger_region", Event(41), "Labyrinth passage"),
            (42, "trigger_region", Event(42), "Labyrinth passage"),
            (43, "trigger_region", Event(43), "Labyrinth passage"),
            (44, "trigger_region", Event(44), "Labyrinth passage"),
        ],
        29 => &[
            (35, "vitaered", Event(35), "Vitae"),
            (340, "vitae", Event(340), "Vitae"),
            (399, "vitaered", Event(399), "Vitae"),
            (419, "vitae", Event(419), "Vitae"),
        ],
        30 => &[
            (234, "vitaered", Event(234), "Vitae"),
            (247, "vitaered", Event(247), "Vitae"),
            (251, "vitaered", Event(251), "Vitae"),
            (252, "vitaered", Event(252), "Vitae"),
            (256, "vitaered", Event(256), "Vitae"),
            (273, "vitaered", Event(273), "Vitae"),
        ],
        31 => &[
            (26, "vitaered", Event(26), "Vitae"),
            (239, "vitaered", Event(239), "Vitae"),
            (206, "bonekey", Event(206), "Bone key"),
            (233, "dungeon_door", Event(233), "Garinol’s study"),
            (204, "garinoljournal", Event(204), "Garinol’s journal"),
            (205, "lamiaskull", Event(205), "Skull of Lamia"),
            (174, "dungeon_door", Event(174), "Mercurio’s chamber"),
            (230, "mercurio", Event(230), "Mercurio"),
            (203, "mercurioplot", Event(203), "Mercurio’s journal"),
        ],
        _ => &[],
    }
}
// The Order is neutral until deliberately attacked. No XP for hunting guards.
mod apartment;
mod awaits;
mod awakening;
mod castle;
mod cathedral;
pub(super) use cathedral::Ending;
mod chantry;
mod departure;
mod docks;
mod factory;
mod flags;
mod heart;
mod hex;
mod home;
mod london;
mod prison;
mod sewers;
mod society;
mod temple;
mod tower;
mod tunnels;
mod vials;
mod vienna;
mod voyage;
mod warehouse;
mod weather;
pub(super) use vials::Commission;
mod north;
pub(super) use north::Shem;
mod returning;
pub(super) use returning::Return;
use returning::Warning;
mod abbey;
#[cfg(test)]
mod tests;
pub(super) use abbey::{Abbey, Fragment};
mod encounters;
pub(super) use encounters::{Resident, occupant, population, reward};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Story {
    /// What the original scene scripts have marked as done.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub marks: BTreeSet<i32>,
    pub city: Return,
    pub society: society::Society,
    pub london: london::London,
    pub temple: temple::Temple,
    pub heart: heart::Heart,
    pub voyage: voyage::Voyage,
    pub ny: docks::Docks,
    pub sewer: sewers::Sewers,
    pub warehouse: warehouse::Warehouse,
    pub factory: factory::Factory,
    pub cathedral: cathedral::Cathedral,
    pub north: north::North,
    pub court: vials::Court,
    pub tunnels: tunnels::Tunnels,
    pub chantry: chantry::Chantry,
    pub departure: departure::Departure,
    pub vienna: vienna::Vienna,
    pub tower: tower::Tower,
    pub prison: prison::Prison,
    pub hex: hex::Hex,
    pub council: bool,
    pub castle: castle::Castle,
    pub legacy: Option<Box<awakening::Legacy>>,
    pub mortis: mortis::Orders,
    pub abbey: Abbey,
    pub fealty: u8,
    pub joined: bool,
    pub escorted: bool,
    pub haven: bool,
    pub coffin: bool,
    pub lesson: bool,
    pub fed: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hunts: BTreeMap<feeding::Citizen, feeding::Hunt>,
    pub crossed: bool,
    pub floors: BTreeMap<u8, campaign::Floor>,
}
impl Story {
    pub fn floor(&self, i: u8) -> &campaign::Floor {
        static EMPTY: std::sync::LazyLock<campaign::Floor> =
            std::sync::LazyLock::new(Default::default);
        self.floors.get(&i).unwrap_or(&EMPTY)
    }
    pub fn valid(&self, room: Room, v: Option<vitae::Vitae>) -> bool {
        let P(i) = room else {
            // The marks of the original's scripts begin with the first night.
            return self
                == &Self {
                    marks: self.marks.clone(),
                    ..Self::default()
                };
        };
        v.is_some_and(|v| v.instructed)
            && !location(i).1.is_empty()
            && self.abbey.valid(self)
            && self.return_valid(i)
            && self.north.valid(self, i)
            && self.court_valid(i)
            && self.tunnels_valid(i)
            && self.chantry_valid(i)
            && self.departure_valid(i)
            && self.vienna_valid(i)
            && self.home_valid(i)
            && self.castle_valid(i)
            && self.society_valid(i)
            && self.london_valid(i) && self.temple_valid(i) && self.heart_valid(i) && self.voyage_valid(i) && self.docks_valid(i) && self.sewer_valid(i) && self.warehouse_valid(i) && self.factory_valid(i) && self.cathedral_valid(i)
            && self.legacy.is_some() == (i >= 75)
            && self.floors.keys().all(|n| *n < 75 || self.legacy.is_some())
            && self.tower_valid(i)
            && self.prison_valid(i)
            && self.hex_valid(i)
            && self.mortis.valid(self)
            && self.fealty <= 3
            && (self.joined || i == 6)
            && (!self.joined || self.fealty != 0)
            && (!self.fed || self.lesson)
            && (self.hunts.is_empty() || self.lesson)
            // Whoever first comes to the haven with Serena sees her scene there
            // instead of Wilhem's.
            && (!self.coffin || self.haven || self.court.progress != Commission::Haven)
            && self.floors.iter().all(|(&n, f)| {
                !location(n).1.is_empty()
                && f.opened.iter().enumerate().all(|(k, id)| {
                    (warehouse::Warehouse::cache(n,*id).is_some() || self.tower_loot(n, *id) || self.society_opened(n, *id)
                        || visits(n).iter().any(|m| m.0 == *id && m.3 == "Vitae"))
                        && !f.opened[..k].contains(id)
                }) && f.ammo.iter().enumerate().all(|(j, a)| {
                a.valid()
                    && matches!(occupant(n,a.key),Some(Kind::Resident(r)) if r.gunner().is_some_and(|(gun,_)|gun==a.gun))
                    && !f.ammo[..j].iter().any(|old| old.key == a.key)
            }) && f.spent.iter().enumerate().all(|(j, &k)| {
                matches!(
                    occupant(n, k),
                    Some(Kind::Resident(Resident::Incinerator | Resident::HolyAide|Resident::SerpentFire|Resident::Grenadier|Resident::SewerLauncher|Resident::Harpoon|Resident::GioStake|Resident::GioRocket|Resident::VenFire))
                ) && !f.spent[..j].contains(&k)
            }) && f.taken.is_empty()
                && f.defeated
                    .iter()
                    .enumerate()
                    .all(|(k, id)| (self.resident(n, *id).is_some() || n==89&&occupant(89,*id).is_some()) && !f.defeated[..k].contains(id))
            })
    }
    pub fn reward(&self) -> u32 {
        self.floors
            .iter()
            .map(|(&n, f)| f.defeated.iter().map(|&id| reward(n, id)).sum::<u32>())
            .sum::<u32>()
            + self.payouts().iter().sum::<u32>()
            + self.small_talk()
    }
    pub fn payouts(&self) -> [u32; 5] {
        [
            self.abbey.reward()
                + self.return_reward()
                + self.north.reward()
                + self.court.reward()
                + self.tunnels.reward()
                + self.chantry.reward()
                + self.departure.reward()
                + 50 * u32::from(self.joined)
                + 50 * u32::from(self.escorted)
                + 25 * u32::from(self.lesson)
                + 25 * u32::from(self.fed),
            self.vienna.reward() + self.tower.reward() + self.prison.reward() + self.hex.reward(),
            150 * u32::from(self.council) + self.castle.reward(),
            self.society.reward()
                + self.london.reward()
                + self.temple.reward()
                + self.heart.reward()
                + self.voyage.reward()
                + 4000 * u32::from(self.escaped())
                + 25 * u32::from(self.legacy.as_ref().is_some_and(|l| l.first)),
            self.ny.reward()
                + self.sewer.reward()
                + self.warehouse.reward()
                + self.factory.reward()
                + self.cathedral.ending.map_or(0, Ending::reward),
        ]
    }
    pub fn quest_name(&self) -> &'static str {
        if self.cathedral.ending.is_some() {
            "Chronicle complete"
        } else if self.cathedral.fell && !self.cathedral.help {
            "Wall of Memory"
        } else if self.factory.answer != 0 {
            "The Cathedral"
        } else if self.factory.inside {
            "Find Orsi"
        } else if self.factory.met {
            "Orsi’s factory"
        } else if self.factory.palette {
            "Alexandra"
        } else if self.warehouse.exposed {
            "Orsi’s shipment"
        } else if self.sewer.codes {
            "The Giovanni shipment"
        } else if self.sewer.attached {
            "Return to Dev Null"
        } else if self.sewer.device {
            "The transponder"
        } else if self.ny.george {
            "Warehouse access codes"
        } else if self.voyage.arrived {
            "Find the shipment"
        } else if self.voyage.boarded {
            "The St. Magdelena"
        } else if self.heart.free {
            "Board the St. Magdelena"
        } else if self.heart.barter {
            "Lucretia’s last form"
        } else if self.heart.found {
            "Return the heart"
        } else if self.temple.heart {
            "Find Lucretia’s heart"
        } else if self.escaped() {
            "Trace the shipments"
        } else if self.legacy.is_some() {
            "Escape the Society"
        } else if self.council {
            "Vyšehrad Castle"
        } else if self.vienna.home {
            "Find Ecaterina"
        } else if self.departure.crossed {
            self.vienna_quest()
        } else if self.chantry.done {
            "The road to Vienna"
        } else if self.tunnels.reported {
            "The Tremere chantry"
        } else if self.court.progress == Commission::Delivered {
            "Josef’s tunnels"
        } else if self.serena() {
            "Ecaterina’s vitae"
        } else if self.warned() {
            "The golem"
        } else if self.abbey.returned {
            "Anezka"
        } else if self.joined {
            "The fragment of Nod"
        } else {
            "The Embrace"
        }
    }
    pub fn quest_object(&self) -> Option<(&'static str, &'static str, &'static str)> {
        if self.factory.easel {
            return Some((
                "journalIcon",
                "Alexandra’s painting",
                "It opens the factory. Show it to the guards in Uptown.",
            ));
        }
        if self.factory.palette {
            return Some((
                "journalIcon",
                "Blood palette",
                "Take it to Alexandra in Barclay storage.",
            ));
        }
        if self.warehouse.ledger {
            return Some((
                "journalIcon",
                "Allesandro’s ledger",
                "It leads to Orsi at Barclay South.",
            ));
        }
        if self.sewer.codes && !self.warehouse.entered {
            return Some((
                "GiovanniAccessCodesIcon",
                "Access codes",
                "For the Giovanni warehouse on the docks.",
            ));
        }
        if self.sewer.device && !self.sewer.attached {
            return Some((
                "devNullTransmitterIcon",
                "Transponder",
                "Connect to FBI CC line 204 in the sewers.",
            ));
        }
        if self.heart.carried() {
            return Some((
                "lucretiasHeartIcon",
                "Lucretia’s heart",
                "Protected. Bring it to the hidden temple.",
            ));
        }
        if self.vienna.invited && !self.vienna.mission {
            return Some((
                "invitationOrsi",
                "Invitation",
                "Orsi’s mansion on the western Ringstrasse.",
            ));
        }
        if self.tunnels.arm && !self.tunnels.reported {
            return Some((
                "reliquaryStJohnIcon",
                "Reliquary",
                "St. George’s arm. Bring it to Prince Brandl.",
            ));
        }
        if self.court.progress == Commission::Carrying {
            return Some((
                Item::Flask.icon(),
                "Ecaterina’s vitae",
                "Sealed for Josef. No blood cost.",
            ));
        }
        None
    }
    pub fn objective(&self, i: u8) -> &'static str {
        if let Some((goal, _)) = self.course(i) {
            return goal;
        }
        match i {
            18 | 29..=31 => self.abbey.goal(i).0,
            20 => "Speak with Anezka.",
            28 => "Return to the East Gate.",
            11 => "Return to Old Town.",
            6 if self.returning_nod() => "Give the fragment to Ecaterina.",
            6 if !self.joined => "Hear Ecaterina’s charge.",
            6 => "Leave the University with Wilhem.",
            _ if self.returning_nod() => "Take the fragment to Ecaterina at the University.",
            _ if self.warned() => "Investigate the golem in the Northern Quarter.",
            12 if !self.coffin => "Visit the Brujah haven.",
            17 if !self.coffin => "Find the sarcophagus downstairs.",
            15 if !self.fed && !self.abbey.hill => "Follow Wilhem. Feeding is optional.",
            15 => "Find the fragment of Nod at the monastery.",
            _ => "Cross Judith Bridge with Wilhem.",
        }
    }
    pub fn destination(&self, i: u8) -> Visit {
        if let Some((_, v)) = self.course(i) {
            return v;
        }
        match i {
            18 | 29..=31 => self.abbey.goal(i).1,
            28 => Door(P(11)),
            12 if self.returning_nod() => Door(P(6)),
            15 if self.abbey.read => Door(P(12)),
            6 if !self.joined || self.returning_nod() => Mentor,
            12 if !self.coffin => Door(P(17)),
            12 => Door(P(15)),
            17 if !self.coffin => Coffin,
            15 if !self.fed && !self.abbey.hill => Vessel,
            15 => Door(P(18)),
            16 => Door(P(24)),
            24 => Door(P(15)),
            _ => Door(P(12)),
        }
    }
    pub fn entry(&self, i: u8) -> Option<Cue> {
        if i >= 93 {
            return self
                .factory_entry(i)
                .or_else(|| self.warehouse.entry(i))
                .or_else(|| self.sewer.entry(i))
                .or_else(|| self.docks_entry(i));
        }
        if i == 92 {
            return self.voyage_entry();
        }
        if let Some(cue) = self.heart_entry(i) {
            return Some(cue);
        }
        if (85..=89).contains(&i) {
            return self.temple_entry(i);
        }
        if i >= 78 {
            return self.london_entry(i);
        }
        if i == 75 && self.legacy.as_ref().is_some_and(|l| !l.first) {
            return Some(Cue::FirstMember);
        }
        if matches!(i, 75 | 76)
            && !self.society.gun
            && (self.floor(75).opened.contains(&223) || self.floor(76).opened.contains(&38))
        {
            return Some(Cue::ModernGun);
        }
        if let Some(cue) = self.hex_entry(i) {
            return Some(cue);
        }
        if i == 52 {
            if !self.prison.orsi {
                return Some(Cue::CellOrsi);
            }
            if !self.prison.raised {
                return Some(Cue::SerenaCorpse);
            }
            if !self.prison.free {
                return Some(Cue::CellFreedom);
            }
        }
        if i == 45 && !self.tower.shadows {
            return Some(Cue::Shadows);
        }
        if i == 45 && self.tower.glass && !self.tower.dead {
            return Some(Cue::LutherDawn);
        }
        if i == 54 && self.vienna.met && !self.vienna.mission {
            return Some(Cue::OrsiMission);
        }
        if i == 12 && self.departure.ready && !self.departure.farewell {
            return Some(if self.departure.abandoned {
                Cue::Farewell
            } else {
                Cue::Leave
            });
        }
        if let Some(c) = self
            .chantry_entry(i)
            .or_else(|| self.tunnel_entry(i))
            .or_else(|| self.court_entry(i))
        {
            return Some(c);
        }
        match i {
            14 if !self.marks.contains(&60) => Some(Cue::BartenderReturn),
            21 if self.city.delayed() && !self.marks.contains(&708) => Some(Cue::TooLateAgain),
            18 | 29..=31 => self.abbey.entry(i),
            20 if !self.city.visited => Some(Cue::VisitAnezka),
            6 if self.returning_nod() => Some(Cue::GolemCharge),
            12 if self.city.warning == Warning::Delayed && !self.city.too_late => {
                Some(Cue::TooLate)
            }
            6 if !self.joined => Some(if self.fealty == 0 {
                Cue::Fealty
            } else {
                Cue::Pledge
            }),
            12 if !self.escorted => Some(Cue::OldTownWalk),
            17 if !self.haven => Some(Cue::HavenWalk),
            15 if !self.lesson => Some(Cue::FirstFeed),
            15 if self.fed && !self.crossed => Some(Cue::VisitBridge),
            _ => None,
        }
    }
}

impl Gate {
    /// A trap that takes the last health box ends the story like a lost fight.
    fn felled(&mut self, h: &Handle) -> bool {
        if self.hero().alive() {
            return false;
        }
        self.stop(h);
        self.phase = Phase::Defeat;
        true
    }

    pub(super) fn chronicle_visit(&mut self, h: &Handle, i: usize, v: Visit) -> bool {
        let P(n) = self.campaign.journey.room else {
            return false;
        };
        // A retry can restore the moment just after the challenge. The
        // speaker may now be facing away from the restored party leader.
        // A deliberate second visit still starts combat without replaying
        // the conversation or changing who has the fragment.
        let s = &self.campaign.journey.story;
        if self.phase == Phase::Explore
            && let Event(k) = v
            && match (n, k) {
                (31, 230) => s.abbey.challenged && s.abbey.fragment == Fragment::Mercurio,
                (35, 30) => s.chantry.challenged && !s.chantry.done,
                _ => false,
            }
            && let Some(to) = (self.team()..self.units.len())
                .find(|&j| self.units[j].key == k && self.units[j].alive())
            && self.alert(h, Some(to))
        {
            return true;
        }
        if let Event(k) = v
            && self.sites[i].name == "Vitae"
        {
            let f = &mut self
                .campaign
                .journey
                .story
                .floors
                .entry(n)
                .or_default()
                .opened;
            if !f.contains(&k) {
                f.push(k);
                self.campaign.bag.add(Item::Flask, 1);
                self.sites[i].used = true;
                CombatWorld::remove(h, self.sites[i].id);
                self.note = "Vitae   +1".into();
                self.save(false);
            }
            return true;
        }
        if n >= 93 {
            return self.cathedral_visit(h, n, v)
                || self.factory_visit(h, n, v)
                || self.warehouse_visit(h, n, v)
                || self.sewer_visit(h, n, v)
                || self.docks_visit(h, n, v);
        }
        if self.voyage_visit(h, n, v) {
            return true;
        }
        if self.heart_visit(h, n, v) {
            return true;
        }
        if (85..=89).contains(&n) {
            return self.temple_visit(h, n, v);
        }
        if n >= 78 {
            return self.london_visit(h, n, v);
        }
        if n >= 75 {
            return self.society_visit(h, n, v);
        }
        if (70..=74).contains(&n) && self.castle_visit(h, n, v) {
            return true;
        }
        if matches!(n, 63..=69) && self.home_visit(h, n, v) {
            return true;
        }
        if self.hex_visit(h, n, v) {
            return true;
        }
        if (49..=52).contains(&n) && self.prison_visit(h, n, v) {
            return true;
        }
        if self.campaign.journey.story.vienna.mission && self.tower_visit(h, n, v) {
            return true;
        }
        if n >= 40 && self.vienna_visit(h, n, v) {
            return true;
        }
        match v {
            Mentor
                if n == 6
                    && self.campaign.journey.story.chantry.done
                    && !self.campaign.journey.story.departure.ready =>
            {
                self.start_talk(h, Cue::Commission)
            }
            Door(P(11)) if n == 12 && self.campaign.journey.story.departure.farewell => {
                self.act(h, Action::Open(Panel::Departure))
            }
            Door(P(to)) if self.campaign.journey.story.sealed(n, to).is_some() => {
                self.message(self.campaign.journey.story.sealed(n, to).unwrap())
            }
            Door(P(24)) if n == 37 => {
                self.campaign.journey.story.tunnels.shortcut = true;
                return false;
            }
            Event(29) if n == 23 && self.campaign.journey.story.tunnels.reported => {
                self.start_talk(h, Cue::PrinceReturn)
            }
            Door(P(22)) if !self.campaign.journey.story.summoned() => {
                self.message("Prague Castle is closed.")
            }
            Event(30) if n == 35 => {
                if let Some(i) = self
                    .units
                    .iter()
                    .position(|u| u.kind == Kind::Resident(Resident::Ardan) && u.alive())
                {
                    if self.possible(Attack::Strike, i) {
                        self.open_attack(h, i, Attack::Strike);
                    } else {
                        self.alert(h, Some(i));
                    }
                }
            }
            Event(30) if n == 23 => self.start_talk(h, Cue::BrandlAgain),
            Mentor if self.campaign.journey.story.asked_for_vitae() => self.start_talk(
                h,
                if self.campaign.journey.story.court.progress == Commission::Asked {
                    Cue::Elder
                } else {
                    Cue::TeacherLater
                },
            ),
            Door(P(21)) if !self.campaign.journey.story.warned() => {
                self.message("The Northern Quarter is sealed.")
            }
            Event(k) if n == 21 || n == 18 && k == 53 => self.northern_visit(h, i, k),
            Passage(entry) if n == 28 => {
                self.reload = Some(self.snapshot().enter(P(n), entry));
            }
            Door(P(20)) if n == 12 => {
                self.message(if self.campaign.journey.story.city.visited {
                    "The convent is closed for the night."
                } else {
                    "The sisters keep vigil. Return after the monastery."
                });
            }
            Mentor if self.campaign.journey.story.university_first() => self.start_talk(
                h,
                if self.campaign.journey.story.city.asked {
                    Cue::TeacherAgain
                } else {
                    Cue::Teacher
                },
            ),
            Mentor if self.campaign.journey.story.warned() => self.start_talk(h, Cue::TeacherLater),

            Event(217) if n == 33 => self.start_talk(h, Cue::Prisoners),
            Event(37) if n == 34 => self.free_erik(h),
            Event(k) if n == 31 => self.abbey_event(h, i, k),
            Event(k) if matches!(n, 37 | 38) => self.tunnel_event(h, n, k),
            Coffin => {
                self.campaign.journey.story.coffin = true;
                self.panel = Panel::Training;
                self.save(false);
                self.note = "Your sarcophagus. Choose an ability to train.".into();
            }
            Mentor => self.start_talk(
                h,
                if self.campaign.journey.story.joined {
                    Cue::EcaterinaReturns
                } else {
                    Cue::Fealty
                },
            ),
            Scholar => self.start_talk(h, Cue::CosmasReturns),
            Smith | Unorna => self.at_counter(h, v),
            Event(107) if n == 12 => self.meet_libussa(h, i),
            Keeper => self.message("The Four Stags Inn. The door leads back to Old Town."),
            Hunt(_) => self.offer_drink(h, i),
            Vessel if n == 15 => {
                if self.campaign.journey.story.fed {
                    return true;
                }
                if self.campaign.party.lead != Person::Christof {
                    self.message("Christof must answer Wilhem.");
                    return true;
                }
                self.offer_drink(h, i);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn end_chronicle_talk(
        &mut self,
        h: &Handle,
        cue: Cue,
        branch: &[u8],
        result: i32,
    ) -> bool {
        let P(_) = self.campaign.journey.room else {
            return false;
        };
        let s = &mut self.campaign.journey.story;
        match cue {
            Cue::Fealty => {
                s.fealty = match branch {
                    b"ev_tentative" => 1,
                    b"ev_wimp" => 2,
                    _ => 3,
                };
                self.story.queued = Some(Cue::Pledge);
            }
            Cue::Pledge if !s.joined => {
                let mut c = self.snapshot();
                c.recruit_wilhem();
                self.log("Wilhem joined you. Find the fragment of Nod.".into());
                self.reload = Some(c.enter(P(6), 0));
                return true;
            }
            Cue::FirstMember => {
                if let Some(l) = &mut s.legacy {
                    l.first = true;
                }
                // Whoever skipped the scene finds him on the floor as well.
                if let Some(id) = h.run(|r, _| r.guid(223)) {
                    aftermath::fell(h, id, true);
                }
                self.pose_company(h, None);
            }
            Cue::OldTownWalk => s.escorted = true,
            Cue::HavenWalk => s.haven = true,
            Cue::FirstFeed => s.lesson = true,
            Cue::AfterFeed => self.story.queued = Some(Cue::VisitBridge),
            Cue::VisitBridge => s.crossed = true,
            _ => {
                let ended = self.end_cathedral(h, cue, result)
                    || self.end_factory(h, cue, branch)
                    || self.end_warehouse(h, cue, result)
                    || self.end_sewer(cue)
                    || self.end_docks(cue)
                    || self.end_voyage(h, cue)
                    || self.end_heart(h, cue, branch)
                    || self.end_temple(h, cue, branch, result)
                    || self.end_london(h, cue, branch)
                    || self.end_society(h, cue)
                    || self.end_castle(h, cue)
                    || self.end_home(cue)
                    || self.end_hex(h, cue)
                    || self.end_prison(h, cue)
                    || self.end_tower(h, cue, branch)
                    || self.end_vienna(h, cue, branch)
                    || self.end_departure(cue, branch)
                    || self.end_chantry(h, cue)
                    || self.end_tunnel(h, cue, branch)
                    || self.end_court(cue, result)
                    || self.end_north(cue)
                    || self.end_return(cue, result)
                    || self.end_abbey(h, cue, branch);
                if ended {
                    self.talk_gift(h, cue);
                }
                return ended;
            }
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        true
    }
}
