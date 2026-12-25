//! Light direction and air belong to the map. A return to the same building
//! at night may share its window mesh, but never its daylight controls.
use super::{Palette, Place, Source};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Site {
    Street,
    // A real roof opening or a courtyard, but no outdoor weather.
    Open,
    Room,
    Below,
    Forge,
    Inn,
    Shop,
    Mine,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grade {
    Vltava,
    Castle,
    Midnight,
    Candle,
    Ochre,
    Hearth,
    Cloister,
    Cistern,
    Sorcery,
    Blood,
    Snow,
    Frost,
    Slate,
    Incense,
    Ash,
    Tomb,
    Elixir,
    Ward,
    London,
    Thames,
    Velvet,
    Club,
    Sand,
    Serpent,
    Hold,
    Harbor,
    Uptown,
    Neon,
    Marble,
    Gold,
    Gunmetal,
    Copper,
    ColdStore,
    Sewer,
    Outfall,
    Kiln,
    Mill,
    Flesh,
    Heart,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct District {
    pub(crate) map: &'static str,
    pub(super) name: &'static str,
    site: Site,
    grade: Grade,
    /// Default moisture of exposed stone, distinct from fog density.
    pub(super) wet: i32,
    pub(super) controls: [i32; 10],
}

use Grade::*;
use Site::*;

impl District {
    pub(super) fn outdoor(self) -> bool {
        matches!(self.site, Street | Open)
    }
    pub(super) fn street(self) -> bool {
        matches!(self.site, Street)
    }
    pub(super) fn below(self) -> bool {
        matches!(self.site, Below | Mine)
    }
    /// Cellars, mines, great halls and the upper floors of the strongholds which lead down into them.
    pub(super) fn dungeon(self) -> bool {
        matches!(self.site, Below | Mine | Open)
            || matches!(
                self.map,
                "p1_arc1" | "v1_hhx1" | "v1_teu2" | "l1_soc1" | "l1_soc2" | "n1_war1" | "n1_war2"
            )
    }
    pub(super) fn architecture(self) -> Option<Place> {
        match self.site {
            Forge => Some(Place::Smithy),
            Inn => Some(Place::Inn),
            Shop => Some(Place::Shop),
            Mine => Some(Place::Upper),
            _ => None,
        }
    }
    pub(super) fn source(self) -> Source {
        match self.architecture() {
            Some(original) => original.source(),
            None if self.outdoor() => Source::Sun,
            _ => Source::Enclosed,
        }
    }
    pub(super) fn snow(self) -> bool {
        self.site == Street && self.map.starts_with("v1_")
    }

    pub(super) fn fill(self) -> f32 {
        match self.map {
            "p2_vysm" => return 0.117,
            "p1_oldt" | "n1_sew3" | "n1_devn" => return 0.095,
            "v1_ste3" | "v1_teu4" => return 0.082,
            _ => {}
        }
        match self.grade {
            Harbor | Ash | Tomb | Outfall => 0.071,
            Snow | Frost | Marble | Gold | Velvet => 0.027,
            Cistern | Sewer | Midnight | Hold | Sorcery => 0.057,
            _ => 0.042,
        }
    }

    pub(super) fn palette(self, ground: f32) -> Palette {
        // Surface bounce, air colour (both linear), extinction per million
        // world units and in-scatter gain. Floors follow each storey.
        #[rustfmt::skip]
        let (base, haze, density, scatter) = match self.grade {
            Vltava    => ([0.74,0.84,1.04], [0.048,0.096,0.159], 223., 1.91),
            Castle    => ([0.82,0.86,1.04], [0.085,0.087,0.160], 197., 1.95),
            Midnight  => ([0.76,0.86,1.07], [0.041,0.078,0.147], 212., 1.97),
            Candle    => ([0.99,0.87,0.83], [0.116,0.077,0.069], 182., 2.64),
            Ochre     => ([1.04,0.94,0.87], [0.124,0.092,0.056], 172., 2.37),
            Hearth    => ([0.91,0.83,0.85], [0.121,0.072,0.051], 246., 2.82),
            Cloister  => ([0.85,0.89,1.06], [0.073,0.094,0.147], 211., 2.87),
            Cistern   => ([0.78,0.92,1.03], [0.036,0.087,0.103], 264., 2.28),
            Sorcery   => ([0.89,0.81,1.02], [0.081,0.052,0.136], 251., 2.42),
            Blood     => ([1.02,0.81,0.88], [0.119,0.046,0.072], 245., 2.56),
            Snow      => ([0.77,0.86,1.04], [0.118,0.161,0.216], 224., 1.82),
            Frost     => ([0.79,0.91,1.07], [0.094,0.146,0.202], 247., 1.95),
            Slate     => ([0.85,0.92,1.04], [0.064,0.095,0.127], 197., 2.35),
            Incense   => ([0.94,0.88,1.06], [0.110,0.089,0.137], 232., 2.71),
            Ash       => ([0.89,0.82,0.92], [0.131,0.085,0.103], 248., 2.03),
            Tomb      => ([0.80,0.90,1.05], [0.048,0.075,0.113], 264., 2.56),
            Elixir    => ([0.80,0.99,0.93], [0.045,0.115,0.092], 231., 2.39),
            Ward      => ([0.86,0.98,1.05], [0.065,0.104,0.133], 173., 2.19),
            London    => ([0.80,0.89,1.08], [0.070,0.105,0.167], 203., 2.07),
            Thames    => ([0.81,0.93,1.06], [0.069,0.121,0.155], 229., 1.95),
            Velvet    => ([1.04,0.82,0.80], [0.151,0.062,0.079], 154., 2.56),
            Club      => ([0.94,0.74,0.97], [0.146,0.042,0.116], 290., 2.41),
            Sand      => ([1.08,0.91,0.75], [0.137,0.104,0.062], 213., 2.35),
            Serpent   => ([1.02,0.95,0.77], [0.059,0.124,0.103], 239., 2.41),
            Hold      => ([0.88,0.97,1.05], [0.064,0.108,0.133], 237., 2.25),
            Harbor    => ([0.76,0.88,1.08], [0.076,0.126,0.179], 218., 2.08),
            Uptown    => ([0.97,0.93,1.04], [0.119,0.102,0.166], 169., 1.95),
            Neon      => ([0.86,1.03,1.05], [0.042,0.107,0.116], 146., 2.31),
            Marble    => ([1.03,1.02,1.07], [0.106,0.075,0.104], 132., 2.42),
            Gold      => ([1.06,1.02,0.98], [0.114,0.088,0.059], 128., 2.59),
            Gunmetal  => ([0.96,1.02,1.04], [0.083,0.112,0.149], 125., 2.17),
            Copper    => ([1.11,1.01,0.93], [0.119,0.079,0.060], 179., 2.25),
            ColdStore => ([0.97,1.04,1.10], [0.061,0.098,0.122], 220., 2.21),
            Sewer     => ([0.82,1.03,0.96], [0.041,0.111,0.099], 277., 2.45),
            Outfall   => ([0.81,0.96,1.08], [0.043,0.098,0.129], 249., 2.49),
            Kiln      => ([1.07,1.02,0.96], [0.120,0.085,0.067], 202., 2.39),
            Mill      => ([0.97,1.03,1.09], [0.082,0.101,0.119], 196., 2.36),
            Flesh     => ([0.97,1.04,1.09], [0.102,0.065,0.098], 188., 2.18),
            Heart     => ([1.03,0.95,1.01], [0.141,0.039,0.066], 211., 2.39),
        };
        Palette {
            base,
            haze,
            density: density * 1e-6,
            scatter,
            floor: ground,
            underground: self.below(),
            classic: false,
            stained_glass: false,
        }
    }
}

const fn location(
    map: &'static str,
    name: &'static str,
    site: Site,
    grade: Grade,
    wet: i32,
    controls: [i32; 10],
) -> District {
    District {
        map,
        name,
        site,
        grade,
        wet,
        controls,
    }
}

// As in Look::for_place: bearing/reach, elevation/mist height, intensity,
// warmth, softness, fog, shafts, low mist, local light, exposure.
#[rustfmt::skip]
pub(super) static PLACES: &[District] = &[
    // The Vltava is cooler and mistier than the streets above it.
    location("p1_oldt", "Old Town at night",   Street, Midnight, 42, [-26,42, 87,12,38,61,108, 87,120,107]),
    location("p1_egnt", "East Gate at night",  Street, Midnight, 37, [-26,42, 84,12,41,70,119,104,121,108]),
    location("p1_gold", "Golden Lane at night",Street, Castle,   44, [-26,42, 86,14,39,58,102, 79,119,107]),
    location("p1_hill", "Petrin Hill at night",Street, Midnight,  0, [-26,42, 91,12,40,67,113,102,117,109]),
    location("p1_judb", "Judith Bridge at night",Street,Vltava, 61, [-26,42, 96,11,45,73,125,133,121,108]),
    location("p1_cast", "Prague Castle",       Street, Castle,   36, [-26,42, 96,14,41,62,132, 83,116,109]),
    location("p1_nqtr", "Northern Quarter",    Street, Vltava,   51, [-26,42, 87,12,38,72,115,106,119,108]),
    location("p1_smty", "Smithy at night",     Forge,  Hearth,    0, [-17,74, 63, 6,22,74,158, 44,148,107]),
    location("p1_inn4", "Four Stags at night", Inn,    Candle,    0, [-16,29, 63, 6,27,75,148, 51,142,110]),
    location("p1_unor", "Unorna at night",     Shop,   Sorcery,   0, [-18,54, 84, 9,30,66,136, 88,125,110]),
    location("p1_simn", "Mines I at night",    Mine,   Tomb,     48, [  5,32, 80, 9,25,62, 94,142,113,109]),
    location("p1_havn", "Prague haven",        Room,   Candle,    0, [ 10,32,103,43,33,43,121, 51,114,108]),
    location("p1_prin", "Prince Brandl",       Room,   Ochre,    19, [  7,26,105,47,30,38,127, 43,112,106]),
    location("p1_rabi", "Rabbi's quarters",    Room,   Candle,    0, [  4,25,106,49,32,40,113, 37,117,107]),
    location("p1_oubl", "Oubliette",           Below,  Tomb,     64, [ 28,37,138,26,29,79,128,121,139,112]),
    location("p1_jos1", "Josef Tunnels I",     Below,  Cistern,  82, [  6,29,116,34,29,65,123,128,112,109]),
    location("p1_jos2", "Josef Tunnels II",    Below,  Cistern,  89, [  9,36,118,28,30,72,124,151,117,110]),
    location("p1_jos3", "Josef Tunnels III",   Below,  Tomb,     51, [  5,31,113,27,28,69,115,116,115,110]),
    location("p1_arc1", "Chantry I",           Room,   Elixir,   32, [  7,27,109,32,25,58,128, 83,111,108]),
    location("p1_arc2", "Chantry II",          Below,  Cistern,  71, [ 10,32,110,28,26,64,117,116,112,109]),
    location("p1_arc3", "Chantry III",         Below,  Sorcery,  54, [ 14,39,120,20,27,67,140,126,124,109]),
    location("p1_arc4", "Chantry IV",          Below,  Blood,    12, [ 19,34,124,17,25,76,151,118,130,110]),

    // Snow stays outside. The high nave and the walled courts admit moonlight.
    location("v1_innr", "Inner Stadt",         Street, Snow,    0, [-43,41, 96,16,43,59,107, 81,113,108]),
    location("v1_outr", "Outer Stadt",         Street, Snow,    0, [-43,41, 82,13,44,59,114, 91,109,102]),
    location("v1_east", "East Ringstrasse",    Street, Frost,  14, [-43,41, 93,14,42,71,121,102,121,110]),
    location("v1_west", "West Ringstrasse",    Street, Snow,    0, [-43,41, 95,14,43,60,106, 89,117,108]),
    location("v1_nrth", "North Ringstrasse",   Street, Frost,   0, [-43,41,100,14,41,65,112, 95,122,110]),
    location("v1_sout", "South Ringstrasse",   Street, Snow,    0, [-43,41, 91,14,39,62,110, 82,120,108]),
    location("v1_weap", "Vienna weaponsmith",  Room,   Hearth,  0, [  6,24,112,60,24,52,134, 46,122,107]),
    location("v1_frog", "Green Frog Inn",      Room,   Candle,  0, [  8,25,107,54,30,51,127, 51,122,110]),
    location("v1_orsi", "Orsi Mansion",        Room,   Gold,   19, [ 16,27,118,45,33,45,139, 43,122,108]),
    location("v1_havn", "Vienna church",       Room,   Incense, 0, [ 20,37,122,30,31,66,156, 66,126,112]),
    location("v1_roof", "Inner House",         Room,   Cloister,0, [ 11,32,115,31,29,53,137, 57,117,108]),
    location("v1_ordr", "Order of Hermes",     Room,   Sorcery, 0, [ 18,34,124,23,26,63,151, 75,129,111]),
    location("v1_ste1", "Stephansdom I",       Open,   Cloister,0, [-36,58,101,12,29,48,153, 59,116,109]),
    location("v1_ste2", "Stephansdom II",      Open,   Incense, 0, [-36,58,108,14,26,64,172, 81,121,111]),
    location("v1_ste3", "Stephansdom III",     Open,   Frost,   0, [-36,58,113,11,24,70,181, 84,126,112]),
    location("v1_teu1", "Teutonic Base I",     Open,   Slate,   0, [-43,41, 98,19,33,51,117, 68,110,108]),
    location("v1_teu2", "Teutonic Base II",    Room,   Ochre,   0, [  7,29,108,41,31,47,114, 55,109,108]),
    location("v1_teu3", "Teutonic Base III",   Below,  Tomb,   28, [  5,29,111,32,29,52,111, 91,110,109]),
    location("v1_teu4", "Teutonic Base IV",    Open,   Slate,   0, [-43,41,108,17,34,62,127, 87,112,111]),
    location("v1_hhx1", "Haus de Hexe I",      Room,   Incense, 0, [ 15,33,118,32,26,62,135, 85,124,109]),
    location("v1_hhx2", "Haus de Hexe II",     Below,  Tomb,   39, [ 10,34,119,23,29,61,125,116,119,111]),
    location("v1_hhx3", "Haus de Hexe III",    Below,  Elixir, 36, [  4,29,113,24,27,64,121,107,115,109]),
    location("v1_hhx4", "Haus de Hexe IV",     Below,  Sorcery,17, [  7,37,120,19,24,74,134,124,116,110]),

    location("p2_oldt", "Old Town under siege",Street, Ash,    20, [-29,36, 76,16,42,65,117, 87,131,109]),
    location("p2_vysm", "Vysehrad Mountain",   Street, Ash,     0, [-29,36,107,13,39,72,131,106,129,113]),
    location("p2_vyc1", "Vysehrad Castle I",   Open,   Slate,  41, [-29,45,106,12,31,67,141,108,120,110]),
    location("p2_vyc2", "Vysehrad Castle II",  Below,  Tomb,   55, [  9,32,116,25,28,66,124,119,113,110]),
    location("p2_vyc3", "Vysehrad Castle III", Below,  Blood,  28, [ 12,33,118,22,25,74,130,114,117,112]),
    location("p2_vyc4", "Vysehrad Castle IV",  Below,  Blood,  17, [ 16,38,124,19,24,80,142,127,123,113]),

    // Modern London. Cold corridors give way to amber torchlight under the city.
    location("l1_soc1", "Leopold I",           Room,   Ward,     0, [  9,24,107,25,25,39,109, 41,109,107]),
    location("l1_soc2", "Leopold II",          Room,   Slate,   12, [  7,26,109,27,24,44,114, 52,108,108]),
    location("l1_soc3", "Leopold III",         Below,  Ward,    34, [ 11,31,113,22,24,54,115, 77,111,109]),
    location("l1_east", "East London",         Street, Thames,  74, [-37,39, 86,14,41,72,114,126,120,108]),
    location("l1_west", "West London",         Street, London,  61, [-37,39, 89,14,39,65,109, 99,122,108]),
    location("l1_havn", "London haven",        Room,   Hold,    74, [ 22,32,119,24,28,67,134,121,121,111]),
    location("l1_ten1", "Club Tenebrae",       Room,   Club,     0, [  4,37,108,34,30,81,151,108,113,108]),
    location("l1_curi", "Curio Shop",          Room,   Ochre,    0, [  7,22,109,52,35,48,123, 46,122,109]),
    location("l1_brot", "Brothel",             Room,   Velvet,   0, [ 11,23,111,52,35,54,131, 57,118,108]),
    location("l1_set1", "Setite Temple I",     Below,  Sand,     0, [  7,30,114,49,28,59,125, 86,115,108]),
    location("l1_set2", "Setite Temple II",    Below,  Serpent, 19, [  6,35,111,37,25,67,122,119,112,109]),
    location("l1_set3", "Setite Temple III",   Below,  Serpent, 27, [ 10,33,117,34,27,70,129,113,115,110]),
    location("l1_set4", "Setite Temple IV",    Below,  Blood,    0, [ 12,33,110,39,26,68,135,118,116,106]),
    location("l1_tol1", "Tower of London I",   Open,   Thames,  57, [-37,39, 93,13,34,70,119,107,119,109]),
    location("l1_tol2", "Tower of London II",  Open,   Slate,   31, [-37,39, 96,13,32,59,128, 77,121,110]),
    location("l1_tol3", "Tower of London III", Open,   London,  27, [-37,39,102,13,31,65,132, 93,123,111]),
    location("l1_tol4", "Tower of London IV",  Below,  Tomb,    38, [ 18,38,122,24,28,71,131,117,126,112]),
    location("l1_carg", "Cargo Ship",          Room,   Hold,    39, [ 13,25,114,26,27,59,118, 87,119,110]),

    // New York. Warm sodium docks, cool offices, reflected service lighting
    // below ground, then increasingly organic shadows inside the Cathedral.
    location("n1_dock", "New York Docks",      Street, Harbor,  77, [-32,43, 91,13,39,72,121,127,118,108]),
    location("n1_utwn", "Uptown",              Street, Uptown,  63, [-32,43, 87,16,42,64,105, 78,116,107]),
    location("n1_devn", "Dev/Null",            Room,   Neon,     0, [  6,21,106,23,25,44,122, 34,109,106]),
    location("n1_gunh", "Gun Haven",           Room,   Gunmetal, 0, [  6,22,107,22,26,39,112, 36,111,107]),
    location("n1_newm", "New Moon",            Room,   Velvet,  17, [  9,26,109,49,32,54,127, 55,118,110]),
    location("n1_loby", "Barclay Lobby",       Room,   Gold,    14, [  8,23,109,42,33,43,123, 42,106,106]),
    location("n1_stor", "Barclay Storage",     Room,   ColdStore,0, [ 14,29,116,23,29,60,117, 73,121,110]),
    location("n1_orsi", "Orsi Penthouse",      Open,   Marble,   0, [-32,43, 96,18,35,47,128, 44,117,108]),
    location("n1_slum", "Slum",                Room,   Hold,    22, [ 19,27,117,27,27,54,131, 68,125,112]),
    location("n1_suit", "Suite",               Room,   Marble,   0, [  9,23,109,39,33,41,120, 45,116,108]),
    location("n1_war1", "Giovanni I",          Room,   Copper,  16, [  7,30, 94,29,30,63,121, 73,100,101]),
    location("n1_war2", "Giovanni II",         Room,   ColdStore,36,[  2,26,108,21,24,63,116, 87,109,108]),
    location("n1_war3", "Giovanni III",        Room,   Copper,  13, [  8,34, 96,35,29,69,130, 79,102,101]),
    location("n1_sew1", "Sewers I",            Below,  Sewer,   87, [ 11,32,114,24,28,69,126,148,114,110]),
    location("n1_sew2", "Sewers II",           Below,  Sewer,   94, [  9,34,116,23,26,74,128,161,116,111]),
    location("n1_sew3", "Sewers III",          Below,  Outfall, 86, [  6,35,113,18,26,71,124,151,111,110]),
    location("n1_sew4", "Sewers IV",           Below,  Outfall, 96, [ 18,42,122,19,29,81,139,179,128,113]),
    location("n1_fac1", "Orsi Factory I",     Room,   Kiln,    32, [  9,34,112,39,27,60,123, 81,114,109]),
    location("n1_fac2", "Orsi Factory II",    Room,   Mill,    52, [  5,33,109,25,27,64,118, 96,109,108]),
    location("n1_fac3", "Orsi Factory III",   Room,   Kiln,    44, [  6,36,111,42,25,68,124,102,111,109]),
    location("n1_fac4", "Orsi Factory IV",    Room,   Mill,    26, [ 12,38,116,23,26,64,135, 93,119,110]),
    location("n1_fls1", "Cathedral of Flesh I",   Below, Flesh, 61, [  5,30,109,25,29,65,121,108,111,109]),
    location("n1_fls2", "Cathedral of Flesh II",  Below, Flesh, 73, [  7,33,111,19,25,68,129,121,113,110]),
    location("n1_fls3", "Cathedral of Flesh III", Below, Heart, 84, [ 10,37,115,24,27,74,139,131,116,111]),
];
