// The pictures behind the stone. A still comes first, the film follows when it is ready.
import { picture } from "./stage.js";
import { SCENES } from "./scenes.js";
import { $, clamp } from "./kit.js";

const list = new Map(SCENES.map((scene) => [scene.name, scene]));
const colour = (hex) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255);

/** The pictures of one place. The Prince's hall belongs to Prague. */
export const scenesOf = (place) => SCENES.filter((scene) => scene.place === place || (place === "prague" && scene.place === "throne"));
export const sceneNamed = (name) => list.get(name);

/** `loaded` ends when the stone and the silver are here. The films wait for it, so that they do not take the line from them. */
export function createClips(stage, loaded = Promise.resolve()) {
  const stills = new Map();
  let current = "", ticket = 0, film = null, still = false;

  const load = (url) => {
    if (!stills.has(url)) {
      stills.set(url, picture(url).catch((problem) => (stills.delete(url), Promise.reject(problem))));
      if (stills.size > 12) stills.delete(stills.keys().next().value);
    }
    return stills.get(url);
  };
  const stop = (video, after = 0) => {
    if (video) setTimeout(() => (video.pause(), video.removeAttribute("src"), video.load()), after);
  };

  // Without WebGL the still sits in a plain frame. Keep the figure in it, whatever shape the frame has.
  const flat = stage ? null : $(".plain img");
  let aim = null;
  const place = () => {
    if (!aim || !flat.naturalWidth) return;
    const box = [flat.clientWidth, flat.clientHeight], full = [flat.naturalWidth, flat.naturalHeight], scale = Math.max(box[0] / full[0], box[1] / full[1]);
    flat.style.objectPosition = aim.map((at, k) => {
      const part = box[k] / (full[k] * scale);
      return part > 0.999 ? "50%" : `${(clamp((at - part / 2) / (1 - part), 0, 1) * 100).toFixed(1)}%`;
    }).join(" ");
  };
  if (flat) flat.addEventListener("load", place), new ResizeObserver(place).observe(flat);

  async function roll(base, view, mine) {
    if (!stage || navigator.connection?.saveData) return;
    await loaded;
    if (still || film || mine !== ticket) return;
    const video = document.createElement("video");
    Object.assign(video, { muted: true, loop: true, playsInline: true, preload: "auto" });
    video.src = `${base}.mp4`;
    video.addEventListener("playing", () => mine === ticket && stage.film(video, view), { once: true });
    video.play().catch(() => {}); // Some phones save power and refuse. The still stays.
    film = video;
  }

  const api = {
    get current() {
      return current;
    },
    ahead(name) {
      if (list.has(name)) loaded.then(() => load(`scenes/${name}.webp`)).catch(() => {});
    },
    /** Show one of the scenes by its name. */
    async show(name, { cut = false, at = null } = {}) {
      const scene = list.get(name);
      if (!scene || name === current) return;
      const mine = ++ticket;
      current = name;
      const base = `scenes/${name}`, focus = at === null ? scene.focus : [at, scene.focus[1]];
      if (!stage) {
        aim = focus;
        flat.src = `${base}.webp`;
        return;
      }
      const image = await load(`${base}.webp`).catch(() => null);
      if (mine !== ticket || !image) return;
      stop(film, 900);
      film = null;
      roll(base, stage.show({ image, focus, tint: colour(scene.tint), cut }), mine);
    },
    /** Another part of the page takes over the picture, such as the fight. */
    release() {
      ticket++;
      current = "";
      if (flat) (aim = null), (flat.style.objectPosition = "");
      stop(film, 900);
      film = null;
    },
    still(on) {
      still = on;
      if (on) stop(film), (film = null);
      else if (current && stage) roll(`scenes/${current}`, undefined, ticket);
    },
  };
  document.addEventListener("visibilitychange", () => film && (document.hidden ? film.pause() : film.play().catch(() => {})));
  return api;
}
