// The page is one marble slab. Every section is a shape cut out of it, with the game behind.
import { createStage } from "./stage.js";
import { createClips, scenesOf } from "./clips.js";
import { createFightView } from "./fightview.js";
import { $, $$, el, icon, word, clamp, wait, phone, short, rem, length, enter } from "./kit.js";
import world, { PLACES } from "./world.js";
import how from "./how.js";
import road from "./road.js";
import report from "./report.js";
import play from "./play.js";

const root = document.documentElement;
// The script is here, so the plain page is not needed, even if it was shown on the way.
clearTimeout(window.giveUp);
root.classList.add("live");

const ORDER = ["home", "world", "play", "download", "how", "roadmap", "report"];
const TITLE = document.title;
const OLD = { install: "download", setup: "download", gallery: "world", features: "how/everything", faq: "download/faq", top: "home" };

// The boxes go by name: where site data is blocked, even looking at them is an error.
const recall = (box, key) => {
  try {
    return window[box].getItem(key);
  } catch {
    return null;
  }
};
const store = (box, key, value) => {
  try {
    window[box].setItem(key, value);
  } catch {}
};

const calmer = matchMedia("(prefers-reduced-motion: reduce)");
const wish = recall("localStorage", "effects");
let quiet = wish ? wish === "off" : calmer.matches;
root.classList.toggle("quiet", quiet);

let stage = null;
try {
  stage = createStage($("#stage"), { quiet });
} catch (problem) {
  console.warn("The stage could not be built.", problem);
}
if (!stage) root.classList.add("flat");

// In this order over the line: the stone, the silver, the sharp stone, and the films last.
const slab = stage;
const stone = slab?.load({ slab: "art/slab-s.webp", bump: "art/slab-n.webp", veins: "art/slab-v.webp", chip: "art/chip.webp", chipBump: "art/chip-n.webp" });
const silver = stone?.then(() => Promise.allSettled([slab.silver.loadTitle("art/", "stack"), slab.silver.load("art/")]));
const loaded = silver?.then(() => slab.load({ slab: "art/slab.webp" }));

const app = {
  stage,
  get quiet() {
    return quiet;
  },
  here: "",
  go(to) {
    if (location.hash === to) route();
    else location.hash = to;
  },
  tab(page, name, first) {
    if (!$(`.panel[data-panel="${CSS.escape(name)}"]`, page)) name = first;
    const before = $(".panel.on", page)?.dataset.panel;
    $$(".panel", page).forEach((panel) => panel.classList.toggle("on", panel.dataset.panel === name));
    $$("[role=tab]", page).forEach((tab) => {
      const on = tab.dataset.tab === name;
      tab.setAttribute("aria-selected", String(on));
      tab.tabIndex = on ? 0 : -1;
      const row = tab.parentElement;
      if (on && row.scrollWidth > row.clientWidth) row.scrollTo({ left: tab.offsetLeft - (row.clientWidth - tab.offsetWidth) / 2, behavior: quiet ? "auto" : "smooth" });
    });
    return before !== name;
  },
  layout: () => layout({}),
};
app.clips = createClips(stage, loaded);
app.fight = createFightView(stage, app.clips);
app.clips.still(quiet);
app.fight.still(quiet);

