// Redemption Gate, demo fight. The rules of the mod for one duel, without any
// DOM and without dependencies. RULES.md names the source line of every rule.
//
// The state is plain data. The functions return a new state and never touch
// the one they are given. The random source is a function that returns 0 <= x < 1.

const DIE = 10;
const HEALTH = 7;
// Dice lost at each number of wounds.
const PENALTY = [0, 0, 1, 1, 2, 2, 5, 5];
export const WOUND_NAMES = ['Unhurt', 'Bruised', 'Hurt', 'Injured', 'Wounded', 'Mauled', 'Crippled', 'Incapacitated'];
const PARTS = {
  body: { name: 'Body', difficulty: 0, effect: 'No change. The easiest target.' },
  arm: { name: 'Arm', difficulty: 1, effect: 'A wound here adds 2 to the difficulty of its attacks and blocks.' },
  leg: { name: 'Leg', difficulty: 1, effect: 'A wound here adds 2 to the difficulty of its dodges.' },
  head: { name: 'Head', difficulty: 2, effect: 'One more damage die. A coat does not cover it.' },
  hand: { name: 'Hand', difficulty: 2, effect: 'One more damage die. A wound here hinders its attacks and blocks.' },
  eye: { name: 'Eye', difficulty: 3, effect: 'Two more damage dice. A wound here blinds it.' },
  heart: { name: 'Heart', difficulty: 3, effect: 'Two more damage dice.' },
};
const partBonus = (part) => Math.max(0, PARTS[part].difficulty - 1);
const partArmor = (part, f) => (part === 'body' || part === 'heart' || part === 'arm' || (part === 'leg' && f.armor >= 3) ? f.armor : 0);

// Strength, Dexterity, Stamina, Wits, Athletics, Brawl, armour.
const FOES = {
  guard: { name: 'Szlachta', dots: [1, 2, 3, 2, 1, 1, 0] },
  scout: { name: 'Szlachta Scout', dots: [1, 3, 2, 3, 2, 1, 0] },
  sentry: { name: 'Szlachta Sentry', dots: [2, 2, 3, 2, 2, 1, 0] },
  hunter: { name: 'Szlachta Hunter', dots: [2, 3, 2, 2, 2, 2, 0] },
  captain: { name: 'Szlachta Captain', dots: [3, 3, 3, 3, 2, 2, 2] },
};
export const FOE_IDS = Object.keys(FOES);
const DEFAULT_FOE = 'hunter';

const body = (o) => ({
  wounds: 0, bashing: 0, blood: 0, maxBlood: 0, willpower: 0,
  stumble: false, legWound: 0, armWound: 0, eyeWound: 0, dazed: 0, distracted: 0,
  acted: false, ...o,
});
const makeHero = () => body({
  who: 'hero', name: 'Christof', weapon: 'sword', vampire: true, trained: true,
  dexterity: 4, strength: 3, stamina: 3, wits: 3, melee: 3, brawl: 2, athletics: 3,
  potence: 1, celerity: 1, damage: 6, armor: 2, maxArmor: 2,
  blood: 5, maxBlood: 14, bloodPerTurn: 2, willpower: 6, maxWillpower: 6,
});
const makeFoe = (id) => {
  const { name, dots: [strength, dexterity, stamina, wits, athletics, brawl, armor] } = FOES[id];
  return body({
    who: 'foe', id, name, weapon: 'talons', vampire: false, trained: id === 'captain',
    strength, dexterity, stamina, wits, athletics, brawl, melee: 0,
    potence: 1, celerity: 0, damage: strength + 1, armor, maxArmor: armor, blood: 1, maxBlood: 1,
    intent: 'press', landed: 0,
  });
};

// ---------------------------------------------------------------- probability

// Dice pools as signed sums: index i of the array means i - n net successes.
const cache = new Map();
function signed(n, difficulty, exploding) {
  const key = `${n}/${difficulty}/${exploding}`;
  const known = cache.get(key);
  if (known) return known;
  const faces = exploding ? 9 : DIE;
  const one = 1 / faces;
  const good = Math.max(0, faces + 1 - difficulty) / faces;
  let p = [1];
  for (let k = 0; k < n; k++) {
    const next = new Array(p.length + 2).fill(0);
    p.forEach((v, i) => {
      next[i] += v * one;
      next[i + 1] += v * (1 - one - good);
      next[i + 2] += v * good;
    });
    p = next;
  }
  if (exploding && n > 0) {
    // Tens rolled before n other faces: negative binomial. Each is a success.
    const tail = 40;
    const out = new Array(p.length + tail).fill(0);
    let ten = 0.9 ** n;
    for (let d = 0; d <= tail; d++) {
      p.forEach((v, i) => { if (i + d < out.length) out[i + d] += v * ten; });
      ten *= (0.1 * (n + d)) / (d + 1);
    }
    p = out;
  }
  cache.set(key, p);
  return p;
}
/** Distribution of net successes, never below zero. `sure` is added at the end. */
export function successes(pool, difficulty, { exploding = true, sure = 0 } = {}) {
  const n = Math.max(0, pool);
  const out = new Array(sure).fill(0).concat([0]);
  signed(n, difficulty, exploding).forEach((v, i) => {
    const k = Math.max(0, i - n) + sure;
    out[k] = (out[k] || 0) + v;
  });
  return out;
}
/** Exact chance of at least `need` net successes. Tens explode on actions, not on damage or soak. */
export function poolChance(pool, difficulty, need = 1, options = {}) {
  if (need <= 0) return 1;
  return Math.min(1, successes(pool, difficulty, options).slice(need).reduce((a, b) => a + b, 0));
}
/** Chance of a botch: no success at all and at least one 1. */
export function botchChance(pool, difficulty) {
  return pool <= 0 ? 0 : ((difficulty - 1) / DIE) ** pool - ((difficulty - 2) / DIE) ** pool;
}
const mean = (dist) => dist.reduce((a, v, i) => a + v * i, 0);
/** Distribution of max(0, a - b) */
function margin(a, b) {
  const out = [0];
  a.forEach((x, i) => b.forEach((y, j) => {
    const k = Math.max(0, i - j);
    out[k] = (out[k] || 0) + x * y;
  }));
  return Array.from(out, (v) => v || 0);
}
const PLAIN = { exploding: false };
const trim = (dist) => {
  let n = dist.length;
  while (n > 1 && dist[n - 1] < 1e-13) n--;
  return dist.slice(0, n);
};
/** Wound levels of one blow. `blow` gives the damage dice for a net margin. */
function woundsFrom(net, blow, soak, halved) {
  const guard = trim(successes(soak, 6, PLAIN));
  const out = [0];
  net.forEach((p, n) => {
    if (n === 0) { out[0] += p; return; }
    if (p === 0) return;
    const { dice, sure } = blow(n);
    margin(trim(successes(dice, 6, { exploding: false, sure })), guard).forEach((q, lost) => {
      const k = halved ? Math.floor(lost / 2) : lost;
      out[k] = (out[k] || 0) + p * q;
    });
  });
  return Array.from(out, (v) => v || 0);
}

