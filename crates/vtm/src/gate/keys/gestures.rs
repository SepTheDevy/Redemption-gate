//! What the mouse does. Kept beside the key table, which prints both.
pub(super) const GESTURES: &[(&str, &str, &str)] = &[
    (
        "World",
        "Click the ground",
        "Walk there. Hold the button to keep walking while exploring.",
    ),
    (
        "World",
        "Click a door or a chest",
        "Walk there and use it. A person talks to you.",
    ),
    (
        "World",
        "Right-click the ground",
        "Put an attack away, or stop walking.",
    ),
    (
        "World",
        "Right-click a thing",
        "See everything you can do with it.",
    ),
    (
        "World",
        "Shift + click the ground",
        "Only walk, even if a foe or a chest is in that place.",
    ),
    (
        "World",
        "Alt + right-click a place",
        "Ping it for a moment, in the world or on the map.",
    ),
    (
        "Fight",
        "Click a foe",
        "Walk into reach and strike with the weapon in hand.",
    ),
    (
        "Fight",
        "Right-click a foe",
        "See your attacks with their chances, called shots and Examine.",
    ),
    (
        "Fight",
        "Click a move, then a foe",
        "Make that attack. Right-click puts it away at no cost.",
    ),
    (
        "Fight",
        "Ctrl + click a person",
        "Attack, even if they mean you no harm.",
    ),
    (
        "Fight",
        "Click a body part",
        "In the box for called shots, strike that part at once.",
    ),
    (
        "Fight",
        "Click an answer",
        "When a foe attacks, defend that way or take the blow.",
    ),
    (
        "Fight",
        "Click a weapon",
        "Attack with it. If it is not in hand yet, take it in hand.",
    ),
    (
        "Fight",
        "Click the shield",
        "When a foe attacks: ask you, defend by itself or never defend.",
    ),
    (
        "Fight",
        "Right-click the shield",
        "Open Defenses and set a habit for each kind of attack.",
    ),
    (
        "Powers",
        "Click a power, then a foe",
        "Powers on yourself work at once. Hold Alt for the roll.",
    ),
    (
        "Powers",
        "Right-click a power",
        "Use it, choose its level or put it on the bar.",
    ),
    (
        "Powers",
        "Drag a power to the bar",
        "Put it on the place where you let go.",
    ),
    (
        "Combine",
        "Click Combine",
        "In your turn, choose up to four moves by clicking foes.",
    ),
    (
        "Combine",
        "Click a step in the box",
        "Take this move out again.",
    ),
    (
        "Combine",
        "Right-click while choosing",
        "Take the last move back.",
    ),
    (
        "Combine",
        "Click + on a card",
        "In Moves, add this move to the row.",
    ),
    (
        "Combine",
        "Drag a step",
        "In Moves, change the order of the row.",
    ),
    (
        "Hotbar",
        "Click a place",
        "Use what lies there. Its key does the same.",
    ),
    (
        "Hotbar",
        "Right-click a place",
        "See other ways to use it, move it, take it off or change its key.",
    ),
    (
        "Hotbar",
        "Drag a move",
        "Put it on another place, or off the bar. Unlock the bar first.",
    ),
    (
        "Hotbar",
        "Click the chosen tab again",
        "Go back to the tab All.",
    ),
    (
        "Hotbar",
        "Click a cost sign",
        "Show only what has this cost. Click again to show everything.",
    ),
    (
        "Hotbar",
        "Wheel over the bar",
        "In the tab All, show more of the part under the pointer.",
    ),
    (
        "Hotbar",
        "Shift + wheel on the bar",
        "Show more or fewer rows.",
    ),
    (
        "Turn order",
        "Click a picture",
        "Look at that fighter. With an attack ready, strike them.",
    ),
    (
        "Turn order",
        "Shift + click a picture",
        "Wait with your turn until after them.",
    ),
    (
        "Turn order",
        "Wheel over the pictures",
        "See who comes earlier or later.",
    ),
    (
        "Party",
        "Click a portrait",
        "Lead that person while exploring.",
    ),
    (
        "Party",
        "Double-click a portrait",
        "Move the camera to that person.",
    ),
    (
        "Party",
        "Right-click a portrait",
        "Choose a formation, give orders or open the Bag.",
    ),
    (
        "Party",
        "Ctrl + drag on open ground",
        "Select who walks together. Group brings everyone back.",
    ),
    (
        "Party",
        "Click the chain",
        "Let that person wait or follow. On the leader, scout alone.",
    ),
    (
        "Party",
        "Drag a portrait away",
        "That person leaves the group. Drag it back to join again.",
    ),
    (
        "Windows",
        "Drag a title",
        "Move the window. It stays there.",
    ),
    (
        "Windows",
        "Drag a corner",
        "Make the window larger or smaller.",
    ),
    (
        "Windows",
        "Arrows, then Enter",
        "Go to anything in the front window and use it.",
    ),
    (
        "Windows",
        "Click a trait",
        "In Character, mark its next dot. Learn pays for it.",
    ),
    (
        "Windows",
        "Right-click a screen part",
        "Hide it. Settings, Interface brings it back.",
    ),
    ("Items", "Double-click an item", "Equip, use or unequip it."),
    (
        "Items",
        "Right-click an item",
        "Compare, split, give, drop, examine and more.",
    ),
    (
        "Items",
        "Drag an item",
        "Equip it, give it to a portrait, store it or drop it.",
    ),
    (
        "Items",
        "Shift + drag a stack",
        "Choose how many to move. The wheel changes the number.",
    ),
    (
        "Items",
        "Ctrl + click an item",
        "Select several. Shift + click selects all between two.",
    ),
    (
        "Items",
        "Click a worn place",
        "See what you have that fits there.",
    ),
    (
        "Items",
        "Click a socket",
        "When you examine a piece, set a gem in or take it out.",
    ),
    (
        "Items",
        "Click an item in a chest",
        "Take it. Space takes everything.",
    ),
    (
        "Trade",
        "Click your item",
        "Sell a small part of the stack. Shift + click sells all of it.",
    ),
    (
        "Trade",
        "Click goods",
        "Buy them. Shift + click asks how many.",
    ),
    (
        "Storage",
        "Double-click your item",
        "Put it in the Storage. You can take it out at the haven.",
    ),
    ("Map", "Click the small map", "Open the map."),
    (
        "Map",
        "Double-click a place",
        "Walk there. In a fight, only see the way.",
    ),
    (
        "Map",
        "Right-click a place",
        "Walk there, set your own mark or ping it.",
    ),
    (
        "Map",
        "Wheel over the map",
        "Zoom in or out at the pointer.",
    ),
    (
        "Journal",
        "Click the goal line",
        "Open the Journal. Go there walks to the goal.",
    ),
    (
        "Journal",
        "Double-click a goal",
        "See it on the map, once you have seen its place.",
    ),
    (
        "Talk",
        "Click an answer",
        "Choose it. A click on the scene goes on to the next line.",
    ),
    ("Saves", "Double-click a save", "Load it."),
    (
        "Saves",
        "Right-click a save",
        "Load it, save over it, rename or delete it.",
    ),
    (
        "Settings",
        "Right-click a setting",
        "Go back to the start value.",
    ),
    (
        "Camera",
        "Hold the wheel and drag",
        "Turn and tilt the camera.",
    ),
    ("Camera", "Turn the wheel", "Zoom in or out."),
];
