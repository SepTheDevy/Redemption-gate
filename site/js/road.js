// The roadmap. Six veins in the marble: blood where the work is done, a stone for every phase.
import { $, $$, el, icon, svg, word, phone } from "./kit.js";

const NAMES = { active: "Working on it", testing: "Being tested", paused: "Paused", parked: "Set aside", playable: "Playable", shipped: "Released" };
const STATES = { done: "Done", part: "Partly done", todo: "Not started" };

export default function road(app) {
  const page = $("#roadmap"), data = window.ROADMAP;
  const pieces = $("[data-panel=pieces]", page), next = $("[data-panel=next]", page), updates = $("[data-panel=updates]", page), open = $("[data-panel=open]", page);
  let chosen = data.streams[0].id, side = "left";

  $(".updated", page).textContent = `Updated ${data.updated}`;

  // On a phone the words stand below the list, so a tap has to bring them into view.
  const reveal = (part) => phone() && setTimeout(() => part.scrollIntoView({ block: "start", behavior: app.quiet ? "auto" : "smooth" }), 60);

  // A crooked line through the row. The same row always gets the same line.
  function vein(stream, row) {
    let seed = row * 971 + 17;
    const random = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
    const count = stream.phases.length, grey = [], twigs = [], blood = [];
    let from = [0, 5];
    const stones = stream.phases.map(([name, state, note], n) => {
      const to = [((n + 1) / count) * 97 - 1, 2.4 + random() * 5.2], bend = [];
      for (const t of [0.3, 0.62]) bend.push([from[0] + (to[0] - from[0]) * (t + random() * 0.08), from[1] + (to[1] - from[1]) * t + (random() - 0.5) * 6]);
      const line = [from, ...bend, to], text = (points) => points.map((p, k) => `${k ? "L" : "M"}${p[0].toFixed(2)} ${p[1].toFixed(2)}`).join("");
      grey.push(text(line));
      if (state !== "todo") blood.push(text(state === "done" ? line : line.slice(0, 3)));
      if (random() > 0.45) twigs.push(text([bend[0], [bend[0][0] + 1.6 + random() * 2, random() > 0.5 ? -1 : 11]]));
      from = to;
      return el("span.point", { "data-state": state, style: `left:${to[0]}%;top:${to[1] * 10}%`, "data-tip": name, "data-tip-more": [STATES[state], note].filter(Boolean).join(". ") });
    });
    const draw = (kind, d) => svg("path", { class: kind, d: d.join("") || "M0 0" });
    const box = (kind, ...paths) => svg("svg", { class: kind, viewBox: "0 0 100 10", preserveAspectRatio: "none", "aria-hidden": "true" }, ...paths);
    return el("span.vein", { "--row": row }, box("dry", draw("twig", twigs), draw("", grey)), box("wet", draw("full", blood)), stones);
  }
  const count = (stream) => stream.phases.filter(([, state]) => state === "done").length;

  const rows = data.streams.map((stream, row) => el("a.stream", { href: `#roadmap/${stream.id}`, "data-id": stream.id, onclick: () => reveal(detail) }, word(stream.title), el("span.chip", { "data-status": stream.status }, `${NAMES[stream.status] || stream.label}`), vein(stream, row), el("span.hidden", null, `${count(stream)} of ${stream.phases.length} phases done`)));
  const detail = el("div.detail.scroll", { "aria-live": "polite" });
  pieces.replaceChildren(
    el("div.left.scroll", null, el("div.streams", null, rows), el("p.key", null, Object.entries(STATES).map(([state, name]) => el("span", null, el("span.point", { "data-state": state }), name)))),
    detail,
  );

  const listed = (items, empty) => (items.length ? el("ul.gems", null, items.map((item) => el("li", null, item))) : el("p.note", null, empty));
  function show(stream) {
    const parts = {
      left: ["What is left", stream.left, () => listed(stream.left, "Nothing is planned here right now.")],
      done: ["Done", stream.done, () => listed(stream.done, "Nothing finished yet.")],
      known: ["Known problems", stream.known, () => listed(stream.known, "None that we know of.")],
      phases: ["Phases", stream.phases, () => el("ul.phases", null, stream.phases.map(([name, state, note]) => el("li", null, el("span.point", { "data-state": state }), el("span", null, el("b", null, name), el("span.hidden", null, `, ${STATES[state]}`)), note ? el("small", null, note) : null)))],
    };
    const list = el("div.list.scroll", { tabindex: "0", role: "region", "aria-label": "Details" });
    const tabs = el("div.subtabs", { role: "group", "aria-label": stream.title }, Object.entries(parts).map(([id, [name, items]]) => el("button", { "data-id": id, onclick: () => pick(id) }, name, " ", el("small", null, String(items.length)))));
    function pick(id) {
      side = id;
      $$("button", tabs).forEach((one) => one.setAttribute("aria-pressed", String(one.dataset.id === id)));
      list.replaceChildren(parts[id][2]());
      list.scrollTop = 0;
    }
    detail.replaceChildren(el("div.top-line", null, el("h3", null, word(stream.title)), el("span.chip", { "data-status": stream.status }, stream.label)), el("p.goal", null, stream.goal), el("p.note", null, stream.why), tabs, list);
    pick(side);
    rows.forEach((one) => (one.dataset.id === stream.id ? one.setAttribute("aria-current", "true") : one.removeAttribute("aria-current")));
  }

  next.append(
    el("div.three", null,
      [["Right now", data.now, data.summary.now], ["Next", data.next], ["Later", data.later]].map(([title, items]) => el("div.slab", null, el("h3", null, word(title)), el("ul.gems.scroll", null, items.map((item) => el("li", null, item)))))),
    el("p.note", null, "There are no dates here, because none have been set. Things move when they are ready."),
  );

  const story = el("div.story.scroll", { "aria-live": "polite", tabindex: "0", role: "region", "aria-label": "The update" });
  const line = el("div.line.scroll", null, data.updates.map(([date, title], n) => el("button", { onclick: () => (tell(n), reveal(story)) }, el("b", null, title), el("span", null, date))));
  updates.append(line, story);
  function tell(n) {
    const [date, title, lines] = data.updates[n];
    $$("button", line).forEach((one, k) => (k === n ? one.setAttribute("aria-current", "true") : one.removeAttribute("aria-current")));
    story.replaceChildren(el("p.note", null, date), el("h3.plainword", null, title), el("ul.gems", null, lines.map((text) => el("li", null, text))));
  }
  tell(0);

  open.append(
    el("div.two.scroll", null,
      el("div", null, el("h3", null, word("What we decided")), el("ul.gems", null, data.decided.map((text) => el("li", null, text)))),
      el("div", null, el("h3", null, word("Still undecided")), data.open.map(([title, text]) => el("p.question", null, el("b", null, title), " ", text)), el("p", null, el("a.button", { href: "#report/idea" }, icon("idea"), "Tell us what you think")))),
  );

  return {
    title: () => "Roadmap",
    enter(sub) {
      const stream = data.streams.find((one) => one.id === sub);
      if (stream) chosen = stream.id;
      app.tab(page, stream || !sub ? "pieces" : sub, "pieces");
      show(data.streams.find((one) => one.id === chosen));
      ({ next: () => app.clips.show("newyork-c"), updates: () => app.clips.show("newyork-b"), open: () => app.clips.show("mines-a") }[sub] || (() => app.clips.show("vienna-b", { at: 0.8 })))();
    },
    key(event) {
      const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      if (!by || !pieces.classList.contains("on") || document.activeElement?.closest(".scroll:not(.left)")) return;
      const now = data.streams.findIndex((one) => one.id === chosen), to = data.streams[now + by];
      if (to && rows.includes(document.activeElement)) rows[now + by].focus();
      if (to) app.go(`#roadmap/${to.id}`);
      return true;
    },
    share: () => ({ updates: 0.3, open: 0.16, next: 0.13 })[$(".panel.on", page)?.dataset.panel] || 0.13,
    window: () => 0,
  };
}
