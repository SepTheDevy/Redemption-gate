// Rose petals: a little curved mesh drawn many times. They drift, turn and settle away.
const VERTEX = `
layout(location = 0) in vec3 aAt; layout(location = 1) in vec3 aNormal; layout(location = 2) in vec2 aUv;
layout(location = 3) in vec4 aPlace; layout(location = 4) in vec4 aTurn; layout(location = 5) in vec2 aMore;
uniform vec3 uView; out vec3 vNormal; out vec3 vAt; out vec2 vUv; out vec2 vMore;
vec3 turn(vec4 q, vec3 v) { return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
void main() {
  vec3 p = turn(aTurn, aAt * vec3(1., -1., 1.)) * aPlace.w + aPlace.xyz;
  vNormal = turn(aTurn, aNormal * vec3(1., -1., 1.)); vAt = p; vUv = aUv; vMore = aMore;
  float d = uView.z - p.z, n = 60., f = 7000.;
  gl_Position = vec4(p.x * 2. / uView.x - 1., -(p.y * 2. / uView.y - 1.), ((f + n) / (f - n) * d - 2. * f * n / (f - n)) / uView.z, d / uView.z);
}`;
const FRAGMENT = `
in vec3 vNormal; in vec3 vAt; in vec2 vUv; in vec2 vMore;
uniform vec3 uView; uniform vec4 uPointer; uniform vec3 uTint; uniform sampler2D uSkin; uniform vec2 uWay;
out vec4 o;
void main() {
  vec4 skin = texture(uSkin, vUv);
  float shape = skin.a * vMore.x;
  if (shape < .02) discard;
  vec3 colour = pow(skin.rgb, vec3(2.2));
  vec3 n = normalize(vNormal) * (gl_FrontFacing ? 1. : -1.);
  if (n.z < 0.) n = -n;
  vec3 lamp = uPointer.xyz - vAt; float far = length(lamp); lamp /= far;
  float reach = uPointer.w / (1. + far * far / 90000.);
  float key = max(dot(n, normalize(vec3(-.55, -.7, .6))), 0.);
  float through = pow(max(dot(-n, normalize(vec3(-.55, -.7, .6))), 0.), 1.5);
  vec3 lit = colour * (.2 + key * .95 + max(dot(n, lamp), 0.) * reach * 1.6 + uTint * .5);
  lit += colour * vec3(1.3, .35, .3) * through * .5;
  lit += pow(max(dot(n, normalize(lamp + vec3(0., 0., 1.))), 0.), 34.) * reach * .1;
  o = vec4(pow(min(lit, 1.), vec3(1. / 2.2)), shape);
}`;

