// The drawing programs of the stage. Shared idea: colours are lit in linear light and
// turned back at the end, positions are CSS pixels with y down and z toward the viewer.

export const common = `
const vec3 SILVER = vec3(.708, .694, .776);
const vec3 BLOOD = vec3(.36, .008, .028);
const vec3 HOT = vec3(1.0, .1, .1);
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
}
float cloud(vec2 p) { return noise(p) * .53 + noise(p * 2.1 + 7.) * .27 + noise(p * 4.3 + 3.) * .2; }
vec3 bright(vec3 c) { return c * c * (c * .305306011 + .682171111) + c * .012522878; }
vec3 show(vec3 c, vec2 at) {
  c = max(c, 0.);
  c = c / (1. + max(max(c.r, max(c.g, c.b)) - .75, 0.));
  c = pow(c, vec3(1. / 2.2));
  return c + (hash(at + .5) - .5) / 200.;
}`;

export const fullscreen = `
out vec2 vUv;
void main() { vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2); vUv = p; gl_Position = vec4(p * 2. - 1., 0., 1.); }`;

export const blurShader = `
uniform sampler2D uFrom; uniform vec2 uStep; in vec2 vUv; out vec4 o;
void main() {
  vec4 c = texture(uFrom, vUv) * .2270;
  c += (texture(uFrom, vUv + uStep * 1.3846) + texture(uFrom, vUv - uStep * 1.3846)) * .3162;
  c += (texture(uFrom, vUv + uStep * 3.2308) + texture(uFrom, vUv - uStep * 3.2308)) * .0703;
  o = c;
}`;