// --------------------------------------------------------------------- traits

const alive = (f) => f.wounds < HEALTH || (f.vampire && f.bashing >= HEALTH);
const other = (who) => (who === 'hero' ? 'foe' : 'hero');
const woundLevel = (f) => Math.min(f.wounds, HEALTH);
const penalty = (f) => (f.ignorePain ? 0 : PENALTY[woundLevel(f)]);
const coatPenalty = (f) => (f.armor <= 1 ? 0 : f.armor <= 3 ? 1 : f.armor === 4 ? 2 : 3);
const sureStrength = (f) => (f.activePotence ? f.potence : 0);
const strengthDice = (f) => f.strength + f.potence - sureStrength(f);
const floor0 = (n) => Math.max(0, n);
const inClinch = (s) => s.grip !== null;

const ATTACKS = {
  strike: { more: 0 }, great: { more: 1 }, riposte: { more: 1 },
  clinch: { more: 0 }, crush: { more: 0 }, bite: { more: 0 }, feed: { more: 0 },
};
/** Step 0 is a single action. Step n of a series costs n dice and adds n to the difficulty. */
function attackPool(f, kind, target, step = 0) {
  let n;
  if (kind === 'crush') return 0;
  if (kind === 'clinch') n = strengthDice(f) + f.brawl;
  else {
    const skill = kind === 'bite' || kind === 'feed' || f.weapon === 'talons' ? f.brawl : f.melee;
    n = floor0(f.dexterity - coatPenalty(f)) + skill + f.celerity;
    if (kind === 'bite' || kind === 'feed') n += 1;
  }
  if (target.eyeWound > 0) n += 2;
  return floor0(n - penalty(f) - step - (f.stumble ? 1 : 0));
}
function attackDifficulty(f, kind, aim, target, step = 0) {
  let d = 6 + ATTACKS[kind].more + (kind === 'strike' ? PARTS[aim].difficulty : 0);
  if (target.weapon === 'sword') d += 1;
  if (f.armWound > 0 && (kind !== 'crush' && kind !== 'bite' && kind !== 'feed')) d += 2;
  if (f.eyeWound > 0) d += 2;
  return Math.min(10, d + step);
}
function guardPool(f, id, step = 0, prior = 0) {
  const skill = { parry: f.melee, dodge: f.athletics, block: f.brawl }[id];
  if (id === 'parry' && f.weapon !== 'sword') return 0;
  return floor0(f.dexterity - coatPenalty(f) + skill + f.celerity - penalty(f) - step - prior);
}
function guardDifficulty(s, f, id, incoming, step = 0) {
  let d = 6 + step + (incoming === 'riposte' ? 2 : 0);
  if (f.distracted === s.round) d += 2;
  if (id === 'dodge' ? f.legWound > 0 : f.armWound > 0) d += 2;
  if (f.eyeWound > 0) d += 2;
  return Math.min(10, d);
}
/** Which wound a blow makes against this victim. A bite is only aggravated against vampires. */
const woundKind = (kind) => (kind === 'clinch' || kind === 'crush' ? 'bashing' : 'lethal');
function canGuard(s, f, id, kind, aim = 'body', step = 0, prior = 0) {
  if (kind === 'crush' || guardPool(f, id, step, prior) === 0) return false;
  if (step > 0 && guardDifficulty(s, f, id, kind, step) >= 10) return false;
  if (id !== 'block') return true;
  return woundKind(kind) === 'bashing' || (kind === 'strike' ? partArmor(aim, f) : f.armor) > 0;
}
/** Damage dice for a net margin. Active Potence turns its die into a success. */
function blowOf(f, kind, aim = 'body') {
  const rated = {
    strike: f.damage + partBonus(aim), great: f.damage + 2, riposte: f.damage + 1,
    clinch: f.strength, crush: f.strength, bite: f.strength + 1, feed: 0,
  }[kind];
  return (net) => {
    if (kind === 'feed') return { dice: 0, sure: 0 };
    const total = floor0(rated + f.potence + (kind === 'crush' ? 0 : net) - penalty(f));
    const sure = Math.min(sureStrength(f), total);
    return { dice: total - sure, sure };
  };
}
const soakPool = (victim, kind, aim = 'body') => victim.stamina + (kind === 'strike' ? partArmor(aim, victim) : victim.armor);
const halves = (victim, kind) => victim.vampire && woundKind(kind) === 'bashing';

// ------------------------------------------------------- what the enemy will do

/** The guard that this foe will raise against this attack, or null. */
function foeGuard(s, kind, aim) {
  const f = s.foe;
  if (inClinch(s) || f.dazed === s.round || kind === 'crush') return null;
  if (f.guard) return canGuard(s, f, f.guard.id, kind, aim, 0, f.guard.prior) ? f.guard : null;
  if (f.acted) return null;
  const canFight = attackPool(f, 'strike', s.hero) > 0;
  const danger = kind === 'great' || (kind === 'strike' && (aim === 'heart' || aim === 'eye'));
  const worth = !canFight || f.intent === 'mend' || f.intent === 'guard' || f.wounds + 1 >= HEALTH
    || (f.trained && (f.wounds >= 2 || danger));
  if (!worth) return null;
  let best = null;
  for (const id of ['parry', 'block', 'dodge']) {
    if (!canGuard(s, f, id, kind, aim)) continue;
    const odds = guardPool(f, id) * (11 - guardDifficulty(s, f, id, kind));
    if (!best || odds > best.odds) best = { id, prior: 0, odds };
  }
  return best && { id: best.id, prior: 0 };
}
/** Decided at the start of every round, before anybody acts. */
function planFoe(s) {
  const f = s.foe;
  if (inClinch(s)) f.intent = 'press';
  else if (f.blood > 0 && f.wounds >= 3) f.intent = 'mend';
  else if (attackPool(f, 'strike', s.hero) === 0) f.intent = f.stumble ? 'press' : 'guard';
  else if (s.difficulty === 'story' && f.landed > 0 && f.landed + 1 === s.round) f.intent = 'rest';
  else f.intent = 'press';
}

// ------------------------------------------------------------ exact expectation

