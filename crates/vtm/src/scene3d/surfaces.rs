//! What the materials of the game are made of.
//!
//! The game says little about it: a material may name the sound of steps on it, and nearly all of them leave that at
//! stone. The names say more, so they decide. The tables below come from looking at every texture of the installed
//! game. They list the beginnings of names, and the longest beginning that fits wins. A name they do not know, from
//! a mod for example, is searched for telling words, and after that the sound of steps counts.

use super::{GROUP_REFLECTIVE, GROUP_TRANSPARENT};
use render::surface::Surface;
use render::surface::SurfaceKind::{self, *};
use vtm_formats::nam::{LayerSource, MODE_NAMES, Material, SURFACES};
use vtm_formats::world::nil::GROUP_WALKABLE;

/// Beginnings of names, separated by spaces, and the kind they stand for.
type Names = &'static [(SurfaceKind, &'static str)];

/// The folder of the materials all cities share.
const GENERAL: Names = &[
    // Paint on a wall, which stays the wall, and shafts of light.
    (Plain, "dclgrafitti lightvolume"),
    (Metal, "dclchainlink"),
    (
        Water,
        "factorywater fleshgreenwater fleshredwater josefwater judithwater londonwater \
         minesriverwater mineswater opaquewater sewerwater water",
    ),
    (Glass, "glass2"),
    (Blood, "dclbloodspatter"),
    (Leather, "encyclopedias"),
    (Paper, "books"),
];

const PRAGUE: Names = &[
    // The third chart is a circle drawn on the floor.
    (Plain, "black tcchart3"),
    (
        Stone,
        "4swall1_1 basement ctarch ctwall ctshingle floor10 floor11 floor12 floor13 glplaque \
         glwall2 glwall3 gravestone jb jl pcfloor1 pcwall pm smahzra smfloor smwall starch \
         stfloor sttrim stwall stone sy tcarch tcfloor tcwall uarch udoortrim ulamptrim ustep \
         uwall vclibuse vcwall wall",
    ),
    (
        Cobble,
        "floor1_ floor2_ floor3_ floor4_ floor5_ floor6_ floor7_ floor8_ floor21_",
    ),
    (Brick, "brick brk glwall1 sbrick sybrick"),
    (
        Plaster,
        "4swall 4swindow concret1 pctrim1 pl1 pl2 pmmural tremwall ucarthagemural umural unorwall",
    ),
    (
        Marble,
        "floor19 pcfloor2 pcthrone pmdoor2 pmfloor1 pmwall18 vcfloor2",
    ),
    (Tile, "ubrujahmosaic"),
    (
        Wood,
        "cvtfloor cvtwall door glbeam glwoodpanel pmdoor shingle shutter swall1 swall2 tctreebark \
         tremdoor udoor1 unordoor vccrate vcwood woo",
    ),
    (
        Metal,
        "clockface ctface metal pcdoor udoor2 vcdoor vcironbars",
    ),
    (
        Glass,
        "glwindow pmwindow ststained_glass tcwindow vcwindow win",
    ),
    (Blood, "pmtabletop"),
    (Earth, "floor4_1 floor4_dirt mud smground"),
    (Foliage, "grass leaves straw"),
    (Cloth, "pmtapestry"),
    (Carpet, "cvtrug pcrug pctrim2 tcrug vcmural vcrug"),
    (Flesh, "vcvohzd"),
    (Bone, "pmdoor3 pmwall8 pmwall9"),
    (Paper, "books jllabrynthclue tcbooks tcchart"),
];

const VIENNA: Names = &[
    (
        Stone,
        "arch column ctcolumn cttrim7 ctwall dkcolumn dkfloor dkwall hhwall2 orwall01 orwall02 \
         sdcross sdtrim sdwall trim wall06 wall07 wall08 wall09 wall10_1",
    ),
    (Cobble, "erfloor1_ floor01 floor02 floor03"),
    (Brick, "dkwall02_8"),
    (
        Plaster,
        "dkainkurnmural dklastjudgment erwall wall01 wall02 wall03 wall04 wall10_2 wall10_3 \
         wall5_1",
    ),
    (
        Marble,
        "hhcolumn hhdoorframe hhfiller hhfloor1 hhfloor2 hhfloor3 hhsymbol hhtrim hhwall1 orcolumn \
         ordoor orfloor orherald ortrim orwall03",
    ),
    (
        Wood,
        "dkherald door erfloor2 erwood gate1 gfdoor hhdoor ohdoor shingle1_1",
    ),
    (Metal, "ctclock cttrim ironwork smdoor"),
    (Gold, "orframe"),
    (Glass, "dkstainedglass erwindow orwindow sdglass window"),
    // The street tiles that are half or more under snow, and the roofs.
    (
        Snow,
        "erfloor1_11 erfloor1_12 erfloor1_13 erfloor1_2 erfloor1_3 floor01_2 floor01_3 floor01_6 \
         floor02_2 shingle snow",
    ),
    (Ice, "ice1"),
    (Earth, "floor04 hhfloor4"),
    // The floor is dry red grass.
    (Foliage, "hangingmoss hhfloor5"),
    (Cloth, "cobwebs"),
    (Carpet, "dkrug ohrug"),
    (Paper, "dkmap orportrait sdportrait"),
    (Glow, "hhlight"),
];

