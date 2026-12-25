// The silver on the stage: the ankh with its five garnets and the chrome title.
import { loadAnkh, drawAnkh } from "./ankh.js";
import { loadTitle, drawTitle } from "./title.js";

const SHADOW_VERTEX = `
layout(location = 0) in vec3 aAt; uniform mat4 uModel, uViewProj;
void main() { gl_Position = uViewProj * uModel * vec4(aAt, 1.); }`;
const SHADOW_FRAGMENT = `out vec4 o; void main() { o = vec4(1.); }`;

const NEAR = 60, FAR = 7000;
const PLAIN = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
const clamp = (v) => Math.max(-2.2, Math.min(2.2, v));

export function createSilver(gl, compile) {
  let model = null, shadow = null;
  const now = { x: 0, y: 0, h: 300, z: 40, yaw: 0, tilt: 0, roll: 0, show: 0 };
  const to = { ...now };
  const glow = [0, 0, 0, 0, 0], glowTo = [0, 0, 0, 0, 0];
  const speed = { x: 0, y: 0, h: 0, z: 0, yaw: 0, roll: 0 };
  let still = true, dim = 1;
  let title = null, glint = -9;
  const sign = { x: 0, y: 0, h: 400, z: 70, show: 0 }, signTo = { ...sign };

  // The model has a height of 2, y up. The stage counts pixels, y down.
  function camera(W, H, LENS, now) {
    const k = now.h / 2, a = (FAR + NEAR) / (FAR - NEAR), b = (2 * FAR * NEAR) / (FAR - NEAR);
    const m = new Float32Array(16);
    m[0] = (2 * k) / W;
    m[12] = (2 * now.x) / W - 1;
    m[5] = (2 * k) / H;
    m[13] = 1 - (2 * now.y) / H;
    m[10] = (-a * k) / LENS;
    m[14] = (a * (LENS - now.z) - b) / LENS;
    m[11] = -k / LENS;
    m[15] = (LENS - now.z) / LENS;
    return m;
  }
  function turned() {
    const [ca, sa, cb, sb, cc, sc] = [Math.cos(now.tilt), Math.sin(now.tilt), Math.cos(now.yaw), Math.sin(now.yaw), Math.cos(now.roll), Math.sin(now.roll)];
    // roll, then tilt, then yaw
    const x = [cb * cc + sb * sa * sc, ca * sc, -sb * cc + cb * sa * sc];
    const y = [-cb * sc + sb * sa * cc, ca * cc, sb * sc + cb * sa * cc];
    const z = [sb * ca, -sa, cb * ca];
    return new Float32Array([...x, 0, ...y, 0, ...z, 0, 0, 0, 0, 1]);
  }

  const api = {
    now,
    get ready() {
      return !!model;
    },
    async load(base) {
      const found = await loadAnkh(gl, base);
      shadow = compile(gl, SHADOW_VERTEX, SHADOW_FRAGMENT, "shadow");
      model = found;
      now.show = 0;
    },
    async loadTitle(base, which) {
      title = await loadTitle(gl, base, which);
      // It starts exactly where its picture stands on the page, and rises from there.
      Object.assign(sign, signTo, { z: 0, show: 0 });
    },
    /** Height divided by width of the chrome title. */
    get titleShape() {
      return title ? title.aspect : 0;
    },
    /** Send the title to a place: its middle, its width and how much of it shows. */
    title({ x = signTo.x, y = signTo.y, w, z = signTo.z, show = 1 }, instant) {
      Object.assign(signTo, { x, y, z, show });
      if (w) signTo.h = w;
      if (instant) Object.assign(sign, signTo);
    },
    /** Let a line of light run over the letters. */
    glint() {
      if (!still) glint = -1.5;
    },
    /** Send the ankh to a place. It swings a little on the way. */
    place(next, instant) {
      Object.assign(to, next);
      if (instant) Object.assign(now, to);
      if (instant) for (const k in speed) speed[k] = 0;
    },
    glow(index, amount) {
      glowTo[index] = amount;
    },
    glows(list) {
      for (let k = 0; k < 5; k++) glowTo[k] = list[k];
    },
    /** Where a garnet is on the screen, and how large. */
    gem(index, W, H, LENS = 1500) {
      if (!model) return null;
      const m = turned(), k = now.h / 2, p = model.gemPos.subarray(index * 3, index * 3 + 3);
      const at = [0, 1, 2].map((r) => m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2]);
      const deep = LENS / (LENS - now.z - at[2] * k);
      return [W / 2 + (now.x + at[0] * k - W / 2) * deep, H / 2 + (now.y - at[1] * k - H / 2) * deep, model.gemR[index] * k * deep];
    },
    step({ dt, clock, quiet, pointer, W, H }) {
      still = quiet;
      for (const k of ["x", "y", "h", "z", "yaw", "roll"]) {
        if (quiet) {
          now[k] = to[k];
          continue;
        }
        // A soft spring: the piece has weight.
        const pull = k === "yaw" || k === "roll" ? 46 : 62, drag = k === "yaw" || k === "roll" ? 8.5 : 14.5;
        for (let i = 0; i < 2; i++) {
          speed[k] += ((to[k] - now[k]) * pull - speed[k] * drag) * (dt / 2);
          now[k] += speed[k] * (dt / 2);
        }
      }
      now.show += (to.show - now.show) * (quiet ? 1 : Math.min(1, dt * 7));
      for (let k = 0; k < 5; k++) glow[k] += (glowTo[k] - glow[k]) * (quiet ? 1 : Math.min(1, dt * (glowTo[k] > glow[k] ? 12 : 4)));
      const ease = quiet ? 1 : 1 - Math.exp(-dt * 7.5);
      for (const k in sign) sign[k] += (signTo[k] - sign[k]) * ease;
      if (glint > -9) glint = glint > 1.6 ? -9 : glint + dt * 1.9;
      now.lean = quiet ? 0 : ((pointer.x - now.x) / W) * pointer.on * 0.55 + Math.sin(clock * 0.5) * 0.045;
      now.nod = quiet ? 0 : ((pointer.y - now.y) / H) * pointer.on * 0.2 + Math.sin(clock * 0.37 + 1) * 0.02;
    },
    /** The places of the garnets as small red lamps for the stone. */
    lamps(W, H, LENS, out) {
      out.fill(0);
      if (!model || now.show < 0.05) return out;
      for (let k = 0; k < 5; k++) {
        const g = api.gem(k, W, H, LENS);
        out.set([g[0], g[1], g[2], glow[k] * now.show], k * 4);
      }
      return out;
    },
    drawShadow(W, H, LENS) {
      if (!model || now.show < 0.05) return;
      gl.useProgram(shadow.program);
      gl.uniformMatrix4fv(shadow.at.uModel, false, posed());
      gl.uniformMatrix4fv(shadow.at.uViewProj, false, camera(W, H, LENS, now));
      gl.bindVertexArray(model.vao);
      gl.drawElements(gl.TRIANGLES, model.json.groups.silver.count, gl.UNSIGNED_SHORT, 0);
      gl.bindVertexArray(null);
    },
    draw(light) {
      ankh(light);
      chrome(light);
    },
    dim(value) {
      dim = value;
    },
  };

  function chrome({ W, H, LENS, pointer }) {
    if (!title || sign.show < 0.02) return;
    const k = sign.h / 2;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    drawTitle(gl, title, {
      matrix: PLAIN, viewProj: camera(W, H, LENS, sign),
      eye: [(W / 2 - sign.x) / k, (sign.y - H / 2) / k, (LENS - sign.z) / k],
      light: [clamp((pointer.x - sign.x) / k), clamp((sign.y - pointer.y) / k), 0.6],
      lightColor: [1, 0.97, 0.94].map((c) => c * (0.35 + pointer.on * 0.75)), fill: dim, alpha: sign.show, sweep: glint, gemFlare: 0.35,
    });
    gl.disable(gl.BLEND);
    gl.enable(gl.DEPTH_TEST);
  }
  function ankh({ W, H, LENS, pointer, clock }) {
      if (!model || now.show < 0.02) return;
      const k = now.h / 2;
      const flare = glow.map((g, i) => (still ? g : g * (0.92 + 0.08 * Math.sin(clock * 3 + i * 1.7))));
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      drawAnkh(gl, model, {
        matrix: posed(), viewProj: camera(W, H, LENS, now),
        eye: [(W / 2 - now.x) / k, (now.y - H / 2) / k, (LENS - now.z) / k],
        light: [clamp((pointer.x - now.x) / k), clamp((now.y - pointer.y) / k), 0.95],
        lightColor: [1, 0.97, 0.94].map((c) => c * (0.35 + pointer.on * 0.75)), fill: dim, flare, alpha: now.show,
      });
      gl.disable(gl.CULL_FACE);
      gl.disable(gl.BLEND);
  }
  function posed() {
    const [yaw, tilt] = [now.yaw, now.tilt];
    now.yaw = yaw + (now.lean || 0);
    now.tilt = tilt + (now.nod || 0);
    const m = turned();
    now.yaw = yaw;
    now.tilt = tilt;
    return m;
  }
  return api;
}