/* Home: the cover. Its five garnets are the five places. */
const GEMS = [0, 1, 2, 3, 4]; // top, left, middle, right, foot
function home() {
  const page = $("#home"), gates = $(".gates", page);
  const view = el("a.vista", { href: "#world/prague" });
  gates.before(view);
  let at = 0, clock = 0, hold = false, near = 0;
  const buttons = PLACES.map(([id, name], n) => {
    const show = () => ((hold = true), pick(n)), free = () => ((hold = false), (clock = 0));
    return el("a.gate", { href: `#world/${id}`, "aria-label": name, "data-side": n === 1 ? "left" : null, onpointerenter: show, onfocus: show, onpointerleave: free, onblur: free }, el("span", null, name));
  });
  gates.append(...buttons);
  gates.hidden = true;
  view.addEventListener("pointerenter", () => (hold = true));
  view.addEventListener("pointerleave", () => (hold = false));

  function pick(n) {
    const [id, name] = PLACES[n], scene = scenesOf(id)[0];
    if (!scene) return;
    at = n;
    clock = 0;
    view.href = `#world/${id}/1`;
    view.replaceChildren(word(name), el("span", null, scene.title), el("b", null, "Look around", icon("right")));
    app.clips.show(scene.name);
    const next = scenesOf(PLACES[(n + 1) % PLACES.length][0])[0];
    if (next) setTimeout(() => app.here === "home" && app.clips.ahead(next.name), 1500);
  }
  const place = () => {
    const [W, H] = stage.size;
    const away = !stage.silver.ready || short();
    if (gates.hidden !== away) gates.hidden = away;
    buttons.forEach((button, n) => {
      const spot = stage.silver.gem(GEMS[n], W, H);
      if (spot) button.style.transform = `translate(${spot[0].toFixed(1)}px,${spot[1].toFixed(1)}px)`;
    });
  };
  stage?.onFrame((dt, time) => {
    if (app.here !== "home") return;
    place();
    stage.silver.glows(GEMS.map((_, n) => (n === at ? 1 : 0.16 + 0.12 * Math.max(0, Math.sin(time * 1.1 - n * 0.9)))));
    if (hold || quiet || phone() || navigator.connection?.saveData) return;
    clock += dt;
    if (clock > 9) pick((at + 1) % PLACES.length);
  });
  return {
    title: () => "",
    enter: () => pick(at),
    shape({ W, H, top, bar, one }) {
      const title = $(".title-box", page).getBoundingClientRect();
      if (short()) return strip({ W, H, top, open: 0 });
      if (phone()) {
        const open = length2("--window");
        return { ...strip({ W, H, top, open }), silver: { x: W / 2, y: top + open * 0.45, h: Math.min(open * 1.02, W * 1.2), z: 40 } };
      }
      const words = $(".cover-words", page).getBoundingClientRect();
      const h = Math.min(0.66 * H, H - top - bar + 10), x = Math.max(title.right + 0.17 * h, words.right + 0.27 * h);
      const edge = x + 0.02 * W;
      return {
        keep: (px, py) => !(px > edge + W * 0.035 * wave(py / H) && py > top + 4 && py < H - bar + 12 && px < W - 20),
        view: [edge - W * 0.06, 0, W - edge + W * 0.06, H],
        silver: { x, y: top + (H - top - bar) * 0.5, h, z: 60 },
        edge,
      };
    },
    window: () => (short() ? 0 : 40),
  };
}
const wave = (t) => Math.sin(t * 5.2 + 0.4) + Math.sin(t * 13 + 1) * 0.45;
const length2 = (name) => parseFloat(root.style.getPropertyValue(name)) || 0;

/* Shapes that several sections share */
function strip({ W, H, top, open }) {
  if (open < 20) return { keep: () => true, view: null };
  return { keep: (x, y) => y < top - 8 || y > top + open - 14 + Math.sin(x / 60) * 10, view: [0, top * 0.6, W, open + top * 0.4 + 50] };
}
function side({ W, H, top, bar, one, share }) {
  if (!share) return { keep: () => true, view: null, edge: W };
  const edge = Math.min(W * (1 - share), (1 - share) * 106 * one);
  return { keep: (x, y) => !(x > edge + 0.012 * W * wave(y / H) && y > top - 2 && y < H - bar + 12 && x < W - 16), view: [edge - 0.02 * W, 0, W - edge + 0.035 * W, H], edge };
}

const download = () => ({
  title: () => "Download",
  enter(sub) {
    app.tab($("#download"), sub || "steps", "steps");
    app.clips.show("throne-a");
  },
  share: () => 0.38,
  window: () => (short() ? 0 : 20),
});

const sections = {};
let press = null, blooded = false;