const LONDON: Names = &[
    (Plain, "grafitti"),
    (
        Stone,
        "ctdoor ctwall2 doortrim slfacade stceiling stcolumn stfloor sttrim stwall tl trim \
         windowtrim1_2",
    ),
    (Cobble, "street1"),
    (
        Brick,
        "csarch cswallsign ctwall1 sbiwall2 sbwall slfacade1_3 wall01 wall02 wall03 \
         windowkeystones",
    ),
    (
        Plaster,
        "cttrim sbcolumn sbfiller sbiceiling sbifiller sbtrim slceiling sllabwall slwall2_2",
    ),
    (
        Concrete,
        "concrete ctfloor curb sbiwall2_3 sidewalk slfloor1 slfloor2 slwall1 wall01_6 wall01_8 \
         wall01_9 wall04",
    ),
    (Asphalt, "asphalt"),
    (Marble, "sbiwall1_1 slfloor3"),
    (Tile, "csfloor sllabfloor slwhiteboard"),
    (
        Wood,
        "csdoor door2 door3 pier1 sbifloor1 sbistagefloor slcrate slfacade1_1 slfacade1_4 \
         slfacadedoor windowshutters windowtrim1_1 wooddeck",
    ),
    (
        PolishedWood,
        "cscolumn cstrim cswall1 sbifloor2 slfiller slhardwoodfloor sltrim slwall2_1",
    ),
    (
        Metal,
        "corrugatedmetal crane diamondplate dockdoor fire_escape magdelena pier29 ship sldoor \
         slfilecab slfusepanel sllabcabinets sllabdrawers sllightswitch sllocker slpipe2 \
         slsecurityswitch tallfence tenabrae_sign undergroundsign",
    ),
    (Steel, "slduct slflexcable slfreezer slsteel slvault"),
    (Gold, "sbdoor sbidoor sbitrim stdoor"),
    (Rust, "ibeam rust slpipe1"),
    (
        Glass,
        "cswindowfacade ctstainedglass glass sbticketbooth slprotonscreen window",
    ),
    (Water, "water"),
    (Blood, "blood"),
    // The sand of the tombs.
    (
        Earth,
        "stfloor1_2 stfloor1_3 stfloor1_4 stfloor1_5 stfloor3_2 stfloor3_3 stfloor3_5 stfloor4",
    ),
    (Cloth, "sbiblackcurtains sbicurtain sbirope sbiwall1_2"),
    (Carpet, "sbicarpet slrug"),
    (
        Paper,
        "cspainting posters sbcheesypainting slantiquemap slpainting tenebrae_poster",
    ),
    (
        Glow,
        "ctneon exit_sign sbmarquee sllight1 sllight2 tenabrae_sign1 tenebrae_sign2",
    ),
];

const NEW_YORK: Names = &[
    // Dirt that lies over another surface.
    (
        Plain,
        "dcldevnullwriting dclgnrcsoot dclpewmarks swwaterstain",
    ),
    (
        Stone,
        "cfarch cfceiling cfcolumn cffloor cftrim cfwall2 swwall3 swwall4 swwall5_1 utfbilogo \
         uttrim utwall1 utwall2 wall01 wall02",
    ),
    (
        Brick,
        "ghwall utnmpaintedsign wall04 wall06 wall07 wall08 wall09",
    ),
    (
        Plaster,
        "dnwall nmceiling nmcolumn nmwall opcolumn opfiller opwall orceiling",
    ),
    (
        Concrete,
        "ghcolumn gwwall1 offloor ofwall sidewalk swfloor1 swwall1 swwall5_2 utcurb utwall5 wall05",
    ),
    (Asphalt, "asphalt utasphalt utstripes"),
    (Marble, "aofloor aotrim aowall utwall4"),
    (Tile, "ghfloor nmfloor nmtrim swwall1_8 swwall2"),
    (
        Wood,
        "aodoor door1 door2 gwceiling nmdoorinside utsign10 utsign11 utsign7 utsign8 utsign9 \
         utsignnewmoon1_1",
    ),
    (
        PolishedWood,
        "bsceiling bscrest bsfiller bswall ophardwoodfloor wall03",
    ),
    (
        Metal,
        "door3 door4 ghsign1_1 gwdoor gwrack gwwall2 gwwall3 manhole ofdiamondplate offiller \
         ofgrate ofwarningstripe steelplate swduct swfloor2 swgrate swibeam swpipe swsubwaycar \
         swswitches utclockface utorsisign warehousesiding window_bars",
    ),
    (Steel, "chain_link gwrollers"),
    (Gold, "bselevatordoor opelevatordoor optrim utbarclayfront"),
    (
        Rust,
        "ofbelt ofdoor ofibeam ofrust steelplate3 swpipe1 utsign1_1 utsign1_2",
    ),
    (
        Glass,
        "nmwindowinside utglass utshopwindow utstorefront utwindow window1",
    ),
    (Blood, "dclblood"),
    // Slime on the floors of the cathedral of flesh, silt in the sewers, also where a few bricks or a grating show.
    (Earth, "cffloor4 swwall3_1_ swwall3_5 swwall3_6 swwall3_7"),
    (Foliage, "swgiantmushroom"),
    (Cloth, "awning"),
    (Carpet, "aorug bslobbycarpet dncarpet"),
    (Leather, "gwblackflaps"),
    (
        Flesh,
        "cffloor3_2 cffloor3_3 cffloor3_4 cffloor4_2 cffloor4_3 cffloor4_4 cffloor5 cfribs \
         cfrosette cftrim1 cftrim7",
    ),
    (Bone, "cfwall3 cfwall4"),
    (
        Paper,
        "dnposter ghtarget nmcds utmovieposter utsign4 utsign5 utsign6",
    ),
    (
        Glow,
        "ghneoncredit ghsign1_2 ghsign2 ghstoresign oflava oflight swlight utlights utneoncafe \
         utsign1_3 utsign1_4 utsign1_5 utsign2 utsignnewmoon1_2 xmaslights",
    ),
];

