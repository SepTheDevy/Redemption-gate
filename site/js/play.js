// "Play a turn": one fight with the mod's dice rules. The rules live in rules.js, the films in fightview.js.
import { $, $$, el, svg, icon, word, clamp, wait, phone, short, length } from "./kit.js";
import { newFight, moves, aims, chain, play as act, foeTurn, answer, RULE_LINES, WOUND_NAMES } from "./rules.js";

const FOE = "Nosferatu";
const SHORT = {
  strike: "Strike", great: "Great blow", clinch: "Clinch", crush: "Crush", bite: "Bite", feed: "Feed", escape: "Break free", feint: "Diversion", riposte: "Riposte",
  parry: "Parry", dodge: "Dodge", block: "Block", potence: "Potence", mend: "Heal", force: "Force it", pain: "Ignore pain",
};
const KEYS = ["qwertyu", "zxcvbnm"];
// Where the seven body parts sit on the Nosferatu, and on which side their names go.
const PARTS = {
  head: [0.602, 0.2, "r"], eye: [0.572, 0.243, "l"], heart: [0.63, 0.318, "r"], body: [0.662, 0.4, "r"], arm: [0.574, 0.375, "l"], hand: [0.535, 0.452, "l"], leg: [0.647, 0.56, "r"],
};
// The films for moves that have none of their own, and the parts of the long clinch film.
const FILM = { "hero-feint": "hero-kick", "foe-strike-miss": "foe-strike-dodge" };
const CLINCH = { Clinch: { from: 0, to: 0.83, impact: 0.5 }, Crush: { from: 0.55, to: 0.86, impact: 0.7 }, "Bite to wound": { from: 0.83, to: 1.9, impact: 1.25 }, Feed: { from: 0.83, impact: 1.2 } };
const FREE = { from: 2.05, impact: 2.1 };
const HOLD = 0.83;
const COST = "The first loses one die and gains one difficulty, the second two of each, and so on.";
// The reasons of rules.js that speak of rules a visitor cannot know yet.
const PLAIN = {
  "A multiple action cannot reach difficulty 10.": "Too hard as a later move. Put it first, or take one out.",
  "Riposte requires a successful earlier defense.": "Put a defense before it. The riposte follows only when that defense works.",
  "Great blow forbids all defenses this turn.": "A great blow and a defense do not go together.",
  "An action has no dice left. Check wounds and action order.": "No dice are left for one more move.",
};
const plain = (reason) => PLAIN[reason] || reason;

const percent = (x) => `${Math.round(x * 100)}%`;
const levels = (x) => `${x.toFixed(1)} ${x.toFixed(1) === "1.0" ? "level" : "levels"}`;
const dice = (n) => `${n} ${n === 1 ? "die" : "dice"}`;

