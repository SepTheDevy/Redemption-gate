// The stage: a slab of marble cut into a few hundred stones, with the living game behind it.
// A page is a shape. Stones outside the shape fall away, stones inside it fly back and close.
// Plain WebGL2, no library. Everything is measured in CSS pixels, y down, z toward the viewer.

import { stoneShaders, worldShader, blurShader, fullscreen } from "./shaders.js";
import { createSilver } from "./silver.js";
import { createPetals } from "./petals.js";

const LENS = 1500; // distance of the eye from the slab
const THICK = 30;

// Small seeded random numbers, so the slab breaks along the same lines on every visit.
const seeded = (seed) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const snap = (v) => Math.round(v * 32) / 32;

export function compile(gl, vertex, fragment, label) {
  const program = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, `#version 300 es\nprecision highp float;\nprecision highp int;\n${text}`);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost())
      throw new Error(`${label}: ${gl.getShaderInfoLog(shader)}`);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost())
    throw new Error(`${label}: ${gl.getProgramInfoLog(program)}`);
  const at = {};
  const count = gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < count; i++) {
    const name = gl.getActiveUniform(program, i).name.replace(/\[0\]$/, "");
    at[name] = gl.getUniformLocation(program, name);
  }
  return { program, at };
}

export function texture(gl, { repeat = false, mips = false, pixel = [0, 0, 0, 255] } = {}) {
  const t = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, t);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(pixel));
  const wrap = repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE;
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  return { t, w: 1, h: 1, mips, ready: false };
}

export function upload(gl, tex, source, w, h) {
  gl.bindTexture(gl.TEXTURE_2D, tex.t);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
  tex.w = w;
  tex.h = h;
  if (tex.mips) {
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    const more = gl.getExtension("EXT_texture_filter_anisotropic");
    if (more) gl.texParameteri(gl.TEXTURE_2D, more.TEXTURE_MAX_ANISOTROPY_EXT, 4);
  }
  tex.ready = true;
}

export async function picture(url) {
  const image = new Image();
  image.decoding = "async";
  // A tab in the background loads pictures but does not decode them, so either answer will do.
  const loaded = new Promise((done, fail) => ((image.onload = done), (image.onerror = fail)));
  image.src = url;
  await Promise.race([loaded, image.decode()]);
  return image;
}