/// People and beasts. Their textures are named after them: `…face` and `…head`, `…hair`, and `…combo` for the body,
/// which mostly shows clothes. Only those are listed that the words do not tell.
const PEOPLE: Names = &[
    (Plain, "astralprojectionspirit darkhunter wraithcombo"),
    (Stone, "gargoyle golem gothstatue nqstatue"),
    // The bronze riders.
    (Metal, "statuehorse statueprince"),
    (
        Steel,
        "armor1 blackknight chainmailda chris_plate_combo2 christof_plate christofupgrade \
         erikchaincombo erikplatecombo gauntletsda heavygcombo_chain heavygmail \
         heavygupgrade4combo helmet knightstjohnface knightstjohnmail platearmorpickup \
         praguesoldier1 rudolfguardface rudolfguardmail samueldaplatecombo suitarmor tk \
         throwingknifemd vgcombo wilhemcombo_chain wilhemcombo_plate wilhemhelmet wilhemnahelmet \
         wilheminacombo_chain wilheminacombo_plate1",
    ),
    (Gold, "rudolfcombo"),
    (Foliage, "greenman"),
    (
        Cloth,
        "anezkanightgown barkeep_vienna christof_ civ03merchant civ04merchant cloakofshadows \
         fredvarney loncivumbrella lonmugger1 samueldacombo serenacombo_ tremereupgrade \
         ventruejacketcombo",
    ),
    (
        Leather,
        "alligatorcombo blackgloves cobra giantcobra heavygcombo_1c heavygcombo_leather leather \
         viper wilhemcombo_leather wilheminacombo_leather zuluwing",
    ),
    // Heads named after the armour below them, and bodies that are mostly bare.
    (
        Skin,
        "anezkaevil_combo anezkamodcombo blackknightface brothelpatroncombo chrishead \
         chriswoundedcombo corpsecombo deadwerewolf erikhead gothgirl1combo heavyghead kazimodcombo \
         lucretiacombo nosferatu3 samuelhead serenahead setitecombo1 tetamodcombo \
         underprincehandcombo wilhemhead wilheminahead zilmodcombo zilmpcombo",
    ),
    (
        Hair,
        "batcombo boarhead catcombo crowcombo horsecombo ratcombo ratfeedcombo ratleadercombo \
         staghead werewolf wolf",
    ),
    (
        Flesh,
        "babyghoulspider cfcorpse cfhead demonhound elemental fleshcraftedtreasurechest \
         ghoulspider gibs guts handconrad heartshield hoppercombo lucretiaheart redhoppercombo \
         szlachta tzimisceheadcombo tzimitzecombo_b vozhd vukfloor werewolfinnermouth zulucombo",
    ),
    (
        Bone,
        "lamiaskull skeletoncombo skull2 vaclavcombo zombucombo",
    ),
    (Glow, "glowingiron"),
];

