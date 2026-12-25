// The world: five places, a few living pictures of each, and a road that fills with blood on the way.
import { $, $$, el, short, rem, length } from "./kit.js";
import { scenesOf } from "./clips.js";

export const PLACES = [
  ["prague", "Prague"], ["mines", "The Silver Mines"], ["vienna", "Vienna"], ["london", "London"], ["newyork", "New York"],
];

export default function world(app) {
  const page = $("#world"), box = $(".places", page), road = $(".road", page), dots = $(".dots", page), caption = $(".caption", page);
  let place = "prague", at = 0, views = scenesOf(place);

  for (const [id, name] of PLACES) road.append(el("li", null, el("a", { href: `#world/${id}`, "data-id": id }, name)));

  const link = (to, n) => `#world/${to}/${n + 1}`;
  const step = (by) => {
    const index = PLACES.findIndex(([id]) => id === place);
    if (views[at + by]) return app.go(link(place, at + by));
    const next = PLACES[(index + by + PLACES.length) % PLACES.length][0];
    app.go(link(next, by > 0 ? 0 : scenesOf(next).length - 1));
  };
  $$("[data-view]", page).forEach((button) => button.addEventListener("click", () => step(Number(button.dataset.view))));
  $("#bare").addEventListener("click", () => bare(true));

  // Only the picture: the rest cannot be reached until any click, H or Escape brings it back.
  const back = $(".back", page), covered = [$(".top"), $(".bar"), ...$$("#world > :not(.back)")];
  const out = (event) => {
    event.preventDefault();
    event.stopPropagation();
    bare(false);
  };
  function bare(on) {
    if (on === document.documentElement.classList.contains("bare")) return;
    document.documentElement.classList.toggle("bare", on);
    covered.forEach((part) => (part.inert = on));
    app.layout();
    if (on) addEventListener("click", out, true);
    else removeEventListener("click", out, true);
    (on ? back : $("#bare")).focus({ preventScroll: true });
  }

  // A swipe over the picture turns to the next one.
  let start = null;
  page.addEventListener("touchstart", (event) => (start = event.touches.length === 1 ? [event.touches[0].clientX, event.touches[0].clientY] : null), { passive: true });
  page.addEventListener("touchend", (event) => {
    if (!start) return;
    const dx = event.changedTouches[0].clientX - start[0], dy = event.changedTouches[0].clientY - start[1];
    if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.6) step(dx < 0 ? 1 : -1);
  });

  return {
    title: () => PLACES.find(([id]) => id === place)[1],
    enter(id, number) {
      const known = PLACES.some(([one]) => one === id);
      const moved = known && id !== place;
      if (known) place = id;
      views = scenesOf(place);
      at = Math.min(Math.max(0, (parseInt(number, 10) || 1) - 1), Math.max(0, views.length - 1));
      const index = PLACES.findIndex(([one]) => one === place), view = views[at];
      $$("article", box).forEach((one) => one.classList.toggle("on", one.dataset.place === place));
      $$("a", road).forEach((one, n) => {
        one.classList.toggle("past", n <= index);
        if (n === index) one.setAttribute("aria-current", "true");
        else one.removeAttribute("aria-current");
      });
      road.style.setProperty("--way", index / (PLACES.length - 1));
      dots.replaceChildren(...views.map((one, n) => el("button", { "aria-label": one.title, "data-tip": one.title, "aria-current": n === at ? "true" : null, onclick: () => app.go(link(place, n)) })));
      if (view) {
        caption.replaceChildren(view.title, el("span.hidden", null, `. ${view.alt}`));
        app.clips.show(view.name);
        const next = views[at + 1] || scenesOf(PLACES[(index + 1) % PLACES.length][0])[0];
        if (next) setTimeout(() => app.clips.ahead(next.name), 900);
      }
      return moved;
    },
    key(event) {
      if (event.key === "ArrowRight") return step(1), true;
      if (event.key === "ArrowLeft") return step(-1), true;
      if (event.key === "h" || event.key === "H") return bare(!document.documentElement.classList.contains("bare")), true;
      if (event.key === "Escape" && document.documentElement.classList.contains("bare")) return bare(false), true;
    },
    leave: () => bare(false),
    // In a low window the picture stands behind the words, with the road under it.
    window: () => (short() ? (1 - (length("--top") + length("--bar") + 3.6 * rem()) / innerHeight) * 100 : 40),
    shape({ W, H, top, bar }) {
      if (document.documentElement.classList.contains("bare")) return { keep: () => false, view: [0, 0, W, H] };
      const one = rem(), text = box.getBoundingClientRect(), band = H - bar - 7.1 * one, hint = $(".world-note").getBoundingClientRect();
      return {
        keep: (x, y) => y < top - 6 || y > band + 14 - (x > hint.left - 26 && x < hint.right + 40 ? 1.7 * one : 0) || (x < text.right + 26 + Math.sin(y / 60) * 22 && y > text.top - 22 + Math.sin(x / 90) * 16),
        view: [0, top * 0.5, W, band - top * 0.5 + 60],
      };
    },
  };
}
