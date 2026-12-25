// Small helpers that every part of the page uses.
import { WORDS } from "./words.js";

export const $ = (what, where = document) => where.querySelector(what);
export const $$ = (what, where = document) => [...where.querySelectorAll(what)];

/** el("button.round", { onclick, "aria-label": "Next" }, icon("right")). Text always goes in as text. */
export function el(name, props, ...kids) {
  const [tag, ...classes] = name.split(".");
  const node = document.createElement(tag || "div");
  if (classes.length) node.className = classes.join(" ");
  if (tag === "button") node.type = "button";
  for (const [key, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (key.startsWith("--")) node.style.setProperty(key, value);
    else node.setAttribute(key, value === true ? "" : value);
  }
  node.append(...kids.flat().filter((kid) => kid !== null && kid !== undefined && kid !== false));
  return node;
}

const SVG = "http://www.w3.org/2000/svg";
export function svg(tag, props, ...kids) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(props || {})) node.setAttribute(key, value);
  node.append(...kids);
  return node;
}
export const icon = (name) => svg("svg", { class: "i", "aria-hidden": "true" }, svg("use", { href: `#i-${name}` }));

/** A heading in the game's own lettering, or plain bold text when it was not traced. */
export function word(text) {
  const file = WORDS[text];
  return file ? el("img.word", { src: `art/h/${file}.svg`, alt: text }) : el("span.plainword", null, text);
}

export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
export const wait = (ms) => new Promise((done) => setTimeout(done, ms));

const narrow = matchMedia("(max-width: 880px), (max-aspect-ratio: 1/1), (max-height: 500px)");
export const phone = () => narrow.matches;
/** A phone on its side, or a small window at a high zoom. */
const low = matchMedia("(max-height: 500px)");
export const short = () => low.matches;

// The text follows the size of the window, so zooming in would shrink it again. Put most of that back.
// Zooming changes both the pixel ratio and the inner width; a move to another monitor changes only the first.
const share = () => (outerWidth > 0 && innerWidth > 0 ? outerWidth / innerWidth : 1);
/** The zoom the page was opened with, if it was clearly one of the browser's own steps. */
const opened = [1.25, 1.5, 1.75, 2, 2.5, 3].find((step) =>
  [0, 14].some((frame) => Math.abs((outerWidth - frame) / innerWidth / step - 1) < 0.01) && Math.abs((devicePixelRatio / step) * 4 - Math.round((devicePixelRatio / step) * 4)) < 0.06 && devicePixelRatio / step > 0.98) || 1;
const before = { ratio: devicePixelRatio / opened, share: share() / opened };
const fit = () => {
  if (Math.abs(devicePixelRatio - before.ratio) < 0.01) document.documentElement.style.removeProperty("--zoom");
  else document.documentElement.style.setProperty("--zoom", clamp((share() / before.share) ** 0.6, 1, 1.4).toFixed(3));
};
addEventListener("resize", fit);
fit();
export const rem = () => parseFloat(getComputedStyle(document.documentElement).fontSize);
/** A length from the stylesheet, such as --top, in pixels. */
export const length = (name) => parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name)) * rem();

/** Let the parts of a page come in one after another. */
const PARTS = [
  ".cover-words > *", ".vista", ".places article.on > *", ".views", ".caption", ".road li", ".world-note", ".side-tabs h2", ".side-tabs a", ".tab-head",
  ".head > *", ".get", ".panel.on > :not(.six, .steps, .three, .desk, .shots, .cards, .streams, form, .two)", ".panel.on .six > article", ".panel.on .steps li", ".panel.on .slab",
  ".panel.on .stream", ".panel.on .detail", ".panel.on .card", ".panel.on .fields label", ".panel.on .two > div", ".panel.on .line button", ".aside details", ".panel.on .folds details", ".table > *",
].join(",");
export function enter(where, late = 120) {
  const parts = $$(PARTS, where).filter((part) => part.offsetParent !== null && !part.parentElement.closest(".enter-now"));
  parts.forEach((part) => part.classList.remove("enter"));
  void where.offsetWidth;
  parts.forEach((part, n) => {
    part.style.setProperty("--n", Math.min(n, 16));
    part.style.setProperty("--late", `${late}ms`);
    part.classList.add("enter");
    part.addEventListener("animationend", (event) => event.target === part && part.classList.remove("enter"), { once: true });
  });
}