/// Things that lie, stand or are carried about, and the backdrops, which count as nothing.
const THINGS: Names = &[
    (
        Plain,
        "backdropsetite black bluesky bottomtowerlondon celphone chryslerbuilding citicorpbuilding \
         coke dflt empirestate fogline genericnyskyline highlevelday jerseycity libertyisland matte \
         moon networkcables notexture portal praguecastle range rockefellercenter stake_stake \
         starfield stars_ statueofliberty stvitus vysehrad windows worldtradecenter",
    ),
    (
        Stone,
        "blackstone cfcolumn cfgargoylelight cfstalagtite cinderblock crosstexture \
         heiroglyphics sandstone sarcophagusprague setitestatue setstatue smithystone stone \
         tenebraegargoyle tenebraesculpture3 tenebraesculpture4 unornarunestone vuksarcophagus \
         walktheabyss whettingwheel1",
    ),
    (Plaster, "holyrelicstatuette"),
    (
        Marble,
        "allesandrodesk arcanulum bookstand2 disciplinetomeb disciplinetomefigure endtablebarclay \
         onyxring statueprincebase",
    ),
    (Tile, "mug pitcher1 setitepottery vase washbowl"),
    (
        Wood,
        "arrow barrel baseballbat bed1 bellow boatnailedwood boatunnailedwood bucket cart coffin \
         compositebow crats creepytree crossbow curiosign easel firewood giovannidrugcrate \
         guillotine highbackchair mask mine_cart orderhermessign paintbrush palette pew1_trashed \
         pew2_trashed pillory pitchforkrod quarterstaff riflerack sarcophagusvienna sign1 sign2 \
         sign3 smallbroom smallchest smithy_sign smithybarrel smithytable spikedclubda splitwood \
         spoke stag_sign stake stoker2 tablebench torch torturetable treetrunk tremerelamp \
         washstand weaponscrate weaponsrackda weave whettingwheel2 woodbuckler workbench",
    ),
    (
        PolishedWood,
        "altar2 antiquechest bookstand1 boxes1 coffeetable execdesksl fancychest gfatherclock orsicube1b \
         pew1 pew2 vasebase",
    ),
    (
        Metal,
        "ammo anvil bloodanalysis bloodanaylsis bloodvat bouy buslondon cashregister cauldron celseparater \
         chandelier chestsuitcase chickenwire coatofarms compundbow devnullrack2 devnulltransmitter \
         dnblock dolorousnail drugsuitcase dumpster examinationtable fireextinguisher flamethrower \
         flashlight floodlight footlocker forklift garbagecan gascan generator genericcar grenade \
         gurney handtruck hangingcage hazmatdrum hydrant incinerator kettle labcart labsink lamp \
         lantern light m16 magnifyinglamp mailbox microscope militaryhelmet minigatlinggun monitor \
         motiondetector motorcyclehelmet newspaperrack nightvision noparking nouturn nyccab nypdcar \
         oillamp ottosvan oxygentank pallette_jack parkingmeter pc phonebooth pipes1 pipes4 pistol \
         policecar propanetank rifle riotshield rocketlauncher satchelchargeb scale shotgun \
         signholder2 skiffbarrel smithyhammer stakegun stanchion stoker stop streetlightny \
         swathelmet taser tenebraesculpture thermaldetector toolcart torturetable2 towerlondonkey \
         trafficsignal trailer uzi wallskull x_raytable",
    ),
    (
        Steel,
        "ainkurnsword ankhvault argentbaton braceletsilver dagger doubleaxe ecaterinavitae evilaxe \
         guillotine1 halberd hatchet1 holyrelicstardavid hook1 labsink1 locketstjude luthershackle \
         mace machette morodagger necklacesilver orsicube1a pointymace poleaxe quarterstaffb \
         revolvermagnum45 saw01 scythe shield shoppingcart1 shuriken silver sword trashcan \
         vnecklace warhammer",
    ),
    (
        Gold,
        "braceletgold brass churchbell gold holyreliccross jewelry monocleofclarity necklacegold \
         pocketwatch reliquarystjohn setcoffin setitecoffin sphinx stephansdomkey treasurechest \
         vaklavcrown walllampsbrothel",
    ),
    (
        Rust,
        "devnullrack1 hook oildrum pitchfork rack1 rack2 shoppingcart2 shovel",
    ),
    (
        Glass,
        "bloodpearl coffeetableglass diamond emerald flask greenfrogsign2 hbottles heal holywater \
         lampglass liquorbottle manapurple molotovcocktail1 orbofulain protonscreen ruby sapphire \
         stainedglasslamp sumnerspecs tremereamulet vitaeglass whiskybottle windchime winebottle",
    ),
    (
        Blood,
        "bloodpalette bloodpool bloodpouchda bloodvat1 evaterinavitae plasmabag vitaered",
    ),
    (Earth, "cappadociandirt coffeegrounds mud1_5"),
    (Foliage, "giantmushroom haybale pinetree treebranch"),
    (
        Cloth,
        "alexandrascarf altar1 ballisticvest bedanezka blanket canvas chair chest2_inside chest_inside \
         chestinside cobwebs darkfabric fatherleopoldscarf flag homelessbag lucretiawrap \
         magiccurtain molotovcocktail2 nomexsuit pillow rags rattymattress riflebag samhat \
         satchelcharge sheet sofadevnull sofasl1 tapestry tatteredcurtains whitesheet",
    ),
    (Carpet, "rolledcarpet"),
    (
        Leather,
        "allessandrochair devnullchair disciplinetomea examinationtable2 execchair fueltankscase \
         garbagebag goldbag handle hatchethandle interpolid neckguardmd nyccabtire sofaallesandro sofasb \
         stackedbooks strap tire trucktire",
    ),
    (Hair, "wolf4"),
    (Wax, "candle waxenpoetica"),
    (Bone, "beserkerfang bonekey femurtoomler siresfinger"),
    (
        Paper,
        "accesscodes ammobox bonds boxesstacked cardboard cash chart_ computerbox documents \
         etruisjournal filefolder flare garinoljournal globe invitationorsi journal mercuriojournal \
         openbook triwall vukudlakpainting",
    ),
    (
        Glow,
        "ctneon explosion flametest flashlight2_lit flashlightb glow greenfrogsign1 lightning \
         martyrsfire muzzleflash neon ricochet streetlight1 sun1 tenebraegargoyleneon \
         walktheabyss_fx x_raybox",
    ),
];

/// Words that tell the kind wherever they stand in a name. The first of them counts.
const WORDS: Names = &[
    (Glass, "stainedglass glass window"),
    (Water, "water"),
    (Blood, "blood"),
    (Snow, "snow"),
    (Glow, "neon flame glow"),
    (Brick, "brick"),
    (Cobble, "cobble"),
    (Marble, "marble"),
    (Tile, "tile mosaic"),
    (Plaster, "plaster mural"),
    (Concrete, "concrete sidewalk curb"),
    (Asphalt, "asphalt"),
    (Rust, "rust"),
    (Gold, "gold brass bronze"),
    (Steel, "steel sword armor chain plate mail"),
    (Metal, "metal iron pipe grate duct fence"),
    (Carpet, "carpet rug"),
    (
        Cloth,
        "curtain tapestry banner flag cloth robe cape dress coat",
    ),
    (Leather, "leather jacket"),
    (Wood, "chair"),
    (Hair, "hair"),
    (Bone, "teeth bone skull"),
    (Glass, "eye"),
    (Skin, "face head skin"),
    (Cloth, "combo"),
    (Flesh, "flesh corpse"),
    (Wax, "candle wax"),
    (Wood, "wood door plank crate barrel beam shutter shingle"),
    (Paper, "book poster paper map painting portrait"),
    (Foliage, "grass leaves leaf moss"),
    (Earth, "mud dirt ground sand"),
    (Stone, "stone rock statue"),
];