function forecast(s, attacker, kind, aim, step, guard) {
  const a = s[attacker];
  const v = s[other(attacker)];
  const pool = attackPool(a, kind, v, step);
  const difficulty = attackDifficulty(a, kind, aim, v, step);
  const sure = (attacker === 'hero' && s.flags.force ? 1 : 0) + (kind === 'clinch' ? sureStrength(a) : 0);
  const defense = guard && kind !== 'crush' ? {
    id: guard.id,
    pool: guardPool(v, guard.id, guard.step || 0, guard.prior || 0),
    difficulty: guardDifficulty(s, v, guard.id, kind, guard.step || 0),
    sure: guard.force ? 1 : 0,
  } : null;
  const blow = blowOf(a, kind, aim);
  const soak = kind === 'feed' ? 0 : soakPool(v, kind, aim);
  // Everything the outcome depends on. Dice at net 0 and 1 fix the damage line,
  // except where wounds eat into it, so take the parts instead.
  const key = [kind, aim, pool, difficulty, sure, a.damage, a.strength, a.potence, sureStrength(a), penalty(a), soak, halves(v, kind),
    defense ? [defense.pool, defense.difficulty, defense.sure] : ''].join();
  let odds = known.get(key);
  if (!odds) {
    let net = [0, 1];
    let countered = 0;
    if (kind !== 'crush') {
      const att = pool === 0 ? [1] : trim(successes(pool, difficulty, { sure }));
      const def = defense ? trim(successes(defense.pool, defense.difficulty, { sure: defense.sure })) : [1];
      net = margin(att, def);
      if (defense) countered = 1 - margin(def, att)[0];
    }
    odds = { stopped: net[0], countered, wounds: kind === 'feed' ? [1] : woundsFrom(net, blow, soak, halves(v, kind)) };
    if (known.size > 20000) known.clear();
    known.set(key, odds);
  }
  const base = blow(0);
  return {
    pool, difficulty, defense, soak, chance: 1 - odds.stopped, stopped: odds.stopped,
    counter: guard && guard.id === 'parry' && kind === 'strike' && a.weapon === 'talons' ? odds.countered : 0,
    wound: mean(odds.wounds),
    unhurt: odds.wounds[0],
    kill: odds.wounds.slice(HEALTH - v.wounds).reduce((x, y) => x + y, 0),
    damage: base.dice + base.sure,
    damageKind: kind === 'feed' ? null : woundKind(kind),
  };
}
const known = new Map();
const versus = (a, b) => 1 - margin(a, b)[0];

// ------------------------------------------------------------------ the menus

const MOVES = [
  ['strike', 'Weapon strike', 'Hit with the sword. You may choose a body part.', 'attack', 'hero-strike-hit'],
  ['great', 'Great blow', 'Two more damage dice at one more difficulty. You cannot defend this round.', 'attack', 'hero-heavy-hit'],
  ['clinch', 'Clinch', 'Grab the enemy. Next round, choose Feed to drink or Bite to wound.', 'attack', 'hero-feed'],
  ['crush', 'Crush', 'Squeeze the enemy you hold. It cannot miss.', 'attack', 'hero-feed'],
  ['bite', 'Bite to wound', 'Tear with your fangs while you hold the enemy.', 'attack', 'hero-feed'],
  ['feed', 'Feed', 'Drink one blood from the enemy you hold. You let go afterwards.', 'attack', 'hero-feed'],
  ['escape', 'Break free', 'Win a contest of strength to end the clinch.', 'contest', 'idle'],
  ['feint', 'Diversion', 'If it works, the enemy defends at two more difficulty next round.', 'contest', 'hero-feint'],
  ['parry', 'Full parry', 'Wait and parry. A better roll than the attack strikes back at once.', 'guard', 'foe-strike-parry'],
  ['dodge', 'Full dodge', 'Wait and step out of the way of the next attack.', 'guard', 'foe-strike-dodge'],
  ['block', 'Full block', 'Wait and block. You need a whole coat to block a blade.', 'guard', 'foe-strike-block'],
  ['riposte', 'Riposte', 'Strike back harder, but only after a successful defense.', 'chain', 'hero-strike-hit'],
  ['potence', 'Potence', 'One Strength die becomes a sure success on every damage roll this round.', 'power', 'hero-power'],
  ['mend', 'Blood healing', 'Heal one level.', 'power', 'hero-power'],
  ['force', 'Force a success', 'Your next action this round gets one sure success.', 'will', 'hero-power'],
  ['pain', 'Ignore wounds', 'Wounds cost you no dice this round.', 'will', 'hero-power'],
].map(([id, name, hint, group, clip]) => ({ id, name, hint, group, clip }));
const MOVE = Object.fromEntries(MOVES.map((m) => [m.id, m]));
const GUARDS = ['parry', 'dodge', 'block'];
const CHAINED = ['strike', 'great', 'clinch', 'riposte', ...GUARDS];
const COMBINED = GUARDS.flatMap((g) => [[g, 'strike'], [g, 'riposte']]);
const title = (w) => w[0].toUpperCase() + w.slice(1);