/** Cut the area into stones: a Voronoi pattern whose edges are broken, not straight. */
function cut(W, H, size, seed) {
  const random = seeded(seed);
  const margin = 70;
  const box = [-margin, -margin, W + margin, H + margin];
  const across = Math.ceil((box[2] - box[0]) / size);
  const down = Math.ceil((box[3] - box[1]) / (size * 0.88));
  const sites = [];
  for (let j = 0; j < down; j++)
    for (let i = 0; i < across; i++) {
      const x = box[0] + (i + 0.5 + (j % 2) * 0.5 - 0.25 + (random() - 0.5) * 0.86) * size;
      const y = box[1] + (j + 0.5 + (random() - 0.5) * 0.86) * size * 0.88;
      // A few places hold two small stones instead of a large one.
      if (random() < 0.16) sites.push([x - size * 0.2, y - size * 0.14], [x + size * 0.21, y + size * 0.17]);
      else sites.push([x, y]);
    }

  // Marble splits along its veins: distance counts less along that line, so the pieces are splinters.
  const [ux, uy] = [0.819, 0.574], along = 1 / 1.75, over = 1.75;
  const pull = (x, y) => {
    const a = (x * ux + y * uy) * along, b = (-x * uy + y * ux) * over;
    return [a * ux - b * uy, a * uy + b * ux];
  };
  const span = (x, y) => {
    const [a, b] = pull(x, y);
    return Math.sqrt(x * a + y * b);
  };

  const stones = sites.map(([sx, sy], i) => {
    let shape = [
      { x: box[0], y: box[1], n: -1 },
      { x: box[2], y: box[1], n: -2 },
      { x: box[2], y: box[3], n: -3 },
      { x: box[0], y: box[3], n: -4 },
    ]; // n: the neighbour behind the edge that starts here
    const near = [];
    for (let j = 0; j < sites.length; j++) {
      if (j === i) continue;
      const d = span(sites[j][0] - sx, sites[j][1] - sy);
      if (d < size * 5) near.push([d, j]);
    }
    near.sort((a, b) => a[0] - b[0]);
    for (const [d, j] of near) {
      const reach = Math.max(...shape.map((p) => span(p.x - sx, p.y - sy)));
      if (d / 2 > reach) break;
      const [ox, oy] = sites[j];
      const mx = (sx + ox) / 2, my = (sy + oy) / 2, [nx, ny] = pull(ox - sx, oy - sy);
      const side = (p) => (p.x - mx) * nx + (p.y - my) * ny;
      const next = [];
      for (let k = 0; k < shape.length; k++) {
        const a = shape[k], b = shape[(k + 1) % shape.length];
        const da = side(a), db = side(b);
        if (da <= 0) next.push(a);
        if (da <= 0 !== db <= 0) {
          const t = da / (da - db);
          next.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, n: da <= 0 ? j : a.n });
        }
      }
      // The edge that starts where the cut enters belongs to the new neighbour.
      shape = next;
      if (shape.length < 3) break;
    }
    return { i, x: sx, y: sy, shape };
  });

  // The broken line between two stones. Both sides ask for the same line, so nothing gaps.
  const lines = new Map();
  const line = (i, a, b, n) => {
    const p = [snap(a.x), snap(a.y)], q = [snap(b.x), snap(b.y)];
    const swap = p[0] > q[0] || (p[0] === q[0] && p[1] > q[1]);
    const [s, e] = swap ? [q, p] : [p, q];
    const key = `${s}|${e}`;
    let points = lines.get(key);
    if (!points) {
      const own = seeded((Math.imul(s[0] * 32, 73856093) ^ Math.imul(s[1] * 32, 19349663) ^ Math.imul(e[0] * 32, 83492791) ^ Math.imul(e[1] * 32, 2971215073)) | 0);
      points = [s, e];
      if (n >= 0) {
        let sway = 0.13;
        for (let round = 0; round < 5; round++) {
          const more = [points[0]];
          for (let k = 1; k < points.length; k++) {
            const [ax, ay] = points[k - 1], [bx, by] = points[k];
            const l = Math.hypot(bx - ax, by - ay);
            if (l > 11) {
              const t = 0.36 + own() * 0.28, off = (own() - 0.5) * 2 * l * sway;
              more.push([snap(ax + (bx - ax) * t - ((by - ay) / l) * off), snap(ay + (by - ay) * t + ((bx - ax) / l) * off)]);
            }
            more.push([bx, by]);
          }
          points = more;
          sway *= 0.92;
        }
      }
      lines.set(key, points);
    }
    return swap ? [...points].reverse() : points;
  };

  const vertices = [], indices = [];
  const add = (x, y, z, nx, ny, nz, stone, rim) => {
    vertices.push(x, y, z, nx, ny, nz, stone, rim);
    return vertices.length / 8 - 1;
  };
  for (const s of stones) {
    const rim = [];
    s.near = new Set();
    for (let k = 0; k < s.shape.length; k++) {
      const a = s.shape[k], b = s.shape[(k + 1) % s.shape.length];
      if (Math.hypot(b.x - a.x, b.y - a.y) < 0.05) continue;
      if (a.n >= 0) s.near.add(a.n);
      rim.push(...line(s.i, a, b, a.n).slice(0, -1));
    }
    let cx = 0, cy = 0;
    for (const p of rim) (cx += p[0]), (cy += p[1]);
    cx /= rim.length;
    cy /= rim.length;
    s.cx = cx;
    s.cy = cy;
    s.reach = Math.max(...rim.map((p) => Math.hypot(p[0] - cx, p[1] - cy)));
    const rough = seeded(s.i * 7919 + 13);
    const middle = add(cx, cy, 0, 0, 0, 1, s.i, 0);
    const top = rim.map((p) => add(p[0], p[1], 0, 0, 0, 1, s.i, 1));
    const rings = [
      [0, 0, 0.35],
      [-THICK * 0.3, 3 + size * 0.02, 0.75],
      [-THICK, 5 + size * 0.045, 0.2],
    ].map(([z, out, face], r) =>
      rim.map((p, k) => {
        const before = rim[(k + rim.length - 1) % rim.length], after = rim[(k + 1) % rim.length];
        let nx = after[1] - before[1], ny = -(after[0] - before[0]);
        const l = Math.hypot(nx, ny) || 1;
        nx /= l;
        ny /= l;
        if (nx * (p[0] - cx) + ny * (p[1] - cy) < 0) (nx = -nx), (ny = -ny);
        const rl = Math.hypot(p[0] - cx, p[1] - cy) || 1;
        nx = nx * 0.6 + ((p[0] - cx) / rl) * 0.4;
        ny = ny * 0.6 + ((p[1] - cy) / rl) * 0.4;
        const push = r ? out * (0.35 + rough() * 1.3) : 0;
        const tilt = (rough() - 0.5) * 0.9;
        return add(p[0] + nx * push, p[1] + ny * push, z * (r ? 0.8 + rough() * 0.4 : 1), nx + tilt * -ny, ny + tilt * nx, face, s.i, 2 + r * 0.5);
      }),
    );
    const count = rim.length;
    for (let k = 0; k < count; k++) {
      const l = (k + 1) % count;
      indices.push(middle, top[k], top[l]);
      for (let r = 0; r < 2; r++) indices.push(rings[r][k], rings[r + 1][k], rings[r][l], rings[r][l], rings[r + 1][k], rings[r + 1][l]);
    }
  }
  return { stones, vertices: new Float32Array(vertices), indices: new Uint32Array(indices) };
}

