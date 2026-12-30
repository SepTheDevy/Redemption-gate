// The finished picture. The light pass leaves linear colour with the exposure
// applied: 1 is white, lamps and the sun may lie above it. The tone curve, the
// tactical veil and the grain come last, on the way into eight bits.
@group(0) @binding(11) var radiance: texture_2d<f32>;

// Compress only the shoulder and return to the game's colour space.
fn lamplight_colour(x:vec3f)->vec3f {
    let hot=max(x-0.64,vec3f(0.));
    let held=min(x,vec3f(0.64))+0.36*hot/(hot+0.36);
    return sqrt(max(held,vec3f(0.)));
}

// A soft film shoulder for the sky, fire and wet limestone.
fn daylight_colour(x:vec3f)->vec3f{
    let y=x*(1.27+.85*x)/(.958+1.067*x+.86*x*x);
    let toe=smoothstep(vec3f(0.),vec3f(.15),y);
    let c=sqrt(max(y*(.76+.24*toe),vec3f(0.)));
    return mix(vec3f(dot(c,vec3f(.25,.62,.13))),c,1.18);
}

// Past the last ground of a calm place lies nothing with a colour. By day it fades into the haze of the horizon.
fn beyond(colour:vec3f,uv:vec2f)->vec3f {
    let grey=vec3f(dot(colour,vec3f(.2126,.7152,.0722)));
    let down=select(1.,smoothstep(.12,.3,-normalize(ray(uv)).z),prague());
    return mix(matte(uv),mix(colour,grey,down),room.calm.x);
}
@fragment fn grade(i:Fragment)->@location(0) vec4f {
    let grain=moving_noise(i.pos.xy)-.5;
    let open=open_sky(i.uv);
    let nothing=surround(i.uv,open);
    if nothing && room.calm.x<=0. {return vec4f(matte(i.uv)+grain*.005,1.);}
    let light=textureLoad(radiance,vec2i(i.pos.xy),0).rgb;
    var colour:vec3f;
    if prague() {colour=daylight_colour(light);} else {colour=lamplight_colour(light);}
    if nothing {colour=beyond(colour,i.uv);}
    else if room.sight.w>0. && !(prague() && open) {
        colour=scouting(colour,shown(i.uv,depth(i.uv)).xyz,i.uv);
    }
    return vec4f(colour+grain/255.,1.);
}

// Two steps of eight bits wide, most often close to none: it hides the steps of a dark gradient
// without adding any of its own.
fn fine_grain(pixel:vec2f,turned:f32)->f32 {
    let x=2.*noise(pixel+5.588238*turned)-1.;
    return sign(x)*(1.-sqrt(max(0.,1.-abs(x))));
}

// The shoulder of `lamplight_colour`. Each colour on its own turns a bright orange flame yellow
// and then white. Held by its strongest part it keeps its hue, but looks like paint. In between
// lies fire: orange around, pale only where it is hottest.
fn flame_colour(x:vec3f,keep:f32)->vec3f {
    let burnt=lamplight_colour(x);
    let top=strongest(x);
    if keep<=0. || top<=.64 {return burnt;}
    let whole=lamplight_colour(vec3f(top)).x;
    let pure=sqrt(max(x,vec3f(0.))/top)*whole;
    return mix(burnt,pure,keep*(1.-.6*smoothstep(2.,14.,top)));
}

// The edge of the picture falls off as it does in a lens.
fn lens_edge(uv:vec2f)->f32 {
    let half_size=max((room.clip.zw-room.clip.xy)*.5,vec2f(1.));
    let at=(uv*room.image.zw-room.clip.xy)/half_size-1.;
    let edge=1.-finish.tint.w*smoothstep(.5,1.5,length(at*vec2f(1.,.85)));
    return edge*edge;
}