/** Cut the stone to the shape of this section and send the silver to its place. */
function layout({ from, instant }) {
  const section = sections[app.here];
  if (!section) return;
  const W = innerWidth, H = innerHeight, one = rem(), top = length("--top"), bar = length("--bar"), small = phone();
  const share = section.share ? section.share() : 0;
  const open = small && !root.classList.contains("bare") ? ((section.window?.() || 0) * H) / 100 : 0;
  root.style.setProperty("--window", `${Math.round(open)}px`);
  const size = { W, H, top, bar, one, share };
  if (!small && section.share) root.style.setProperty("--open", share ? (1 - side(size).edge / W).toFixed(4) : "0");
  else root.style.removeProperty("--open");
  const bare = root.classList.contains("bare");
  const shape = bare ? sections.world.shape(size) : small && app.here === "world" && short() ? beside(size) : small ? { ...(section.shape && app.here === "home" ? section.shape(size) : strip({ ...size, open })) } : section.shape ? section.shape(size) : side(size);

  if (!stage) {
    const box = $(".plain").style, view = shape.view;
    $(".plain").hidden = !view;
    if (view) {
      const x = open || (app.here === "world" && !shape.foot) ? 0 : (shape.edge || view[0]) + 8, y = bare ? 0 : top;
      const foot = bare ? H : shape.foot || (small ? top + open : H - bar - (app.here === "world" ? 6.6 * one : one));
      Object.assign(box, { left: `${x}px`, top: `${y}px`, width: `${W - x - (small || bare ? 0 : one)}px`, height: `${foot - y}px` });
      box.display = "";
    } else box.display = "none";
    return;
  }
  // As long as the stone is not to be seen, everything goes to its place at once.
  const now = instant || quiet || !root.classList.contains("stone");
  if (shape.view) stage.worldRect(...shape.view, now);
  stage.setShape(shape.keep, { from: from || [W * 0.6, H * 0.5], instant: now });
  stage.silver.place(shape.silver ? { roll: 0, yaw: 0, tilt: 0, show: 1, ...shape.silver } : { x: 2.45 * one, y: top / 2 + 0.1 * one, h: 3.1 * one, z: 24, yaw: 0, tilt: 0, roll: 0, show: bare ? 0 : 1 }, now);
  if (app.here === "home") {
    const box = $(".title-box").getBoundingClientRect();
    stage.silver.title({ x: box.left + box.width / 2, y: box.top + box.height / 2, w: box.width, z: small ? 90 : 74, show: 1 }, now);
  } else stage.silver.title({ show: 0 }, now), stage.silver.glows([0, 0, 0, 0, 0]);
  calm();
}
function calm() {
  if (!stage) return;
  const parts = [$(".top .side"), ...$$("[data-calm]", $(`#${app.here}`))].map((part) => part.getBoundingClientRect()).filter((r) => r.width > 4 && r.height > 4).map((r) => [r.left - 8, r.top - 6, r.width + 16, r.height + 12]);
  if (app.here !== "home") parts.splice(1, 0, [0, 0, 4.6 * rem(), length("--top") * 0.8]);
  stage.calm(parts);
}

let back = ""; // the last address that was a place on the page
function read(hash) {
  let words = "";
  try {
    words = decodeURIComponent(hash.slice(1));
  } catch {}
  if (Object.hasOwn(OLD, words)) words = OLD[words];
  const [name, sub, extra] = words.split("/");
  return [name === "about" || name === "content" || Object.hasOwn(sections, name) ? name : "home", sub, extra];
}
function route(first) {
  const [name, sub, extra] = read(location.hash), about = $("#about");
  if (name === "about" || name === "content") {
    if (!app.here) enterSection("home", undefined, undefined, true);
    if (name === "about" && !about.open) (about.returnValue = ""), about.showModal();
    return;
  }
  back = location.hash;
  if (about.open) about.close("moved");
  enterSection(name, sub, extra, first);
}

function enterSection(name, sub, extra, first) {
  const changed = name !== app.here, before = app.here;
  if (changed) sections[before]?.leave?.();
  app.here = name;
  root.dataset.at = name;
  for (const page of $$(".page")) {
    const on = page.id === name;
    page.classList.toggle("on", on);
    page.inert = !on;
  }
  $$(".bar [data-go]").forEach((slot) => (slot.dataset.go === name ? slot.setAttribute("aria-current", "page") : slot.removeAttribute("aria-current")));
  if (name !== "play" && name !== "how") app.fight.leave();
  const panel = () => $(".page.on .panel.on")?.dataset.panel;
  const was = panel(), moved = sections[name].enter(sub, extra) || was !== panel();
  const title = sections[name].title?.();
  document.title = title ? `${title} · Redemption Gate` : TITLE;
  if (document.activeElement?.closest("[inert]")) $("#content").focus({ preventScroll: true });
  if (first) return;
  const page = $(`#${name}`);
  if (changed) page.scrollTop = 0;
  layout({ from: press });
  if (changed || moved) enter(changed ? page : $(".panel.on", page) || page, changed && !quiet ? 210 : 30);
  if (changed && stage && !quiet) {
    stage.petals.gust(ORDER.indexOf(name) > ORDER.indexOf(before) ? -520 : 520);
    if (name === "home") setTimeout(() => stage?.silver.glint(), 700);
  }
  press = null;
}

