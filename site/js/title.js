// The chrome title. Same studio, same pointer lamp and same tone curve as ankh.glsl.js.
// The title is one flat quad: x -1..1, y -height/width..height/width, z = 0. Put it anywhere with `matrix`.
import {STUDIO_GLSL, program, texture, studioUniforms} from './ankh.js';

export const TITLE_VS = /* glsl */`#version 300 es
layout(location=0) in vec2 aPos;
uniform mat4 uModel, uViewProj; uniform float uAspect;   // uAspect = height/width of the picture
out vec3 vP; out vec2 vUv, vQ;
void main(){ vQ=aPos*vec2(1.,uAspect); vec4 p=uModel*vec4(vQ,0.,1.); vP=p.xyz; vUv=aPos*vec2(.5,-.5)+.5; gl_Position=uViewProj*p; }`;

// Chrome: needs STUDIO_GLSL in front of it.
export const CHROME_GLSL = /* glsl */`
// lp = the lamp in the title's own units (origin in its middle, half its width = 1).
// n = relief normal in the plane of the title, W = plane to world, q = place on the title.
vec3 chrome(vec3 P, vec3 n, mat3 W, vec3 V, vec2 q, float ao, float rough, vec3 lp){
  // hand polish: the faces are never quite flat, so reflections wander along them
  vec2 w = vec2(sin(q.x*23.+q.y*31.)+.5*sin(q.x*61.-q.y*19.), sin(q.y*41.-q.x*17.)+.5*sin(q.x*47.+q.y*53.));
  n = normalize(n+vec3(w*.022+q*vec2(.10,.36),0.));
  vec3 N = normalize(W*n); float nv = max(dot(N,V),.03); vec3 R = reflect(-V,N);
  vec3 Q = normalize(R*W);                                             // reflection in the title's own axes
  vec3 F = vec3(.955,.945,.965); F += (1.-F)*pow(1.-nv,5.);
  vec3 c = studio(R,rough);
  // the painted sky of chrome lettering: pale above, a white line, then black ground that lifts again
  float y = Q.y-Q.x*.15-clamp(lp.y,-1.,1.)*.10+clamp((lp.x-q.x)*Q.x,-1.,1.)*.22+.035*sin(q.x*9.+1.);   // tilted, so that the two sides of a stem never match
  vec3 sky = mix(vec3(.98,.98,1.08), vec3(.34,.34,.44), smoothstep(.05,.90,y));
  vec3 gnd = mix(vec3(.004,.003,.008), vec3(.055,.045,.075), smoothstep(-.20,-.98,y));
  vec3 e = mix(gnd,sky,smoothstep(-.012,.030,y)) + vec3(.95,.95,1.05)*exp(-pow((y-.045)/.035,2.));
  c = c*.72+e*uFill*.85;
  float so = saturate(pow(nv+ao,.5)-1.+ao);
  c *= F*mix(so,1.,.10);
  vec3 L, li = lamp(P,L); vec3 H = normalize(L+V); float nl = saturate(dot(N,L)), nh = saturate(dot(N,H));
  c += li*F*nl*smoothstep(.1,.6,ao)*(ggx(nh,.030+rough*.3)*.045+ggx(nh,.16)*.20+.05);
  // the lamp grazes the letters: faces that look at the pointer flare up near it, the far sides sink
  vec3 g = vec3(lp.xy-q,.16); float d2 = dot(g.xy,g.xy), f = exp(-d2/.10)+.30*exp(-d2/.7), k = dot(n,normalize(g));
  c *= .80+f*.42+f*(k-.45)*.9;
  c += uLightCol*F*f*smoothstep(.1,.6,ao)*(pow(saturate(k),7.)*1.25+pow(saturate(k),40.)*2.2);
  return max(c,0.);
}
`;
export const TITLE_FS = /* glsl */`#version 300 es
precision highp float;
in vec3 vP; in vec2 vUv, vQ; out vec4 o;
uniform sampler2D uNor, uMask; uniform mat4 uModel; uniform float uAlpha, uAspect;
uniform float uShadow;        // strength of the shadow on the stone, 0..1
uniform float uSweep;         // a glint that runs over the letters: its x on the title (-1.3 .. 1.3); far outside = off
uniform vec4 uGem[4]; uniform float uGemFlare;   // the small garnet diamonds: middle, half size
${STUDIO_GLSL}
${CHROME_GLSL}
// The metal at one point of the picture; q = place on the title, t = its texel (coverage in a).
vec3 metal(vec3 P, vec2 q, vec4 t, float ao, mat3 W, vec3 V, vec3 lp){
  vec3 n = t.xyz*2.-1.; float len = min(length(n),1.), rough = .055+saturate((1.-len)*2.2-.01); n /= max(len,1e-3);   // faces that fall inside one texel blur, not sparkle
  vec3 c = chrome(P,n,W,V,q,ao,rough,lp);
  vec2 b = vec2(9.);
  for(int i=0;i<4;i++){ if(uGem[i].z<=0.) continue; vec2 k=(q-uGem[i].xy)/uGem[i].zw; if(abs(k.x)+abs(k.y)<abs(b.x)+abs(b.y)) b=k; }
  float r = abs(b.x)+abs(b.y), g = smoothstep(.76,.68,r);
  if(g>0.){                                                            // cut garnet
    vec3 N = normalize(W*normalize(n*vec3(.8,.8,1.))), L, li = lamp(P,L);
    vec3 s = vec3(.20,.005,.020)*(.35+1.1*saturate(dot(N,normalize(vec3(.35,-.55,.6)))))+vec3(.60,.020,.045)*li*pow(saturate(dot(N,normalize(L*vec3(-1.,-1.,1.)))),3.);
    s += studio(reflect(-V,N),.03)*.15 + uGemFlare*mix(vec3(1.7,.35,.16),vec3(.9,.02,.03),saturate(r*1.5));
    c = mix(c,s,g);
  }
  float d = (q.x+q.y*.45-uSweep)/.045; d = exp(-d*d);
  return c + c*d*2.2 + vec3(.9,.92,1.05)*d*.10*pow(saturate(n.y*.5+.75),2.);
}
void main(){
  float a = texture(uNor,vUv).a, sh = texture(uMask,vUv).b*uShadow*.92; vec3 c = vec3(0.);
  vec2 ux = dFdx(vUv), uy = dFdy(vUv);
  if(a>.003){                                                          // four samples a pixel: ridges and lips stay clean lines
    mat3 W = mat3(uModel); float s = length(W[0]); W /= s; vec3 V = normalize(uEye-vP), lp = (uLight-uModel[3].xyz)*W/s; float w = 0.;
    vec2 k[4] = vec2[4](vec2(-.125,-.375),vec2(.375,-.125),vec2(.125,.375),vec2(-.375,.125));
    for(int i=0;i<4;i++){
      vec2 uv = vUv+ux*k[i].x+uy*k[i].y; vec4 t = textureGrad(uNor,uv,ux*.5,uy*.5); if(t.a<.01) continue;
      float m = textureGrad(uMask,uv,ux*.5,uy*.5).x;
      c += tone(metal(vP,(uv*2.-1.)*vec2(1.,-uAspect),t,m,W,V,lp))*t.a; w += t.a;
    }
    c /= max(w,.001);
  }
  o = vec4(c*a, a+(1.-a)*sh)*uAlpha;
}`;

