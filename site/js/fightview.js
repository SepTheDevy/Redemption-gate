// The filmed fight: Christof on the left, the Nosferatu on the right, one short film for every blow.
import { picture } from "./stage.js";
import { $, wait } from "./kit.js";

export function createFightView(stage, clips) {
  const films = new Map();
  let facts = null, asked = null, view = null, on = false, still = false, now = null, ticket = 0, fast = false, aim = [0.48, 0.5], goal = 0.48, panning = false;

  const ready = () => (asked ||= fetch("fight/fight.json").then((answer) => (answer.ok ? answer.json() : null)).catch(() => null).then((found) => (facts = found)));
  const known = (name) => facts?.clips.find((clip) => clip.name === name);
  function film(name) {
    if (!films.has(name)) {
      const video = document.createElement("video");
      Object.assign(video, { muted: true, playsInline: true, preload: "auto", src: `fight/${name}.mp4` });
      films.set(name, video);
    }
    return films.get(name);
  }
  /** The clinch happens far on the right of its film. The picture follows it there and back. */
  function look(name, time, now) {
    goal = name === "hero-feed" && time > 0.2 && time < 2 ? 0.72 : aim[0];
    if (view && now) view.focus[0] = goal;
    if (!panning) pan();
  }
  function pan() {
    const rest = view && on ? goal - view.focus[0] : 0;
    panning = Math.abs(rest) > 0.002;
    if (!panning) return;
    view.focus[0] += rest * 0.12;
    requestAnimationFrame(pan);
  }
  function run(name, { loop = false, from = 0, frozen = false } = {}) {
    const video = film(name);
    if (now && now !== video) now.pause();
    now = video;
    video.loop = loop;
    video.playbackRate = fast && !loop ? 2.6 : 1;
    try {
      video.currentTime = from;
    } catch {}
    if (stage && view) stage.film(video, view);
    look(name, from, frozen);
    return frozen ? video.pause() : video.play().catch(() => {});
  }

  const api = {
    ready,
    get facts() {
      return facts;
    },
    get open() {
      return on;
    },
    /** Put the fight on the stage. `at` holds the film on one moment. Without the films the Prince's hall stands in for it. */
    async show(name = "idle", { loop = true, at = null, focus = facts?.focus || [0.48, 0.5] } = {}) {
      const mine = ++ticket;
      await ready();
      if (mine !== ticket) return false;
      if (!facts) return clips.show("throne-a"), false;
      const again = on;
      aim = focus;
      on = true;
      if (!again) {
        clips.release();
        const image = await picture("fight/idle.webp").catch(() => null);
        if (mine !== ticket) return false;
        if (!stage) $(".plain img").src = "fight/idle.webp";
        else if (image) view = stage.show({ image, focus: [...focus], tint: [0.42, 0.36, 0.42] });
      }
      if (view) view.focus = [...focus];
      if (!still) run(known(name) ? name : "idle", at === null ? { loop } : { from: at, frozen: true });
      return true;
    },
    /** Play one blow. `hit` is called when it lands, the promise ends with the film. `from` and `to` pick a part of it. */
    async play(name, hit = () => {}, { from = 0, to = null, impact = null } = {}) {
      const clip = known(name);
      if (!clip || !on || still || document.hidden) {
        await wait(fast ? 60 : 240);
        hit();
        return wait(fast ? 60 : 300);
      }
      const mine = ++ticket, blow = impact ?? clip.impact ?? from, end = to ?? clip.seconds;
      run(name, { from });
      const video = now, start = performance.now();
      let landed = false;
      await new Promise((done) => {
        const watch = () => {
          if (mine === ticket) look(name, video.currentTime);
          const late = performance.now() - start > (end - from + 1.5) * 1000;
          if (!landed && (video.currentTime >= blow || late || mine !== ticket)) (landed = true), hit();
          if (to !== null && video.currentTime >= to) video.pause();
          if (video.ended || late || mine !== ticket || (to !== null && video.currentTime >= to)) return done();
          setTimeout(watch, 20);
        };
        watch();
      });
      if (!landed) hit();
    },
    /** Let the running film hurry up, and the ones that follow, until it is switched off again. */
    hurry(value) {
      fast = value;
      if (now && !now.loop) now.playbackRate = value ? 2.6 : 1;
    },
    idle(name = "idle") {
      if (on && !still) run(name, { loop: true });
    },
    /** Load films before they are needed, but never at the cost of the one that runs, or of a thin line. */
    async ahead(names) {
      if (!facts || still || navigator.connection?.saveData) return;
      const idle = film("idle");
      if (idle.readyState < 4) await new Promise((done) => idle.addEventListener("canplaythrough", done, { once: true }));
      if (on) names.filter(known).forEach(film);
    },
    /** Where a point of the film stands in the window, in pixels. */
    where(u, v) {
      if (stage) return stage.where(u, v);
      const box = $(".plain img").getBoundingClientRect(), aspect = 16 / 9, shape = box.width / box.height;
      const [w, h] = aspect > shape ? [box.height * aspect, box.height] : [box.width, box.width / aspect];
      return [box.left + box.width / 2 + (u - 0.5) * w, box.top + box.height / 2 + (v - 0.5) * h];
    },
    leave() {
      ticket++;
      if (!on) return;
      on = false;
      now?.pause();
      now = null;
    },
    still(value) {
      still = value;
      if (value) now?.pause();
      else if (on) api.idle();
    },
  };
  return api;
}