const heroFree = (s) => s.turn === 'hero' && !s.hero.acted;
const reacting = (s) => s.turn === 'foe' && s.asked && !s.hero.acted && !inClinch(s);
/** Why a guard cannot meet the coming attack, or null. */
function guardRefusal(s, id, step = 0) {
  const h = s.hero;
  if (h.dazed === s.round) return 'You are dazed and lose this turn.';
  if (h.acted) return 'Your action is spent.';
  if (inClinch(s)) return 'Held fast. Break free first.';
  if (guardPool(h, id, step) === 0) return 'No dice left for it.';
  if (!canGuard(s, h, id, 'strike', 'body', step)) {
    return id === 'block' && h.armor === 0 ? 'Block lethal damage with armour.' : 'A multiple action cannot reach difficulty 10.';
  }
  return null;
}
function refusal(s, id) {
  const h = s.hero;
  if (s.turn === 'over') return 'The fight is over.';
  const group = MOVE[id].group;
  if (group === 'power' || group === 'will') {
    if (!heroFree(s) && !reacting(s)) return 'Use before an attack or defense.';
    if (group === 'will') {
      if (h.willpower === 0) return 'No Willpower left.';
      if (s.flags.willSpent) return 'One Willpower each round.';
      return id === 'pain' && PENALTY[woundLevel(h)] === 0 ? 'Your wounds cost no dice yet.' : null;
    }
    if (id === 'potence' && h.activePotence) return 'Already active this round.';
    if (id === 'mend' && h.wounds === 0) return 'You are not wounded.';
    if (h.blood === 0) return 'No blood left.';
    return s.flags.bloodSpent >= h.bloodPerTurn ? 'Blood limit reached this turn.' : null;
  }
  if (!heroFree(s)) return s.turn === 'foe' ? 'Wait for your turn.' : 'Your action is spent.';
  if (id === 'riposte') return 'Riposte requires a successful earlier defense.';
  if (GUARDS.includes(id)) return s.foe.acted ? 'The enemy has already acted this round.' : guardRefusal(s, id);
  if (id === 'crush') return inClinch(s) ? null : 'First clinch your target.';
  if (id === 'escape') return !inClinch(s) ? 'Nobody holds you.' : null;
  if (id === 'bite' || id === 'feed') {
    if (!inClinch(s)) return 'First clinch your target.';
    if (s.round <= s.grip) return id === 'feed' ? 'Feed next round.' : 'Bite next round.';
    if (id === 'feed' && s.foe.blood === 0) return 'No blood available.';
    if (id === 'feed' && h.blood >= h.maxBlood) return 'Your blood is full.';
    return attackPool(h, id, s.foe) === 0 ? 'No bite dice or action available.' : null;
  }
  if (inClinch(s)) return 'You are in a clinch.';
  if (id === 'feint') return 5 - penalty(h) <= 0 ? 'No dice left for it.' : null;
  if (attackPool(h, id, s.foe) === 0) return 'No dice left for it.';
  return null;
}
const NO_FIGHT = { pool: 0, difficulty: 0, chance: null, wound: 0, kill: 0 };
function describe(s, id, aim = 'body') {
  const m = MOVE[id];
  const reason = refusal(s, id);
  const cost = { blood: m.group === 'power' ? 1 : 0, will: m.group === 'will' ? 1 : 0 };
  const row = {
    id, name: m.name, hint: m.hint, group: m.group, ...NO_FIGHT, cost,
    allowed: reason === null, reason: reason || '', clip: m.clip,
    endsTurn: cost.blood + cost.will === 0, aimable: id === 'strike', chainable: CHAINED.includes(id),
  };
  const h = s.hero;
  if (m.group === 'attack' || id === 'riposte') {
    const f = forecast(s, 'hero', id, aim, 0, foeGuard(s, id, aim));
    return { ...row, pool: f.pool, difficulty: id === 'crush' ? 0 : f.difficulty, chance: f.chance, wound: f.wound, kill: f.kill, damage: f.damage, damageKind: f.damageKind, soak: f.soak, defense: f.defense };
  }
  if (m.group === 'guard') {
    const f = forecast(s, 'foe', 'strike', 'body', 0, { id, force: s.flags.force });
    return { ...row, pool: f.defense.pool, difficulty: f.defense.difficulty, chance: f.stopped, unhurt: f.unhurt, counter: f.counter };
  }
  if (id === 'feint') {
    const pool = floor0(5 - penalty(h));
    const chance = versus(successes(pool, 6, { sure: s.flags.force ? 1 : 0 }), successes(s.foe.wits + 2, 6));
    return { ...row, pool, difficulty: 6, chance };
  }
  if (id === 'escape') {
    const pool = wrestle(h);
    return { ...row, pool, difficulty: 6, chance: versus(successes(pool, 6, { sure: sureStrength(h) + (s.flags.force ? 1 : 0) }), successes(wrestle(s.foe), 6 + (s.foe.eyeWound ? 2 : 0))) };
  }
  return row;
}
const wrestle = (f) => floor0(strengthDice(f) + f.brawl - penalty(f));

/** Rows for the right-click menu. */
export const moves = (state) => MOVES.filter((m) => m.group !== 'chain').map((m) => describe(state, m.id));

/** Body parts for a move that can be aimed. Empty for every other move. */
export function aims(state, moveId = 'strike') {
  if (moveId !== 'strike') return [];
  const reason = refusal(state, 'strike');
  return Object.entries(PARTS).map(([id, p]) => {
    const f = forecast(state, 'hero', 'strike', id, 0, foeGuard(state, 'strike', id));
    return {
      id, name: p.name, effect: p.effect, pool: f.pool, difficulty: f.difficulty,
      extraDifficulty: p.difficulty, extraDamage: partBonus(id), soak: f.soak, damage: f.damage,
      chance: f.chance, wound: f.wound, kill: f.kill, defense: f.defense,
      allowed: reason === null, reason: reason || '',
    };
  });
}

// --------------------------------------------------------------------- series

const readSteps = (list) => list.map((x) => {
  const [id, aim = 'body'] = typeof x === 'string' ? x.split(':') : [x.id, x.aim || 'body'];
  if (!MOVE[id]) throw new Error(`Unknown move: ${id}`);
  if (!PARTS[aim]) throw new Error(`Unknown body part: ${aim}`);
  return { id, aim: id === 'strike' ? aim : 'body' };
});
function structure(steps) {
  if (steps.length < 2 || steps.length > 4) return 'Choose two to four actions in order.';
  let guarded = false;
  for (let i = 0; i < steps.length; i++) {
    const { id } = steps[i];
    if (!CHAINED.includes(id)) return id === 'crush' || id === 'bite' || id === 'feed' ? 'This attack cannot join a series.' : 'Only attacks and defenses can join a series.';
    if (id === 'riposte' && !guarded) return 'Riposte requires a successful earlier defense.';
    if (id === 'clinch' && i < steps.length - 1) return 'End with the clinch. It prevents further physical actions.';
    guarded ||= GUARDS.includes(id);
  }
  return guarded && steps.some((x) => x.id === 'great') ? 'Great blow forbids all defenses this turn.' : null;
}
function planSteps(s, steps, react = false) {
  const full = steps.every((x) => GUARDS.includes(x.id));
  let reason = structure(steps);
  if (!reason && s.turn === 'over') reason = 'The fight is over.';
  if (!reason && inClinch(s)) reason = 'Declare before your first action, outside a grapple.';
  if (!reason && react && !GUARDS.includes(steps[0].id)) reason = 'Answer the incoming attack with a defense first.';
  if (!reason && !(react ? reacting(s) : heroFree(s))) reason = s.hero.acted ? 'Your action is spent.' : 'Wait for your turn.';
  if (!reason && !react && s.foe.acted && steps.some((x) => GUARDS.includes(x.id))) reason = 'The enemy has already acted this round.';
  let guards = 0;
  let foeMet = foeGuard(s, steps[0].id, steps[0].aim);
  const rows = steps.map(({ id, aim }, i) => {
    const step = full ? 0 : i + 1;
    if (GUARDS.includes(id)) {
      const g = { id, step, prior: full ? i : 0, force: s.flags.force && i === 0 };
      const pool = guardPool(s.hero, id, step, g.prior);
      const difficulty = guardDifficulty(s, s.hero, id, 'strike', step);
      const why = pool === 0 ? 'An action has no dice left. Check wounds and action order.'
        : step > 0 && difficulty >= 10 ? 'A multiple action cannot reach difficulty 10.'
          : !canGuard(s, s.hero, id, 'strike', 'body', step, g.prior) ? 'Block lethal damage with armour.' : null;
      reason ||= why;
      const f = forecast(s, 'foe', 'strike', 'body', 0, g);
      const when = guards++ ? 'spare' : 'guard';
      return { id, name: MOVE[id].name.replace('Full ', '').replace(/^./, (c) => c.toUpperCase()), aim: null, step, pool, difficulty, chance: f.stopped, wound: 0, kill: 0, when, clip: MOVE[id].clip };
    }
    // Later steps follow after the enemy's turn. It has then no guard left,
    // unless it gave up its own turn for one.
    let guard = null;
    if (i === 0) guard = foeMet;
    else if (foeMet) guard = { id: foeMet.id, prior: foeMet.prior + i };
    if (guard && !canGuard(s, s.foe, guard.id, id, aim, 0, guard.prior)) guard = null;
    const calm = i === 0 ? s : { ...s, flags: { ...s.flags, force: false } };
    const f = forecast(calm, 'hero', id, aim, step, guard);
    reason ||= f.pool === 0 ? 'An action has no dice left. Check wounds and action order.'
      : f.difficulty >= 10 ? 'A multiple action cannot reach difficulty 10.' : null;
    return { id, name: MOVE[id].name, aim: id === 'strike' ? aim : null, step, pool: f.pool, difficulty: f.difficulty, chance: f.chance, wound: f.wound, kill: f.kill, when: i === 0 || s.foe.acted ? 'now' : 'after', clip: MOVE[id].clip, defense: f.defense };
  });
  return { full, reason, rows };
}
/** Two to four moves in one turn. Each step is an id, "strike:head" or {id, aim}. */
export function chain(state, moveIds) {
  const steps = readSteps(moveIds);
  const { reason, rows } = steps.length ? planSteps(state, steps, state.turn === 'foe') : { reason: structure(steps), rows: [] };
  const attacks = rows.filter((r) => !GUARDS.includes(r.id));
  return {
    allowed: !reason, reason: reason || '', steps: rows,
    total: {
      anyHit: 1 - attacks.reduce((p, r) => p * (1 - r.chance), 1),
      wound: attacks.reduce((n, r) => n + r.wound, 0),
    },
  };
}

