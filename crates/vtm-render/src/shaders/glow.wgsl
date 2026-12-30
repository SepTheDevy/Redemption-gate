// The light that spills over in the eye. The finished light pass is halved
// six times and put together again from the smallest picture upwards, so
// that a flame gets a tight rim as well as a shine over half the room. The
// fourth channel carries the brightness of the whole picture along, by which
// the eyes get used to a place.
struct Finish {
    glow: vec4f,  // where flames begin to glow and where they do so fully, share of kept hue, on or off
    tint: vec4f,  // strength and colour of the smallest step, vignette
    share: vec4f, // colours of the look, eyes on or off, step of the grain
    eyes: vec4f,  // what this frame adds to the quick eye, the slow eye and the mean, strength of the door
}
@group(0) @binding(34) var<uniform> finish: Finish;
@group(0) @binding(35) var before_step: texture_2d<f32>;
@group(0) @binding(36) var glow_smooth: sampler;

@vertex fn everywhere(@builtin(vertex_index) n:u32)->@builtin(position) vec4f {
    return vec4f(vec2f(f32((n<<1u)&2u),f32(n&2u))*2.-1.,0.,1.);
}

// What of a place in the picture glows. Its fourth channel says how much of the light comes from
// the flame, the sign, the moon or a highlight itself. Lit snow and pale walls hold back until
// they are brighter than white.
fn beaming(uv:vec2f)->vec4f {
    let seen=textureSampleLevel(before_step,glow_smooth,uv,0.);
    let light=seen.rgb;
    let top=strongest(light);
    let own=seen.a*smoothstep(finish.glow.x,finish.glow.y,top);
    let lit=(1.-seen.a)*.3*smoothstep(1.1,3.,top);
    // The heart of a flame must not outshine everything else by far.
    return vec4f(light*(own+lit)/(1.+top*.12),sqrt(min(weigh(light),4.)));
}
// Four corners of a square. A single bright pixel counts for less, or it would flicker as it moves.
fn calmed(a:vec4f,b:vec4f,c:vec4f,d:vec4f,part:f32)->array<vec4f,2> {
    let mean=(a+b+c+d)*.25;
    let weight=part/(1.+strongest(mean.rgb));
    return array(vec4f(mean.rgb*weight,mean.a*part),vec4f(weight));
}
@fragment fn glow_first(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let unit=1./vec2f(textureDimensions(before_step));
    let uv=pos.xy*2.*unit;
    if FAST_LIGHTING {
        let u=unit*vec2f(1.,-1.);
        return .25*(beaming(uv+unit)+beaming(uv-unit)+beaming(uv+u)+beaming(uv-u));
    }
    var outer:array<vec4f,9>;
    for(var i=0;i<9;i++) {outer[i]=beaming(uv+unit*2.*vec2f(f32(i%3-1),f32(i/3-1)));}
    let middle=calmed(beaming(uv+unit*vec2f(-1.,-1.)),beaming(uv+unit*vec2f(1.,-1.)),
        beaming(uv+unit*vec2f(-1.,1.)),beaming(uv+unit*vec2f(1.,1.)),.5);
    var light=middle[0];
    var whole=middle[1].x;
    for(var k=0;k<4;k++) {
        let i=k%2+k/2*3;
        let part=calmed(outer[i],outer[i+1],outer[i+3],outer[i+4],.125);
        light+=part[0];
        whole+=part[1].x;
    }
    return vec4f(light.rgb/whole,light.a);
}
@fragment fn glow_shrink(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let unit=1./vec2f(textureDimensions(before_step));
    let uv=pos.xy*2.*unit;
    var light=vec4f(0.);
    for(var i=0;i<9;i++) {
        let at=vec2f(f32(i%3-1),f32(i/3-1));
        let weight=.125/f32((1+abs(i%3-1))*(1+abs(i/3-1)));
        light+=weight*textureSampleLevel(before_step,glow_smooth,uv+unit*2.*at,0.);
    }
    for(var i=0;i<4;i++) {
        let at=vec2f(f32(i%2)*2.-1.,f32(i/2)*2.-1.);
        light+=.125*textureSampleLevel(before_step,glow_smooth,uv+unit*at,0.);
    }
    return light;
}
// The next smaller step, softly enlarged. It is added to what the larger one holds already.
fn enlarged_glow(uv:vec2f)->vec3f {
    let unit=1./vec2f(textureDimensions(before_step));
    var light=vec3f(0.);
    for(var i=0;i<9;i++) {
        let at=vec2f(f32(i%3-1),f32(i/3-1));
        let weight=.25/f32((1+abs(i%3-1))*(1+abs(i/3-1)));
        light+=weight*textureSampleLevel(before_step,glow_smooth,uv+unit*at,0.).rgb;
    }
    return light;
}
@fragment fn glow_grow(@builtin(position) pos:vec4f)->@location(0) vec4f {
    return vec4f(enlarged_glow(pos.xy*.5/vec2f(textureDimensions(before_step))),0.);
}

// The eyes. X is the brightness they know from this place, Y the one they have just got used to, both
// in stops. Z is how far they have closed or opened because of it, W the factor for the picture.
@group(0) @binding(40) var former_eyes: texture_2d<f32>;
@fragment fn get_used(@builtin(position) pos:vec4f)->@location(0) vec4f {
    var sum=0.;
    var whole=0.;
    for(var i=0;i<60;i++) {
        let at=(vec2f(f32(i%10),f32(i/10))+.5)*vec2f(.1,.16666667);
        // What lies in the middle counts for more.
        let weight=1.2-length((at-.5)*vec2f(1.4,1.2));
        sum+=weight*textureSampleLevel(before_step,glow_smooth,at,0.).a;
        whole+=weight;
    }
    let bright=2.*log2(sum/whole+.03);
    let was=textureLoad(former_eyes,vec2i(0),0);
    // A picture without a history begins with rested eyes.
    if finish.eyes.w<0. {return vec4f(bright,bright,0.,1.);}
    let known=mix(was.x,bright,finish.eyes.z);
    let quick=mix(was.y,bright,finish.eyes.x);
    let slow=mix(was.z,clamp(.45*(known-bright),-.35,.35),finish.eyes.y);
    let door=clamp(.55*(bright-quick),-1.3,1.)*finish.eyes.w;
    return vec4f(known,quick,slow,exp2(slow*(1.-finish.eyes.w)+door));
}
