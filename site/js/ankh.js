// The silver of the site: one studio, one silver, one garnet, for the ankh and the chrome title.
// Plain WebGL2, no library. Colours leave the shaders tone-mapped, sRGB, premultiplied.
//
// World: +x right, +y up, +z to the viewer. `light` is the pointer's lamp, a point in world units
// in front of the piece (z about 0.9). Everything else in the studio stays where it is.

export const STUDIO_GLSL = /* glsl */`
#define saturate(x) clamp(x,0.,1.)
uniform vec3 uEye;        // camera, world
uniform vec3 uLight;      // pointer lamp, world
uniform vec3 uLightCol;   // its colour x strength, about (1.)
uniform float uExposure;  // 1.
uniform float uFill;      // strength of the fixed studio, 1.
// One soft box: c,r,u = its middle, right and up as unit vectors; s = half size (tangent units).
float softbox(vec3 d, vec3 c, vec3 r, vec3 u, vec2 s, float soft){
  float z = dot(d,c); if(z<=.02) return 0.;
  vec2 p = abs(vec2(dot(d,r),dot(d,u))/z);
  vec2 k = smoothstep(s+soft, s-min(soft,min(s.x,s.y)*.9), p);
  return k.x*k.y*(s.x/(s.x+soft*.5))*(s.y/(s.y+soft*.5));
}
// What a mirror sees in direction d. rough 0..1 widens every edge.
vec3 studio(vec3 d, float rough){
  float so = .025+rough*.95;
  // violet room: near black below, a little haze above, a bright horizon that chrome loves
  vec3 c = mix(vec3(.008,.006,.014), vec3(.085,.082,.115), smoothstep(-.55,.9,d.y));
  c += vec3(.21,.205,.25)*exp(-pow((d.y-.10)/(.10+rough*.5),2.))*(.35+.65*smoothstep(-.4,.8,-d.z+.4))*(1.-rough*.5);
  // the wall behind the viewer: a dim large sheet, so that faces turned to us are pewter, not black
  c += vec3(.20,.20,.215)*softbox(d,vec3(-.10,.20,.975),vec3(.995,0.,.102),vec3(-.02,.98,-.20),vec2(.62,.50),.42+rough*.6);
  // key: a tall window, cold, upper left, with glazing bars
  vec3 k = normalize(vec3(-.62+uLight.x*.30,.62+uLight.y*.22,.56)), kr = normalize(cross(vec3(0.,1.,0.),k)), ku = cross(k,kr);
  float bar = 1.-.75*(1.-saturate(rough*4.))*max(smoothstep(.030,.012,abs(dot(d,kr)/max(dot(d,k),.05))), smoothstep(.030,.012,abs(dot(d,ku)/max(dot(d,k),.05)-.08)));
  c += vec3(2.65,2.72,3.05)*softbox(d,k,kr,ku,vec2(.34,.50),so)*bar;
  // cold strip far right, warm lamp low right, narrow top light
  c += vec3(1.15,1.20,1.75)*softbox(d,vec3(.944,.20,.262),vec3(-.267,0.,.963),vec3(-.19,.98,-.055),vec2(.16,.95),so);
  c += vec3(2.30,1.18,.50)*softbox(d,vec3(.60,-.62,.505),vec3(.644,0.,-.765),vec3(.474,.785,.399),vec2(.26,.20),so*.9);
  c += vec3(1.9,1.9,2.1)*softbox(d,vec3(.18,.95,.255),vec3(.98,-.19,0.),vec3(-.05,-.25,.967),vec2(.75,.11),so);
  // garnet bounce from the lower left, where nothing else is
  c += vec3(.30,.025,.06)*softbox(d,vec3(-.72,-.58,.38),vec3(.467,0.,.884),vec3(-.513,.815,.271),vec2(.45,.35),so+.2);
  return c*uFill;
}
float ggx(float nh, float a){ float a2=a*a, k=nh*nh*(a2-1.)+1.; return a2/(3.14159*k*k); }
vec3 lamp(vec3 P, out vec3 L){ vec3 l=uLight-P; float d2=dot(l,l); L=l/sqrt(d2); return uLightCol*(1.9/(1.+d2*.85)); }
// Worn silver. ao 0..1, tarnish 0..1 (0 = polished, 1 = black in the grooves).
vec3 silver(vec3 P, vec3 N, vec3 V, float ao, float tarnish){
  float nv = saturate(dot(N,V)); N = normalize(N+V*max(0.,-dot(N,V)+.02)); nv = max(nv,.02);
  vec3 R = reflect(-V,N);
  float ro = mix(.115,.66,smoothstep(0.,.85,tarnish));
  vec3 f0 = mix(vec3(.955,.945,.965), vec3(.040,.033,.042), smoothstep(.10,.92,tarnish));
  vec3 F = f0+(max(vec3(1.-ro),f0)-f0)*pow(1.-nv,5.);
  float so = saturate(pow(nv+ao,exp2(-12.*ro-1.))-1.+ao);
  vec3 c = studio(R,ro)*F*mix(so,1.,.06);
  vec3 L, li = lamp(P,L); vec3 H = normalize(L+V); float nl = saturate(dot(N,L)), nh = saturate(dot(N,H)), a = ro*ro;
  float sh = smoothstep(.05,.55,ao);
  // a tight glint, a wide sheen, and a trace of scatter from the tarnish
  float sp = ggx(nh,a+.018)*.060/(.08+nl*.9+nv*.4) + ggx(nh,a+.16)*.20;
  c += li*sh*(F*sp*nl*3.4 + f0*nl*.07 + vec3(.012,.010,.014)*nl);
  c += vec3(.008,.007,.012)*ao*tarnish*uFill;
  return c;
}
vec3 tone(vec3 c){ c*=uExposure; c = c*(c*1.62+.05)/(c*(c*1.55+.62)+.105); return pow(saturate(c),vec3(1./2.2)); }
`;

