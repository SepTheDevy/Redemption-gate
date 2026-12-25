//! What the mouse does. Kept beside the key table, which prints both.
pub(super) const GESTURES: &[(&str, &str, &str)] = &[
    (
        "World",
        "Left-click ground",
        "Walk there. Hold the button to keep walking while exploring.",
    ),
    (
        "Party",
        "Click a portrait",
        "Control that character while exploring.",
    ),
    (
        "Party",
        "Click the chain",
        "Hold position. On the leader, scout alone.",
    ),
    (
        "Party",
        "Click the pause mark",
        "Link the character to the party again.",
    ),
    (
        "Party",
        "Regroup",
        "Bring all waiting allies back to the leader.",
    ),
    (
        "World",
        "Left-click an enemy",
        "Attack with the chosen move, else the weapon in hand.",
    ),
    (
        "World",
        "Right-click an enemy",
        "See attacks, hit chances, Examine and Ping.",
    ),
    (
        "World",
        "Right-click elsewhere",
        "Stop aiming, then stop walking.",
    ),
    (
        "World",
        "Ctrl + left-click",
        "Only attack. A click beside a foe does not walk.",
    ),
    (
        "World",
        "Alt + right-click",
        "Ping the floor or a target in the world or on the map.",
    ),
    (
        "World",
        "Shift + left-click",
        "Only walk there, even if a foe or a chest is in that place.",
    ),
    (
        "Camera",
        "Middle button drag",
        "Orbit the camera around its current focus.",
    ),
    ("Camera", "Scroll wheel", "Zoom in or out."),
    (
        "Combat",
        "Left-click a hotbar attack",
        "Choose an attack, then click a foe.",
    ),
    (
        "Powers",
        "Click a power, then a foe",
        "Powers on yourself work at once. Hold Alt for the roll.",
    ),
    (
        "Powers",
        "Click Potence",
        "Spend 1 blood for automatic Strength successes this round.",
    ),
    (
        "Powers",
        "Click Celerity before acting",
        "Trade 1 blood and 1 bonus die for a late physical action.",
    ),
    (
        "Powers",
        "Click Break free",
        "Spend 1 Willpower to remove a binding effect.",
    ),
    (
        "Powers",
        "Right-click Lure of Flames",
        "In Powers, cycle the flame ranks you have learned.",
    ),
    (
        "Powers",
        "Click Disciplines at a coffin",
        "Inspect the next rank and spend XP to learn it.",
    ),
    (
        "Targeting",
        "Click model or press 1-7",
        "Choose where to hit. Up and Down cycle body parts.",
    ),
    (
        "Targeting",
        "Wheel or Left / Right",
        "Turn the model. Amber marks worn armour.",
    ),
    (
        "Targeting",
        "G / Enter / Esc",
        "Aim through armour, confirm or back out without cost.",
    ),
    (
        "Combat",
        "Right-click a portrait",
        "Wait until a later combatant has acted, or see more actions.",
    ),
    (
        "Maneuvers",
        "Shift + left-click a card",
        "Choose a maneuver, then click a slot to assign it.",
    ),
    (
        "Maneuvers",
        "Right-click a slot",
        "Restore the original action for this slot.",
    ),
    (
        "Combine",
        "Arrows + Space",
        "Choose a move and add it. Backspace removes the last step.",
    ),
    (
        "Combine",
        "Page Up / Page Down",
        "Cycle weapon, brawl and ranged cards.",
    ),
    (
        "Combine",
        "Click a row or its arrows",
        "Cycle its target or move the step earlier or later.",
    ),
    (
        "Combine",
        "Press a slot key",
        "Save a target-free plan. Press again to reset that slot.",
    ),
    (
        "Maneuvers",
        "Hover a card + slot key",
        "Assign the maneuver to that shortcut.",
    ),
    (
        "Inventory",
        "Left-click an item",
        "Equip, remove or use it.",
    ),
    (
        "Inventory",
        "Drag an item",
        "Equip it in a matching slot or swap places in the bag.",
    ),
    (
        "Inventory",
        "Right-click or Ctrl + click",
        "Inspect, compare gear or assign a belt shortcut.",
    ),
    (
        "Inventory",
        "Shift + left-click a stack",
        "Split items between your bag and storage.",
    ),
    (
        "Inventory",
        "Wheel in quantity picker",
        "Adjust the number of items to transfer.",
    ),
    (
        "Inventory",
        "Wheel or drag a model",
        "Turn the model in Inventory or Examine.",
    ),
    (
        "Inventory",
        "Armoury",
        "Compare individual rolls, sockets and curses.",
    ),
    (
        "Armoury",
        "Compare, then Try",
        "Preview five rounds without changing gear or using a gem.",
    ),
    (
        "Armoury",
        "Select gear, then a gem",
        "Fit a compatible gem between encounters.",
    ),
    (
        "Armoury",
        "Click a fitted gem",
        "Return the gem to your pack.",
    ),
    (
        "Armoury",
        "Recut 5",
        "Preview a new cut before spending five loose copies.",
    ),
    (
        "Armoury",
        "Scrolls",
        "Choose a path and spend one blood to learn its first dot.",
    ),
    (
        "Map",
        "Left-click a marker",
        "Approach an enemy, pick up loot or use a passage.",
    ),
    (
        "Map",
        "Right-click an enemy",
        "Examine the creature and its combat statistics.",
    ),
    (
        "Maneuvers",
        "Click a card's diamond",
        "Pin or unpin it without spending an action.",
    ),
    ("Panels", "Wheel over controls or log", "Scroll the list."),
    (
        "Hotbar",
        "Click + or -",
        "Show two, three or four action rows.",
    ),
    (
        "Hotbar",
        "Click a tab",
        "Expand a category. Click it again for the combined view.",
    ),
    (
        "Hotbar",
        "Drag a red divider",
        "Change group widths while unlocked in All.",
    ),
    (
        "Hotbar",
        "Drag an unlocked action",
        "Reorder a section or move a skill to an empty middle slot.",
    ),
    (
        "Hotbar",
        "Shift + click an unlocked action",
        "Pin a move to the middle bar or unpin it.",
    ),
    (
        "Hotbar",
        "Click the + in the middle",
        "Pick moves, powers and defenses without spending a turn.",
    ),
    (
        "Hotbar",
        "Click an unlocked empty middle slot",
        "Put a new or already pinned move in that exact square.",
    ),
    (
        "Hotbar",
        "Right-click an unlocked pin",
        "Remove that shortcut from the middle bar.",
    ),
    (
        "Hotbar",
        "Wheel over a category",
        "Page through commands without zooming the camera.",
    ),
    (
        "Hotbar",
        "Ctrl + wheel over the bar",
        "Enlarge or shrink the icons and tabs.",
    ),
    (
        "Hotbar",
        "Shift + wheel over the bar",
        "Show two, three or four action rows.",
    ),
    (
        "Hotbar",
        "Click the diagonal arrow",
        "Cycle the three button sizes.",
    ),
    (
        "Combat",
        "Hover the incoming attack",
        "See who is acting, the dice and what a hit can do.",
    ),
    (
        "Combat",
        "Click a move in Combine",
        "Add an optional step. Use arrows to reorder.",
    ),
    (
        "Combat log",
        "Drag the upper left handle",
        "Change the size of the recent rolls window.",
    ),
    (
        "Map",
        "Wheel over the minimap",
        "Zoom the map without moving the camera.",
    ),
    (
        "Prague",
        "Enter on the title screen",
        "Continue a save or begin the story in Prague.",
    ),
    (
        "Prague",
        "Space or Enter in a scene",
        "Advance the film, camera shot or spoken line.",
    ),
    (
        "Prague",
        "Esc during a conversation",
        "Skip to the next choice or the end of the scene.",
    ),
    (
        "Prague",
        "Click a reply or press its number",
        "Choose Christof's answer.",
    ),
    (
        "Prague",
        "Click a name on the city map",
        "Walk to a person, the sword or an exit.",
    ),
    (
        "Prague",
        "Click Buy or Sell",
        "Trade the amount shown. Esc leaves the shop.",
    ),
];
