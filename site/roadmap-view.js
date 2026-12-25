// Draws what roadmap.js says: the Roadmap page, the strip on the front page and the known
// problems on the bug page. It runs before site.js, so what it draws also rises into view.
(() => {
  const map = window.ROADMAP;
  if (!map) return;

  const make = (tag, attributes = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    node.append(...children.filter((child) => child !== null && child !== undefined));
    return node;
  };
  const list = (items) => make("ul", { class: "bullets" }, ...items.map((item) => make("li", {}, item)));
  const fill = (id, ...nodes) => document.getElementById(id)?.replaceChildren(...nodes);
  const count = (phases, state) => phases.filter((phase) => phase[1] === state).length;
  const track = (phases) => {
    const bar = make("div", { class: "bar-track", "aria-hidden": "true" });
    for (const state of ["done", "part"]) {
      const piece = make("i", { class: state });
      piece.style.width = `${(count(phases, state) / phases.length) * 100}%`;
      bar.append(piece);
    }
    return bar;
  };
  const tally = (phases) => {
    const parts = [`${count(phases, "done")} of ${phases.length} steps done`];
    if (count(phases, "part")) parts.push(`${count(phases, "part")} partly done`);
    if (count(phases, "todo")) parts.push(`${count(phases, "todo")} not started`);
    return parts.join(" · ");
  };
  const fold = (title, items) =>
    items.length
      ? make("details", {}, make("summary", {}, `${title} `, make("em", {}, `(${items.length})`)), list(items))
      : null;

  // Front page strip.
  for (const [id, words] of Object.entries(map.summary)) {
    const spot = document.getElementById(`sum-${id}`);
    if (spot) spot.textContent = words;
  }
  for (const spot of document.querySelectorAll("[data-updated]")) spot.textContent = `Last updated ${map.updated}`;

  // Right now, next, later.
  fill("now-list", list(map.now));
  fill("next-list", list(map.next));
  fill("later-list", list(map.later));

  // Everything added together.
  const every = map.streams.flatMap((stream) => stream.phases);
  fill("total", track(every), make("p", {}, `${tally(every)}. A step can be a day of work or several weeks of it.`));

  fill(
    "streams",
    ...map.streams.map((stream) =>
      make(
        "article",
        { class: "stream", id: stream.id },
        make(
          "header",
          {},
          make("h3", {}, stream.title),
          make("span", { class: `status ${stream.status}` }, stream.label),
        ),
        make("p", { class: "goal" }, stream.goal),
        make("p", { class: "why" }, stream.why),
        track(stream.phases),
        make("p", { class: "count" }, tally(stream.phases)),
        make(
          "ul",
          { class: "phases" },
          ...stream.phases.map(([name, state, note]) =>
            make(
              "li",
              { class: state },
              make("span", {
                class: `pip ${state}`,
                role: "img",
                "aria-label": { done: "Done", part: "Partly done", todo: "Not started" }[state],
              }),
              make("div", {}, name, note ? make("small", {}, note) : null),
            ),
          ),
        ),
        fold("What is done", stream.done),
        fold("What is left", stream.left),
        fold("Known problems", stream.known),
      ),
    ),
  );

  fill(
    "open-questions",
    ...map.open.map(([title, words]) => make("div", { class: "card" }, make("h3", {}, title), make("p", {}, words))),
  );
  fill("decided", list(map.decided));
  fill(
    "log",
    ...map.updates.map(([date, title, items]) =>
      make("li", {}, make("time", {}, date), make("div", {}, make("h3", {}, title), list(items))),
    ),
  );

  // The bug page shows what is known already, so nobody writes it up twice.
  fill(
    "known-list",
    ...map.streams
      .filter((stream) => stream.known.length)
      .map((stream) =>
        make(
          "details",
          { class: "ask" },
          make("summary", {}, `${stream.title} `, make("em", {}, `(${stream.known.length})`)),
          list(stream.known),
        ),
      ),
  );

  // A link to one area arrives before the area is drawn, so go there now.
  if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
})();