export async function loadTitle(gl, base='', which='wide'){
  const j = (await (await fetch(base+'title.json')).json())[which];
  const [nor,mask] = await Promise.all([texture(gl,base+j.normal), texture(gl,base+j.mask)]);
  const vao = gl.createVertexArray(); gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,1,1]),gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0,2,gl.FLOAT,false,0,0); gl.bindVertexArray(null);
  const g = new Float32Array(16); j.gems.forEach((k,i)=>g.set(k,i*4));
  return {json:j, aspect:j.height/j.width, vao, nor, mask, gems:g, prog:program(gl,TITLE_VS,TITLE_FS)};
}
// s: {matrix (uniform scale; scale 1 = 2 world units wide), viewProj, eye, light, lightColor?, exposure?, fill?, alpha?, shadow?, sweep?, gemFlare?}
// Premultiplied output: blend with ONE, ONE_MINUS_SRC_ALPHA. Draws without depth test.
export function drawTitle(gl, t, s){
  const {p,u} = t.prog; gl.useProgram(p); gl.bindVertexArray(t.vao); gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE);
  studioUniforms(gl,u,s); gl.uniformMatrix4fv(u.uModel,false,s.matrix); gl.uniform1f(u.uAspect,t.aspect); gl.uniform1f(u.uAlpha,s.alpha??1);
  gl.uniform1f(u.uShadow,s.shadow??1); gl.uniform1f(u.uSweep,s.sweep??-9); gl.uniform1f(u.uGemFlare,s.gemFlare??0); gl.uniform4fv(u.uGem,t.gems);
  gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D,t.nor.t); gl.uniform1i(u.uNor,0);
  gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D,t.mask.t); gl.uniform1i(u.uMask,1);
  gl.drawArrays(gl.TRIANGLE_STRIP,0,4); gl.bindVertexArray(null);
}