export function createStage(canvas, { quiet = false } = {}) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: true, powerPreference: "high-performance", stencil: false });
  if (!gl) return null;

  const stone = compile(gl, stoneShaders.vertex, stoneShaders.fragment, "stone");
  const mask = compile(gl, stoneShaders.vertex, stoneShaders.mask, "mask");
  const world = compile(gl, fullscreen, worldShader, "world");
  const blur = compile(gl, fullscreen, blurShader, "blur");
  const silver = createSilver(gl, compile, texture, upload);
  const petals = createPetals(gl, compile, texture, upload);

  let W = 1, H = 1, ratio = 1, scale = 1;
  let slab = null;
  const buffers = { vao: gl.createVertexArray(), v: gl.createBuffer(), i: gl.createBuffer(), count: 0 };
  const empty = gl.createVertexArray();
  const state = gl.createTexture();
  let table = new Float32Array(0);
  const lamps = new Float32Array(20);

  const tex = {
    slab: texture(gl, { mips: true, pixel: [14, 12, 21, 255] }),
    bump: texture(gl, { mips: true, pixel: [128, 128, 160, 255] }),
    veins: texture(gl, { mips: true, pixel: [0, 255, 0, 255] }),
    chip: texture(gl, { repeat: true, mips: true, pixel: [128, 122, 142, 255] }),
    chipBump: texture(gl, { repeat: true, mips: true, pixel: [128, 128, 255, 255] }),
  };

  // Two pictures of the world: the one that is shown and the one that comes.
  const views = [0, 1].map(() => ({ tex: texture(gl), video: null, fresh: false, focus: [0.5, 0.5], tint: [0.5, 0.5, 0.6], gain: 1 }));
  let front = 0, fade = 1, dark = 1;

  // Small pictures of where the stone is, blurred, for shadows and for light that spills over.
  const target = (w, h) => {
    const t = gl.createTexture(), f = gl.createFramebuffer();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]])
      gl.texParameteri(gl.TEXTURE_2D, k, v);
    gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
    return { t, f, w, h };
  };
  let small = null;

  const pointer = { x: 0, y: 0, tx: 0, ty: 0, on: 0, seen: 0 };
  const worldAt = [0, 0, 1, 1], worldTo = [0, 0, 1, 1];
  let calm = [], shape = () => true, blood = 0, bloodTo = 0, pulse = -1, crack = 0, crackTo = 0, glow = [0, 0], jolt = 0;
  let last = 0, clock = 0, running = false, alive = true, awake = 0, drawn = 0;
  const pace = { sum: 0, count: 0, quick: 0, ups: 0, capped: false, trial: null };
  const listeners = new Set();

  function resize(force) {
    const w = innerWidth, h = innerHeight;
    const dense = Math.min(devicePixelRatio || 1, 1.75) * scale;
    if (!force && w === W && h === H && dense === ratio) return;
    const again = force || w !== W || h !== H || !slab;
    W = w;
    H = h;
    ratio = dense;
    canvas.width = Math.max(1, Math.round(W * ratio));
    canvas.height = Math.max(1, Math.round(H * ratio));
    if (small) for (const s of Object.values(small)) gl.deleteTexture(s.t), gl.deleteFramebuffer(s.f);
    const a = [Math.ceil(W / 7), Math.ceil(H / 7)], b = [Math.ceil(W / 28), Math.ceil(H / 28)];
    small = { a: target(...a), b: target(...a), c: target(...b), d: target(...b), e: target(...a) };
    if (!again) return;
    pointer.x = pointer.tx = W * 0.32;
    pointer.y = pointer.ty = H * 0.3;
    const size = clamp(Math.sqrt((W * H) / 210), 62, 128);
    slab = cut(W, H, size, 41);
    table = new Float32Array(slab.stones.length * 12);
    gl.bindVertexArray(buffers.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffers.v);
    gl.bufferData(gl.ARRAY_BUFFER, slab.vertices, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffers.i);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, slab.indices, gl.STATIC_DRAW);
    for (const [k, n, o] of [[0, 3, 0], [1, 3, 12], [2, 2, 24]]) {
      gl.enableVertexAttribArray(k);
      gl.vertexAttribPointer(k, n, gl.FLOAT, false, 32, o);
    }
    gl.bindVertexArray(null);
    buffers.count = slab.indices.length;
    gl.bindTexture(gl.TEXTURE_2D, state);
    for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.NEAREST);
    const random = seeded(977);
    for (const s of slab.stones) {
      const a = random() * 6.283, tilt = random() * 0.9 - 0.45;
      const l = Math.hypot(Math.cos(a), Math.sin(a), tilt);
      Object.assign(s, {
        axis: [Math.cos(a) / l, Math.sin(a) / l, tilt / l],
        luck: random(), luck2: random(),
        p: [0, 0, 0], v: [0, 0, 0], turn: 0, spin: 0, wait: 0, mode: "seated", crack: 0, lift: 0, hot: 0,
      });
      s.keep = shape(s.cx, s.cy, W, H);
      if (!s.keep) s.mode = "gone";
    }
    rims();
  }

  function rims() {
    for (const s of slab.stones) {
      s.rim = false;
      if (s.keep) for (const n of s.near) if (!slab.stones[n].keep) s.rim = true;
    }
  }

  /** Give the slab another shape. The change starts at `from` and runs outward. */
  function setShape(next, { from = [W / 2, H / 2], instant = quiet, force = 1 } = {}) {
    shape = next;
    wake();
    if (!slab) return;
    const speed = Math.hypot(W, H) / 0.3;
    for (const s of slab.stones) {
      const keep = shape(s.cx, s.cy, W, H);
      const far = Math.hypot(s.cx - from[0], s.cy - from[1]);
      if (instant) {
        s.keep = keep;
        s.mode = keep ? "seated" : "gone";
        s.p.fill(0);
        s.v.fill(0);
        s.turn = s.spin = s.wait = 0;
        continue;
      }
      if (keep === s.keep) continue;
      s.keep = keep;
      if (!keep) {
        s.wait = far / speed + s.luck * 0.09;
        s.mode = "loose";
        const out = [(s.cx - from[0]) / (far + 60), (s.cy - from[1]) / (far + 60)];
        const kick = (120 + s.luck * 460) * force;
        s.kick = [out[0] * kick, out[1] * kick * 0.7 - 60 - s.luck2 * 260, (s.luck2 - 0.28) * 1500 * force, (s.luck - 0.5) * 9];
      } else {
        s.wait = (s.mode === "gone" ? 0.05 + s.luck * 0.16 : 0) + (1 - clamp(far / Math.hypot(W, H), 0, 1)) * 0.1;
        if (s.mode === "gone") {
          // Come back from the nearest side of the screen, a little closer to the viewer.
          const sides = [s.cx, W - s.cx, (H - s.cy) * 0.8];
          const side = sides.indexOf(Math.min(...sides));
          const away = Math.min(...sides) + s.reach + 60 + s.luck * 220;
          s.p = side === 0 ? [-away, (s.luck2 - 0.5) * 260, 0] : side === 1 ? [away, (s.luck2 - 0.5) * 260, 0] : [(s.luck2 - 0.5) * 300, away, 0];
          s.p[2] = 120 + s.luck2 * 320;
          s.v = [0, 0, 0];
          s.turn = (s.luck - 0.5) * 3.4;
          s.spin = 0;
        }
        s.mode = "back";
      }
    }
    rims();
    if (!instant) jolt = Math.max(jolt, 0.6 * force);
  }

  function stones(dt) {
    const near = 150, moving = pointer.on > 0.02;
    let busy = 0;
    for (const s of slab.stones) {
      let lift = 0;
      if (s.mode === "seated") {
        if (moving && s.rim) {
          const d = Math.hypot(pointer.x - s.cx, pointer.y - s.cy);
          lift = Math.max(0, 1 - d / near) * pointer.on;
        }
      } else if (s.wait > 0) {
        s.wait -= dt;
        busy++;
        if (s.wait <= 0 && s.mode === "loose") {
          s.v = [s.kick[0], s.kick[1], s.kick[2]];
          s.spin = s.kick[3];
        }
      } else if (s.mode === "loose") {
        busy++;
        s.v[1] += 2700 * dt;
        for (let k = 0; k < 3; k++) s.p[k] += s.v[k] * dt;
        s.turn += s.spin * dt;
        const deep = LENS / (LENS - s.p[2]);
        if (s.p[2] > LENS * 0.7 || s.p[2] < -4200 || (s.cy + s.p[1] - H / 2) * deep > H / 2 + s.reach * deep + 40) {
          s.mode = "gone";
          s.v.fill(0);
        }
      } else if (s.mode === "back") {
        busy++;
        const k = 200, c = 27;
        let rest = 0;
        for (let step = 0; step < 2; step++) {
          const h = dt / 2;
          for (let j = 0; j < 3; j++) {
            s.v[j] += (-k * s.p[j] - c * s.v[j]) * h;
            s.p[j] += s.v[j] * h;
          }
          s.spin += (-k * s.turn - c * s.spin) * h;
          s.turn += s.spin * h;
        }
        rest = Math.abs(s.p[0]) + Math.abs(s.p[1]) + Math.abs(s.p[2]) + Math.abs(s.turn) * 60;
        if (rest < 0.7) {
          s.mode = "seated";
          s.p.fill(0);
          s.v.fill(0);
          s.turn = s.spin = 0;
          s.hot = 1;
          if (s.home) (s.home = false);
        }
      }
      s.lift += (lift - s.lift) * Math.min(1, dt * 9);
      if (s.lift < 0.002) s.lift = 0;
      s.hot = Math.max(0, s.hot - dt * 2.2);
      s.crack += ((crack > 0 ? clamp((crack * Math.hypot(W, H) * 0.62 - Math.hypot(s.cx - crackAt[0], s.cy - crackAt[1])) / 90, 0, 1) : 0) - s.crack) * Math.min(1, dt * (crack > 0 ? 16 : 3));

      const o = s.i * 12, half = (s.turn + s.lift * 0.05 * (s.luck - 0.5) * 2) / 2, sn = Math.sin(half);
      table[o] = s.cx;
      table[o + 1] = s.cy;
      table[o + 2] = s.mode === "gone" || (s.mode === "back" && s.wait > 0) ? 0 : 1;
      table[o + 3] = s.crack;
      table[o + 4] = s.p[0] + (s.crack * (s.luck - 0.5) * 2.4);
      table[o + 5] = s.p[1] + (s.crack * (s.luck2 - 0.5) * 2.4);
      table[o + 6] = s.p[2] + s.lift * 11;
      table[o + 7] = s.hot;
      table[o + 8] = s.axis[0] * sn;
      table[o + 9] = s.axis[1] * sn;
      table[o + 10] = s.axis[2] * sn;
      table[o + 11] = Math.cos(half);
    }
    return busy;
  }
  let crackAt = [0, 0];

  function bind(unit, t, at) {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, t);
    if (at !== undefined) gl.uniform1i(at, unit);
  }

  function drawStones(p) {
    gl.useProgram(p.program);
    gl.uniform3f(p.at.uView, W, H, LENS);
    bind(0, state, p.at.uState);
    gl.bindVertexArray(buffers.vao);
    gl.drawElements(gl.TRIANGLES, buffers.count, gl.UNSIGNED_INT, 0);
  }

  function film(view) {
    const v = view.video;
    if (!v || v.readyState < 2 || (!view.fresh && view.tex.ready)) return;
    upload(gl, view.tex, v, v.videoWidth, v.videoHeight);
    view.fresh = false;
  }

  function frame(now) {
    if (!running) return;
    requestAnimationFrame(frame);
    const real = Math.min(0.1, (now - last) / 1000 || 0.016);
    last = now;
    if (document.hidden) return;
    resize();
    if (!quiet) measure(real);
    const dt = Math.min(real, 0.034);
    clock += dt;
    // With the effects off nothing moves by itself: after a change draw for a moment, then only now and then.
    if (!quiet || now < awake || now - drawn > 250) (drawn = now), draw(dt);
    for (const f of listeners) f(dt, clock);
  }
  function wake() {
    awake = performance.now() + 500;
  }

  // Draw fewer pixels when the computer cannot keep up, more again when it can.
  function measure(real) {
    pace.sum += real;
    if (++pace.count < 40) return;
    const mean = pace.sum / pace.count, trial = pace.trial;
    pace.sum = pace.count = 0;
    if (trial && mean < trial.mean * 0.9) pace.trial = null;
    else if (trial && trial.steps > 1) {
      // Fewer pixels did not help, so the pixels are not what is slow: a battery saver, for example.
      scale = trial.scale;
      pace.capped = true;
      pace.trial = null;
      return;
    }
    pace.quick = mean < 0.021 ? pace.quick + 1 : 0;
    if (mean > 0.024 && scale > 0.5 && !pace.capped) {
      pace.trial ||= { mean, scale, steps: 0 };
      pace.trial.steps++;
      scale *= 0.82;
    } else if (pace.quick > 5 && scale < 1 && pace.ups < 2) {
      scale = Math.min(1, scale / 0.82);
      pace.quick = 0;
      pace.ups++;
    }
  }

  function draw(dt) {
    pointer.x += (pointer.tx - pointer.x) * Math.min(1, dt * 11);
    pointer.y += (pointer.ty - pointer.y) * Math.min(1, dt * 11);
    pointer.on += ((pointer.seen ? 1 : 0) - pointer.on) * Math.min(1, dt * 5);
    const ease = (a, b, speed) => a + (b - a) * Math.min(1, dt * speed);
    for (let k = 0; k < 4; k++) worldAt[k] = quiet ? worldTo[k] : ease(worldAt[k], worldTo[k], 7);
    blood = quiet ? bloodTo : blood + clamp(bloodTo - blood, -dt * 1.6, dt * 0.7);
    crack = crackTo ? Math.min(crackTo, crack + dt * 2.6) : 0;
    jolt = Math.max(0, jolt - dt * 3.2);
    if (pulse >= 0) {
      pulse += dt * 0.55;
      if (pulse > 1.3) pulse = -1;
    }
    fade = Math.min(1, fade + dt * (quiet ? 100 : 1.9));
    dark = ease(dark, 0, 2.2);
    for (const v of views) film(v);
    stones(dt);

    gl.bindTexture(gl.TEXTURE_2D, state);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, 3, slab.stones.length, 0, gl.RGBA, gl.FLOAT, table);

    // Where is stone? A small picture of it, blurred twice.
    gl.disable(gl.BLEND);
    gl.disable(gl.DEPTH_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, small.a.f);
    gl.viewport(0, 0, small.a.w, small.a.h);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    drawStones(mask);
    gl.useProgram(blur.program);
    gl.bindVertexArray(empty);
    const pass = (from, to, x, y) => {
      gl.bindFramebuffer(gl.FRAMEBUFFER, to.f);
      gl.viewport(0, 0, to.w, to.h);
      bind(0, from.t, blur.at.uFrom);
      gl.uniform2f(blur.at.uStep, x / from.w, y / from.h);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    pass(small.a, small.b, 1.1, 0);
    pass(small.b, small.a, 0, 1.1);
    pass(small.a, small.c, 3, 0);
    pass(small.c, small.d, 0, 1.5);
    pass(small.d, small.c, 1.5, 0);
    pass(small.c, small.d, 0, 1.5);

    // The ankh lies above the stone and throws a shadow of its own.
    silver.step({ dt, clock, quiet, pointer, W, H });
    gl.bindFramebuffer(gl.FRAMEBUFFER, small.e.f);
    gl.viewport(0, 0, small.e.w, small.e.h);
    gl.clear(gl.COLOR_BUFFER_BIT);
    silver.drawShadow(W, H, LENS);
    gl.useProgram(blur.program);
    gl.bindVertexArray(empty);
    pass(small.e, small.b, 1, 0);
    pass(small.b, small.e, 0, 1);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0.02, 0.016, 0.03, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const sway = quiet ? [0, 0] : [(pointer.x / W - 0.5) * pointer.on, (pointer.y / H - 0.5) * pointer.on];
    const shake = quiet ? 0 : jolt * jolt * 5;
    const a = views[1 - front], b = views[front];
    const tint = [0, 1, 2].map((k) => a.tint[k] * (1 - fade) + b.tint[k] * fade);

    gl.useProgram(world.program);
    gl.bindVertexArray(empty);
    gl.uniform2f(world.at.uSize, W, H);
    gl.uniform1f(world.at.uTime, clock);
    gl.uniform4fv(world.at.uRect, worldAt);
    gl.uniform2f(world.at.uSway, sway[0], sway[1]);
    gl.uniform1f(world.at.uFade, fade);
    gl.uniform1f(world.at.uDark, dark);
    gl.uniform4f(world.at.uFitA, a.tex.w / a.tex.h, a.focus[0], a.focus[1], a.tex.ready ? a.gain : 0);
    gl.uniform4f(world.at.uFitB, b.tex.w / b.tex.h, b.focus[0], b.focus[1], b.tex.ready ? b.gain : 0);
    bind(0, a.tex.t, world.at.uA);
    bind(1, b.tex.t, world.at.uB);
    bind(2, small.a.t, world.at.uStone);
    bind(3, small.d.t, world.at.uWide);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.useProgram(stone.program);
    gl.uniform1f(stone.at.uTime, clock);
    gl.uniform2f(stone.at.uShake, Math.sin(clock * 71) * shake, Math.cos(clock * 83) * shake);
    gl.uniform4f(stone.at.uPointer, pointer.x, pointer.y, 190, 0.35 + pointer.on * 0.65);
    gl.uniform3fv(stone.at.uTint, tint);
    gl.uniform3f(stone.at.uBlood, blood, pulse, glow[0]);
    const zone = new Float32Array(32);
    calm.slice(0, 8).forEach((r, k) => zone.set(r, k * 4));
    gl.uniform4fv(stone.at.uCalm, zone);
    gl.uniform1i(stone.at.uCalmCount, Math.min(8, calm.length));
    gl.uniform2f(stone.at.uFit, tex.slab.w / tex.slab.h, W / H);
    bind(1, tex.slab.t, stone.at.uSlab);
    bind(2, tex.bump.t, stone.at.uBump);
    bind(3, tex.veins.t, stone.at.uVeins);
    bind(4, tex.chip.t, stone.at.uChip);
    bind(5, tex.chipBump.t, stone.at.uChipBump);
    bind(6, small.d.t, stone.at.uWide);
    bind(7, small.e.t, stone.at.uShade);
    gl.uniform4fv(stone.at.uGems, silver.lamps(W, H, LENS, lamps));
    gl.uniform1f(stone.at.uSilver, silver.now.show * Math.min(1, silver.now.h / 260));
    drawStones(stone);

    const light = { W, H, LENS, clock, dt, quiet, pointer, tint, sway, wide: small.d.t, close: small.a.t, bind };
    silver.draw(light);
    petals.draw(light);
    gl.bindVertexArray(null);
  }

  const api = {
    gl,
    silver,
    petals,
    get size() {
      return [W, H];
    },
    setShape,
    async load(files) {
      await Promise.all(
        Object.entries(files).map(async ([name, url]) => {
          // A missing picture must not stop the page: the stone then stays plain.
          const image = await picture(url).catch(() => null);
          if (image) upload(gl, tex[name], image, image.naturalWidth, image.naturalHeight), wake();
        }),
      );
    },
    /** Show a picture or a film behind the stone. */
    show({ image, video, focus = [0.5, 0.5], tint = [0.5, 0.45, 0.5], gain = 1, cut = false }) {
      const next = views[1 - front];
      wake();
      next.tex.ready = false;
      next.focus = focus;
      next.tint = tint;
      next.gain = gain;
      next.video = null;
      if (image) upload(gl, next.tex, image, image.naturalWidth || image.width, image.naturalHeight || image.height);
      if (video) api.film(video, next);
      front = 1 - front;
      fade = cut || quiet ? 1 : 0;
      return next;
    },
    /** Let a film run where a still stands now. */
    film(video, view = views[front]) {
      view.video = video;
      view.fresh = video.readyState >= 2;
      const again = () => {
        if (view.video !== video) return;
        view.fresh = true;
        if (video.requestVideoFrameCallback) video.requestVideoFrameCallback(again);
        else setTimeout(again, 33);
      };
      if (video.requestVideoFrameCallback) video.requestVideoFrameCallback(again);
      else again();
    },
    /** Where a point of the picture (0 to 1) stands in the window now, in pixels. The same sum as in the shader. */
    where(u, v) {
      const [x, y, w, h] = worldAt, view = views[front], shape = w / h, aspect = view.tex.w / view.tex.h || 16 / 9;
      const part = aspect > shape ? [shape / aspect, 1] : [1, aspect / shape];
      const sway = quiet ? [0, 0] : [(pointer.x / W - 0.5) * pointer.on * 0.022, (pointer.y / H - 0.5) * pointer.on * 0.026];
      const [p, q] = [u, v].map((at, k) => {
        const size = part[k] / 1.05, from = Math.min(1 - size, Math.max(0, view.focus[k] - size / 2));
        return (at - from) / size - sway[k];
      });
      return [x + p * w, y + q * h];
    },
    worldRect(x, y, w, h, instant) {
      worldTo.splice(0, 4, x, y, w, h);
      if (instant) worldAt.splice(0, 4, x, y, w, h);
      wake();
    },
    calm(rects) {
      calm = rects;
      wake();
    },
    blood(amount) {
      bloodTo = amount;
    },
    beat() {
      if (!quiet) pulse = 0;
    },
    crack(x, y) {
      crackAt = [x, y];
      crackTo = quiet ? 0 : 1;
      crack = 0.001;
      jolt = 1;
    },
    heal() {
      crackTo = 0;
    },
    jolt(force) {
      jolt = Math.max(jolt, force);
    },
    /** Knock one stone out; it finds its way back. */
    knock(x, y) {
      if (quiet) return false;
      let best = null, dist = 90;
      for (const s of slab.stones) {
        const d = Math.hypot(s.cx - x, s.cy - y);
        if (s.keep && s.mode === "seated" && d < dist) (best = s), (dist = d);
      }
      if (!best) return false;
      best.mode = "back";
      best.wait = 0;
      best.v = [(best.cx - x) * 9, (best.cy - y) * 9 - 160, 2600];
      best.spin = (best.luck - 0.5) * 30;
      jolt = Math.max(jolt, 0.35);
      for (const n of best.near) slab.stones[n].hot = 0.7;
      return true;
    },
    pointer(x, y, seen = true) {
      pointer.tx = x;
      pointer.ty = y;
      pointer.seen = seen;
      wake();
    },
    quiet(on) {
      quiet = on;
      wake();
    },
    onFrame(f) {
      listeners.add(f);
      return () => listeners.delete(f);
    },
    start() {
      if (running || !alive) return;
      running = true;
      last = performance.now();
      requestAnimationFrame(frame);
    },
    stop() {
      running = false;
    },
    /** Draw one picture now, for tests and for people who want no motion. */
    once(dt = 0.016) {
      resize();
      draw(dt);
    },
    resize,
  };
  canvas.addEventListener("webglcontextlost", (event) => {
    event.preventDefault();
    alive = running = false;
    canvas.dispatchEvent(new CustomEvent("stagelost"));
  });
  resize(true);
  return api;
}