export function createPetals(gl, compile, texture, upload) {
  const MOST = 64;
  let program = null, mesh = null, skin = null;
  const flock = [];
  const data = new Float32Array(MOST * 10);
  let wind = 0, wish = 0, source = null, owed = 0;

  async function load(base) {
    const [about, raw, image] = await Promise.all([
      fetch(`${base}petal.json`).then((r) => r.json()),
      fetch(`${base}petal.bin`).then((r) => r.arrayBuffer()),
      (async () => {
        const i = new Image();
        i.src = `${base}petal-tex.webp`;
        await i.decode();
        return i;
      })(),
    ]);
    program = compile(gl, VERTEX, FRAGMENT, "petals");
    skin = texture(gl, { mips: true });
    upload(gl, skin, image, image.naturalWidth, image.naturalHeight);
    mesh = build(about, raw);
  }

  function build(about, raw) {
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const all = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, all);
    gl.bufferData(gl.ARRAY_BUFFER, raw, gl.STATIC_DRAW);
    const parts = [about.positions, about.normals, about.uvs];
    parts.forEach((part, k) => {
      gl.enableVertexAttribArray(k);
      gl.vertexAttribPointer(k, k === 2 ? 2 : 3, gl.FLOAT, false, part.stride || 0, part.offset);
    });
    const each = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, each);
    gl.bufferData(gl.ARRAY_BUFFER, data.byteLength, gl.DYNAMIC_DRAW);
    for (const [k, n, o] of [[3, 4, 0], [4, 4, 16], [5, 2, 32]]) {
      gl.enableVertexAttribArray(k);
      gl.vertexAttribPointer(k, n, gl.FLOAT, false, 40, o);
      gl.vertexAttribDivisor(k, 1);
    }
    const order = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, order);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(raw, about.indices.offset, about.indices.count), gl.STATIC_DRAW);
    gl.bindVertexArray(null);
    return { vao, each, count: about.indices.count };
  }

  const quaternion = (axis, angle) => {
    const s = Math.sin(angle / 2);
    return [axis[0] * s, axis[1] * s, axis[2] * s, Math.cos(angle / 2)];
  };

  function add(x, y, z, vx, vy, vz, size = 26) {
    if (flock.length >= MOST) flock.shift();
    const a = Math.random() * 6.283, t = Math.random() * 2 - 1, r = Math.sqrt(1 - t * t);
    flock.push({
      at: [x, y, z], v: [vx, vy, vz], axis: [Math.cos(a) * r, Math.sin(a) * r, t], turn: Math.random() * 6.283,
      spin: 0.6 + Math.random() * 1.9, size: size * (0.65 + Math.random() * 0.75), age: 0, sway: Math.random() * 6.283, life: 13 + Math.random() * 7,
    });
  }

  return {
    load,
    /** A few petals let go of the roses now and then. */
    drift(amount, place) {
      wish = amount;
      source = place;
    },
    burst(x, y, count = 16) {
      for (let k = 0; k < count; k++) {
        const a = Math.random() * 6.283, f = 90 + Math.random() * 420;
        add(x, y, 120 + Math.random() * 200, Math.cos(a) * f, Math.sin(a) * f * 0.7 - 160, Math.random() * 260, 28);
      }
    },
    gust(force) {
      wind = Math.max(-900, Math.min(900, wind + force));
    },
    draw({ W, H, LENS, clock, dt, quiet, pointer, tint, bind }) {
      if (!mesh || quiet) return;
      wind *= Math.exp(-dt * 1.6);
      owed += dt * wish;
      if (owed > 1) {
        owed -= 1;
        const from = source ? source() : null;
        if (from && Math.random() < 0.7) add(from[0] + (Math.random() - 0.5) * from[2], from[1] + (Math.random() - 0.5) * from[3], 60 + Math.random() * 240, -30 - Math.random() * 70, -20 - Math.random() * 40, 0);
        else add(Math.random() * W * 1.1, -40, 80 + Math.random() * 380, -20, 40, 0, 24);
      }
      let count = 0;
      for (let k = flock.length - 1; k >= 0; k--) {
        const p = flock[k];
        p.age += dt;
        const deep = LENS / (LENS - p.at[2]);
        if (p.age > p.life || p.at[1] > H / 2 + (H / 2 + 80) / deep) {
          flock.splice(k, 1);
          continue;
        }
        const flutter = Math.sin(clock * 1.7 + p.sway) * 46;
        p.v[0] += ((wind + flutter - 16) - p.v[0]) * dt * 1.5;
        p.v[1] += ((44 + Math.sin(clock * 2.3 + p.sway * 2) * 26) - p.v[1]) * dt * 1.7;
        p.v[2] += (0 - p.v[2]) * dt;
        const dx = p.at[0] - pointer.x, dy = p.at[1] - pointer.y, d = Math.hypot(dx, dy);
        if (d < 130 && pointer.on > 0.3) {
          p.v[0] += (dx / (d + 8)) * dt * 620;
          p.v[1] += (dy / (d + 8)) * dt * 420;
        }
        for (let j = 0; j < 3; j++) p.at[j] += p.v[j] * dt;
        p.turn += p.spin * dt * (1 + Math.abs(p.v[0]) / 160);
        const q = quaternion(p.axis, p.turn);
        const alpha = Math.min(1, p.age * 1.4) * Math.min(1, (p.life - p.age) / 1.5);
        data.set([p.at[0], p.at[1], p.at[2], p.size, ...q, alpha, 0], count++ * 10);
      }
      if (!count) return;
      gl.useProgram(program.program);
      gl.uniform3f(program.at.uView, W, H, LENS);
      gl.uniform4f(program.at.uPointer, pointer.x, pointer.y, 210, 0.35 + pointer.on * 0.65);
      gl.uniform3fv(program.at.uTint, tint);
      bind(0, skin.t, program.at.uSkin);
      gl.bindVertexArray(mesh.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, mesh.each);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, data.subarray(0, count * 10));
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.drawElementsInstanced(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0, count);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
    },
  };
}