export const ANKH_VS = /* glsl */`#version 300 es
layout(location=0) in vec3 aPos; layout(location=1) in vec3 aNor; layout(location=2) in vec4 aTan; layout(location=3) in vec2 aUv;
uniform mat4 uModel, uViewProj; uniform mat4 uTilt;
out vec3 vP, vN, vO; out vec4 vT; out vec2 vUv;
void main(){ vO=aPos; vec4 p=uModel*vec4(aPos,1.); vP=p.xyz; mat3 m=mat3(uModel); vN=m*aNor; vT=vec4(m*aTan.xyz,aTan.w); vUv=aUv; gl_Position=uViewProj*p; }`;

export const ANKH_FS = /* glsl */`#version 300 es
precision highp float;
in vec3 vP, vN, vO; in vec4 vT; in vec2 vUv; out vec4 o;
uniform sampler2D uNor, uMask; uniform int uGems; uniform float uAlpha;
uniform mat4 uModel; uniform vec3 uGemPos[5]; uniform float uGemR[5]; uniform float uFlare[5]; uniform float uGemLight;
${STUDIO_GLSL}
vec3 gem(vec3 P, vec3 Ng, vec3 V, vec2 q, float flare){
  mat3 M = mat3(uModel); float s = length(M[0]); mat3 W = transpose(M)/s;   // world to object
  vec3 L, li = lamp(P,L); vec3 n = W*Ng, v = W*V, l = W*L;
  float nv = max(dot(n,v),.02), r2 = dot(q,q);
  vec3 t = refract(-v,n,1./1.77);
  float zt = sqrt(max(1.-r2,0.))*.62; vec2 b = q+t.xy/max(-t.z,.25)*(zt+.16);  // where the eye meets the floor of the stone
  float path = (zt+.16)/max(-t.z,.25), br = length(b);
  // light goes in on one side, gathers on the other
  vec2 lx = l.xy/max(l.z,.35); lx *= min(1.,1.1/max(length(lx),1e-3));
  float caust = exp(-dot(b+lx*.52,b+lx*.52)/.17), pool = exp(-dot(b+lx*.30,b+lx*.30)/.62);
  vec2 kx = vec2(-.62,.62);                                                   // the same from the fixed window
  float cw = exp(-dot(b+kx*.72,b+kx*.72)/.20);
  vec3 glow = li*(caust*1.35+pool*.13)+vec3(.80,.80,.95)*uFill*(cw*.62+.035);
  glow *= smoothstep(1.25,.70,br);
  vec3 body = exp(-path*vec3(.75,4.6,3.3));
  vec3 c = glow*body*vec3(.40,.17,.21);
  c += flare*(exp(-dot(b,b)/.30)*vec3(1.55,.030,.028)+exp(-dot(b,b)/.05)*vec3(1.5,.24,.07)+vec3(.20,.004,.009))*(.55+.45*nv);
  float F = .077+.923*pow(1.-nv,5.);
  vec3 R = reflect(-V,Ng), H = normalize(L+V);
  c += studio(R,.012)*F*1.35*smoothstep(1.02,.90,sqrt(r2)) + li*pow(saturate(dot(Ng,H)),900.)*3.2;
  return c*mix(1.,.35,smoothstep(.86,1.,sqrt(r2)));
}
void main(){
  vec3 V = normalize(uEye-vP), Ng = normalize(vN), c;
  if(uGems==1){ int i = int(vT.w*127.+.5); c = gem(vP,Ng,V,vec2(vUv.x*2.-1.,1.-vUv.y*2.),uFlare[i]); }
  else {
    vec3 T = normalize(vT.xyz-Ng*dot(Ng,vT.xyz)), B = cross(Ng,T)*vT.w;
    vec3 n = texture(uNor,vUv).xyz*2.-1.; vec3 m = texture(uMask,vUv).xyz;
    vec3 N = normalize(T*n.x+B*n.y+Ng*max(n.z,.05));
    c = silver(vP,N,V,m.r,m.g);
    // the garnets light the silver around them
    for(int i=0;i<5;i++){ float f = uFlare[i]*uGemLight; if(f<=.002) continue;
      vec3 g = (uModel*vec4(uGemPos[i]+vec3(0.,0.,uGemR[i]*1.1),1.)).xyz-vP; float s = length(uModel[0].xyz)*uGemR[i]; float d2 = dot(g,g)/(s*s); vec3 L = normalize(g);
      float nl = saturate(dot(N,L)); vec3 R = reflect(-V,N);
      c += f*vec3(1.,.075,.06)*(nl*.9+pow(saturate(dot(R,L)),14.)*3.2)*(1.-m.g*.75)*m.r*1.5/(.35+d2*.42); }
  }
  o = vec4(tone(c),1.)*uAlpha;
}`;