export const stoneShaders = {
  vertex: `
layout(location = 0) in vec3 aAt; layout(location = 1) in vec3 aNormal; layout(location = 2) in vec2 aInfo;
uniform vec3 uView; uniform vec2 uShake; uniform sampler2D uState;
out vec3 vRest; out vec3 vAt; out vec3 vNormal; out float vRim; flat out vec4 vTurn; flat out vec3 vMood;
vec3 turn(vec4 q, vec3 v) { return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
void main() {
  int i = int(aInfo.x + .5);
  vec4 a = texelFetch(uState, ivec2(0, i), 0), b = texelFetch(uState, ivec2(1, i), 0), q = texelFetch(uState, ivec2(2, i), 0);
  vRest = aAt; vRim = aInfo.y; vTurn = q; vMood = vec3(a.w, b.w, float(i));
  if (a.z < .5) { gl_Position = vec4(2., 2., 2., 1.); return; }
  vec3 at = turn(q, aAt - vec3(a.xy, 0.)) + vec3(a.xy, 0.) + b.xyz;
  at.xy += uShake;
  vAt = at;
  vNormal = turn(q, aNormal);
  float d = uView.z - at.z, n = 60., f = 7000.;
  gl_Position = vec4((at.x * 2. / uView.x - 1.) + 0., -(at.y * 2. / uView.y - 1.), ((f + n) / (f - n) * d - 2. * f * n / (f - n)) / uView.z, d / uView.z);
}`,
  mask: `
in float vRim; out vec4 o;
void main() { o = vec4(1.); }`,
  fragment: `
in vec3 vRest; in vec3 vAt; in vec3 vNormal; in float vRim; flat in vec4 vTurn; flat in vec3 vMood;
uniform vec3 uView; uniform float uTime; uniform vec4 uPointer; uniform vec3 uTint; uniform vec3 uBlood;
uniform vec4 uCalm[8]; uniform int uCalmCount; uniform vec2 uFit;
uniform sampler2D uSlab, uBump, uVeins, uChip, uChipBump, uWide, uShade; uniform vec4 uGems[5]; uniform float uSilver;
out vec4 o;
${common}
vec3 turn(vec4 q, vec3 v) { return v + 2. * cross(q.xyz, cross(q.xyz, v) + q.w * v); }
void main() {
  bool top = vRim < 1.5;
  vec2 share = vRest.xy / uView.xy;
  // Fit the slab like a cover picture: fill, keep the shape, hold the left edge.
  vec2 fit = uFit.x > uFit.y ? vec2(uFit.y / uFit.x, 1.) : vec2(1., uFit.x / uFit.y);
  vec2 uv = share * fit + (1. - fit) * vec2(.12, .4);
  vec2 here = vec2(vAt.x / uView.x, 1. - vAt.y / uView.y);
  float open = 1. - texture(uWide, here).r;

  float calm = 0.;
  for (int i = 0; i < uCalmCount; i++) {
    vec4 r = uCalm[i];
    vec2 away = max(max(r.xy - vRest.xy, vRest.xy - r.xy - r.zw), 0.);
    calm = max(calm, 1. - smoothstep(0., 64., length(away)));
  }

  vec3 colour, n; float gloss;
  vec4 vein = vec4(0.);
  if (top) {
    colour = bright(texture(uSlab, uv).rgb);
    vec4 bump = texture(uBump, uv);
    n = vec3(bump.r * 2. - 1., -(bump.g * 2. - 1.), 0.) * (1. - calm * .7);
    n.z = sqrt(max(.05, 1. - dot(n.xy, n.xy)));
    n = turn(vTurn, n);
    gloss = bump.b;
    vein = texture(uVeins, uv);
    float light = dot(colour, vec3(.3, .5, .2));
    colour = mix(colour, colour * mix(.1, .04, smoothstep(.06, .5, light)) + vec3(.0032, .0025, .0052), calm * smoothstep(.003, .05, light) * .97);
    vein.rb *= 1. - calm * .93;
  } else {
    vec2 at = vec2(vRest.x * .8 + vRest.y * .55, vRest.y * .8 - vRest.x * .3 + vRest.z * 1.4);
    colour = bright(texture(uChip, at / 330.).rgb);
    vec3 bump = texture(uChipBump, at / 330.).rgb * 2. - 1.;
    n = normalize(vNormal);
    n = normalize(n + vec3(bump.x, -bump.y, 0.) * .85);
    gloss = .35;
    colour *= mix(1.15, .34, smoothstep(0., 30., -vRest.z));
  }

  vec3 eye = normalize(vec3(uView.xy * .5, uView.z) - vAt);
  // The visitor carries a cold lamp. A weak one hangs high on the left.
  vec3 toLamp = uPointer.xyz - vAt;
  float far = length(toLamp);
  toLamp /= far;
  float reach = uPointer.w / (1. + far * far / 76000.);
  vec3 key = normalize(vec3(-.55, -.75, .75));
  float a = max(dot(n, toLamp), 0.), b = max(dot(n, key), 0.);
  float sharp = mix(26., 190., gloss);
  float sa = pow(max(dot(n, normalize(toLamp + eye)), 0.), sharp) * (sharp + 8.) / 26.;
  float sb = pow(max(dot(n, normalize(key + eye)), 0.), sharp) * (sharp + 8.) / 26.;
  vec3 lamp = vec3(.82, .85, 1.05), moon = vec3(.7, .72, .95);
  vec3 lit;
  if (top) {
    lit = colour * (.6 + b * .42 + a * reach * .95 * lamp);
    // Quartz in the veins glitters under the lamp; the dark stone between them only gleams.
    lit += (sa * reach * lamp * mix(.006, .05, vein.r) + sb * moon * .003) * mix(.2, 1., gloss) * (1. - calm * .75);
    // The world shines on the polished face near the hole.
    lit += uTint * open * open * (.018 + colour * .8);
  } else {
    float into = max(dot(n, normalize(vec3(0., 0., -1.) + vec3(uView.xy * .5 - vAt.xy, 0.) / 900.)), 0.);
    lit = colour * (.16 + b * .72 + a * reach * 1.1 * lamp + uTint * (.35 + into) * (.35 + open) * 1.25);
    lit += sa * reach * lamp * .06;
  }

  // The ankh: its shadow, and the red light of the garnets that burn.
  lit *= 1. - uSilver * .72 * texture(uShade, here + vec2(-13., 20.) / uView.xy).r;
  for (int i = 0; i < 5; i++) {
    if (uGems[i].w < .01) continue;
    vec3 g = vec3(uGems[i].xy, 46.) - vAt;
    float s = dot(g, g) / (uGems[i].z * uGems[i].z);
    vec3 l = normalize(g);
    lit += uGems[i].w * vec3(1., .05, .06) * (colour * 1.6 + .012 + pow(max(dot(n, normalize(l + eye)), 0.), 40.) * .14) * max(dot(n, l), 0.) * 2.6 / (1. + s * .02);
  }

  // Blood in the veins: it runs from the source and leaves the vein wet.
  if (uBlood.x > .001 || uBlood.y >= 0.) {
    float edge = uBlood.x * 1.08 - .02;
    float wet = smoothstep(edge + .015, edge - .04, vein.g) * step(.001, uBlood.x);
    float head = exp(-pow((vein.g - edge) * 26., 2.)) * step(.001, uBlood.x) * (1. - smoothstep(1., 1.06, edge));
    float beat = uBlood.y >= 0. ? exp(-pow((vein.g - uBlood.y) * 14., 2.)) : 0.;
    float full = max(wet, beat);
    lit = mix(lit, BLOOD * (.75 + a * reach * 2.4), vein.r * full * .9);
    lit += (HOT * (head * .85 + beat * .5) + BLOOD * wet * .4) * (vein.r * .8 + vein.b * vein.b * .34);
    lit += sa * vein.r * full * .05;
  }

  if (top) {
    float border = 1. - vRim, line = max(fwidth(vRim), .001);
    float crack = vMood.x;
    float hair = 1. - smoothstep(0., line * 1.1, border);
    lit *= 1. - hair * mix(.2, .96, crack) ;
    lit += colour * hair * .12 * (1. - crack);
    lit += HOT * vMood.y * vMood.y * exp(-border / line / 5.) * .5;
    lit += (BLOOD * .9 + HOT * .16) * crack * exp(-border / line / 2.6) * (.25 + .75 * noise(vRest.xy / 26. + uTime));
  }
  // Pieces that come close catch more light, pieces that fall go into the dark.
  lit *= 1. + clamp(vAt.z / 900., -.8, .5);
  vec2 q = share - vec2(.42, .42);
  lit *= 1. - dot(q, q) * .55;
  o = vec4(show(lit, gl_FragCoord.xy), 1.);
}`,
};

