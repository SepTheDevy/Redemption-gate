Interface scripts for Redemption Gate

  vtm silver-mines DATA --verify --ui-script FILE

A script plays the interface in the offscreen run. The pointer and the keys go
through the device queue, as they do in a real window. Pictures and report.txt
land in target/ui-script/NAME/ below the current folder. The last line says
"ui-script: ok" or "ui-script: N failed", and then the program ends with 1.

One command per line. // begins a remark. A mistake in the file is found
before the game loads and is named with its line. A failed line lets go of
everything it held, and the script goes on with the next line. A game that
closes before the last line counts as failed.

With --sound-trace the output also names every sound with the frame it began
in, and the whole mix is saved as target/mines-mix.wav. sounds.ui says which
sounds belong to its steps.

Starting point (any of these begins a new run on a fresh private profile)
  title | mine | training | camp | chapter N
  prague ROOM [later]   a room of the first act, "later" with the mines free
  before CUE             the place and the moment of the story where that
                         conversation begins by itself, such as EtriusFirst
  save FILE              a copy of this file goes into the private profile
  company NAME, NAME     who travels along
  xp N                   that much experience to spend, or a little more
                         (more than about 50 cannot be saved)
  seed N                 fixes loot and dice, 1234 without this line
  new-screen             plays on the new main screen, as the option
                         --new-screen does for every script and for the game.
                         There a box has the name of the command it gives.
                         Once is enough for the whole file
  settings FOLDER        the settings and keys in this folder go along, as copies
  step MS                length of a frame, 20 without this line
N is the number of a place, such as 6 for the University. A wrong number lists
all of them. A chapter starts without the road before it. Some of its people
and doors can therefore differ from a real journey, and the game refuses to
save there. For saving and loading use "mine" without company, or "save FILE".

Picture
  size WxH               size of the real picture. The logical size follows
                         from it, as in the game
  shapes                 repeats the rest of the file in the five shapes, each
                         from the same starting point
  shot NAME              saves a picture
  film NAME | film end   records every frame between the two lines as NAME.mp4.
                         Needs ffmpeg. With --sound-trace the report says where
                         in the mix the film begins
  scene NAME             plays a conversation of this room by its name in
                         prague/dialogue.rs, such as "scene MeetLuther";
                         "scene Document 102" opens a page by its number
  regions                writes the names and boxes of everything clickable
  life                   writes where everything stands that the original scripts
                         keep moving by itself: patrols, rats, belts, bats
  crowd N                opens a window for tests with N things on each side

Hands
  move T | click T | double T | right T        add ctrl, shift or alt at the end
  press [left|right|middle] [T] | release [left|right|middle] [T]
  drag A -> B | marquee A -> B                 marquee moves in finer steps
  down CHORD | up CHORD                        a key that stays down
  key CHORD | hold CHORD MS | type "TEXT"      ctrl+A, shift+TAB, ESC, F6
  wheel N [T]
  random N SEED          N careless clicks, drags, keys and wheel turns. Nothing
                         may be lost, hang on the pointer or leave the game,
                         and at the end ESC has to close everything. Buttons
                         that quit, load or reset are left alone

Targets
  Item(Arrow)            the action behind a box, as "regions" writes it.
                         Slot(* takes any rest. #2 takes the second copy.
                         Without a number the visible copy counts
  spot Cell(Storage,3)   a place of the new windows by its name in the code:
                         Worn(Christof,Main), Menu(0,2), Close(Party).
                         A star at the end takes any rest here too
  at 640,360             logical pixels
  foe 1 | foe near | hero | hero Wilhem
  thing chest            the nearest one with this in its name or kind. The
                         error for a wrong name lists all of them
  ground 3.5,-2          metres from the leader along the two map axes
  ground free 4          any open spot about 4 m away
  map -1890,695,-348     a point of the level in the numbers of the log

Questions
  wait MS | until CONDITION MS | expect CONDITION
  panel NAME             selected count N         fight on|off
  phase NAME             Explore Player Enemy Ally React Resolve Defeat
  turn of NAME|player|foe
  bag ITEM N [PERSON]    worn ITEM [PERSON]
  hit ACTION             scene on|off
  note contains "..."    hit count ACTION N
  menu contains "..."    count ACTION N           hp NAME < N   (boxes left)
  aim contains "..."
  text "..." visible     region ACTION [not] exists
  spot NAME              can be reached with the pointer
  position NAME moved|still                       since the last gesture
  action NAME ready|blocked
"not" in front turns a condition around. A misspelled ACTION or panel behind
"not", or with a count of 0, passes unseen, so copy names from "regions".
Numbers take =, !=, <, <=, > and >=.
"text" knows the strings the game holds (note, log, tooltips, buttons of the
bar). It does not read the drawn letters.
"aim contains" knows what a press at the pointer would do, with its chance and
the reason when it is not possible.

Time
  cost on | cost report NAME     computing time of the interface: the picture
                                 alone, and with check, upload and drawing
  response T | response key K    from the input to the first changed picture
                                 of the interface and the first change of the
                                 world, in frames and in ms

Help for tests
  stand 3 foe 1          puts the company 3 m from somebody
  skip scene             leaves a running scene with ESC
  blood 2                the blood pool of whoever is in control
  wounds 6 foe 1         the wounds somebody has already taken
  beast rage             the Beast breaks loose in whoever is in control:
                         hunger, rage or terror of the nearest foe's fire