// The colours of a look: finished colour in, finished colour out.
@group(0) @binding(24) var mood: texture_3d<f32>;
@group(0) @binding(25) var mood_smooth: sampler;
@group(0) @binding(37) var spilled: texture_2d<f32>;
@group(0) @binding(38) var eyes: texture_2d<f32>;
fn in_mood(plain:vec3f)->vec3f {
    let cell=clamp(plain,vec3f(0.),vec3f(1.))*(32./33.)+.5/33.;
    return textureSampleLevel(mood,mood_smooth,cell,0.).rgb;
}
// A dry, polished plane picks up the lit room and the people standing on it. Use
// the same depth trace as water, but read the finished linear light, before glow,
// contrast and grain. The existing directional bounce remains on a miss.
fn polished_floor(i:Fragment,light:vec3f)->vec3f {
    let px=vec2i(i.pos.xy);
    let tag=textureLoad(surface_colour,px,0).a;
    let kind=surface_kind(tag);
    if kind!=SURFACE_MARBLE && kind!=SURFACE_TILE && kind!=SURFACE_POLISHED_WOOD {return light;}
    if surface_figure(tag) || surface_covers(tag) || surface_glows(tag) {return light;}
    let n=textureLoad(surface_normal,px,0).xyz;
    if n.z<.96 {return light;}
    let z=depth(i.uv);
    if room.surface.z>0. && shown(i.uv,z).w>0. {return light;}
    let start=ray(i.uv)*z;
    let dir=normalize(start);
    let hit=reflected_hit(start+n*1.4,reflect(dir,n),false);
    if hit.w<=0. {return light;}
    let uv=hit.xy/room.image.zw;
    var amount=hit.w;
    if room.sight.w>0. {
        // A reflection must not reveal anything beyond the party's line of sight.
        let there=ray(uv)*depth(uv);
        amount*=smoothstep(.72,1.,known(there.xy-room.sight.xy,room.sight.w,false));
    }
    // The soft image broadens with the distance to the reflected object. A
    // foot beside the floor stays sharp even on waxed boards.
    let grain=surface_traits(kind).x;
    let spread=clamp(.05*hit.z*grain/(z*room.right.w),.35,2.4)/room.image.zw;
    let opposite=vec2f(spread.x,-spread.y);
    let reflected=.25*(
        textureSampleLevel(radiance,mood_smooth,uv+spread,0.).rgb+
        textureSampleLevel(radiance,mood_smooth,uv-spread,0.).rgb+
        textureSampleLevel(radiance,mood_smooth,uv+opposite,0.).rgb+
        textureSampleLevel(radiance,mood_smooth,uv-opposite,0.).rgb);
    let grazing=1.-clamp(-dot(dir,n),0.,1.);
    let weight=amount*(.17+.36*grazing*grazing)*(.22/grain);
    return mix(light,reflected,weight);
}
@fragment fn grade_mood(i:Fragment)->@location(0) vec4f {
    let grain=fine_grain(i.pos.xy,room.surface.w);
    let nothing=surround(i.uv,open_sky(i.uv));
    if nothing && room.calm.x<=0. {return vec4f(matte(i.uv)+(moving_noise(i.pos.xy)-.5)*.005,1.);}
    var light=textureLoad(radiance,vec2i(i.pos.xy),0).rgb;
    if !FAST_LIGHTING && !nothing {light=polished_floor(i,light);}
    if finish.glow.w>0. {
        let at=i.pos.xy*.5/vec2f(textureDimensions(spilled));
        light+=textureSampleLevel(spilled,glow_smooth,at,0.).rgb*finish.tint.rgb;
    }
    if finish.share.y>0. {light*=textureLoad(eyes,vec2i(0),0).w;}
    if finish.tint.w>0. {light*=lens_edge(i.uv);}
    let plain=flame_colour(light,finish.glow.z);
    var colour=mix(plain,in_mood(plain),finish.share.x);
    if nothing {colour=beyond(colour,i.uv);}
    else if room.sight.w>0. {colour=scouting(colour,shown(i.uv,depth(i.uv)).xyz,i.uv);}
    return vec4f(colour+grain/255.,1.);
}

// The eight bits that DLSS returns have neither grain nor values in between, so a dark sky or
// a wall fading into the night shows broad steps. Where neighbours differ by hardly more than
// one step, their mean lies in between. Then the grain comes back.
@group(0) @binding(39) var enlarged: texture_2d<f32>;
@fragment fn smooth_darks(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let px=vec2i(pos.xy);
    let here=textureLoad(enlarged,px,0).rgb;
    let top=strongest(here);
    var colour=here;
    if top<.34 {
        let last=vec2i(textureDimensions(enlarged))-1;
        let turned=6.2831853*noise(pos.xy+5.588238*finish.share.z);
        var sum=vec3f(0.);
        var whole=0.;
        for(var k=0;k<6;k++) {
            let angle=turned+2.3999632*f32(k);
            let at=px+vec2i(round((2.5+3.4*f32(k))*vec2f(cos(angle),sin(angle))));
            let there=textureLoad(enlarged,clamp(at,vec2i(0),last),0).rgb;
            let far=abs(there-here)*255.;
            let near=1.-smoothstep(1.2,2.6,max(far.r,max(far.g,far.b)));
            sum+=near*there;
            whole+=near;
        }
        // Only a flat place has enough neighbours of its own kind.
        colour=mix(here,(here+sum)/(1.+whole),smoothstep(2.5,5.,whole)*(1.-smoothstep(.22,.34,top)));
        // The calm background is so wide that its steps lie further apart than any neighbour. But
        // its true colour is known.
        let calm=matte(pos.xy/vec2f(textureDimensions(enlarged)));
        let off=abs(here-calm)*255.;
        colour=mix(calm,colour,smoothstep(1.2,2.2,max(off.r,max(off.g,off.b))));
    }
    // In a bright place nobody sees a step. There the grain is too fine to change a whole one.
    let grain=fine_grain(pos.xy+vec2f(37.,17.),finish.share.z)*(1.-.55*smoothstep(.3,.5,top));
    return vec4f(colour+grain/255.,1.);
}