// ------------------------------------------------------------------- rolling

const RNG = Symbol('rng');
const pick = (s, rng) => (typeof rng === 'function' ? rng : s[RNG] || Math.random);
function clone(state, rng) {
  const { log, ...rest } = state;
  const next = JSON.parse(JSON.stringify(rest));
  next.log = log.slice();
  Object.defineProperty(next, RNG, { value: pick(state, rng), enumerable: false });
  return next;
}
/** Gives a state that went through JSON its random source back. */
export const withRng = (state, rng) => clone(state, rng);

const die = (s) => Math.min(DIE, 1 + Math.floor(s[RNG]() * DIE));
function rollDice(s, ev, o) {
  const { who, label, kind, pool, difficulty, exploding = true, sure = 0, force = false, target = null } = o;
  const dice = Array.from({ length: pool }, () => die(s));
  let extra = 0;
  if (exploding) {
    for (let i = 0; i < dice.length && extra < Math.max(pool, 64); i++) {
      if (dice[i] === DIE) { dice.push(die(s)); extra++; }
    }
  }
  const hits = dice.filter((d) => d >= difficulty).length;
  const ones = dice.filter((d) => d === 1).length;
  const r = {
    type: 'roll', who, kind, label, pool, dice, bonus: extra, difficulty, target,
    ones, sure: sure + (force ? 1 : 0),
    successes: Math.max(0, hits - ones) + (force ? 1 : 0) + sure,
    botch: exploding && !force && sure === 0 && hits === 0 && ones > 0,
  };
  ev.push(r);
  return r;
}
const say = (s, ev, text) => { ev.push({ type: 'text', text }); s.log.push({ round: s.round, text }); };
const clip = (ev, name) => ev.push({ type: 'clip', name });

function injure(f, kind, levels) {
  for (let i = 0; i < levels; i++) {
    if (f.wounds < HEALTH) { f.wounds++; if (kind === 'bashing') f.bashing++; }
    else if (f.bashing > 0) f.bashing--;
  }
}
function heal(f, n) {
  f.wounds = floor0(f.wounds - n);
  f.bashing = floor0(f.bashing - n);
  for (const limb of ['legWound', 'armWound', 'eyeWound']) f[limb] = floor0(f[limb] - n);
}