export default function play(app) {
  const page = $("#play"), table = $(".table", page), title = $("h2", table), { fight } = app;
  let state = null, mode = "busy", ask = null, plan = null, aiming = false, run = 0, hurried = false, here = false, shown = null, loop = 0, taught = new Set(), best = 0, moved = false, ended = 0, sized = 0, kept = [];

  // ---------------------------------------------------------------- the parts on the stone
  const round = el("span.round-count");
  const again = el("button.quiet-button", { onclick: () => begin(true), "data-tip": "Start a new fight" }, icon("again"), el("span", null, "New fight"));
  const tray = el("div.tray");
  const say = el("p.say", { "aria-live": "polite" }), teach = el("p.teach");
  const blood = el("span.drops"), will = el("span.drops.will");
  const pools = el("div.pools", null,
    el("div", { "data-tip": "Blood", "data-tip-more": "Heals wounds and wakes Potence. Drink from the enemy to get more." }, el("b", null, "Blood"), blood),
    el("div", { "data-tip": "Willpower", "data-tip-more": "Buys a sure success, or a round without pain." }, el("b", null, "Willpower"), will));
  const labels = [el("p"), el("p"), el("p")];
  const slots = [0, 1].map((row) => Array.from({ length: 7 }, (_, n) => slot(row, n)));
  const bar = el("div.moves", { role: "group", "aria-label": "Your moves" }, labels[0], slots[0].map((s) => s.node), labels[1], labels[2], slots[1].map((s) => s.node));
  table.replaceChildren(el("div.turn-line", null, title, round, again), tray, el("div.words", null, say, teach), pools, bar);

  // ---------------------------------------------------------------- the parts on the picture
  const plates = { hero: plate("hero", "Christof"), foe: plate("foe", FOE) };
  const target = el("button.target", { "aria-haspopup": "menu", onclick: quickBlow, oncontextmenu: openAt, onpointermove: follow, onpointerleave: () => (readout.hidden = true) });
  const spots = el("div.spots"), floats = el("div.floats", { "aria-hidden": "true" }), readout = el("div.tip.readout", { "aria-hidden": "true", hidden: true }), menu = el("div.menu", { role: "menu", hidden: true });
  const duel = el("div.duel");
  const arena = el("div.arena", { hidden: true }, target, spots, floats, readout, menu);
  page.after(arena);
  seat();
  let press = 0, held = false;
  target.addEventListener("pointerdown", (event) => {
    if (event.pointerType === "mouse") return;
    press = setTimeout(() => ((held = true), openMenu(event.clientX, event.clientY)), 430);
  });
  for (const end of ["pointerup", "pointercancel", "pointerleave"]) target.addEventListener(end, () => clearTimeout(press));
  // The finger that opened the menu still has to leave the glass. That is no choice yet.
  target.addEventListener("touchend", (event) => held && event.cancelable && event.preventDefault(), { passive: false });
  menu.addEventListener("click", (event) => held && ((held = false), event.preventDefault(), event.stopPropagation()), true);
  addEventListener("pointerdown", () => (held = false), true);
  addEventListener("pointerdown", (event) => {
    if (!menu.hidden && !menu.contains(event.target)) closeMenu();
    if (here && mode === "busy" && !event.target.closest("a, button, .bar, .top")) hurry();
  });

  function plate(who, name) {
    const gems = Array.from({ length: 7 }, () => el("i.gem")), wounds = el("span"), marks = el("span.marks");
    return { gems, wounds, marks, node: el(`div.plate.${who}`, null, el("div.plate-name", null, word(name)), el("div.life", { role: "img" }, gems), el("p", null, wounds, marks)) };
  }
  function slot(row, n) {
    const picture = el("span.pic"), name = el("b"), big = el("em"), key = el("kbd", { "aria-hidden": "true" }, KEYS[row][n].toUpperCase());
    const node = el("button.move", { onclick: () => press_(row, n) }, key, picture, name, big);
    return { node, picture, name, big, icon: "", spec: null };
  }
  function press_(row, n) {
    const { spec, node } = slots[row][n];
    if (!spec) return false;
    if (spec.off) {
      node.animate?.(app.quiet ? [] : [{ translate: "0" }, { translate: "-.2rem" }, { translate: ".2rem" }, { translate: "0" }], 160);
      if (mode !== "busy" && spec.more) tell(spec.more);
      return true;
    }
    spec.go();
    return true;
  }

  // ---------------------------------------------------------------- what can be done now
  function moveSpec(m, extra = {}) {
    const numbers = m.group === "attack"
      ? m.pool ? `${dice(m.pool)} against ${m.difficulty}. ${percent(m.chance)} to land, about ${levels(m.wound)}${m.kill >= 0.01 ? `, ${percent(m.kill)} to end the fight` : ""}.` : `Always lands, about ${levels(m.wound)}.`
      : m.group === "guard" ? `${dice(m.pool)} against ${m.difficulty}. ${percent(m.unhurt)} to stay unhurt.`
      : m.group === "contest" ? `${dice(m.pool)} against ${m.difficulty}. ${percent(m.chance)} to work.` : "";
    const cost = m.cost.blood ? "1 blood" : m.cost.will ? "1 Will" : "";
    return {
      id: m.id, icon: m.id, name: SHORT[m.id], tip: m.name, hint: m.hint, more: m.allowed ? numbers || `Costs ${m.cost.blood ? "one blood" : "one Willpower"}.` : plain(m.reason), off: !m.allowed,
      big: cost || (m.allowed ? percent(m.group === "guard" ? m.unhurt : m.pool || m.chance ? m.chance : 1) : ""), go: () => choose(m.id), ...extra,
    };
  }
  function answerSpec(o, extra = {}) {
    const both = o.id.includes("+");
    return {
      id: o.id, icon: o.id.split("+")[0], name: both ? o.name : o.id === "soak" ? "Take it" : SHORT[o.id], tip: both ? `${o.name}` : o.id === "soak" ? "Trust the coat" : `Full ${o.id}`,
      hint: both ? "Defend and hit back in the same turn, with fewer dice for each." : o.id === "soak" ? "Save your action. Stamina and armour take the blow, and you strike afterwards." : "All your dice go into this defense.",
      more: o.allowed ? `${dice(o.pool)} against ${o.difficulty}. ${percent(o.chance)} to stay unhurt.` : plain(o.reason), off: !o.allowed, big: o.allowed ? percent(o.chance) : "", lit: o.allowed, go: () => choose(o.id), ...extra,
    };
  }
  function specs() {
    const all = Object.fromEntries(moves(state).map((m) => [m.id, m])), one = (id, extra) => moveSpec(all[id], extra);
    const powers = ["potence", "mend", "force", "pain"].map((id) => one(id));
    if (mode === "ask") {
      const at = (id) => [...ask.options, ...ask.combined].find((o) => o.id === id);
      return {
        labels: ["Take the blow, or answer and strike back", "Meet the blow", "Blood and Willpower"],
        rows: [[answerSpec(at("soak"), { span: 1, wide: true }), ...["parry+strike", "dodge+strike", "block+strike"].map((id) => answerSpec(at(id), { span: 2, wide: true }))], [...["parry", "dodge", "block"].map((id) => answerSpec(at(id), { wide: id === "block" })), ...powers]],
      };
    }
    const guards = ["parry", "dodge", "block"].map((id) => one(id, { wide: id === "block" }));
    if (plan) {
      const add = (id, extra) => {
        const base = one(id === "riposte" ? "strike" : id), next = plan.length && plan.length < 4 ? chain(state, [...plan, id]) : null, step = next?.steps.at(-1);
        const why = plan.length > 3 ? "Four moves are the most." : next ? plain(next.reason) : id === "riposte" ? PLAIN["Riposte requires a successful earlier defense."] : base.off ? base.more : "";
        return { ...base, id, icon: id, name: SHORT[id], tip: `Add ${SHORT[id].toLowerCase()}`, hint: "", more: why || (step ? `${dice(step.pool)} against ${step.difficulty} in this place.` : COST), off: Boolean(why), big: "", go: () => (plan.push(id), refresh()), ...extra };
      };
      const line = plan.length > 1 ? chain(state, plan) : null;
      return {
        labels: ["Pick two to four moves", "Defend", "Blood and Willpower"],
        rows: [[add("strike", { span: 2, wide: true }), add("great"), add("riposte"),
          { id: "clear", icon: "out", name: "Cancel", tip: "Cancel", hint: "Back to single moves.", more: "", big: "", go: cancel },
          { id: "go", icon: "chain", name: "Do it", tip: "Do it", hint: "", more: line ? plain(line.reason) || "Every move in one turn." : "Pick at least two moves.", span: 2, wide: true, off: !line?.allowed, big: line?.allowed ? percent(line.total.anyHit) : "", lit: Boolean(line?.allowed), go: () => choose([...plan]) }],
        [...["parry", "dodge", "block"].map((id) => add(id, { wide: id === "block" })), ...powers.map((p) => ({ ...p, off: true, more: "Finish your plan first." }))]],
      };
    }
    if (state.grip !== null)
      return {
        labels: ["You hold it", "Defend", "Blood and Willpower"],
        rows: [[one("bite", { span: 2, wide: true, lit: all.bite.allowed }), one("feed", { span: 2, wide: true, lit: all.feed.allowed }), one("crush", { span: 2, wide: true }), one("escape", { wide: true })], [...guards, ...powers]],
      };
    return {
      labels: ["Attack", "Defend", "Blood and Willpower"],
      rows: [[one("strike", { span: 2, wide: true, main: true }), one("great"), one("clinch"), one("feint"),
        { id: "aim", icon: "aim", name: "Aim", tip: "Aim at a part", hint: "Head, eye, heart, arm, hand or leg. Smaller parts are harder to hit and hurt more.", more: "", big: "", off: !all.strike.allowed, on: aiming, go: () => (phone() ? openMenu(innerWidth / 2, length("--top") + 20, true) : ((aiming = !aiming), refresh())) },
        { id: "combine", icon: "chain", name: "Combine", tip: "Combine moves", hint: "Two to four moves in one turn.", more: COST, big: "", wide: true, off: !all.strike.allowed, go: () => ((plan = []), (aiming = false), (kept = [tray.dataset.show, ...tray.childNodes]), refresh()) }],
      [...guards, ...powers]],
    };
  }

  function cancel() {
    keep(() => {
      plan = null;
      fill(...kept);
      refresh();
    });
  }
  const inside = () => table.contains(document.activeElement) || arena.contains(document.activeElement);
  /** When a change takes away the button that has the focus, the first move gets it. */
  function keep(change) {
    const was = inside();
    change();
    if (was && !(inside() && document.activeElement.checkVisibility())) (slots.flat().find((s) => s.spec && !s.spec.off) || slots[0][0]).node.focus({ preventScroll: true });
  }

  /** Bring every button up to date. The buttons stay the same ones, so the hand never loses its place. */
  const refresh = () => state && keep(update);
  function update() {
    const over = mode === "over", busy = mode === "busy";
    const now = specs();
    labels.forEach((label, n) => label.textContent !== now.labels[n] && (label.textContent = now.labels[n]));
    slots.forEach((row, r) => row.forEach((s, n) => {
      const spec = now.rows[r][n];
      s.node.hidden = !spec;
      if (!spec) return void (s.spec = null);
      const off = spec.off || busy || over;
      s.spec = { ...spec, off };
      if (s.icon !== spec.icon) s.picture.replaceChildren(icon((s.icon = spec.icon)));
      if (s.name.textContent !== spec.name) s.name.textContent = spec.name;
      s.big.textContent = spec.big || "";
      s.node.style.setProperty("--span", spec.span || 1);
      s.node.classList.toggle("wide-phone", Boolean(spec.wide));
      s.node.classList.toggle("main", Boolean(spec.main));
      s.node.classList.toggle("lit", Boolean(spec.lit) && !off);
      s.node.classList.toggle("no", Boolean(spec.off));
      s.node.setAttribute("aria-disabled", off);
      if (spec.on !== undefined) s.node.setAttribute("aria-pressed", spec.on);
      else s.node.removeAttribute("aria-pressed");
      s.node.dataset.tip = spec.tip;
      s.node.dataset.tipMore = [spec.hint, spec.more].filter(Boolean).join(" ");
      s.node.setAttribute("aria-description", s.node.dataset.tipMore);
    }));
    bar.classList.toggle("busy", busy || over);
    head(over ? (state.winner === "hero" ? "You won the fight" : "You fell") : (busy ? state.turn === "hero" && !ask : mode === "hero") ? "Your turn" : "Their turn");
    round.textContent = `Round ${state.round}`;
    arena.dataset.mode = bar.dataset.mode = mode;
    target.setAttribute("aria-disabled", mode !== "hero" || Boolean(plan));
    const strike = blow();
    target.setAttribute("aria-label", mode === "hero" ? `${FOE}: ${strike.name}, ${percent(strike.chance ?? 1)}. Open the menu for every move.` : FOE);
    drawSpots();
    if (plan) drawPlan();
    readout.hidden = true;
  }
  let headed = "";
  function head(text) {
    if (headed === text) return;
    headed = text;
    const next = word(text);
    title.replaceChildren(next);
    if (!app.quiet) next.animate([{ opacity: 0, translate: "-.8rem 0" }, { opacity: 1, translate: "0 0" }], { duration: 200, easing: "ease-out" });
  }
  /** The line below the dice. `more` stands elsewhere in the picture already and is only read out. */
  function tell(text, more) {
    say.replaceChildren(text.replace(/(?:the )?Nosferatu/gi, `the ${FOE}`).replace(/(^|[.!] )the /g, "$1The "), more ? el("span.hidden", null, ` ${more}`) : "");
  }
  function lesson(when) {
    const line = RULE_LINES.find((r) => when.includes(r.when) && !taught.has(r.text));
    if (!line) return;
    taught.add(line.text);
    teach.textContent = line.text;
  }

  // ---------------------------------------------------------------- life, blood and marks
  function read() {
    const { hero, foe } = state;
    return { hero: { wounds: hero.wounds, blood: hero.blood, will: hero.willpower }, foe: { wounds: foe.wounds } };
  }
  function draw() {
    for (const who of ["hero", "foe"]) {
      const p = plates[who], lost = Math.min(7, shown[who].wounds);
      p.gems.forEach((gem, n) => {
        const out = n >= 7 - lost;
        if (out && !gem.classList.contains("out") && !app.quiet) gem.animate([{ scale: 2.1, filter: "brightness(2.4)" }, { scale: 1, filter: "none" }], { duration: 420, easing: "ease-out" });
        gem.classList.toggle("out", out);
      });
      p.wounds.textContent = WOUND_NAMES[lost];
      p.gems[0].parentElement.setAttribute("aria-label", `${7 - lost} of 7 levels left`);
      p.marks.replaceChildren(...marks(who).map(([text, tip]) => el("i", { title: tip }, text)));
    }
    pips(blood, shown.hero.blood, state.hero.maxBlood);
    pips(will, shown.hero.will, state.hero.maxWillpower);
  }
  function pips(box, left, most) {
    if (box.children.length !== most) box.replaceChildren(...Array.from({ length: most }, () => el("i")));
    [...box.children].forEach((pip, n) => pip.classList.toggle("out", n >= left));
    box.setAttribute("aria-label", `${left} of ${most}`);
    box.setAttribute("role", "img");
  }
  function marks(who) {
    const f = state[who], now = state.round, out = [];
    if (who === "hero") {
      if (state.grip !== null) out.push(["holding", "Christof has the enemy by the throat"]);
      if (f.activePotence) out.push(["Potence", "One Strength die is a sure success"]);
      if (state.flags.force) out.push(["sure success", "The next action has one success already"]);
      if (f.ignorePain) out.push(["no pain", "Wounds cost no dice this round"]);
    } else {
      if (state.grip !== null) out.push(["held", "It cannot defend"]);
      if (f.dazed >= now) out.push(["dazed", "It loses a turn"]);
      if (f.distracted >= now) out.push(["distracted", "It defends at two more difficulty"]);
      if (f.guard) out.push(["on guard", "It waits for your blow"]);
      if (f.eyeWound > 0) out.push(["blinded", "Two more difficulty on everything"]);
      if (f.armWound > 0) out.push(["arm wound", "Two more difficulty on attacks and blocks"]);
      if (f.legWound > 0) out.push(["leg wound", "Two more difficulty on dodges"]);
    }
    if (f.stumble) out.push(["off balance", "One die fewer on the next attack"]);
    return out.slice(0, 3);
  }

  // ---------------------------------------------------------------- the dice
  const FACE = "M20 1 37 14v16L20 43 3 30V14Z", KITE = "M20 1 33 26 20 34 7 26Z", EDGES = "M7 26 3 30M33 26l4 4M20 34v9";
  function die(value, sure) {
    const number = el("b", null, sure ? "+" : String(value === 10 ? "10" : value));
    return { value, number, node: el("span.die", null, svg("svg", { viewBox: "0 0 40 44", "aria-hidden": "true" }, svg("path", { class: "d", d: FACE }), svg("path", { class: "k", d: KITE }), svg("path", { class: "e", d: EDGES })), number) };
  }
  const NOUN = { damage: ["damage", "damage"], soak: ["stopped", "stopped"] };
  async function throwDice(r, late) {
    const owner = r.who === "hero" ? "Christof" : FOE, need = r.kind === "contest" ? 6 : r.difficulty;
    const sum = el("output"), box = el("div.dice"), row = el(`div.throw.${r.who}`, null, el("p", null, el("b", null, `${owner}: ${r.label}`), el("span", null, `${dice(r.dice.length - r.bonus + r.sure)}, ${need} or more`)), box, sum);
    tray.append(row);
    tray.scrollTop = tray.scrollHeight;
    const all = [...Array.from({ length: r.sure }, () => die(10, true)), ...r.dice.map((value) => die(value))];
    all.forEach((d, n) => (d.sure = n < r.sure));
    const extra = all.length - r.bonus, fast = () => hurried || app.quiet;
    const land = (d) => {
      d.number.textContent = d.sure ? "+" : d.value;
      d.node.classList.remove("rolling");
      d.node.classList.add(d.sure || d.value >= need ? "win" : d.value === 1 ? "one" : "miss");
      if (d.value === 10 && r.bonus && !d.sure) d.node.classList.add("ten");
    };
    const toss = (list, start) => Promise.all(list.map(async (d, n) => {
      box.append(d.node);
      if (fast()) return land(d);
      d.node.classList.add("rolling");
      const time = 330 + n * 38 + Math.random() * 90;
      d.node.animate([{ transform: `translate(${-3 - n * 0.4}rem, ${-1.4 - (n % 3) * 0.5}rem) rotate(${-420 - n * 40}deg) scale(.6)`, opacity: 0 }, { opacity: 1, offset: 0.25 }, { transform: "translate(0, .12rem) rotate(18deg) scale(1.08)", offset: 0.82 }, { transform: "none" }], { duration: time, delay: start, easing: "cubic-bezier(.2,.7,.35,1)", fill: "backwards" });
      const spin = setInterval(() => (d.number.textContent = 1 + Math.floor(Math.random() * 10)), 55);
      const goal = performance.now() + start + time * 0.86;
      while (performance.now() < goal && !hurried) await wait(24);
      clearInterval(spin);
      land(d);
    }));
    await toss(all.slice(0, extra), late);
    if (r.bonus) await toss(all.slice(extra), 60);
    if (!fast()) await wait(90);
    const [one, many] = NOUN[r.kind] || ["success", "successes"];
    sum.append(el("b", null, String(r.successes)), ` ${r.botch ? "botch" : r.successes === 1 ? one : many}`);
    if (r.botch) sum.classList.add("botch");
    if (!fast()) sum.animate([{ scale: 1.5, opacity: 0 }, { scale: 1, opacity: 1 }], { duration: 190, easing: "ease-out" });
    if (r.who === "hero" && r.kind !== "soak") best = Math.max(best, r.successes);
  }
  const roll = (rolls) => Promise.all(rolls.map((r, n) => throwDice(r, n * 110)));

  // ---------------------------------------------------------------- showing what happened
  /** The stone answers only while the fight is on the page. */
  const fx = () => (here ? app.stage : null);
  const pause = (ms) => wait(hurried ? Math.min(ms, 60) : ms);
  function hurry() {
    if (hurried || mode !== "busy") return;
    hurried = true;
    fight.hurry(true);
  }
  function split(events) {
    const beats = [];
    let beat = null;
    const open = () => beats.push((beat = { rolls: [], after: [], texts: [], clip: null, hurts: [], round: null, over: null }));
    for (const event of events) {
      const opens = event.type === "round" || event.type === "over" || (event.type === "clip" && beat?.clip) || (event.type === "roll" && (event.kind === "attack" || (event.kind === "contest" && event.who === "hero")) && beat && (beat.clip || beat.texts.length || beat.after.length || beat.rolls.length));
      if (!beat || opens) open();
      if (event.type === "roll") (["damage", "soak"].includes(event.kind) ? beat.after : beat.rolls).push(event);
      else if (event.type === "clip") beat.clip = event.name;
      else if (event.type === "hurt") beat.hurts.push(event);
      else if (event.type === "text") beat.texts.push(event.text);
      else if (event.type === "round") beat.round = event;
      else if (event.type === "over") beat.over = event;
      else (beat.extra ||= []).push(event);
    }
    return beats;
  }
  async function show(events) {
    const mine = run, wasHeld = arena.dataset.held === "yes";
    for (const beat of split(events)) {
      await one(beat, mine);
      if (mine !== run) return false;
    }
    if (wasHeld && state.grip === null && state.turn !== "over" && arena.dataset.held === "yes") await fight.play("hero-feed", () => {}, FREE);
    if (mine !== run) return false;
    shown = read();
    draw();
    return true;
  }
  async function one(beat, mine) {
    if (beat.round && beat.round.round > 1) {
      round.textContent = `Round ${beat.round.round}`;
      if (!app.quiet) round.animate([{ scale: 1.35, color: "#ffc274" }, { scale: 1 }], 380);
    }
    if (beat.rolls.length || beat.after.length) fill("dice");
    if (beat.rolls.length) {
      if (phone()) page.scrollTo({ top: 0, behavior: app.quiet ? "auto" : "smooth" });
      const attack = beat.rolls[0];
      lesson([...(attack.botch ? ["botch"] : []), ...(attack.target && attack.target !== "body" ? ["aim"] : []), "roll", "difficulty"]);
      await roll(beat.rolls);
      await pause(160);
    }
    if (mine !== run) return;
    let rolled = null;
    const attack = beat.rolls.find((r) => r.kind === "attack"), defense = beat.rolls.find((r) => r.kind === "defense"), by = attack?.who || (beat.clip?.startsWith("foe") ? "foe" : "hero"), on = by === "hero" ? "foe" : "hero";
    const landed = /-hit$|feed$/.test(beat.clip || "") && (beat.after.length > 0 || beat.hurts.length > 0 || attack?.label === "Feed");
    let at = null;
    const hit = () => {
      if (mine !== run) return;
      at = point(beat.clip, on);
      if (attack || beat.after.length) {
        if (landed) {
          const force = beat.hurts.reduce((sum, h) => sum + h.levels, 0);
          fx()?.jolt(0.35 + Math.min(1, force * 0.22));
          if (force && at) fx()?.petals.burst(at[0], at[1], 8 + force * 7);
        } else if (!beat.clip || beat.clip.includes("strike") || beat.clip.includes("heavy")) float(at, defense && attack?.successes ? { Parry: "Parried", Dodge: "Dodged", Block: "Blocked" }[defense.label.replace("Full ", "").replace(/^./, (c) => c.toUpperCase())] || "Stopped" : "Missed", "calm");
      }
      if (beat.after.length) {
        lesson(["soak"]);
        rolled = roll(beat.after).then(() => mine === run && wound(beat, at, on));
      } else wound(beat, at, on);
    };
    await film(beat, attack, hit);
    await rolled;
    if (mine !== run) return;
    for (const e of beat.extra || []) {
      if (e.type === "spend" || e.type === "gain") {
        shown[e.who][e.what === "blood" ? "blood" : "will"] = e.left;
        lesson([e.type === "gain" ? "feed" : e.what === "blood" ? "blood" : "will"]);
        if (e.type === "gain") float(point(null, "hero"), "+1 blood", "good");
      }
      if (e.type === "heal") (shown[e.who].wounds = e.wounds), float(point(null, e.who), `+${e.levels} level`, "good");
    }
    draw();
    const lines = beat.texts.join(" ");
    if (lines) {
      tell(lines);
      await pause(clamp(lines.length * 11, 260, 900));
    }
  }
  function wound(beat, at, on) {
    for (const h of beat.hurts) {
      shown[h.who].wounds = h.wounds;
      float(h.who === on ? at : point(null, h.who), `−${h.levels}`, h.who === "hero" ? "bad" : "hurt");
    }
    if (!beat.hurts.length && beat.after.length) float(at, "Soaked", "calm");
    draw();
  }
  function point(clip, who) {
    const facts = fight.facts;
    if (gripped()) return who === "hero" ? fight.where(0.71, 0.33) : fight.where(0.8, 0.33);
    if (!facts) return who === "hero" ? [innerWidth * 0.55, innerHeight * 0.35] : [innerWidth * 0.8, innerHeight * 0.35];
    const spot = facts.clips.find((c) => c.name === (FILM[clip] || clip))?.at || facts[who].chest;
    return fight.where(...spot);
  }
  async function film(beat, attack, hit) {
    const name = beat.clip;
    if (!name) {
      hit();
      return pause(beat.hurts.length || beat.after.length ? 420 : 80);
    }
    if (name === "hero-power") {
      const what = state.log.at(-1)?.text || "";
      fx()?.blood(1);
      fx()?.beat();
      if (!beat.extra?.some((e) => e.type === "heal")) float(point(null, "hero"), beat.extra?.some((e) => e.what === "willpower") ? "Willpower" : "Potence", "good");
      hit();
      await pause(620);
      app.stage?.blood(0);
      return what;
    }
    if (name === "hero-feed") {
      const label = attack ? attack.label : "Crush";
      arena.dataset.held = "yes";
      await fight.play("hero-feed", hit, CLINCH[label] || CLINCH.Clinch);
      if (label === "Feed") arena.dataset.held = "no";
      return;
    }
    if (arena.dataset.held === "yes" && ["foe-strike-hit", "hero-strike-miss"].includes(name)) {
      // It struggles in the grip, or the bite finds nothing. There is no film for that, so the stone shakes instead.
      fx()?.jolt(0.7);
      hit();
      return pause(420);
    }
    if (name === "foe-gone") return void fight.idle("foe-gone");
    if (name === "foe-down" || name === "hero-down") arena.dataset.held = "no";
    return fight.play(FILM[name] || name, hit);
  }
  function float(at, text, kind) {
    const box = area();
    if (!at || !here || !box) return;
    const [x, y] = [clamp(at[0], box[0] + 45, box[2] - 45), clamp(at[1], box[1] + 40, box[3] - 24)];
    const node = el(`span.float.${kind}`, { "--x": `${x.toFixed(0)}px`, "--y": `${y.toFixed(0)}px` }, text);
    floats.append(node);
    if (app.quiet) setTimeout(() => node.remove(), 1100);
    else node.addEventListener("animationend", () => node.remove());
  }

  // ---------------------------------------------------------------- turns
  function begin(user) {
    const was = inside();
    run++;
    let next = newFight(Math.random, { foeName: FOE });
    // Christof has the first word, so that a visitor can act at once.
    for (let n = 0; next.turn !== "hero" && n < 60; n++) next = newFight(Math.random, { foeName: FOE });
    state = next;
    ask = plan = null;
    aiming = hurried = moved = false;
    fight.hurry(false);
    taught = new Set();
    best = 0;
    shown = read();
    mode = "hero";
    arena.dataset.held = "no";
    if (user) fight.show("idle");
    drawIntro();
    tell("Christof acts first.");
    teach.textContent = "";
    refresh();
    draw();
    if (was && !inside()) slots[0][0].node.focus();
  }
  /** Load the films that the next moves can need, and no more. */
  function stock() {
    fight.ahead(["hero-strike-hit", "hero-strike-miss", "foe-strike-hit"]);
    if (moved) fight.ahead(["foe-strike-parry", "foe-strike-dodge", "foe-strike-block", "hero-heavy-hit", "hero-heavy-miss", "hero-feed", "hero-kick"]);
    if (state.foe.wounds > 3) fight.ahead(["foe-down", "foe-gone"]);
    if (state.hero.wounds > 4) fight.ahead(["hero-down"]);
  }
  async function choose(id) {
    if (mode !== "hero" && mode !== "ask") return;
    const asked = mode === "ask" && ask.options.concat(ask.combined).some((o) => o.id === id);
    const [what, aim] = Array.isArray(id) ? [id] : id.split(":");
    let out;
    try {
      out = asked ? answer(state, id) : act(state, what, aim ? { aim } : {});
    } catch (error) {
      return tell(error.message);
    }
    closeMenu();
    mode = "busy";
    aiming = false;
    plan = null;
    if (asked) ask = null;
    moved = true;
    if (Array.isArray(id)) lesson(["chain"]);
    refresh();
    await follow_(out);
  }
  /** Show the outcome, then hand the turn on until the visitor is asked again. */
  async function follow_(out) {
    const mine = run;
    state = out.state;
    if (here) stock();
    if (!(await show(out.events))) return;
    while (mine === run) {
      if (state.turn === "over") {
        mode = "over";
        rest();
        refresh();
        ended = performance.now();
        drawEnd();
        if (inside()) $("button", tray).focus({ preventScroll: true });
        break;
      }
      if (state.turn === "hero") {
        mode = "hero";
        rest();
        refresh();
        break;
      }
      ask = null;
      const foe = foeTurn(state);
      state = foe.state;
      head("Their turn");
      if (!(await show(foe.events))) return;
      if (!foe.asks) {
        if (!foe.events.some((e) => e.type === "text")) tell(foe.intent.text), await pause(400);
        continue;
      }
      if (foe.asks.auto) {
        await pause(260);
        if (mine !== run) return;
        const next = answer(state, foe.asks.auto);
        state = next.state;
        if (!(await show(next.events))) return;
        continue;
      }
      ask = foe.asks;
      mode = "ask";
      rest();
      refresh();
      drawAsk();
      break;
    }
    if (mine === run) (hurried = false), fight.hurry(false);
  }
  /** What the film shows while nothing happens. */
  function rest() {
    if (!here) return;
    if (state.turn === "over") return void (state.winner === "hero" && fight.idle("foe-gone"));
    if (arena.dataset.held !== "yes" || state.grip === null) {
      arena.dataset.held = "no";
      fight.idle();
    }
    stock();
  }

  // ---------------------------------------------------------------- what the tray says
  function fill(kind, ...kids) {
    tray.dataset.show = kind;
    tray.replaceChildren(...kids);
  }
  function drawIntro() {
    const tap = matchMedia("(hover: none)").matches, line = (name, ...words) => el("li", null, icon(name), el("span", null, ...words));
    const seen = roomy();
    fill("intro",
      el("ul", null,
        line("strike", el("b", null, seen ? `${tap ? "Tap" : "Click"} the ${FOE}` : "Press Strike"), ` to strike ${seen ? "it" : `the ${FOE}`}.`),
        line("aim", el("b", null, seen ? `${tap ? "Hold your finger on it" : "Right-click it"}` : "Press Aim"), " for every move and every part of its body."),
        line("parry", el("b", null, "When it strikes first, you choose"), " how to meet the blow.")),
      el("p.small", null, `The mod's own dice rules. Christof comes in with three wounds, and the ${FOE} has the numbers of a Szlachta Hunter from the Silver Mines.`));
  }
  function drawAsk() {
    const { attack } = ask;
    fill("ask", el("div.threat", null, icon("strike"), el("div", null, el("p.big", null, `${percent(attack.chance)} to land if you do nothing`),
      el("p", null, `${dice(attack.pool)} against ${attack.difficulty}, about ${levels(attack.wound)}.`))), el("p.small", null, "Parry, dodge or block below. Or take the blow and keep your own turn whole."));
    tell(`The ${FOE} swings at you.`, `${percent(attack.chance)} to land if you do nothing.`);
  }
  function drawPlan() {
    const line = plan.length > 1 ? chain(state, plan) : null;
    fill("plan",
      el("ol.steps-row", null, Array.from({ length: Math.max(2, Math.min(4, plan.length + 1)) }, (_, n) => {
        const id = plan[n], step = line?.steps[n];
        return id
          ? el("li", null, el("button", { onclick: () => plan && (plan.splice(n, 1), refresh()), "data-tip": "Take it out" }, icon(id), el("b", null, SHORT[id]), el("span", null, step ? (step.pool ? `${dice(step.pool)} against ${step.difficulty}` : "no dice left") : ""), el("em", null, step && step.pool ? percent(step.chance) : "")))
          : el("li.empty", null, el("span", null, n < 2 ? "Pick a move" : "One more?"));
      })),
      el("p", null, line ? (line.allowed ? el("span", null, el("b", null, percent(line.total.anyHit)), ` to land at least one, about ${levels(line.total.wound)} in all.`) : plain(line.reason)) : `Several moves in one turn. ${COST}`));
  }
  function drawEnd() {
    const won = state.winner === "hero", lost = Math.min(7, state.foe.wounds), took = Math.min(7, state.hero.wounds);
    const result = won ? `The ${FOE} falls in ${state.round} ${state.round === 1 ? "round" : "rounds"}.` : `Christof falls in round ${state.round}.`;
    fill("end",
      el("p.big", null, result),
      el("p", null, won ? `Christof is ${WOUND_NAMES[took].toLowerCase()} and still has ${state.hero.blood} blood. Best roll: ${best} ${best === 1 ? "success" : "successes"}.` : `The ${FOE} was ${WOUND_NAMES[lost].toLowerCase()}. Parry more often, and heal with blood before it gets that far.`),
      el("p.small", null, "The mod runs every fight on these rules: the whole coterie, bows and guns, Disciplines and the bosses."),
      el("div.line-of", null, el("button.button.main", { onclick: () => begin(true) }, icon("again"), "Fight again"), el("a.button", { href: "#download" }, icon("down"), "Get the mod"), el("a.quiet-button", { href: "#how" }, "How it plays")));
    tell("", result);
    teach.textContent = "";
  }

  // ---------------------------------------------------------------- the Nosferatu itself
  /** The move that one click on the enemy makes. */
  function blow() {
    const all = moves(state), find = (id) => all.find((m) => m.id === id);
    if (state.grip === null) return find("strike");
    return [find("bite"), find("crush")].find((m) => m.allowed) || find("crush");
  }
  function quickBlow(event) {
    if (held) return void (held = false);
    if (mode !== "hero" || plan || aiming) return;
    const m = blow();
    if (m.allowed) choose(m.id);
    else tell(m.reason);
    event.preventDefault();
  }
  function follow(event) {
    if (event.pointerType === "touch" || mode !== "hero" || aiming || !menu.hidden) return void (readout.hidden = true);
    const m = blow();
    if (readout.dataset.for !== m.id + state.round + m.chance) {
      readout.dataset.for = m.id + state.round + m.chance;
      readout.replaceChildren(el("b", null, `${m.name} · ${m.pool ? percent(m.chance) : "always lands"}`), `About ${levels(m.wound)} of damage.`, el("small", null, "Right-click for more"));
    }
    readout.hidden = false;
    const w = readout.offsetWidth, h = readout.offsetHeight;
    readout.style.left = `${Math.min(innerWidth - w - 8, event.clientX + 20)}px`;
    readout.style.top = `${Math.min(innerHeight - h - 8, event.clientY + 18)}px`;
  }
  function drawSpots() {
    if (!aiming || mode !== "hero") return void (spots.children.length && spots.replaceChildren());
    spots.replaceChildren(...aims(state, "strike").map((a, n) => {
      const [u, v, side] = PARTS[a.id];
      return el(`button.part.${side}`, { "--n": n, "data-u": u, "data-v": v, "data-tip": `${a.name} · ${percent(a.chance)}`, "data-tip-more": `${a.effect} ${dice(a.pool)} against ${a.difficulty}, about ${levels(a.wound)}.`, "aria-disabled": !a.allowed, onclick: () => (a.allowed ? choose(`strike:${a.id}`) : tell(a.reason)) },
        el("i.spot"), el("span", null, el("b", null, a.name), ` ${percent(a.chance)}`));
    }));
  }

  // ---------------------------------------------------------------- the right-click menu
  function openAt(event) {
    event.preventDefault();
    if (mode !== "hero" || plan || (held && !menu.hidden)) return;
    const box = target.getBoundingClientRect(), keyed = target.matches(":focus-visible");
    openMenu(keyed ? box.left + box.width / 2 : event.clientX, keyed ? box.top + box.height / 3 : event.clientY, keyed);
  }
  function openMenu(x, y, keyed) {
    readout.hidden = true;
    const item = (spec) => el("button", { role: "menuitem", "aria-disabled": spec.off, onclick: () => (spec.off ? tell(spec.more) : (closeMenu(), spec.go())) }, icon(spec.icon), el("b", null, spec.tip), el("em", null, spec.big), spec.off && el("small", null, spec.more));
    const all = moves(state), pick = (...ids) => all.filter((m) => ids.includes(m.id)).map((m) => item(moveSpec(m)));
    const parts = aims(state, "strike").map((a) => item({ icon: "aim", tip: a.name, big: percent(a.chance), off: !a.allowed, more: a.reason, go: () => choose(`strike:${a.id}`) }));
    const column = (name, items) => el("div", { role: "group", "aria-label": name }, el("p", null, name), items);
    menu.replaceChildren(
      ...(state.grip === null ? [column("Move", pick("strike", "great", "clinch", "feint", "parry", "dodge", "block")), column("Strike a part", parts)] : [column("Move", pick("bite", "feed", "crush", "escape"))]),
      column("Blood and Willpower", pick("potence", "mend", "force", "pain")));
    menu.hidden = false;
    const w = menu.offsetWidth, h = menu.offsetHeight, top = length("--top") + 6, low = innerHeight - length("--bar") - 6;
    menu.style.left = `${clamp(x + 6, 8, innerWidth - w - 8)}px`;
    menu.style.top = `${clamp(y - 20, top, Math.max(top, low - h))}px`;
    if (keyed) $("button:not([aria-disabled=true])", menu)?.focus();
  }
  function closeMenu() {
    if (menu.hidden) return false;
    const had = menu.contains(document.activeElement);
    menu.hidden = true;
    if (had) target.hidden ? keep(() => document.activeElement.blur()) : target.focus();
    return true;
  }

  // ---------------------------------------------------------------- everything that follows the picture
  /** A low, narrow window has no room for the picture beside the moves. */
  function roomy() {
    return !short() || innerWidth >= 600;
  }
  /** Without a picture the plates stand among the words. */
  function seat() {
    if (roomy()) duel.remove(), target.after(plates.hero.node, plates.foe.node);
    else duel.append(plates.hero.node, plates.foe.node), $(".turn-line", table).after(duel);
  }
  /** The film shows the clinch. The still picture never does. */
  const gripped = () => arena.dataset.held === "yes" && Boolean(app.stage) && !app.quiet;
  /** The open part of the picture: left, top, right, bottom. */
  function area() {
    if (!roomy()) return null;
    const top = length("--top"), low = innerHeight - length("--bar");
    if (phone() && !short()) return [0, top, innerWidth, top + parseFloat(document.documentElement.style.getPropertyValue("--window"))];
    return [table.getBoundingClientRect().right, top, innerWidth, low + 8];
  }
  /** On a low window the stone opens beside the moves, not above them. */
  function open() {
    const [left, top, right, low] = area(), edge = left + 16, instant = app.quiet || performance.now() - sized < 500;
    if (!app.stage) return void Object.assign($(".plain").style, { left: `${left + 6}px`, width: `${right - left - 6}px` });
    app.stage.setShape((x, y) => !(x > edge && x < right - 8 && y > top - 4 && y < low), { from: [(edge + right) / 2, (top + low) / 2], instant });
    app.stage.worldRect(left - 12, top * 0.6, right - left + 16, low - top * 0.6 + 6, instant);
  }
  /** The enemy can be clicked where it is seen, never behind the stone or the buttons. */
  function aimAt(box, hold) {
    if (!box) return void (target.hidden = true);
    const [x0, y0] = hold ? fight.where(0.63, 0.16) : fight.where(0.515, 0.13), [x1, y1] = hold ? fight.where(0.9, 0.86) : fight.where(0.745, 0.8);
    const left = Math.max(x0, box[0]), top = Math.max(y0, box[1]), wide = Math.min(x1, box[2]) - left, high = Math.min(y1, box[3]) - top;
    target.hidden = wide < 40 || high < 40;
    target.classList.toggle("cut", y1 > box[3] + 12);
    target.style.cssText = `left:${left.toFixed(1)}px;top:${top.toFixed(1)}px;width:${wide.toFixed(1)}px;height:${high.toFixed(1)}px`;
  }
  /** A plate hangs over its owner. Where the window is too low for that, it moves off the head. */
  function hang(who, box, hold) {
    const p = plates[who], w = p.node.offsetWidth, h = p.node.offsetHeight, hero = who === "hero";
    const [x, y] = hold ? fight.where(hero ? 0.64 : 0.84, 0.2) : fight.where(hero ? 0.302 : 0.672, hero ? 0.145 : 0.165), high = box[1] + h + 6;
    const aside = hold ? 0 : clamp((high - y) / (h / 3), 0, 1), step = fight.where(1, 0)[0] - fight.where(0, 0)[0];
    const to = [clamp(x + step * aside * (hero ? 0.128 : 0.03) - w / 2, box[0] + 8, box[2] - w - 8), Math.max(high, y) - h];
    p.at = p.at && !app.quiet ? p.at.map((v, k) => v + (to[k] - v) * 0.2) : to;
    p.node.style.transform = `translate(${p.at[0].toFixed(1)}px, ${p.at[1].toFixed(1)}px)`;
  }
  function place() {
    loop = here ? requestAnimationFrame(place) : 0;
    if (!fight.facts || !here) return;
    const box = area(), hold = gripped();
    aimAt(box, hold);
    if (box && !phone()) for (const who of ["hero", "foe"]) hang(who, box, hold);
    else for (const who of ["hero", "foe"]) (plates[who].node.style.transform = ""), (plates[who].at = null);
    for (const spot of spots.children) {
      const [x, y] = fight.where(+spot.dataset.u, +spot.dataset.v);
      spot.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
    }
  }

  addEventListener("resize", () => ((sized = performance.now()), closeMenu(), seat()));
  page.addEventListener("scroll", closeMenu, { passive: true });

  return {
    title: () => "Play a turn",
    async enter() {
      here = true;
      if (!state) begin(false);
      arena.hidden = false;
      const base = state.turn === "over" ? (state.winner === "hero" ? ["foe-gone"] : ["hero-down", { at: 2.5 }]) : arena.dataset.held === "yes" ? ["hero-feed", { at: HOLD }] : ["idle"];
      cancelAnimationFrame(loop);
      place();
      if ((await fight.show(...base)) && here) stock();
    },
    leave() {
      here = false;
      closeMenu();
      arena.hidden = true;
      floats.replaceChildren();
      app.stage?.blood(0);
    },
    key(event) {
      const key = event.key.toLowerCase();
      if (!menu.hidden) {
        const items = $$("button", menu), at = items.indexOf(document.activeElement);
        if (key === "escape") return closeMenu();
        if (key === "arrowdown" || key === "arrowup") {
          event.preventDefault();
          items[(at + (key === "arrowdown" ? 1 : items.length - 1) + items.length) % items.length].focus();
          return true;
        }
      }
      if (key === "escape" && plan) return cancel(), true;
      if (key === "escape" && aiming) return (aiming = false), refresh(), true;
      // The key that hurries the last blow must not start the next fight.
      if (key === " " && (mode === "busy" || performance.now() - ended < 700)) return event.preventDefault(), hurry(), true;
      if (key === "enter" && plan && !event.target.closest("button, a")) return press_(0, slots[0].findIndex((s) => s.spec?.id === "go")), true;
      for (const row of [0, 1]) {
        const n = KEYS[row].indexOf(key);
        if (n < 0) continue;
        const { node, spec } = slots[row][n];
        if (!spec || mode === "busy" || mode === "over") return true;
        node.classList.add("pressed");
        setTimeout(() => node.classList.remove("pressed"), 130);
        return press_(row, n), true;
      }
      return false;
    },
    share: () => (innerWidth < 1450 ? 0.56 : 0.6),
    window() {
      if (!short()) return innerHeight < 720 ? 24 : 27;
      if (!roomy()) return 0;
      queueMicrotask(open); // after the layout that asks
      return ((innerHeight - length("--top") - length("--bar")) / innerHeight) * 100;
    },
  };
}
