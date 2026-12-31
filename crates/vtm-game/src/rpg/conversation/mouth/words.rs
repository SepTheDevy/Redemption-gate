//! The words the letter-to-sound rules get wrong: the small irregular ones, the old forms the story likes and its
//! names. Each entry is the word and its sounds.

#[rustfmt::skip]
pub(super) const LISTED: &str = "\
a ax/the dh ax/to t uw/too t uw/two t uw/of ah v/off ao f/you y uw/your y ao r/you're y ao r/yours y ao r z/\
i ay/we w iy/me m iy/he h iy/she sh iy/be b iy/they dh ey/their dh eh r/there dh eh r/they're dh eh r/then dh eh n/\
than dh ae n/that dh ae t/this dh ih s/these dh iy z/those dh ow z/them dh eh m/though dh ow/thus dh ah s/\
is ih z/was w ax z/were w er/are aa r/am ae m/been b ih n/being b iy ih ng/has h ae z/had h ae d/have h ae v/\
having h ae v ih ng/do d uw/does d ah z/doesn't d ah z ax n t/don't d ow n t/won't w ow n t/done d ah n/did d ih d/\
doing d uw ih ng/go g ow/goes g ow z/gone g ao n/going g ow ih ng/gonna g ah n ax/gotta g aa t ax/wanna w aa n ax/\
said s eh d/says s eh z/say s ey/one w ah n/once w ah n s/ones w ah n z/none n ah n/some s ah m/come k ah m/\
comes k ah m z/coming k ah m ih ng/become b ih k ah m/becomes b ih k ah m z/what w ah t/who h uw/whom h uw m/\
whose h uw z/where w eh r/which w ih ch/why w ay/how h aw/when w eh n/would w uh d/could k uh d/should sh uh d/\
all ao l/any eh n iy/many m eh n iy/very v eh r iy/every eh v r iy/ever eh v er/never n eh v er/even iy v ax n/\
evening iy v n ih ng/only ow n l iy/other ah dh er/another ax n ah dh er/brother b r ah dh er/mother m ah dh er/\
others ah dh er z/father f aa dh er/water w ao t er/daughter d ao t er/again ax g eh n/against ax g eh n s t/\
through th r uw/throughout th r uw aw t/enough ih n ah f/thought th ao t/brought b r ao t/tough t ah f/\
people p iy p ax l/because b ih k ao z/'cause k ao z/before b ih f ao r/about ax b aw t/above ax b ah v/love l ah v/\
loved l ah v d/loves l ah v z/lovely l ah v l iy/beloved b ih l ah v ax d/give g ih v/given g ih v ax n/gives g ih v z/\
live l ih v/lives l ay v z/lived l ih v d/living l ih v ih ng/move m uw v/prove p r uw v/lose l uw z/loose l uw s/\
losing l uw z ih ng/whole h ow l/holy h ow l iy/who's h uw z/blood b l ah d/bloody b l ah d iy/flood f l ah d/\
good g uh d/god g aa d/gods g aa d z/dead d eh d/death d eh th/deaths d eh th s/head h eh d/heads h eh d z/\
dread d r eh d/heart h aa r t/hearts h aa r t s/heard h er d/hear h iy r/fear f iy r/fears f iy r z/near n iy r/\
dear d iy r/year y iy r/years y iy r z/tears t iy r z/tear t eh r/wear w eh r/bear b eh r/earth er th/learn l er n/\
search s er ch/early er l iy/great g r ey t/break b r ey k/steak s t ey k/heaven h eh v ax n/heavy h eh v iy/\
eye ay/eyes ay z/our aw er/ours aw er z/hour aw er/hours aw er z/four f ao r/fourth f ao r th/world w er l d/\
word w er d/words w er d z/work w er k/works w er k s/worse w er s/worst w er s t/worth w er th/worthy w er dh iy/\
worry w er iy/women w ih m ax n/woman w uh m ax n/child ch ay l d/children ch ih l d r ax n/childe ch ay l d/\
childer ch ih l d er/childhood ch ay l d h uh d/childish ch ay l d ih sh/mind m ay n d/kind k ay n d/find f ay n d/\
blind b l ay n d/behind b ih h ay n d/bind b ay n d/wind w ih n d/kindred k ih n d r ax d/humankind h y uw m ax n k ay n d/\
mankind m ae n k ay n d/most m ow s t/almost ao l m ow s t/post p ow s t/ghost g ow s t/host h ow s t/lost l ao s t/\
cost k ao s t/both b ow th/truth t r uw th/true t r uw/blue b l uw/truly t r uw l iy/full f uh l/pull p uh l/\
put p uh t/push p uh sh/bush b uh sh/business b ih z n ax s/busy b ih z iy/build b ih l d/built b ih l t/\
friend f r eh n d/friends f r eh n d z/fiend f iy n d/fiends f iy n d z/field f iy l d/field's f iy l d z/\
city s ih t iy/pity p ih t iy/pretty p r ih t iy/study s t ah d iy/body b aa d iy/bodies b aa d iy z/money m ah n iy/\
monk m ah ng k/monks m ah ng k s/month m ah n th/son s ah n/sons s ah n z/front f r ah n t/honor aa n er/\
honored aa n er d/honour aa n er/honest aa n ax s t/heir eh r/school s k uw l/fool f uw l/foot f uh t/book b uh k/\
look l uh k/looks l uh k s/door d ao r/doors d ao r z/poor p uh r/floor f l ao r/war w ao r/warm w ao r m/warn w ao r n/\
warrior w ao r y er/warriors w ao r y er z/ward w ao r d/reward r ih w ao r d/toward t ao r d/towards t ao r d z/\
swear s w eh r/sword s ao r d/swords s ao r d z/sure sh uh r/surely sh uh r l iy/sugar sh uh g er/pleasure p l eh zh er/\
treasure t r eh zh er/measure m eh zh er/please p l iy z/pleased p l iy z d/lead l iy d/leader l iy d er/\
leaders l iy d er z/leave l iy v/leaves l iy v z/leaving l iy v ih ng/read r iy d/ready r eh d iy/already ao l r eh d iy/\
instead ih n s t eh d/bread b r eh d/breath b r eh th/breathe b r iy dh/beast b iy s t/beasts b iy s t s/\
feast f iy s t/least l iy s t/east iy s t/ancient ey n sh ax n t/ancients ey n sh ax n t s/danger d ey n j er/\
dangerous d ey n j er ax s/stranger s t r ey n j er/strangers s t r ey n j er z/strange s t r ey n j/change ch ey n j/\
angel ey n j ax l/angels ey n j ax l z/anger ae ng g er/angry ae ng g r iy/hunger h ah ng g er/finger f ih ng g er/\
longer l ao ng g er/stronger s t r ao ng g er/younger y ah ng g er/young y ah ng/touch t ah ch/country k ah n t r iy/\
trouble t r ah b ax l/double d ah b ax l/couple k ah p ax l/cousin k ah z ax n/courage k er ih j/soul s ow l/\
souls s ow l z/shoulder sh ow l d er/own ow n/known n ow n/know n ow/knows n ow z/knowest n ow ax s t/knew n uw/\
knowledge n aa l ih j/now n aw/town t aw n/down d aw n/power p aw er/powers p aw er z/powerful p aw er f ax l/\
tower t aw er/towers t aw er z/flower f l aw er/coward k aw er d/crown k r aw n/brown b r aw n/allow ax l aw/\
allowed ax l aw d/bow b aw/vow v aw/vows v aw z/slow s l ow/show sh ow/shown sh ow n/shadow sh ae d ow/follow f aa l ow/\
law l ao/saw s ao/laugh l ae f/laughter l ae f t er/aunt ae n t/half h ae f/calm k aa m/palm p aa m/\
island ay l ax n d/castle k ae s ax l/listen l ih s ax n/hasten h ey s ax n/often ao f ax n/answer ae n s er/\
answers ae n s er z/iron ay er n/science s ay ax n s/ocean ow sh ax n/special s p eh sh ax l/social s ow sh ax l/\
minute m ih n ax t/moment m ow m ax n t/human h y uw m ax n/humans h y uw m ax n z/humanity h y uw m ae n ih t iy/\
image ih m ih j/magic m ae j ih k/orange ao r ax n j/machine m ax sh iy n/police p ax l iy s/service s er v ax s/\
justice j ah s t ax s/office ao f ax s/promise p r aa m ax s/practice p r ae k t ax s/evil iy v ax l/devil d eh v ax l/\
demon d iy m ax n/demons d iy m ax n z/reason r iy z ax n/season s iy z ax n/prison p r ih z ax n/poison p oy z ax n/\
lord l ao r d/lords l ao r d z/lady l ey d iy/ladies l ey d iy z/milord m ih l ao r d/milady m ih l ey d iy/\
mistress m ih s t r ax s/mister m ih s t er/mr m ih s t er/mrs m ih s ax z/st s ey n t/dr d aa k t er/sir s er/\
sire s ay er/sires s ay er z/squire s k w ay er/fire f ay er/hire h ay er/desire d ih z ay er/entire eh n t ay er/\
empire eh m p ay er/admire ae d m ay er/tired t ay er d/vampire v ae m p ay er/vampires v ae m p ay er z/\
vampiric v ae m p ih r ih k/undead ah n d eh d/unlife ah n l ay f/unliving ah n l ih v ih ng/immortal ih m ao r t ax l/\
mortal m ao r t ax l/mortals m ao r t ax l z/soldier s ow l j er/captain k ae p t ax n/prince p r ih n s/\
queen k w iy n/duke d uw k/king k ih ng/saint s ey n t/saints s ey n t s/christian k r ih s ch ax n/\
christ k r ay s t/church ch er ch/monastery m aa n ax s t eh r iy/convent k aa n v ax n t/abbey ae b iy/\
cathedral k ax th iy d r ax l/university y uw n ih v er s ih t iy/chantry ch ae n t r iy/stomach s t ah m ax k/\
hello h ax l ow/okay ow k ey/ok ow k ey/yeah y eh/hey h ey/hee h iy/ah aa/aah aa/ahh aa/aye ay/ay ay/oh ow/ooh uw/o ow/\
uh ah/um ah m/hmm h m/hm h m/mm m/shh sh/tsk t s k/ha h aa/hah h aa/nah n aa/huh h ah/eh eh/ugh ah g/humph h ah m f/\
argh aa r/arrr aa r/arr aa r/noooo n ow/nooo n ow/ow aw/ouch aw ch/bye b ay/hi h ay/ahem ax h eh m/wow w aw/\
thee dh iy/thou dh aw/thy dh ay/thine dh ay n/thyself dh ay s eh l f/hath h ae th/doth d ah th/dost d ah s t/\
didst d ih d s t/hast h ae s t/hadst h ae d s t/art aa r t/wilt w ih l t/wert w er t/shalt sh ae l t/canst k ae n s t/\
wouldst w uh d s t/couldst k uh d s t/shouldst sh uh d s t/mayst m ey s t/mayest m ey ax s t/must m ah s t/unto ah n t uw/\
into ih n t uw/onto aa n t uw/nay n ey/yea y ey/ye y iy/yer y er/ere eh r/anon ax n aa n/lo l ow/whence w eh n s/\
hither h ih dh er/thither th ih dh er/whither w ih dh er/mayhap m ey h ae p/prithee p r ih dh iy/nigh n ay/\
whomever h uw m eh v er/together t ax g eh dh er/whether w eh dh er/rather r ae dh er/neither n iy dh er/either iy dh er/\
further f er dh er/farther f aa r dh er/without w ih dh aw t/within w ih dh ih n/with w ih th/withal w ih dh ao l/\
\
yes y eh s/survive s er v ay v/survived s er v ay v d/survives s er v ay v z/taken t ey k ax n/\
mistaken m ih s t ey k ax n/data d ey t ax/defile d ih f ay l/defiled d ih f ay l d/\
defilement d ih f ay l m ax n t/alike ax l ay k/control k ax n t r ow l/innocent ih n ax s ax n t/\
innocents ih n ax s ax n t s/innocence ih n ax s ax n s/journey j er n iy/journal j er n ax l/\
spirit s p ih r ih t/spirits s p ih r ih t s/close k l ow s/domain d ow m ey n/crusader k r uw s ey d er/\
excellent eh k s ax l ax n t/wound w uw n d/wounds w uw n d z/wounded w uw n d ax d/relic r eh l ih k/\
relics r eh l ih k s/reliquary r eh l ax k w eh r iy/alexandra ae l ax g z ae n d r ax/prevent p r ih v eh n t/\
present p r eh z ax n t/prepare p r ih p eh r/prepared p r ih p eh r d/today t ax d ey/tomorrow t ax m aa r ow/\
private p r ay v ax t/visit v ih z ih t/direct d ax r eh k t/arrival ax r ay v ax l/progeny p r aa j ax n iy/\
fragment f r ae g m ax n t/obey ow b ey/prey p r ey/fashion f ae sh ax n/caravan k eh r ax v ae n/\
silence s ay l ax n s/liberate l ih b er ey t/hotel h ow t eh l/generation j eh n er ey sh ax n/\
travel t r ae v ax l/finest f ay n ax s t/ireland ay er l ax n d/monster m aa n s t er/monsters m aa n s t er z/\
bond b aa n d/ear iy r/ears iy r z/solace s aa l ax s/forgotten f er g aa t ax n/forsaken f er s ey k ax n/\
bade b ae d/pitiable p ih t iy ax b ax l/brothel b r aa th ax l/dealt d eh l t/intrigued ih n t r iy g d/\
chamber ch ey m b er/chambers ch ey m b er z/antechamber ae n t iy ch ey m b er/ahead ax h eh d/\
interest ih n t r ax s t/interesting ih n t r ax s t ih ng/dungeon d ah n j ax n/breast b r eh s t/\
bloodsucker b l ah d s ah k er/bloodsuckers b l ah d s ah k er z/advice ae d v ay s/straight s t r ey t/\
everywhere eh v r iy w eh r/nowhere n ow w eh r/anywhere eh n iy w eh r/finish f ih n ih sh/teeth t iy th/\
items ay t ax m z/juice j uw s/suicide s uw ih s ay d/wife w ay f/sometimes s ah m t ay m z/undo ah n d uw/\
pursue p er s uw/pursues p er s uw z/explain ih k s p l ey n/court k ao r t/\
shed sh eh d/food f uw d/mood m uw d/brood b r uw d/pulls p uh l z/nothing n ah th ih ng/something s ah m th ih ng/anything eh n iy th ih ng/everything eh v r iy th ih ng/\
someone s ah m w ah n/anyone eh n iy w ah n/everyone eh v r iy w ah n/somewhere s ah m w eh r/therefore dh eh r f ao r/\
himself h ih m s eh l f/yourself y ao r s eh l f/myself m ay s eh l f/itself ih t s eh l f/ourselves aw er s eh l v z/\
themselves dh eh m s eh l v z/here h iy r/we're w iy r/aren't aa r n t/ain't ey n t/can't k ae n t/isn't ih z ax n t/\
i'm ay m/i've ay v/i'll ay l/i'd ay d/let's l eh t s/it's ih t s/'tis t ih z/'twas t w ax z/'twere t w er/'em ax m/\
ol' ow l/ma'am m ae m/o'clock ax k l aa k/o'er ao r/ne'er n eh r/e'er eh r/till t ih l/until ax n t ih l/\
perhaps p er h ae p s/maybe m ey b iy/although ao l dh ow/always ao l w ey z/also ao l s ow/away ax w ey/\
alone ax l ow n/along ax l ao ng/alive ax l ay v/alas ax l ae s/ago ax g ow/across ax k r ao s/around ax r aw n d/\
among ax m ah ng/upon ax p aa n/apart ax p aa r t/afraid ax f r ey d/ashamed ax sh ey m d/aware ax w eh r/\
awaken ax w ey k ax n/awake ax w ey k/await ax w ey t/arise ax r ay z/arrive ax r ay v/attack ax t ae k/\
ally ae l ay/allies ae l ay z/alliance ax l ay ax n s/amulet ae m y ax l ax t/area eh r iy ax/idea ay d iy ax/\
real r iy l/really r iy l iy/create k r iy ey t/created k r iy ey t ax d/creature k r iy ch er/creatures k r iy ch er z/\
creator k r iy ey t er/theatre th iy ax t er/museum m y uw z iy ax m/diamond d ay m ax n d/violence v ay ax l ax n s/\
violent v ay ax l ax n t/quiet k w ay ax t/diet d ay ax t/lion l ay ax n/giant j ay ax n t/triumph t r ay ax m f/\
ritual r ih ch uw ax l/usual y uw zh uw ax l/actually ae k ch uw ax l iy/situation s ih ch uw ey sh ax n/\
century s eh n ch er iy/centuries s eh n ch er iy z/nature n ey ch er/future f y uw ch er/natural n ae ch r ax l/\
capture k ae p ch er/torture t ao r ch er/virtue v er ch uw/fortune f ao r ch ax n/statue s t ae ch uw/\
education eh j uw k ey sh ax n/computer k ax m p y uw t er/security s ih k y uh r ih t iy/purity p y uh r ih t iy/\
pure p y uh r/cure k y uh r/during d uh r ih ng/fury f y uh r iy/curious k y uh r iy ax s/use y uw z/used y uw z d/\
useful y uw s f ax l/useless y uw s l ax s/refuse r ih f y uw z/news n uw z/new n uw/few f y uw/crew k r uw/view v y uw/\
fight f ay t/night n ay t/tonight t ax n ay t/right r ay t/knight n ay t/knife n ay f/wise w ay z/wisdom w ih z d ax m/\
rise r ay z/wizard w ih z er d/children's ch ih l d r ax n z/ring r ih ng/king's k ih ng z/bring b r ih ng/\
beautiful b y uw t ax f ax l/beauty b y uw t iy/secret s iy k r ax t/secrets s iy k r ax t s/sacred s ey k r ax d/\
sacrifice s ae k r ax f ay s/salvation s ae l v ey sh ax n/salve s ae v/shall sh ae l/valor v ae l er/value v ae l y uw/\
valley v ae l iy/valiant v ae l y ax n t/balance b ae l ax n s/talent t ae l ax n t/malice m ae l ax s/palace p ae l ax s/\
alley ae l iy/challenge ch ae l ax n j/walk w ao k/talk t ao k/chalk ch ao k/false f ao l s/salt s ao l t/\
want w aa n t/wanted w aa n t ax d/wants w aa n t s/wander w aa n d er/watch w aa ch/wash w aa sh/swallow s w aa l ow/\
quarter k w ao r t er/quarrel k w ao r ax l/quality k w aa l ax t iy/quantity k w aa n t ax t iy/\
tongue t ah ng/league l iy g/plague p l ey g/vague v ey g/rogue r ow g/guard g aa r d/guards g aa r d z/guess g eh s/\
guest g eh s t/guide g ay d/guild g ih l d/guilt g ih l t/guilty g ih l t iy/disguise d ih s g ay z/\
gift g ih f t/gifts g ih f t s/girl g er l/get g eh t/gets g eh t s/getting g eh t ih ng/forget f er g eh t/\
target t aa r g ax t/begin b ih g ih n/together's t ax g eh dh er z/tiger t ay g er/eager iy g er/gear g iy r/geese g iy s/\
ghoul g uw l/ghouls g uw l z/clan k l ae n/clans k l ae n z/caine k ey n/caine's k ey n z/cain k ey n/abel ey b ax l/\
cainite k ey n ay t/cainites k ey n ay t s/vitae v iy t ay/coterie k ow t er iy/torpor t ao r p er/\
diablerie d iy aa b l er iy/elder eh l d er/methuselah m ax th uw z ax l ax/primogen p r ih m ax j ax n/\
seneschal s eh n ax sh ax l/justicar j ah s t ax k aa r/sheriff sh eh r ax f/masquerade m ae s k er ey d/\
antediluvian ae n t iy d ih l uw v iy ax n/antediluvians ae n t iy d ih l uw v iy ax n z/gehenna g ax h eh n ax/\
jyhad j ih h aa d/golconda g ao l k aa n d ax/humanitas h y uw m ae n ih t aa s/voivode v oy v ow d/\
voivode's v oy v ow d z/szlachta sh l aa h t ax/vozhd v ao zh d/vissicitude v ih s ih s ih t uw d/\
christof k r ih s t ao f/christof's k r ih s t ao f s/chris k r ih s/anezka aa n eh zh k ax/anezka's aa n eh zh k ax z/\
wilhem v ih l h eh l m/wilhem's v ih l h eh l m z/wilhelm v ih l h eh l m/ecaterina eh k aa t er iy n ax/\
ecaterina's eh k aa t er iy n ax z/vukodlak v uw k ow d l aa k/vukodlak's v uw k ow d l aa k s/luther l uw th er/\
josef y ow s eh f/erik eh r ih k/serena s er iy n ax/serena's s er iy n ax z/orsi ao r s iy/orsi's ao r s iy z/\
lily l ih l iy/lucretia l uw k r iy sh ax/lucretia's l uw k r iy sh ax z/lucinde l uw s ih n d/samuel s ae m y uw ax l/\
pink p ih ng k/unorna uw n ao r n ax/garinol g aa r ih n ao l/garinol's g aa r ih n ao l z/etrius eh t r iy ax s/\
ardan aa r d ax n/ardan's aa r d ax n z/virstania v er s t aa n iy ax/libussa l iy b uw s ax/libussa's l iy b uw s ax z/\
ahzra aa z r ax/ahzra's aa z r ax z/cosmas k aa z m ax s/cosmas' k aa z m ax s/geza g ey z ax/zil z ih l/teta t ey t ax/\
mercurio m er k y uh r iy ow/mercurio's m er k y uh r iy ow z/mendel m eh n d ax l/mirabilis m ih r aa b ih l ax s/\
mirabilis' m ih r aa b ih l ax s/alessandro aa l eh s aa n d r ow/allesandro aa l eh s aa n d r ow/\
giovanni j ow v aa n iy/leopold l iy ax p ow l d/dominic d aa m ax n ih k/melmoth m eh l m ax th/ragwick r ae g w ih k/\
thelonius th ax l ow n iy ax s/eglantine eh g l ax n t ay n/eglantin' eh g l ax n t ih n/michaela m ih k ey l ax/\
michaela's m ih k ey l ax z/blazej b l aa zh ey/rebecca r ax b eh k ax/uldolpho uw l d ow l f ow/udolpho uw d ow l f ow/\
tzimisce zh ih m iy s iy/brujah b r uw h aa/tremere t r ax m iy r/tremere's t r ax m iy r z/\
nosferatu n ao s f er aa t uw/ventrue v eh n t r uw/toreador t ao r iy ax d ao r/malkavian m ae l k ey v iy ax n/\
malkavians m ae l k ey v iy ax n z/malkav m ae l k ae v/lasombra l ax s ow m b r ax/lasombra's l ax s ow m b r ax z/\
gangrel g ae ng g r ax l/ravnos r ae v n ow s/assamite ae s ax m ay t/setite s eh t ay t/setites s eh t ay t s/\
cappadocian k ae p ax d ow sh ax n/cappadocians k ae p ax d ow sh ax n z/caitiff k ey t ih f/camarilla k ae m er ih l ax/\
sabbat s ax b aa t/promethian p r ax m iy th iy ax n/promethians p r ax m iy th iy ax n z/premysl p r eh m ih s ax l/\
premysls p r eh m ih s ax l z/schreck sh r eh k/pieterzoon p iy t er z uw n/hardestadt h aa r d ax s t ae t/\
temesvar t eh m ax sh v aa r/vysehrad v ih sh ax r aa d/petrin p eh t r ih n/prague p r aa g/prague's p r aa g z/\
vienna v iy eh n ax/london l ah n d ax n/york y ao r k/carthage k aa r th ih j/europe y uh r ax p/hungary h ah ng g er iy/\
bohemia b ow h iy m iy ax/haus h aw s/hexe h eh k s ax/ringstrasse r ih ng sh t r aa s ax/stephansdom sh t eh f aa n s d ow m/\
teutonic t uw t aa n ih k/arianna aa r iy aa n ax/orvus ao r v ax s/vaclav v aa t s l aa v/brandl b r aa n d ax l/\
zelios z eh l iy ow s/le l ax/comte k ao n t/de d ax/von f ao n/van v ae n/golem g ow l ax m/golem's g ow l ax m z/\
golems g ow l ax m z/regent r iy j ax n t/regent's r iy j ax n t s/monocle m aa n ax k ax l/conclave k aa n k l ey v/\
chicane sh ih k ey n/wheeze w iy z/juicebag j uw s b ae g/internet ih n t er n eh t/fbi eh f b iy ay/tv t iy v iy/\
cia s iy ay ey/lan l ae n/hacker h ae k er/null n ah l/dev d eh v/jews j uw z/jewish j uw ih sh/rabbi r ae b ay/\
hebrew h iy b r uw/abraham ey b r ax h ae m/adam ae d ax m/eve iy v/lilith l ih l ax th/seth s eh th/\
corpse k ao r p s/hearse h er s/pierce p iy r s/fierce f iy r s/weird w iy r d/seize s iy z/receive r ih s iy v/\
deceive d ih s iy v/height h ay t/eight ey t/weight w ey t/neighbor n ey b er/reign r ey n/foreign f ao r ax n/\
sovereign s aa v r ax n/ceiling s iy l ih ng/protein p r ow t iy n/villain v ih l ax n/mountain m aw n t ax n/\
mountains m aw n t ax n z/fountain f aw n t ax n/certain s er t ax n/curtain k er t ax n/bargain b aa r g ax n/\
against's ax g eh n s t/climb k l ay m/comb k ow m/tomb t uw m/womb w uw m/bomb b aa m/lamb l ae m/debt d eh t/\
doubt d aw t/subtle s ah t ax l/muscle m ah s ax l/scene s iy n/scent s eh n t/scepter s eh p t er/sceptre s eh p t er/\
autumn ao t ax m/column k aa l ax m/damn d ae m/damned d ae m d/hymn h ih m/solemn s aa l ax m/condemn k ax n d eh m/\
psychic s ay k ih k/chaos k ey aa s/chaotic k ey aa t ih k/character k eh r ax k t er/choir k w ay er/echo eh k ow/\
stomach's s t ah m ax k s/ache ey k/chorus k ao r ax s/scheme s k iy m/schemes s k iy m z/monarch m aa n aa r k/\
archbishop aa r ch b ih sh ax p/chief ch iy f/parchment p aa r ch m ax n t/chef sh eh f/champagne sh ae m p ey n/\
area's eh r iy ax z/panic p ae n ih k/havoc h ae v ax k/haven h ey v ax n/havens h ey v ax n z/raven r ey v ax n/\
paper p ey p er/table t ey b ax l/able ey b ax l/unable ah n ey b ax l/noble n ow b ax l/title t ay t ax l/\
idle ay d ax l/bible b ay b ax l/battle b ae t ax l/little l ih t ax l/people's p iy p ax l z/purpose p er p ax s/\
favor f ey v er/savor s ey v er/labor l ey b er/baby b ey b iy/crazy k r ey z iy/lazy l ey z iy/hatred h ey t r ax d/\
naked n ey k ax d/wicked w ih k ax d/wretched r eh ch ax d/cursed k er s t/blessed b l eh s ax d/sword's s ao r d z/\
fate f ey t/taste t ey s t/haste h ey s t/waste w ey s t/paste p ey s t/chaste ch ey s t/range r ey n j/\
have's h ae v z/shoe sh uw/shoes sh uw z/canoe k ax n uw/toe t ow/foe f ow/foes f ow z/woe w ow/heroes h iy r ow z/\
hero h iy r ow/zero z ih r ow/echoes eh k ow z/potato p ax t ey t ow/negro n iy g r ow/bosom b uh z ax m/wolf w uh l f/\
wolves w uh l v z/werewolf w eh r w uh l f/werewolves w eh r w uh l v z/butcher b uh ch er/pudding p uh d ih ng/\
bullet b uh l ax t/bury b eh r iy/buried b eh r iy d/buries b eh r iy z/burial b eh r iy ax l/guarantee g eh r ax n t iy/\
america ax m eh r ih k ax/american ax m eh r ih k ax n/england ih ng g l ax n d/english ih ng g l ih sh/\
language l ae ng g w ih j/languid l ae ng g w ax d/anguish ae ng g w ih sh/persuade p er s w ey d/suite s w iy t/\
view's v y uw z/review r ih v y uw/interview ih n t er v y uw/bouquet b uw k ey/buffet b ax f ey/ballet b ae l ey/\
d'oeuvres d er v z/hors ao r/rendezvous r aa n d ey v uw/coup k uw/debut d ey b y uw/genre zh aa n r ax/\
heroin h eh r ow ax n/heroine h eh r ow ax n/medicine m eh d ax s ax n/engine eh n j ax n/examine ih g z ae m ax n/\
imagine ih m ae j ax n/determine d ih t er m ax n/famine f ae m ax n/genuine j eh n y uw ax n/marine m er iy n/\
opposite aa p ax z ax t/infinite ih n f ax n ax t/favorite f ey v r ax t/exquisite eh k s k w ih z ax t/\
infidel ih n f ih d eh l/infidels ih n f ih d eh l z/blasphemy b l ae s f ax m iy/enemy eh n ax m iy/\
enemies eh n ax m iy z/family f ae m l iy/company k ah m p ax n iy/memory m eh m er iy/mystery m ih s t er iy/\
misery m ih z er iy/treachery t r eh ch er iy/history h ih s t er iy/victory v ih k t er iy/factory f ae k t er iy/\
territory t eh r ih t ao r iy/different d ih f r ax n t/general j eh n r ax l/several s eh v r ax l/\
government g ah v er m ax n t/wednesday w eh n z d ey/february f eh b y uw eh r iy/chocolate ch aa k l ax t/\
clothes k l ow z/months m ah n th s/twelfth t w eh l f th/health h eh l th/wealth w eh l th/stealth s t eh l th/\
weapon w eh p ax n/weapons w eh p ax n z/pleasant p l eh z ax n t/peasant p eh z ax n t/weather w eh dh er/\
leather l eh dh er/feather f eh dh er/meadow m eh d ow/jealous j eh l ax s/zealous z eh l ax s/zealot z eh l ax t/\
threat th r eh t/sweat s w eh t/meant m eh n t/dreamt d r eh m t/cleanse k l eh n z/deaf d eh f/realm r eh l m/\
realms r eh l m z/idiot ih d iy ax t/period p ih r iy ax d/material m ax t ih r iy ax l/serious s ih r iy ax s/\
mysterious m ih s t ih r iy ax s/glorious g l ao r iy ax s/experience ih k s p ih r iy ax n s/obedience ow b iy d iy ax n s/\
audience ao d iy ax n s/patience p ey sh ax n s/patient p ey sh ax n t/conscience k aa n sh ax n s/precious p r eh sh ax s/\
suspicious s ax s p ih sh ax s/delicious d ih l ih sh ax s/vicious v ih sh ax s/gracious g r ey sh ax s/spacious s p ey sh ax s/\
religious r ih l ih j ax s/religion r ih l ih j ax n/legion l iy j ax n/region r iy j ax n/courageous k er ey j ax s/\
righteous r ay ch ax s/righteousness r ay ch ax s n ax s/question k w eh s ch ax n/questions k w eh s ch ax n z/\
suggest s ax j eh s t/exact ih g z ae k t/exactly ih g z ae k l iy/exist ih g z ih s t/example ih g z ae m p ax l/\
exalted ih g z ao l t ax d/exile eh g z ay l/anxious ae ng k sh ax s/luxury l ah k sh er iy/lucky l ah k iy/\
unique y uw n iy k/unite y uw n ay t/united y uw n ay t ax d/unity y uw n ih t iy/union y uw n y ax n/unison y uw n ih s ax n/\
universe y uw n ih v er s/uninvited ah n ih n v ay t ax d/unimportant ah n ih m p ao r t ax n t/";