// What stands close to the camera and hides the hero from it: posts, beams and the edges of walls.
// It becomes a quiet, dark frame. Nothing on the ground and nobody at all is meant by that.
var<private> aside:f32;
// The part of the light here that comes from a flame, a sign, the moon or a highlight itself.
var<private> beacon:vec3f;
fn in_the_way(p:vec3f,z:f32)->f32 {
    // The place of the hero is known without a range too. Only a view without a hero has none.
    let hero=dot(room.sight.xyz,room.forward.xyz);
    if hero<=0. || manner.clearing<=0. {return 0.;}
    let risen=p.z-(room.eye.z+room.sight.z-52.);
    return manner.clearing*(1.-smoothstep(.5,.85,z/hero))*smoothstep(66.,121.,risen);
}

// The way of a pixel since the last frame, by which DLSS finds it again. The
// scene draws that of its surfaces. The open sky has none: the turn of the
// camera alone moves it. And some places cannot be found at all: what stood
// hidden behind something else, and what the tactical view has opened or
// closed at a stroke. By their true way DLSS would take the colours that were
// there before, so they are sent out of the picture, where nothing is.
struct Past {
    // Three rows of a matrix from a far point on the screen now to that point
    // before. Their W is the step of the eye itself, seen by the former camera.
    x: vec4f,
    y: vec4f,
    z: vec4f,
    raster: vec4f, // drawn pixels per pixel of the screen, jitter
    before: vec4f, // jitter, q and near*q of the last frame
    sight: vec4f,  // the tactical observer in the world, range
    horizon: array<vec4f,64>,
}
@group(0) @binding(12) var<uniform> past: Past;
@group(0) @binding(13) var drawn_motion: texture_2d<f32>;
@group(0) @binding(14) var former_depth: texture_2d<f32>;

// Whether something clearly nearer than Z filled this place of the last frame
// and all of its surroundings. The rim of a figure keeps its history.
fn hidden(at:vec2f,z:f32)->bool {
    let last=vec2i(textureDimensions(former_depth))-1;
    for(var i=0;i<9;i++) {
        let tap=clamp(vec2i(floor(at))+vec2i(i%3,i/3)-1,vec2i(0),last);
        if past.before.w>.9*z*max(.0001,past.before.z-textureLoad(former_depth,tap,0).x) {return false;}
    }
    return true;
}
// Whether nothing beside this pixel is clearly nearer than Z. The tactical
// view opens a wall in fine dots. What shows through one keeps its history,
// as DLSS makes a soft edge of them.
fn clear(at:vec2f,z:f32)->bool {
    let last=vec2i(textureDimensions(scene_depth))-1;
    for(var i=0;i<9;i++) {
        let tap=clamp(vec2i(at)+vec2i(i%3,i/3)-1,vec2i(0),last);
        if room.up.w<.9*z*max(.0001,room.forward.w-stored(tap)) {return false;}
    }
    return true;
}
// How much the tactical view shows of a place: all of it around the observer,
// nothing of it behind a corner or far beyond his range.
fn known(offset:vec2f,range:f32,before:bool)->f32 {
    if range<=0. {return 1.;}
    let seen=(1.-veil(offset,before))*(1.-smoothstep(1.,1.9,length(offset)/range));
    return mix(seen,1.,room.calm.x);
}
@fragment fn motion(i:Fragment)->@location(0) vec2f {
    let nowhere=vec2f(2.*room.image.z,0.);
    let at=vec3f((i.pos.xy-past.raster.zw)/past.raster.xy,1.);
    let far=dot(past.z.xyz,at);
    let z=depth(i.uv);
    var way=textureLoad(drawn_motion,vec2i(i.pos.xy),0).xy;
    var former=z; // the depth of this place as the last frame saw it
    if !open_sky(i.uv) {
        former=z*far+past.z.w;
        let p=(room.eye.xyz+ray(i.uv)*z).xy;
        let now=known(p-room.eye.xy-room.sight.xy,room.sight.w,false);
        if abs(now-known(p-past.sight.xy,past.sight.w,true))>.5 {return nowhere;}
    }
    else if surround(i.uv,true) {
        // The dark surround belongs to the screen and stands still with it. Bare ground does not.
        way=vec2f(0.);
        if room.calm.x>0. {
            let place=z*vec3f(dot(past.x.xyz,at),dot(past.y.xyz,at),far)+vec3f(past.x.w,past.y.w,past.z.w);
            former=place.z;
            way=(place.xy/max(place.z,.0001)-at.xy)*past.raster.xy;
        }
    }
    else {way=(vec2f(dot(past.x.xyz,at),dot(past.y.xyz,at))/max(far,.0001)-at.xy)*past.raster.xy;}
    let was=at.xy+way/past.raster.xy;
    if !in_view(was) {return nowhere;}
    if hidden(was*past.raster.xy+past.before.xy,former) && clear(i.pos.xy,z) {return nowhere;}
    return way;
}