// ---- small WebGL helpers ----
export function program(gl, vs, fs){
  const p = gl.createProgram();
  for(const [t,s] of [[gl.VERTEX_SHADER,vs],[gl.FRAGMENT_SHADER,fs]]){ const h=gl.createShader(t); gl.shaderSource(h,s); gl.compileShader(h); if(!gl.getShaderParameter(h,gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(h)); gl.attachShader(p,h); }
  gl.linkProgram(p); if(!gl.getProgramParameter(p,gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const u={}; for(let i=0,n=gl.getProgramParameter(p,gl.ACTIVE_UNIFORMS);i<n;i++){ const a=gl.getActiveUniform(p,i).name; u[a.replace('[0]','')]=gl.getUniformLocation(p,a); }
  return {p,u};
}
// Textures go up unflipped (v = 0 is the top row), without colour conversion or premultiplying.
export async function texture(gl, url){
  const b = await (await fetch(url)).blob(), im = await createImageBitmap(b,{premultiplyAlpha:'none',colorSpaceConversion:'none'});
  const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D,t);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL,false); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL,false); gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL,gl.NONE);
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA8,gl.RGBA,gl.UNSIGNED_BYTE,im); gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
  const an = gl.getExtension('EXT_texture_filter_anisotropic'); if(an) gl.texParameterf(gl.TEXTURE_2D,an.TEXTURE_MAX_ANISOTROPY_EXT,8);
  return {t, w:im.width, h:im.height};
}
export async function loadAnkh(gl, base=''){
  const j = await (await fetch(base+'ankh.json')).json();
  const [buf, nor, mask] = await Promise.all([fetch(base+j.bin).then(r=>r.arrayBuffer()), texture(gl,base+j.textures.normal), texture(gl,base+j.textures.mask)]);
  const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER,new Uint8Array(buf,0,j.indexOffset),gl.STATIC_DRAW);
  [[3,gl.SHORT,0],[3,gl.BYTE,8],[4,gl.BYTE,12],[2,gl.UNSIGNED_SHORT,16]].forEach(([n,t,o],i)=>{ gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i,n,t,true,j.stride,o); });
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,new Uint8Array(buf,j.indexOffset),gl.STATIC_DRAW);
  gl.bindVertexArray(null);
  const g = ['top','left','centre','right','foot'].map(k=>j.gems[k]);
  return {json:j, vao, nor, mask, prog:program(gl,ANKH_VS,ANKH_FS), gemPos:new Float32Array(g.flatMap(k=>k.centre)), gemR:new Float32Array(g.map(k=>k.radius))};
}
export function studioUniforms(gl, u, s){
  gl.uniformMatrix4fv(u.uViewProj,false,s.viewProj); gl.uniform3fv(u.uEye,s.eye); gl.uniform3fv(u.uLight,s.light);
  gl.uniform3fv(u.uLightCol,s.lightColor||[1,.97,.94]); gl.uniform1f(u.uExposure,s.exposure??1); gl.uniform1f(u.uFill,s.fill??1);
}
// s: {matrix (model, uniform scale), viewProj, eye, light, lightColor?, exposure?, fill?, flare:[top,left,centre,right,foot] 0..1+, gemLight?, alpha?}
// Needs a depth buffer. Leaves depth test and face culling on; blending is the caller's.
export function drawAnkh(gl, a, s){
  const {p,u} = a.prog; gl.useProgram(p); gl.bindVertexArray(a.vao); gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE);
  studioUniforms(gl,u,s); gl.uniformMatrix4fv(u.uModel,false,s.matrix); gl.uniform1f(u.uAlpha,s.alpha??1);
  gl.uniform3fv(u.uGemPos,a.gemPos); gl.uniform1fv(u.uGemR,a.gemR); gl.uniform1fv(u.uFlare,s.flare||[0,0,0,0,0]); gl.uniform1f(u.uGemLight,s.gemLight??1);
  gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D,a.nor.t); gl.uniform1i(u.uNor,0);
  gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D,a.mask.t); gl.uniform1i(u.uMask,1);
  const G = a.json.groups;
  gl.uniform1i(u.uGems,0); gl.drawElements(gl.TRIANGLES,G.silver.count,gl.UNSIGNED_SHORT,G.silver.first*2);
  gl.uniform1i(u.uGems,1); gl.drawElements(gl.TRIANGLES,G.gems.count,gl.UNSIGNED_SHORT,G.gems.first*2);
  gl.bindVertexArray(null);
}