/// Things that hang flat on a wall, by the beginning of their names.
const HANGINGS: [&str; 5] = [
    "tapestry",
    "banner",
    "flag",
    "tatteredcurtain",
    "coatofarms",
];

/// Whether a thing hangs on a wall. A tapestry's rack stands on the floor.
pub(super) fn hangs_on_a_wall(name: &str) -> bool {
    let begins = |part: &str| {
        let head = name.get(..part.len());
        head.is_some_and(|h| h.eq_ignore_ascii_case(part))
    };
    HANGINGS.into_iter().any(begins) && !begins("tapestryrack")
}

/// The surface of a material that a level or a model calls by this name.
pub(super) fn of_material(name: &[u8], material: &Material) -> Surface {
    let kind = kind_of(&String::from_utf8_lossy(name), material.surface);
    Surface {
        glows: kind == Glow || shines(material),
        ..Surface::new(kind)
    }
}

/// The surface of a group of polygons in a level, given that of its material. Levels have no material for window
/// panes, display cases and a crystal ball. They take that of a wall and say in the flags of the group that one sees
/// through it. In the same way they make the water of a trough out of mud and that of a pool out of stone that
/// mirrors. Polished floors and table tops arrive solid with their reflection flag still set
/// (see `location::solid`). A material with an opacity of its own, like a cobweb, says itself what it is.
pub(super) fn of_group(surface: Surface, material: &Material, flags: u32) -> Surface {
    let props = &material.props;
    let own = material.multi || props.alpha || props.addblend || props.masked || props.fullylit;
    if !own && flags & (GROUP_TRANSPARENT | GROUP_REFLECTIVE) == GROUP_REFLECTIVE {
        let kind = match surface.kind {
            Plain | Stone | Concrete => Marble,
            Wood => PolishedWood,
            _ => surface.kind,
        };
        return Surface { kind, ..surface };
    }
    if own || flags & GROUP_TRANSPARENT == 0 || flags & GROUP_WALKABLE != 0 {
        return surface;
    }
    let kind = match surface.kind {
        Glass | Water | Blood | Ice => surface.kind,
        Earth => Water,
        _ if flags & GROUP_REFLECTIVE != 0 => Water,
        _ => Glass,
    };
    Surface { kind, ..surface }
}

/// Whether the game draws all of a material at full brightness or adds it to the picture. The water does so too, but
/// the light map follows as its last layer. A picture of the places that glow, as the windows of a house have, is a
/// pass of its own and marks the pixels where it is bright.
fn shines(material: &Material) -> bool {
    let props = &material.props;
    if !material.multi {
        return props.fullylit || props.addblend;
    }
    let layers = &material.layers[..material.layer_count];
    let bright = |mode: u8| matches!(MODE_NAMES[usize::from(mode)], "fullbright" | "full_add");
    layers.iter().any(|l| bright(l.mode))
        && !layers.iter().any(|l| l.source == LayerSource::Lightmap)
}

/// The kind for a name and the sound of steps (an index into [`SURFACES`]).
pub(super) fn kind_of(name: &str, sound: u8) -> SurfaceKind {
    let name = name.to_ascii_lowercase();
    let (folder, name) = parts(&name);
    by_table(folder, name)
        .or_else(|| by_word(name))
        .or_else(|| by_sound(sound))
        .unwrap_or(if folder.is_some() { Stone } else { Plain })
}

/// The folder of a material and its name. Copies of a material that are seen from both sides or at full brightness
/// are made of the same.
fn parts(name: &str) -> (Option<&str>, &str) {
    let mut path = name.rsplit(['\\', '/']);
    let last = path.next().unwrap_or_default();
    let name = last.trim_end_matches("_dbl").trim_end_matches("_full");
    (path.next(), name)
}

/// What the tables say. Models have no folder. Some borrow a material of a level, and its name ends in the city.
fn by_table(folder: Option<&str>, name: &str) -> Option<SurfaceKind> {
    let known = match folder {
        Some(folder) => by_beginning(city(folder), name),
        None => by_beginning(PEOPLE, name)
            .max(by_beginning(THINGS, name))
            .or_else(|| by_beginning(city(name.rsplit_once('_')?.1), name)),
    };
    known.map(|(_, kind)| kind)
}

/// The table for a folder or for the sign of a city at the end of a name.
fn city(name: &str) -> Names {
    match name {
        "general" => GENERAL,
        "prague" | "p" => PRAGUE,
        "vienna" | "v" => VIENNA,
        "london" | "l" => LONDON,
        "new_york" | "ny" => NEW_YORK,
        _ => &[],
    }
}

/// The longest beginning of the name in a table, with its length.
fn by_beginning(table: Names, name: &str) -> Option<(usize, SurfaceKind)> {
    table
        .iter()
        .flat_map(|(kind, names)| names.split_whitespace().map(|n| (n.len(), n, *kind)))
        .filter(|(_, beginning, _)| name.starts_with(beginning))
        .map(|(length, _, kind)| (length, kind))
        .max_by_key(|(length, _)| *length)
}

fn by_word(name: &str) -> Option<SurfaceKind> {
    WORDS
        .iter()
        .find(|(_, words)| words.split_whitespace().any(|w| name.contains(w)))
        .map(|(kind, _)| *kind)
}