/* Tooltips stand beside the thing. The first one waits, the next one does not. */
function tips() {
  const tip = $(".tip");
  let timer = 0, last = 0, owner = null;
  const hide = () => {
    clearTimeout(timer);
    if (!tip.hidden) last = performance.now();
    tip.hidden = true;
    owner = null;
  };
  const show = (what) => {
    const { tip: text, tipMore: more } = what.dataset;
    tip.replaceChildren(more ? el("b", null, text) : text, more ? el("small", null, more) : "");
    tip.hidden = false;
    const at = what.getBoundingClientRect(), box = tip.getBoundingClientRect(), gap = 10;
    const above = at.top - box.height - gap > 6;
    tip.style.left = `${clamp(at.left + at.width / 2 - box.width / 2, 8, innerWidth - box.width - 8)}px`;
    tip.style.top = `${above ? at.top - box.height - gap : Math.min(at.bottom + gap, innerHeight - box.height - 6)}px`;
  };
  const start = (event) => {
    const what = event.target.closest?.("[data-tip]");
    if (what === owner) return;
    hide();
    if (!what || event.pointerType === "touch") return;
    owner = what;
    timer = setTimeout(show, performance.now() - last < 350 ? 0 : 200, what);
  };
  document.addEventListener("pointerover", start);
  document.addEventListener("focusin", (event) => event.target.matches?.(":focus-visible") && start(event));
  document.addEventListener("focusout", hide);
  document.addEventListener("pointerdown", hide);
  addEventListener("blur", hide);
}