/** One exchange, from the first die to the wound. Returns the net margin and the defense. */
function exchange(s, ev, attacker, kind, aim, step, guard) {
  const a = s[attacker];
  const victimSide = other(attacker);
  const v = s[victimSide];
  const hero = attacker === 'hero';
  const pool = attackPool(a, kind, v, step);
  const difficulty = attackDifficulty(a, kind, aim, v, step);
  const move = hero ? MOVE[kind].name : kind === 'crush' ? 'Crush' : 'Attack';
  let att = { successes: 1, botch: false };
  let def = null;
  if (kind !== 'crush') {
    att = rollDice(s, ev, {
      who: attacker, kind: 'attack', label: aim === 'body' ? move : `${move}, ${aim}`, pool, difficulty,
      sure: kind === 'clinch' ? sureStrength(a) : 0, force: hero && s.flags.force, target: aim,
    });
    a.stumble = false;
    if (hero) s.flags.force = false;
    if (guard) {
      const defense = {
        who: victimSide, kind: 'defense', label: title(guard.id),
        pool: guardPool(v, guard.id, guard.step || 0, guard.prior || 0),
        difficulty: guardDifficulty(s, v, guard.id, kind, guard.step || 0),
        force: !hero && s.flags.force,
      };
      def = rollDice(s, ev, defense);
      if (!hero) s.flags.force = false;
    }
  }
  const d = def ? def.successes : 0;
  const counter = def && guard.id === 'parry' && a.weapon === 'talons' && kind === 'strike' && d > att.successes;
  const net = counter ? d - att.successes : floor0(att.successes - d);
  const landed = net > 0 && !counter;
  if (hero) clip(ev, kind === 'great' ? (landed ? 'hero-heavy-hit' : 'hero-heavy-miss') : kind === 'strike' || kind === 'riposte' ? (landed ? 'hero-strike-hit' : 'hero-strike-miss') : landed ? 'hero-feed' : 'hero-strike-miss');
  else if (landed) clip(ev, 'foe-strike-hit');
  else clip(ev, def && att.successes > 0 ? `foe-strike-${guard.id}` : counter ? 'foe-strike-parry' : 'foe-strike-miss');

  if (landed) {
    if (kind !== 'feed') wound(s, ev, attacker, kind, aim, net);
  } else if (counter) {
    say(s, ev, `${v.name} parries and strikes back.`);
    clip(ev, 'hero-strike-hit');
    wound(s, ev, victimSide, 'strike', 'body', net);
  } else if (def && att.successes > 0) say(s, ev, `${v.name} ${{ parry: 'parries', dodge: 'dodges', block: 'blocks' }[guard.id]}.`);
  else say(s, ev, kind === 'feed' || kind === 'bite' ? 'The bite finds nothing.' : `${a.name} misses.`);

  for (const [roll, side] of [[att, attacker], [def, victimSide]]) {
    if (roll && roll.botch && alive(s[side])) {
      s[side].stumble = true;
      say(s, ev, `${s[side].name} stumbles. One fewer die on the next attack.`);
    }
  }
  return { landed, defended: def !== null && d > 0 && d >= att.successes };
}
/** Damage and soak are plain dice at difficulty 6. A ten is one success and never rolls again. */
function wound(s, ev, attacker, kind, aim, net) {
  const a = s[attacker];
  const side = other(attacker);
  const v = s[side];
  const { dice, sure } = blowOf(a, kind, aim)(net);
  const type = woundKind(kind);
  const damage = rollDice(s, ev, { who: attacker, kind: 'damage', label: 'Damage', pool: dice, difficulty: 6, exploding: false, sure });
  let lost = 0;
  if (damage.successes > 0) {
    const soak = rollDice(s, ev, { who: side, kind: 'soak', label: 'Soak', pool: soakPool(v, kind, aim), difficulty: 6, exploding: false });
    lost = floor0(damage.successes - soak.successes);
    if (halves(v, kind)) lost = Math.floor(lost / 2);
  }
  const worn = kind === 'strike' ? partArmor(aim, v) : v.armor;
  const wasAlive = alive(v);
  injure(v, type, lost);
  if (lost > 0) {
    ev.push({ type: 'hurt', who: side, levels: lost, kind: type, wounds: v.wounds, name: WOUND_NAMES[woundLevel(v)], aim });
    say(s, ev, `${v.name} loses ${lost} ${lost === 1 ? 'level' : 'levels'}. ${WOUND_NAMES[woundLevel(v)]}.`);
  } else say(s, ev, `${v.name} soaks the blow.`);
  if (worn > 0 && damage.successes >= 2 * worn) {
    v.armor = 0;
    ev.push({ type: 'status', who: side, status: 'armour-broken' });
    say(s, ev, `${v.name}'s coat breaks.`);
  }
  if (!alive(v)) {
    if (wasAlive) finish(s, ev, side);
    return;
  }
  if (lost > v.stamina + (v.vampire ? 2 : 0)) {
    v.dazed = s.round + 1;
    ev.push({ type: 'status', who: side, status: 'dazed' });
    say(s, ev, `${v.name} is dazed and will lose the next turn.`);
  }
  if (lost > 0 && attacker === 'foe') a.landed = s.round;
  if (lost > 0 && kind === 'strike' && attacker === 'hero') {
    const limb = { leg: 'legWound', arm: 'armWound', hand: 'armWound', eye: 'eyeWound' }[aim];
    if (limb) {
      v[limb] += lost;
      const status = { legWound: 'leg-wound', armWound: 'arm-wound', eyeWound: 'blinded' }[limb];
      ev.push({ type: 'status', who: side, status });
      say(s, ev, { legWound: `${v.name} suffers a leg wound. +2 difficulty using it.`, armWound: `${v.name} suffers an arm or hand wound. +2 difficulty using it.`, eyeWound: `${v.name} is blinded. Attacks against it gain two dice.` }[limb]);
    }
  }
}
function finish(s, ev, side) {
  s.turn = 'over';
  s.winner = other(side);
  s.queue = [];
  s.grip = null;
  s.actionsLeft = 0;
  clip(ev, side === 'foe' ? 'foe-down' : 'hero-down');
  if (side === 'foe') clip(ev, 'foe-gone');
  say(s, ev, `${s[side].name} falls.`);
  ev.push({ type: 'over', winner: s.winner, rounds: s.round });
}

// ----------------------------------------------------------------- the rounds

function startRound(s, ev) {
  s.round++;
  s.flags = { force: false, willSpent: false, bloodSpent: 0, defended: false };
  s.queue = [];
  s.guards = [];
  s.asked = false;
  s.hero.ignorePain = false;
  s.hero.activePotence = false;
  s.foe.guard = null;
  const scores = ['hero', 'foe'].map((who) => {
    const f = s[who];
    const d = die(s);
    f.acted = f.dazed === s.round;
    const rating = f.dexterity + f.wits + f.celerity;
    return { who, die: d, rating, score: floor0(f.dexterity - coatPenalty(f)) + f.wits + f.celerity + d - penalty(f) };
  });
  scores.sort((a, b) => b.score - a.score || b.rating - a.rating);
  s.order = scores.map((x) => x.who);
  s.initiative = Object.fromEntries(scores.map((x) => [x.who, { die: x.die, score: x.score }]));
  planFoe(s);
  ev.push({ type: 'round', round: s.round, order: s.order.slice(), initiative: s.initiative });
  s.log.push({ round: s.round, text: `Round ${s.round}. ${s[s.order[0]].name} acts first.` });
  for (const who of ['hero', 'foe']) if (s[who].acted) say(s, ev, `${s[who].name} is dazed and loses this turn.`);
}
/** Hands the turn to whoever is next. Follow-ups run once everybody has acted. */
function advance(s, ev) {
  while (s.turn !== 'over') {
    const next = s.order.find((who) => !s[who].acted);
    if (next) { s.turn = next; break; }
    if (s.queue.length) { followUp(s, ev, s.queue.shift()); continue; }
    startRound(s, ev);
  }
  s.actionsLeft = s.turn === 'hero' ? 1 : 0;
}
function followUp(s, ev, { id, aim, step }) {
  if (s.hero.dazed === s.round) return;
  if (id === 'riposte' && !s.flags.defended) { say(s, ev, 'Follow-up lost. No successful defense to answer.'); return; }
  if (attackPool(s.hero, id, s.foe, step) === 0) { say(s, ev, 'Follow-up lost. No dice left.'); return; }
  heroAttack(s, ev, id, aim, step);
}
function heroAttack(s, ev, id, aim, step) {
  const guard = foeGuard(s, id, aim);
  if (guard) {
    s.foe.acted = true;
    s.foe.guard = { id: guard.id, prior: guard.prior + 1 };
  }
  const { landed } = exchange(s, ev, 'hero', id, aim, step, guard);
  if (id === 'feed') {
    s.grip = null;
    if (landed) {
      s.foe.blood--;
      s.hero.blood++;
      ev.push({ type: 'gain', who: 'hero', what: 'blood', amount: 1, left: s.hero.blood });
      say(s, ev, `${s.hero.name} drinks. +1 blood, ${s.hero.blood} of ${s.hero.maxBlood}. ${s.foe.name} is released.`);
    } else say(s, ev, `${s.foe.name} slips free.`);
  } else if (id === 'clinch' && landed && s.turn !== 'over') {
    s.grip = s.round;
    ev.push({ type: 'status', who: 'foe', status: 'held' });
    say(s, ev, `${s.hero.name} holds ${s.foe.name}. Next round, choose Feed to drink or Bite to wound.`);
  }
}
function contest(s, ev, who) {
  const [a, b] = [who, other(who)].map((side) => rollDice(s, ev, {
    who: side, kind: 'contest', label: 'Strength + Brawl', pool: wrestle(s[side]), difficulty: 6 + (s[side].eyeWound ? 2 : 0),
    sure: sureStrength(s[side]), force: side === 'hero' && s.flags.force,
  }));
  s.flags.force = false;
  const free = a.successes > b.successes;
  if (free) s.grip = null;
  say(s, ev, `${s[who].name} ${free ? 'breaks free' : 'remains held'}.`);
}