export const worldShader = `
uniform vec2 uSize, uSway; uniform vec4 uRect, uFitA, uFitB; uniform float uTime, uFade, uDark;
uniform sampler2D uA, uB, uStone, uWide; in vec2 vUv; out vec4 o;
${common}
vec3 look(sampler2D t, vec4 fit, vec2 p, float zoom) {
  if (fit.w <= 0.) return vec3(.004, .003, .007);
  float shape = uRect.z / uRect.w;
  vec2 part = fit.x > shape ? vec2(shape / fit.x, 1.) : vec2(1., fit.x / shape);
  part /= zoom;
  vec2 from = clamp(fit.yz - part * .5, vec2(0.), 1. - part);
  return bright(texture(t, clamp(from + p * part, .002, .998)).rgb) * fit.w;
}
void main() {
  vec2 at = vec2(vUv.x, 1. - vUv.y) * uSize;
  vec2 p = (at - uRect.xy) / uRect.zw + uSway * vec2(.022, .026);
  vec3 b = look(uB, uFitB, p, 1.05);
  vec3 c = b;
  if (uFade < 1.) {
    // The new picture eats into the old one, with a thin hot line between them.
    float grain = cloud(at / 170. + 11.) * .82 + noise(at / 14.) * .1 + (at.x / uSize.x) * .16;
    float edge = uFade * 1.3 - .12;
    float over = 1. - smoothstep(edge - .035, edge + .035, grain);
    vec3 a = look(uA, uFitA, p, 1.05 + uFade * .03);
    c = mix(a, b, over);
    float line = exp(-pow((grain - edge) * 34., 2.)) * smoothstep(0., .1, uFade) * (1. - smoothstep(.86, 1., uFade));
    c += vec3(.9, .07, .06) * line * .6;
  }
  // The slab throws a shadow into the picture: tight below the edge, soft further in.
  vec2 up = vec2(1., -1.) / uSize;
  float close = texture(uStone, (vUv + vec2(-9., 13.) * vec2(1., 1.) / uSize)).r;
  float wide = texture(uWide, (vUv + vec2(-16., 24.) / uSize)).r;
  c *= 1. - .8 * smoothstep(.1, .95, close);
  c *= 1. - .62 * smoothstep(.05, .9, wide);
  c *= 1. - uDark * .96;
  o = vec4(show(c, gl_FragCoord.xy), 1.);
}`;