function controls() {
  addEventListener("hashchange", () => route());
  const typing = (node) => node?.closest?.("input, textarea, select, [contenteditable]");

  addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || $("dialog[open]") || typing(event.target)) return;
    const tab = event.target.closest?.("[role=tab]");
    if (tab) {
      const all = $$("[role=tab]", tab.closest("[role=tablist]")), at = all.indexOf(tab);
      const to = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[event.key];
      if (to !== undefined) {
        const next = all[(to + all.length) % all.length];
        event.preventDefault();
        next.click();
        return next.focus();
      }
      if (event.key === " ") return event.preventDefault(), tab.click();
    }
    if (sections[app.here].key?.(event)) return event.preventDefault();
    if (event.shiftKey) return;
    const slot = "123456".includes(event.key) && event.key.length === 1 ? $$(".slot")[event.key - 1] : event.key.toLowerCase() === "d" && app.here !== "play" ? $(".medal") : null;
    if (slot) return app.go(slot.getAttribute("href"));
    if (event.key === "Escape" && app.here !== "home") app.go("#home");
  });

  // One turn of the wheel, one section. Lists that can scroll keep the wheel for themselves.
  let sum = 0, locked = 0, quietSince = 0;
  addEventListener("wheel", (event) => {
    if (event.ctrlKey || phone() || $("dialog[open]") || root.classList.contains("bare")) return;
    const now = performance.now(), gap = now - quietSince;
    quietSince = now;
    for (let node = event.target; node && node !== document.body; node = node.parentElement)
      if (node.scrollHeight > node.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(node).overflowY)) return;
    if (gap > 180) sum = 0;
    if (now < locked || (now < locked + 900 && gap < 180)) return;
    sum += event.deltaMode ? event.deltaY * 30 : event.deltaY;
    if (Math.abs(sum) < 50) return;
    const to = ORDER.indexOf(app.here) + Math.sign(sum);
    sum = 0;
    if (!ORDER[to]) return;
    locked = now + 650;
    app.go(`#${ORDER[to]}`);
  }, { passive: true });

  addEventListener("pointermove", (event) => {
    stage?.pointer(event.clientX, event.clientY, true);
    if (event.pointerType !== "touch" && !quiet) {
      root.style.setProperty("--px", (event.clientX / innerWidth - 0.5).toFixed(3));
      root.style.setProperty("--py", (event.clientY / innerHeight - 0.5).toFixed(3));
    }
  }, { passive: true });
  document.addEventListener("pointerleave", () => stage?.pointer(0, 0, false));
  addEventListener("pointerdown", (event) => (press = [event.clientX, event.clientY]), { passive: true });
  // Stone that carries no words can be knocked loose.
  addEventListener("click", (event) => {
    if (event.target.closest("a, button, input, textarea, label, summary, dialog, [data-calm] *, .bar")) return;
    if (!quiet && stage?.knock(event.clientX, event.clientY)) stage.jolt(0.35);
  });

  let timer = 0;
  addEventListener("resize", () => {
    clearTimeout(timer);
    layout({ instant: true });
    timer = setTimeout(() => layout({ instant: true }), 160);
  });
  document.fonts?.ready.then(calm);

  // A frame whose words go on below fades at its foot.
  const more = () => {
    for (const box of $$(".page.on :is(.scroll, .how .panel.on, .desk > *)")) box.classList.toggle("more", box.scrollHeight - box.clientHeight - box.scrollTop > 6);
  };
  const soon = () => { requestAnimationFrame(more); setTimeout(more, 500); };
  document.addEventListener("scroll", more, { capture: true, passive: true });
  document.addEventListener("toggle", soon, true);
  for (const name of ["click", "keyup", "hashchange", "resize"]) addEventListener(name, soon);
  soon();

  // Blood runs through the marble for the download.
  for (const link of $$('[href="#download"], .get .button')) {
    const run = (on) => () => stage && !quiet && stage.blood(on ? 1 : 0);
    for (const [name, on] of [["pointerenter", 1], ["focus", 1], ["pointerleave", 0], ["blur", 0], ["click", 0]]) link.addEventListener(name, run(on));
  }

  const button = $("#effects");
  const paint = () => {
    button.setAttribute("aria-pressed", String(!quiet));
    $("span", button).textContent = quiet ? "Effects off" : "Effects on";
  };
  button.addEventListener("click", () => {
    quiet = !quiet;
    store("localStorage", "effects", quiet ? "off" : "on");
    root.classList.toggle("quiet", quiet);
    stage?.quiet(quiet);
    app.clips.still(quiet);
    app.fight.still(quiet);
    paint();
  });
  paint();

  // The address stays, so that a reload comes back to this section.
  $(".skip").addEventListener("click", (event) => {
    event.preventDefault();
    $("#content").focus({ preventScroll: true });
  });

  const about = $("#about");
  about.addEventListener("close", () => {
    if (about.returnValue === "moved") return;
    if (location.hash === "#about") history.replaceState(null, "", back || `#${app.here}`);
    $('.top a[href="#about"]').focus({ preventScroll: true });
  });
  about.addEventListener("click", (event) => event.target === about && about.close());
}

/** Cut out of the slab beside the text, for a phone on its side. */
function beside({ W, H, top, bar }) {
  const edge = $(".places").getBoundingClientRect().right + 10, foot = Math.min(H - bar, $(".road").getBoundingClientRect().top) - 4;
  if (W - edge < 120) return { keep: () => true, view: null };
  return { keep: (x, y) => x < edge + 14 + Math.sin(y / 40) * 10 || y < top - 4 || y > foot, view: [edge, 0, W - edge, foot + 30], edge, foot };
}

/** The slab takes the place of its picture. */
function showStone() {
  if (!stage || root.classList.contains("stone")) return;
  stage.setShape(() => true, { instant: true });
  stage.start();
  stage.once();
  root.classList.add("stone");
  stage.petals.load("art/").then(() => slab.petals.drift(0.8, () => (app.here === "home" ? [innerWidth * 0.82, innerHeight * 0.7, innerWidth * 0.3, innerHeight * 0.3] : null))).catch(() => {});
}
const showTitle = () => stage?.silver.titleShape && root.classList.add("chrome");