/** A new duel. `foe` may name another Szlachta of the Silver Mines. `foeName` only changes the words.
 *  `wounds` (0 to 6) is how hurt the hero arrives. That is the scene of the demo, not a rule. */
export function newFight(rng, { difficulty = 'standard', foe = DEFAULT_FOE, foeName, wounds = 3 } = {}) {
  if (!FOES[foe]) throw new Error(`Unknown foe: ${foe}`);
  if (!['story', 'standard', 'ruthless'].includes(difficulty)) throw new Error(`Unknown difficulty: ${difficulty}`);
  const s = {
    difficulty, round: 0, order: [], initiative: {}, hero: makeHero(), foe: makeFoe(foe), turn: 'hero',
    actionsLeft: 1, grip: null, winner: null, queue: [], guards: [], asked: false, flags: {}, log: [], opening: [],
  };
  if (foeName) s.foe.name = foeName;
  if (!Number.isInteger(wounds) || wounds < 0 || wounds >= HEALTH) throw new Error(`Wounds must be 0 to 6: ${wounds}`);
  s.hero.wounds = wounds;
  Object.defineProperty(s, RNG, { value: rng || Math.random, enumerable: false });
  const ev = [];
  startRound(s, ev);
  advance(s, ev);
  s.opening = ev;
  return s;
}

function spend(s, ev, id) {
  const h = s.hero;
  const will = MOVE[id].group === 'will';
  if (will) { h.willpower--; s.flags.willSpent = true; } else { h.blood--; s.flags.bloodSpent++; }
  ev.push({ type: 'spend', who: 'hero', what: will ? 'willpower' : 'blood', amount: 1, left: will ? h.willpower : h.blood });
  clip(ev, 'hero-power');
  if (id === 'potence') { h.activePotence = true; say(s, ev, 'Potence. One sure success on damage this round.'); }
  if (id === 'force') { s.flags.force = true; say(s, ev, 'Willpower spent. One guaranteed success on the next action this round.'); }
  if (id === 'pain') { h.ignorePain = true; say(s, ev, 'Willpower spent. Wound dice penalties suspended this round.'); }
  if (id === 'mend') {
    heal(h, 1);
    ev.push({ type: 'heal', who: 'hero', levels: 1, wounds: h.wounds, name: WOUND_NAMES[h.wounds] });
    say(s, ev, `Blood healing. ${WOUND_NAMES[h.wounds]}.`);
  }
}
const illegal = (reason) => { throw new Error(reason); };
/** Everything the hero does by choice. `moveId` is an id or a list of two to four steps. */
export function play(state, moveId, { aim = 'body', rng } = {}) {
  if (Array.isArray(moveId) && moveId.length === 1) {
    const [only] = readSteps(moveId);
    return play(state, only.id, { aim: only.aim, rng });
  }
  const s = clone(state, rng);
  const ev = [];
  if (Array.isArray(moveId)) {
    const steps = readSteps(moveId);
    const { reason, full } = planSteps(s, steps);
    if (reason) illegal(reason);
    declare(s, ev, steps, full);
    advance(s, ev);
    return { state: s, events: ev };
  }
  if (!MOVE[moveId]) illegal(`Unknown move: ${moveId}`);
  if (!PARTS[aim]) illegal(`Unknown body part: ${aim}`);
  const reason = refusal(s, moveId);
  if (reason) illegal(reason);
  const { group } = MOVE[moveId];
  if (group === 'power' || group === 'will') { spend(s, ev, moveId); return { state: s, events: ev }; }
  s.hero.acted = true;
  if (group === 'guard') {
    s.guards = [{ id: moveId, step: 0, prior: 0 }];
    ev.push({ type: 'status', who: 'hero', status: `guard-${moveId}` });
    say(s, ev, `${s.hero.name} waits, ready to ${moveId}.`);
  } else if (moveId === 'escape') contest(s, ev, 'hero');
  else if (moveId === 'feint') feint(s, ev);
  else heroAttack(s, ev, moveId, moveId === 'strike' ? aim : 'body', 0);
  advance(s, ev);
  return { state: s, events: ev };
}
function declare(s, ev, steps, full) {
  s.hero.acted = true;
  const plan = steps.map((x, i) => ({ ...x, step: full ? 0 : i + 1, prior: full ? i : 0 }));
  s.guards = plan.filter((x) => GUARDS.includes(x.id));
  const attacks = plan.filter((x) => !GUARDS.includes(x.id));
  s.queue = attacks;
  say(s, ev, `${s.hero.name} combines ${steps.length} actions.`);
  if (attacks[0] === plan[0]) followUp(s, ev, s.queue.shift());
}
function feint(s, ev) {
  const a = rollDice(s, ev, { who: 'hero', kind: 'contest', label: 'Diversion', pool: floor0(5 - penalty(s.hero)), difficulty: 6, force: s.flags.force });
  const b = rollDice(s, ev, { who: 'foe', kind: 'contest', label: 'Wits + 2', pool: s.foe.wits + 2, difficulty: 6 });
  s.flags.force = false;
  clip(ev, 'hero-feint');
  if (a.successes > b.successes) {
    s.foe.distracted = s.round + 1;
    ev.push({ type: 'status', who: 'foe', status: 'distracted' });
    say(s, ev, `${s.foe.name} falls for it. +2 to its defense difficulty next round.`);
  } else say(s, ev, `${s.foe.name} is not fooled.`);
}

/**
 * The enemy's turn. `asks` is null when nothing comes at the hero. The events then
 * hold the whole turn. Otherwise finish the turn with answer(). `asks.auto` names the
 * answer when there is no choice left: a reserved guard, or trust in the soak.
 */
