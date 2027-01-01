// How it plays: the round as a line of turns, the screen with its garnets, and the odds.
import { $, $$, el, icon, phone, short } from "./kit.js";

// Version 1.4.0, 100 seeds per encounter. Each strategy starts fresh in 53 encounters, including 20 boss fights.
const LEVELS = ["Story", "Standard", "Ruthless"];
const WINS = [
  ["New to the game", [5077, 4922, 4567], 5300],
  ["Average", [5189, 5108, 4948], 5300],
  ["Expert", [5228, 5146, 5085], 5300],
  ["New, against a boss", [1930, 1868, 1687], 2000],
];
const STEPS = [["world", "Walk"], ["strike", "Fight"], ["play", "You act"], ["parry", "They act"], ["scroll", "Rest"]];

export default function how(app) {
  const page = $("#how");

  // The night: five steps in the shape of the game's own turn order.
  const night = $("[data-panel=night]", page), order = $(".order", night), steps = $$("li", order);
  let step = 0;
  const strip = el("div.strip", { role: "group", "aria-label": "Steps of the night" }, STEPS.map(([sign, name], n) => el("button", { onclick: () => app.go(`#how/night/${n + 1}`), "aria-label": `${n + 1}. ${name}` }, el("i", null, icon(sign)), name)));
  const onward = el("button.button", { onclick: () => app.go(step === steps.length - 1 ? "#play" : `#how/night/${step + 2}`) });
  order.before(strip);
  night.append(el("p.acts", null, onward));

  function turn(n) {
    step = Math.min(steps.length - 1, Math.max(0, n));
    steps.forEach((one, k) => one.classList.toggle("on", k === step));
    $$("button", strip).forEach((one, k) => (k === step ? one.setAttribute("aria-current", "step") : one.removeAttribute("aria-current")));
    onward.replaceChildren(step === steps.length - 1 ? "Try it yourself" : "Next", icon("right"));
    const [kind, name] = steps[step].dataset.clip.split(":");
    if (kind === "scene") app.fight.leave(), app.clips.show(name);
    // The opening is narrow beside the text: one fighter fits. Above the text both do.
    else app.fight.show(name, phone() ? {} : { focus: [name.startsWith("foe") ? 0.61 : 0.36, 0.45] });
  }

  // The screen: garnets on the picture, words beside it. Either one lights the other.
  const shots = $(".shots", page), figures = $$("figure", shots);
  const choose = (name) => {
    figures.forEach((figure) => figure.classList.toggle("on", figure.dataset.shot === name));
    $$("button", tabs).forEach((one) => one.setAttribute("aria-pressed", String(one.dataset.shot === name)));
  };
  const tabs = el("div.shot-tabs", { role: "group", "aria-label": "Which window" }, figures.map((figure) => el("button", { "data-shot": figure.dataset.shot, onclick: () => choose(figure.dataset.shot) }, figure.dataset.label)));
  shots.before(tabs);
  for (const figure of figures) {
    const image = $("img", figure), frame = el("div", { "--shape": image.getAttribute("width") / image.getAttribute("height") });
    image.replaceWith(el("div.glass", null, frame));
    frame.append(image);
    $$("p", figure).forEach((line, n) => {
      const [x, y] = line.dataset.at.split(",");
      const spot = el("button.spot", { style: `left:${x}%;top:${y}%`, "aria-label": line.textContent.trim() }, String(n + 1));
      const light = (on) => () => (spot.classList.toggle("lit", on), line.classList.toggle("lit", on));
      line.dataset.n = n + 1;
      for (const one of [spot, line]) one.addEventListener("pointerenter", light(true)), one.addEventListener("pointerleave", light(false));
      spot.addEventListener("focus", light(true));
      spot.addEventListener("blur", light(false));
      frame.append(spot);
    });
  }
  choose("combat");

  // How hard: a hundred garnets, one for each fight.
  const odds = $(".odds", page), table = $(".settings", page);
  let level = 1, who = 0;
  const switchOf = (label, names, pick, extra = "") => el(`div.switch${extra}`, { role: "group", "aria-label": label }, names.map((name, n) => el("button", { onclick: () => (pick(n), count()) }, name)));
  const levels = switchOf("Setting", LEVELS, (n) => (level = n));
  const whos = switchOf("Player", WINS.map(([name]) => name), (n) => (who = n), ".who");
  const gems = el("div.hundred", { "aria-hidden": "true" }, Array.from({ length: 100 }, (_, k) => el("i", { "--k": k })));
  const score = el("p.score", { role: "status" });
  odds.append(el("div.switches", null, levels, whos, score), gems);
  function count() {
    const [, victories, total] = WINS[who];
    const won = Math.round(victories[level] * 100 / total);
    score.title = victories[level] + " wins in " + total + " simulations";
    $$("button", levels).forEach((one, n) => one.setAttribute("aria-pressed", String(n === level)));
    $$("button", whos).forEach((one, n) => one.setAttribute("aria-pressed", String(n === who)));
    $$("i", gems).forEach((one, n) => one.classList.toggle("won", n < won));
    score.replaceChildren(el("b", null, String(won)), " of 100 fights won");
    $$("tr", table).forEach((row) => [...row.children].forEach((cell, n) => cell.classList.toggle("chosen", n === level + 1)));
  }
  count();

  // Bosses: cards that lie face down.
  for (const [n, item] of $$(".cards li", page).entries()) {
    const face = el("span.face", { "aria-hidden": "true" }, item.textContent);
    const card = el("button.card", { "aria-pressed": "false", "aria-label": `Rule ${n + 1}, face down` }, el("span.back", null, "Turn over"), face);
    card.addEventListener("click", () => {
      const open = card.getAttribute("aria-pressed") !== "true";
      card.setAttribute("aria-pressed", String(open));
      card.setAttribute("aria-label", open ? face.textContent : `Rule ${n + 1}, face down`);
    });
    item.replaceChildren(card);
  }

  // Fewer clicks: a small stone for every click.
  let k = 0;
  for (const row of $$(".pips tbody tr", page))
    [...row.children].slice(1, 3).forEach((cell, side) => {
      const clicks = parseInt(cell.textContent, 10);
      if (clicks) cell.replaceChildren(el("b.count", null, String(clicks)), ...Array.from({ length: clicks }, () => el(side ? "i.aim" : "i", { "--k": k++ % 24, "aria-hidden": "true" })));
    });

  const SCENES = { everything: "london-c", keys: "prague-c", bosses: ["mines-c", 0.655], goals: ["throne-a", 0.64], clicks: "newyork-a", rules: "vienna-a" };
  const share = () => Number($(".panel.on", page)?.dataset.open || 0);
  return {
    title: () => $("[aria-selected=true]", page)?.textContent || "How it plays",
    enter(tab = "night", extra) {
      app.tab(page, tab, "night");
      if ($(".panel.on", page) === night) turn((parseInt(extra, 10) || 1) - 1);
      else if (share()) app.fight.leave(), app.clips.show(...[SCENES[tab] || "prague-a"].flat().map((v, n) => (n ? { at: v } : v)));
    },
    key(event) {
      const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!by) return;
      if (night.classList.contains("on")) return steps[step + by] && app.go(`#how/night/${step + by + 1}`), true;
      if ($("[data-panel=screen]", page).classList.contains("on")) {
        const now = figures.findIndex((figure) => figure.classList.contains("on"));
        return choose(figures[(now + by + figures.length) % figures.length].dataset.shot), true;
      }
    },
    share,
    window: () => (share() > 0.2 && !short() ? 27 : 0),
  };
}