/** The closed cover. Blood runs, the stone cracks, and the page falls open. */
async function opening(stage) {
  const W = innerWidth, H = innerHeight, box = $(".title-box").getBoundingClientRect();
  const wide = Math.min(W * 0.5, H * 0.72), tall = Math.min(H * 0.8, W * 1.25);
  stage.setShape(() => true, { instant: true });
  stage.silver.place({ x: W / 2, y: H * 0.54, h: tall, z: 50, yaw: -0.5, show: 0 }, true);
  stage.silver.title({ x: W / 2, y: H * 0.4, w: phone() ? box.width : wide, z: 110, show: 0 }, true);
  let skipped = false, wake = () => {};
  const skip = () => ((skipped = true), wake());
  const kinds = ["pointerdown", "keydown", "wheel", "touchstart"];
  kinds.forEach((kind) => addEventListener(kind, skip, { passive: true }));
  const pause = (ms) => (skipped ? null : Promise.race([wait(ms), new Promise((done) => (wake = done))]));
  stage.silver.place({ yaw: 0, show: 1 });
  await pause(180);
  stage.silver.title({ show: 1 });
  stage.blood(1);
  await pause(520);
  stage.silver.glint();
  stage.beat();
  await pause(620);
  stage.crack(W * 0.72, H * 0.4);
  stage.jolt(0.7);
  await pause(430);
  kinds.forEach((kind) => removeEventListener(kind, skip));
  stage.heal();
  stage.blood(0);
  stage.petals.burst(W * 0.86, H * 0.72, 26); // from the roses
}

/** roadmap.js is edited by hand. A slip in it costs the roadmap, but not the whole page. */
function roadmap() {
  try {
    return road(app);
  } catch (problem) {
    console.error(problem);
    const page = $("#roadmap"), file = "https://github.com/SepTheDevy/Redemption-gate/blob/redemption-gate/site/roadmap.js";
    $(".tabs", page).remove();
    $("[data-panel=pieces]", page).replaceChildren(el("p", null, "The roadmap could not be loaded. You can ", el("a.link", { href: file }, "read it as plain text on GitHub"), "."));
    return { title: () => "Roadmap", enter: () => (app.tab(page, "pieces", "pieces"), app.clips.show("vienna-b", { at: 0.8 })), share: () => 0.13, window: () => 0 };
  }
}

async function start() {
  window.pageStarted = true;
  window.ROADMAP ||= { streams: [] };
  Object.assign(sections, { home: home(), world: world(app), play: play(app), how: how(app), roadmap: roadmap(), report: report(app), download: download() });
  const facts = window.ROADMAP;
  if (facts.summary) {
    $$("[data-version]").forEach((one) => (one.textContent = facts.version));
    $("[data-now]").textContent = facts.summary.now;
  }
  tips();
  controls();
  route(true);

  // On a quick line the slab opens. Otherwise the words come first, and the stone and the silver join in.
  const mayOpen = () => stage && app.here === "home" && !quiet && !document.hidden && !$("dialog[open]");
  const quick = mayOpen() && !recall("sessionStorage", "opened") && (await Promise.race([silver.then(() => true), wait(Math.max(0, 2000 - performance.now()))]));
  if (quick && mayOpen() && stage.silver.ready) {
    showStone();
    showTitle();
    await opening(stage);
  }
  store("sessionStorage", "opened", "1");
  root.classList.remove("wait");
  const from = [innerWidth * 0.72, innerHeight * 0.42];
  layout({ from });
  enter($(`#${app.here}`), quiet ? 0 : 260);

  await stone;
  if (stage && !root.classList.contains("stone")) {
    showStone();
    await wait(quiet ? 0 : 350);
    layout({ from });
  }
  await silver;
  showTitle();
  window.pageReady = true;
}

start().catch((problem) => {
  console.error(problem);
  root.className = "";
  $$("[inert]").forEach((page) => (page.inert = false));
});
$("#stage").addEventListener("stagelost", () => {
  // The graphics card gave up. The page goes on with still pictures.
  app.clips.release();
  app.fight.leave();
  stage = app.stage = null;
  root.classList.remove("stone", "chrome");
  root.classList.add("flat");
  // The other files hold on to these two, so they are filled anew and not replaced.
  const anew = (old, next) => Object.defineProperties(old, Object.getOwnPropertyDescriptors(next)).still(quiet);
  anew(app.clips, createClips(null));
  anew(app.fight, createFightView(null, app.clips));
  $(".gates").hidden = true;
  if (app.here) enterSection(...read(back));
});
export { app };