export function foeTurn(state, { rng } = {}) {
  if (state.turn !== 'foe') illegal('It is not the enemy’s turn.');
  const s = clone(state, rng);
  const ev = [];
  const f = s.foe;
  const quiet = (id, text) => {
    f.acted = true;
    advance(s, ev);
    return { state: s, events: ev, intent: { id, text }, asks: null };
  };
  if (!inClinch(s) && f.intent === 'mend') {
    f.blood--;
    heal(f, 1);
    ev.push({ type: 'heal', who: 'foe', levels: 1, wounds: f.wounds, name: WOUND_NAMES[f.wounds] });
    say(s, ev, `${f.name} spends blood to recover 1 health.`);
    f.guard = guardPool(f, 'dodge') > 0 ? { id: 'dodge', prior: 0 } : null;
    if (f.guard) say(s, ev, `${f.name} guards.`);
    return quiet('mend', 'It closes a wound with its blood and stays on guard.');
  }
  if (!inClinch(s) && f.intent === 'rest') {
    say(s, ev, `${f.name} circles.`);
    return quiet('rest', 'It circles and does not attack this round.');
  }
  const kind = inClinch(s) ? 'crush' : 'strike';
  if (kind === 'crush' && blowOf(f, 'crush')(1).dice === 0) {
    contest(s, ev, 'foe');
    return quiet('struggle', 'It tries to break free.');
  }
  if (kind === 'strike' && attackPool(f, 'strike', s.hero) === 0) {
    f.stumble = false;
    f.guard = guardPool(f, 'dodge') > 0 ? { id: 'dodge', prior: 0 } : null;
    say(s, ev, f.guard ? `${f.name} guards.` : `${f.name} is too badly hurt to attack.`);
    return quiet('guard', 'It has no dice left to attack.');
  }
  const attack = forecast(s, 'foe', kind, 'body', 0, null);
  s.asked = true;
  s.actionsLeft = 0;
  const plan = s.guards[0];
  const row = (id, name, reason, guard) => {
    const x = forecast(s, 'foe', kind, 'body', 0, guard && { ...guard, force: s.flags.force });
    return {
      id, name, pool: guard ? x.defense?.pool || 0 : attack.soak, difficulty: guard ? x.defense?.difficulty || 0 : 6,
      chance: x.unhurt, stopped: x.stopped, counter: x.counter, wound: x.wound, allowed: !reason, reason: reason || '',
      clip: guard ? `foe-strike-${id.split('+')[0]}` : 'foe-strike-hit',
    };
  };
  const ready = plan && canGuard(s, s.hero, plan.id, kind, 'body', plan.step, plan.prior);
  const options = [
    ...GUARDS.map((id) => {
      const mine = ready && plan.id === id;
      const reason = mine ? null : guardRefusal(s, id) || (kind === 'crush' ? 'Held fast. Break free first.' : null);
      return row(id, title(id), reason, mine ? plan : { id, step: 0, prior: 0 });
    }),
    row('soak', 'Trust the soak', ready ? 'Your guard is already up.' : null, null),
  ];
  const combined = COMBINED.map(([g, then]) => {
    const { reason, rows } = planSteps(s, readSteps([g, then]), true);
    return { ...row(`${g}+${then}`, `${title(g)} + ${then}`, reason, { id: g, step: 1, prior: 0 }), steps: rows };
  });
  const auto = ready ? plan.id : s.hero.acted || inClinch(s) ? 'soak' : null;
  return {
    state: s, events: ev,
    intent: kind === 'crush' ? { id: 'crush', text: 'It crushes you in the clinch.' } : { id: 'strike', text: 'It swings at you.' },
    asks: {
      attack: {
        id: kind, name: kind === 'crush' ? 'Crush' : 'Attack', pool: attack.pool, difficulty: kind === 'crush' ? 0 : attack.difficulty,
        chance: attack.chance, wound: attack.wound, damage: attack.damage, damageKind: attack.damageKind, soak: attack.soak,
      },
      options, combined, auto,
    },
  };
}
/** Finishes the enemy's attack. `id` comes from asks.options or asks.combined. */
export function answer(state, id, { rng } = {}) {
  if (state.turn !== 'foe' || !state.asked) illegal('Nothing to answer.');
  const s = clone(state, rng);
  const ev = [];
  const h = s.hero;
  const kind = inClinch(s) ? 'crush' : 'strike';
  let guard = null;
  const plan = s.guards[0];
  if (plan && canGuard(s, h, plan.id, kind, 'body', plan.step, plan.prior)) {
    if (id !== undefined && id !== plan.id) illegal('Your guard is already up.');
    guard = s.guards.shift();
  } else if (id !== 'soak' && id !== undefined) {
    const steps = readSteps(String(id).split('+'));
    if (steps.length > 1) {
      const { reason } = planSteps(s, steps, true);
      if (reason) illegal(reason);
      s.asked = false;
      declare(s, ev, steps, steps.every((x) => GUARDS.includes(x.id)));
      guard = s.guards.shift();
    } else {
      if (!GUARDS.includes(id)) illegal(`Unknown answer: ${id}`);
      const reason = guardRefusal(s, id) || (kind === 'crush' ? 'Held fast. Break free first.' : null);
      if (reason) illegal(reason);
      guard = { id, step: 0, prior: 0 };
      h.acted = true;
    }
  }
  s.asked = false;
  s.foe.acted = true;
  const { defended } = exchange(s, ev, 'foe', kind, 'body', 0, guard);
  if (defended) s.flags.defended = true;
  advance(s, ev);
  return { state: s, events: ev };
}

/** Plain sentences for the help texts. `when` says which moment they belong to. */
export const RULE_LINES = [
  { when: 'roll', text: 'You roll ten-sided dice. Every die that reaches the difficulty is a success, and every 1 takes one success away.' },
  { when: 'roll', text: 'A 10 is a success and brings one more die. This holds for actions, never for damage or soak.' },
  { when: 'difficulty', text: 'The usual difficulty is 6. The sword in your hand makes you harder to hit, so its attacks need a 7.' },
  { when: 'soak', text: 'Successes left over after the defense become extra damage dice. The victim then rolls Stamina and armour, and each success stops one wound.' },
  { when: 'chain', text: 'You can combine two to four actions. The first loses one die and gains one difficulty, the second two of each, and so on.' },
  { when: 'aim', text: 'Smaller targets are harder to hit. The head adds 2 to the difficulty and gives one more damage die.' },
  { when: 'botch', text: 'No success and at least one 1 is a botch. You stumble and lose one die on your next attack.' },
  { when: 'feed', text: 'Clinch first. From the next round on you can bite or drink, and drinking gives you one blood.' },
  { when: 'blood', text: 'One blood heals one level or wakes Potence. You can spend two blood each round.' },
  { when: 'will', text: 'One Willpower gives your next action a sure success, or lets you ignore your wounds for a round. You can spend one each round.' },
];