/// Stone says nothing, because every material has it that does not name a sound. Wet and silent surfaces can be
/// of any kind.
fn by_sound(sound: u8) -> Option<SurfaceKind> {
    Some(match *SURFACES.get(usize::from(sound))? {
        "carpet" => Carpet,
        "dirt" => Earth,
        "metal" => Metal,
        "snow" => Snow,
        "street" => Asphalt,
        "wood" | "creaky" => Wood,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use vtm_formats::archive::Resource;
    use vtm_formats::nam::{ImageRef, Layer, LookupImages, MaterialCache, Props};
    use vtm_formats::text::read_lines;
    use vtm_formats::tga::{PixelFormat, TextureMode};
    use vtm_game::world::Install;

    /// What a material has that names no sound.
    const NO_SOUND: u8 = 5;

    fn sound(word: &str) -> u8 {
        SURFACES.iter().position(|s| *s == word).unwrap() as u8
    }

    /// What hangs on a wall opens with it. What stands before one doesn't.
    #[test]
    fn a_tapestry_hangs_and_its_rack_stands() {
        for name in [
            "Tapestry3",
            "tapestryorderofhermes",
            "FLAG_d",
            "banner_b",
            "tatteredcurtain",
            "coatofarms1",
        ] {
            assert!(hangs_on_a_wall(name), "{name}");
        }
        for name in [
            "tapestryrack",
            "TapestryRack2",
            "bed2a",
            "wallflag",
            "flat",
            "",
        ] {
            assert!(!hangs_on_a_wall(name), "{name}");
        }
    }

    #[test]
    fn names_tell_the_kind() {
        assert_eq!(SURFACES[usize::from(NO_SOUND)], "stone");
        for (name, kind) in [
            ("prague\\floor2_1_p", Cobble),
            ("prague\\brick4_p", Brick),
            ("Prague\\Wood5_P", Wood),
            ("london\\slhardwoodfloor_l", PolishedWood),
            ("london/cspainting01_l", Paper),
            ("new_york\\ofdiamondplate1_ny", Metal),
            ("new_york\\ofrustfiller1_1_ny", Rust),
            ("vienna\\hhfloor3_v", Marble),
            ("general\\sewerwater", Water),
            ("christof_cloth", Cloth),
            // The surcoat and the cape cover most of the leather and the chain below them.
            ("christof_leather", Cloth),
            ("wilhemcombo_leather", Leather),
            ("christof_plate", Steel),
            ("chrisheadcloth_2", Skin),
            ("hair3", Hair),
            ("teeth", Bone),
            ("werewolfcombo", Hair),
            ("candle2", Wax),
            ("winebottle1", Glass),
        ] {
            assert_eq!(kind_of(name, NO_SOUND), kind, "{name}");
        }
    }

    #[test]
    fn longest_beginning_wins() {
        // A street of the same family, once swept and once under snow.
        assert_eq!(kind_of("vienna\\erfloor1_1_v", NO_SOUND), Cobble);
        assert_eq!(kind_of("vienna\\erfloor1_11_v", NO_SOUND), Snow);
        assert_eq!(kind_of("prague\\floor4_2_p", NO_SOUND), Cobble);
        assert_eq!(kind_of("prague\\floor4_dirt_p", NO_SOUND), Earth);
        // The panels and the door of a house, and the stone eagle between them.
        assert_eq!(kind_of("london\\slfacade1_1_l", NO_SOUND), Wood);
        assert_eq!(kind_of("london\\slfacade1_2_l", NO_SOUND), Stone);
        assert_eq!(kind_of("london\\slfacadedoor_l", NO_SOUND), Wood);
        // A chart on the wall, and one drawn on the floor.
        assert_eq!(kind_of("prague\\tcchart1_p", NO_SOUND), Paper);
        assert_eq!(kind_of("prague\\tcchart3_p", NO_SOUND), Plain);
        // A chair is no hair and a suitcase for drugs no rug.
        assert_eq!(kind_of("highbackchair1", NO_SOUND), Wood);
        assert_eq!(kind_of("drugsuitcase", NO_SOUND), Metal);
    }

    #[test]
    fn copies_and_loans_keep_their_kind() {
        for name in [
            "christof_cloth",
            "lantern1",
            "treebranch4",
            "chrisheadcloth_2",
        ] {
            let kind = kind_of(name, NO_SOUND);
            for copy in ["_dbl", "_full", "_full_dbl"] {
                assert_eq!(
                    kind_of(&format!("{name}{copy}"), NO_SOUND),
                    kind,
                    "{name}{copy}"
                );
            }
        }
        // A model that borrows a floor of Prague and an arch of Vienna.
        assert_eq!(kind_of("floor2_1_p", NO_SOUND), Cobble);
        assert_eq!(kind_of("arch2_3_v", NO_SOUND), Stone);
    }

    #[test]
    fn unknown_names_fall_back() {
        assert_eq!(kind_of("prague\\my_marble_hall", NO_SOUND), Marble);
        assert_eq!(kind_of("prague\\zzz", sound("snow")), Snow);
        assert_eq!(kind_of("prague\\zzz", sound("creaky")), Wood);
        assert_eq!(kind_of("prague\\zzz", sound("wet")), Stone);
        assert_eq!(kind_of("prague\\zzz", u8::MAX), Stone);
        assert_eq!(kind_of("mymod\\zzz", NO_SOUND), Stone);
        assert_eq!(kind_of("zzz", NO_SOUND), Plain);
        assert_eq!(kind_of("", NO_SOUND), Plain);
    }

    #[test]
    fn bright_materials_glow() {
        let of = |name: &str, props: Props| {
            of_material(
                name.as_bytes(),
                &Material {
                    props,
                    surface: NO_SOUND,
                    ..Default::default()
                },
            )
        };
        assert_eq!(of("prague\\wood5_p", Props::default()), Surface::new(Wood));
        assert!(of("exit_sign_l", Props::default()).glows);
        for props in [
            Props {
                fullylit: true,
                ..Default::default()
            },
            Props {
                addblend: true,
                ..Default::default()
            },
        ] {
            let lit = of("lightcaged_lit", props);
            assert!(lit.glows && lit.kind == Metal);
        }
        // The glow picture of a door lights its window, not the door.
        let door = Material {
            glow: Some(ImageRef {
                name: b"jldoor1_3_glow".to_vec(),
                format: PixelFormat::Rgb565,
                nomip: false,
            }),
            ..Default::default()
        };
        assert!(!of_material(b"prague\\jldoor1_3_p", &door).glows);
        // A lantern has a single bright layer. The light map of the water makes it no lamp.
        let layer = |source, name: &str| Layer {
            source,
            mode: MODE_NAMES.iter().position(|m| *m == name).unwrap() as u8,
            ..Default::default()
        };
        let mut layers = Material {
            multi: true,
            layer_count: 1,
            ..Default::default()
        };
        layers.layers[0] = layer(LayerSource::None, "fullbright");
        assert!(of_material(b"lantern1", &layers).glows);
        layers.layers[1] = layer(LayerSource::Lightmap, "lightmap_mod");
        assert!(of_material(b"lantern1", &layers).glows);
        layers.layer_count = 2;
        assert!(!of_material(b"general\\mineswater", &layers).glows);
    }

    #[test]
    fn levels_make_glass_and_water_out_of_walls() {
        let of = |name: &str, props: Props, flags: u32| {
            let material = Material {
                props,
                surface: NO_SOUND,
                ..Default::default()
            };
            let surface = of_material(name.as_bytes(), &material);
            of_group(surface, &material, flags).kind
        };
        let plain = Props::default;
        // A crystal ball, the wall that lends it the material, and the door of a bookcase.
        assert_eq!(of("prague\\jbfiller_p", plain(), 0x2004), Glass);
        assert_eq!(of("prague\\jbfiller_p", plain(), 0x4), Stone);
        assert_eq!(of("vienna\\arch2_3_v", plain(), 0x300_2804), Glass);
        // The water in a trough, and that in the tub of a smithy, which mirrors.
        assert_eq!(of("prague\\floor4_1_p", plain(), 0x4000), Water);
        assert_eq!(of("vienna\\column03_3_v", plain(), 0xc000), Water);
        // Only the polished use of this stone in a level gains a sheen.
        let polished = super::super::location::solid(0xd000).0;
        assert_eq!(of("prague\\stfloor1_p", plain(), GROUP_WALKABLE), Stone);
        assert_eq!(of("prague\\stfloor1_p", plain(), polished), Marble);
        assert_eq!(of("vienna\\orfloor1_2_v", plain(), polished), Marble);
        let table = super::super::location::solid(0xc000).0;
        let wood = Surface {
            kind: Wood,
            ..Surface::default()
        };
        assert_eq!(
            of_group(wood, &Material::default(), table).kind,
            PolishedWood
        );
        let steel = Surface {
            kind: Steel,
            ..wood
        };
        assert_eq!(of_group(steel, &Material::default(), table), steel);
        let web = Props {
            alpha: true,
            ..Default::default()
        };
        assert_eq!(of("vienna\\cobwebs", web, 0x2000), Cloth);
        assert_eq!(of("prague\\stfloor1_p", web, polished), Stone);
    }

    #[test]
    fn tables_are_tidy() {
        for table in [
            GENERAL, PRAGUE, VIENNA, LONDON, NEW_YORK, PEOPLE, THINGS, WORDS,
        ] {
            let mut seen = BTreeSet::new();
            for name in table.iter().flat_map(|(_, names)| names.split_whitespace()) {
                assert_eq!(name, name.to_ascii_lowercase());
                assert!(seen.insert(name), "{name} is listed twice");
            }
        }
    }

    /// The area of a flat polygon.
    fn area(corners: &[[f32; 3]]) -> f32 {
        let edge =
            |i: usize| -> [f32; 3] { std::array::from_fn(|a| corners[i][a] - corners[0][a]) };
        let mut sum = [0.; 3];
        for k in 2..corners.len() {
            let (a, b) = (edge(k - 1), edge(k));
            for (i, s) in sum.iter_mut().enumerate() {
                let (j, l) = ((i + 1) % 3, (i + 2) % 3);
                *s += (a[j] * b[l] - a[l] * b[j]) * 0.5;
            }
        }
        sum.iter().map(|x| x * x).sum::<f32>().sqrt()
    }

    /// Prints what the levels and the models of the game are made of.
    #[test]
    #[ignore = "Read every level and model in VTM_DATA"]
    fn installed_materials() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let install = Install::open(std::path::Path::new(&data)).unwrap();
        let (fs, res) = (&install.fs, &install.res);
        // The area of every material in the levels. What a level makes see-through counts on its own.
        let mut on_levels: BTreeMap<(Vec<u8>, u32), f32> = BTreeMap::new();
        let files = res.list(fs, b"Levels", b"nil");
        for file in &files {
            let mut o = res.open_resource(fs, &Resource::Level(file)).unwrap();
            let bytes = super::super::read_all(&mut o.stream);
            let level = vtm_formats::world::nil::parse(&bytes).unwrap();
            for s in &level.sectors {
                let (mut face, mut corner) = (0, 0);
                for g in &s.groups {
                    let name = usize::try_from(g.material)
                        .ok()
                        .and_then(|i| level.materials.get(i))
                        .map_or_else(Vec::new, |n| n.to_ascii_lowercase());
                    let flags = if g.flags & GROUP_TRANSPARENT == 0 {
                        0
                    } else {
                        g.flags
                    };
                    let sum = on_levels.entry((name, flags)).or_default();
                    for _ in 0..g.surface_count {
                        let n = usize::from(s.surfaces[face].vertex_count);
                        let corners: Vec<_> = s.surface_vertices[corner..corner + n]
                            .iter()
                            .map(|v| s.vertices[usize::from(v.vertex)])
                            .collect();
                        *sum += area(&corners);
                        face += 1;
                        corner += n;
                    }
                }
            }
        }
        // The materials of the parts that move, which are doors for the most part. They come with the scenes.
        let mut on_parts: BTreeSet<Vec<u8>> = BTreeSet::new();
        for file in &res.list(fs, b"Scenes", b"nsd") {
            let mut o = res.open_resource(fs, &Resource::Scene(file)).unwrap();
            let bytes = super::super::read_all(&mut o.stream);
            let scene = vtm_formats::world::nsd::parse(&bytes).unwrap();
            for mesh in scene.things.iter().filter_map(|t| t.mesh.as_ref()) {
                on_parts.extend(mesh.textures.iter().map(|n| n.to_ascii_lowercase()));
            }
        }
        // The materials of every model.
        let mut on_models: BTreeMap<String, BTreeSet<Vec<u8>>> = BTreeMap::new();
        vtm_formats::model_census::for_each_member(res, |m| {
            if m.kind == "nod"
                && let Ok(p) = vtm_formats::nod::parse(&m.bytes)
            {
                let used = p.nod.groups.iter().filter_map(|g| {
                    let name = p.nod.materials.get(usize::try_from(g.material).ok()?)?;
                    Some(name.to_ascii_lowercase())
                });
                let path = m.path.to_ascii_lowercase();
                let stem = path.rsplit('/').next().unwrap().trim_end_matches(".nod");
                on_models.entry(stem.to_owned()).or_default().extend(used);
            }
        })
        .unwrap();

        let mut scripts = |script: &[u8]| -> Option<Vec<Vec<u8>>> {
            let mut o = res.open_resource(fs, &Resource::Material(script))?;
            Some(read_lines(&mut o.stream))
        };
        let mut images = LookupImages::new(fs, res, TextureMode::Bits16);
        let mut cache = MaterialCache::default();
        let mut surface = |name: &[u8], flags: u32| {
            cache
                .get_or_resolve(name, &mut scripts, &mut images)
                .map(|r| of_group(of_material(name, &r.material), &r.material, flags))
        };
        let mut sums = vec![(0_f32, Vec::new(), 0, 0); SurfaceKind::COUNT];
        let total: f32 = on_levels.values().sum();
        for ((name, flags), area) in &on_levels {
            let Some(s) = surface(name, *flags) else {
                continue;
            };
            let sum = &mut sums[usize::from(s.kind as u8)];
            sum.0 += area / total;
            sum.1
                .push((*area, String::from_utf8_lossy(name).into_owned()));
        }
        for name in &on_parts {
            if let Some(s) = surface(name, 0) {
                sums[usize::from(s.kind as u8)].2 += 1;
            }
        }
        for name in on_models.values().flatten().collect::<BTreeSet<_>>() {
            if let Some(s) = surface(name, 0) {
                sums[usize::from(s.kind as u8)].3 += 1;
            }
        }
        for (kind, (share, names, parts, models)) in SurfaceKind::all().zip(&mut sums) {
            names.sort_by(|a, b| b.0.total_cmp(&a.0));
            let largest: Vec<_> = names.iter().take(4).map(|(_, n)| n.as_str()).collect();
            println!(
                "{:14} {:5.2} % of the levels, {:3} materials there, {parts:3} on moving parts and {models:3} on \
                 models: {}",
                kind.name(),
                *share * 100.,
                names.len(),
                largest.join(", ")
            );
        }
        for who in [
            "christof",
            "christof_plate_f",
            "christofmod",
            "wilhem",
            "erik",
            "serena",
            "samuel",
            "pink",
            "lily",
            "anezka",
            "countorsi",
            "etrius",
            "lutherblack",
            "vukodlak",
            "werewolf",
        ] {
            let list: Vec<_> = on_models[who]
                .iter()
                .filter_map(|n| {
                    Some(format!(
                        "{} {}",
                        String::from_utf8_lossy(n),
                        surface(n, 0)?.kind.name()
                    ))
                })
                .collect();
            println!("{who}: {}", list.join(", "));
        }
        assert_eq!(files.len(), 112);
        let on_levels = on_levels.keys().map(|(name, _)| name);
        for name in on_levels.chain(&on_parts).filter(|n| !n.is_empty()) {
            let name = String::from_utf8_lossy(name);
            let (folder, stem) = parts(&name);
            assert!(
                by_table(folder, stem).is_some(),
                "Nobody has looked at {name}"
            );
        }
    }
}
