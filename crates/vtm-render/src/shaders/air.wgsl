// The air of a place with a look of its own. It takes the place of `integrate` and leaves the same: light that the air
// sends to the eye and, in the fourth channel, the share of the picture that gets through.
//
// `rays` follows light with shadows in it: sun and moon through windows and streets, shafts, beams and the glow of the
// lamps next to the party. It takes few steps, and `settle` averages them over pixels and frames. `weather` adds
// everything with a closed form: even haze, mist and smoke in layers, boxes of smoke. `glow` is drawn once for every
// lamp on top.
struct AirLayer {
    colour: vec3f,
    // Extinction per unit where it is thickest.
    density: f32,
    // Height of the floor or the ceiling. Below -30000 the map of the floors says it.
    level: f32,
    // Height over which it thins out. Below zero it hangs down from the ceiling.
    depth: f32,
    patches: f32,
    // How fast the patches move, in units per second.
    drift: f32,
}
struct AirZone {
    lo: vec3f,
    density: f32,
    hi: vec3f,
    edge: f32,
    colour: vec3f,
    spare: f32,
}
struct AirShaft {
    // These rows turn a point of the world into one of the shaft: from -1 to 1 across the opening and upwards, and
    // from 0 to 1 along the light.
    across: vec4f,
    up: vec4f,
    along: vec4f,
    light: vec3f,
    // Width of its edge in shares of the opening, one at the far end.
    soft: f32,
    // Where the light goes.
    way: vec3f,
    length: f32,
    bars: vec2f,
    size: vec2f,
}
struct AirBeam {
    at: vec3f,
    length: f32,
    axis: vec3f,
    // Tangent of the half angle.
    spread: f32,
    light: vec3f,
    spare: f32,
    // Points across the beam, level with the ground.
    right: vec3f,
    spare_too: f32,
}
struct PlaceAir {
    layers: f32,
    zones: f32,
    shafts: f32,
    beams: f32,
    // Distance from the eye at which the air begins, distance of the party, and the floor under it.
    start: f32,
    party: f32,
    base: f32,
    // Step of the grain. It moves in every frame, with or without DLSS.
    grain: f32,
    // What the player has set: haze, light in the air and mist on the floor, one for the place as it came.
    thick: f32,
    shine: f32,
    low: f32,
    steps: f32,
    // Two lamps near the party with a shadow map, below zero for none.
    close: vec2f,
    // One when the last frame showed the same place from about the same spot.
    kept: f32,
    spare: f32,
    // The first five rows of `room` in the last frame.
    before: array<vec4f,5>,
    layer: array<AirLayer,3>,
    zone: array<AirZone,4>,
    shaft: array<AirShaft,8>,
    beam: array<AirBeam,8>,
}
@group(0) @binding(26) var<uniform> place_air: PlaceAir;
@group(0) @binding(27) var air_steps: texture_2d<f32>;
@group(0) @binding(28) var air_kept: texture_2d<f32>;
// How far the light of each shaft gets from every part of its opening, and in the lower half that of each beam.
@group(0) @binding(29) var air_ends: texture_2d<f32>;

// Haze behind the party counts for more than haze in front of it.
const AIR_BEHIND=2.6;
// How much of the light from everywhere, of sun and moon and of the lamps mist sends to the eye.
const MIST_FILL=1.6;
const MIST_KEY=.42;
const MIST_LAMPS=.34;
// A single layer never hides more than two thirds of what lies behind it, however low the camera stands.
const MIST_MOST=1.1;
// Strength of the glow around a lamp, and how far from its flame it is no longer brightest.
const GLOW=1.4;
const GLOW_HEART=22.;
// No more light than this comes from a single shaft or beam, however far the eye looks along it.
const AIR_FULL=.85;
// Radius of a beam where it leaves its lamp.
const AIR_GLASS=9.;

// Integral of a density from height zero to `z`. It is one at zero, and thins out over `h` above and over `under`
// below. Without a depth below it stays one there, as mist on uneven ground does.
fn layer_sum(z:f32,h:f32,under:f32)->f32{
    if z>0. {return h*(1.-exp(-z/h));}
    if under<=0. {return z;}
    return under*(exp(z/under)-1.);
}
// The height at which `layer_sum` has come to `sum`.
fn layer_height(sum:f32,h:f32,under:f32)->f32{
    if sum>0. {return -h*log(max(1.-sum/h,1e-6));}
    if under<=0. {return sum;}
    return under*log(max(1.+sum/under,1e-6));
}
// How far along a ray the share `part` of a layer lies. `z` is the height of the start above the floor, or below the
// ceiling, and `slope` how it changes along the ray.
fn layer_at(z:f32,slope:f32,long:f32,h:f32,under:f32,part:f32)->f32{
    if abs(slope*long)<.02*h {return part*long;}
    let sum=mix(layer_sum(z,h,under),layer_sum(z+slope*long,h,under),part);
    return clamp((layer_height(sum,h,under)-z)/slope,0.,long);
}
// Length of the ray through a layer, counted by how thick the layer is there.
fn layer_path(z:f32,slope:f32,long:f32,h:f32,under:f32)->f32{
    let rise=slope*long;
    if abs(rise)>=.02*h {return (layer_sum(z+rise,h,under)-layer_sum(z,h,under))/slope;}
    let mid=z+.5*rise;
    if mid>0. {return long*exp(-mid/h);}
    if under<=0. {return long;}
    return long*exp(mid/under);
}

// The floor of the storey that a point belongs to, smoothed over the cells of the map.
fn air_floor(p:vec3f)->f32{
    if room.optics.w<=0. {return room.grade.w;}
    let size=vec2i(textureDimensions(ground));
    let at=(p.xy-room.lower.xy)/(room.upper.xy-room.lower.xy)*vec2f(size)-.5;
    let base=floor(at);
    let part=at-base;
    var sum=0.;
    var weight=0.;
    for(var k=0;k<4;k++){
        let corner=vec2i(k&1,k>>1);
        let floors=vec4f(textureLoad(ground,clamp(vec2i(base)+corner,vec2i(0),size-vec2i(1)),0));
        let near=mix(1.-part,part,vec2f(corner));
        for(var i=0;i<4;i++){
            if floors[i]<=p.z+14. && floors[i]> -32768. {
                // A storey far below shows through a hole in this one.
                let w=(near.x*near.y+.001)/(1.+.0004*pow(p.z-floors[i],2.));
                sum+=w*floors[i];
                weight+=w;
                break;
            }
        }
    }
    if weight<=0. {return place_air.base;}
    return sum/weight;
}

// Soft drifting patches around one, drawn out along the wind. Two layers of noise pass each other at different heights.
fn air_patches(p:vec2f,q:vec2f,drift:f32)->f32{
    let t=room.eye.w*drift;
    let a=vec2f(.81*p.x+.59*p.y,1.7*(.81*p.y-.59*p.x));
    let b=vec2f(.81*q.x+.59*q.y,1.7*(.81*q.y-.59*q.x));
    let broad=field(a*.0038+vec2f(.0051,.0012)*t);
    let fine=field(b*.0109-vec2f(.0083,.0041)*t+broad*1.9);
    let wisp=field(b*.027+vec2f(.021,-.006)*t-fine*1.4);
    return 2.*smoothstep(.27,.77,.54*broad+.33*fine+.13*wisp);
}

// `lamp_sees_air` without the steps of its sheet. A lamp that moves has none.
fn air_sees(j:i32,p:vec3f)->f32{
    if lamps.sight_side<=0. || f32(j)>=lamps.fixed {return 1.;}
    let d=p-lamps.list[j].at;
    let inner=lamps.sight_side-2.;
    let at=(sight_fold(d)*.5+.5)*inner;
    let base=floor(at-.5);
    let part=at-.5-base;
    // The planes of the walls that the four directions around this one see.
    let uv=(sight_square(j)+base+1.)/vec2f(textureDimensions(lamp_sight));
    let x=textureGather(0,lamp_sight,bounce_smooth,uv);
    let y=textureGather(1,lamp_sight,bounce_smooth,uv);
    let z=textureGather(2,lamp_sight,bounce_smooth,uv);
    let behind=(d.x*x+d.y*y+d.z*z-1.)/sqrt(max(x*x+y*y+z*z,vec4f(1e-12)));
    let seen=1.-smoothstep(vec4f(5.),vec4f(26.),behind);
    let open=dot(seen,vec4f((1.-part.x)*part.y,part.x*part.y,part.x*(1.-part.y),(1.-part.x)*(1.-part.y)));
    return mix(1.,open,lamps.sight_share);
}
// The light of all lamps that arrives at a point in the air.
fn air_lamps(p:vec3f)->vec3f{
    var sum=vec3f(0.);
    var walk=lamps_near(p);
    for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)){
        if lamp_for_faces(j) {continue;}
        let d=p-lamps.list[j].at;
        let d2=dot(d,d);
        let came=lamp_fade(j,d2)*lamp_aim(j,d*inverseSqrt(d2+.01));
        if came<=.002 {continue;}
        sum+=lamps.list[j].light*came*air_sees(j,p);
    }
    return max(sum,vec3f(0.));
}
// Sun or moon as they shine in the air.
fn air_key()->vec3f{
    if manner.has_key>0. {return manner.key*manner.key_power*select(.56,1.16,courtyard());}
    return sun()*room.upper.w;
}
// What arrives of them at a point.
fn air_sun(p:vec3f)->vec3f{
    let q=window(p);
    if room.control.w<=0. || !inside(q) {return vec3f(0.);}
    return glazing(q.xy)*visibility(q.xy,q.z);
}
// A number between zero and one that differs in every pixel of a square of sixteen. `upsample` averages the square.
fn air_step(px:vec2f)->f32{
    let p=vec2u(px);
    let x=p.x^p.y;
    return (f32(((x&1u)<<3u)|((p.y&1u)<<2u)|(x&2u)|((p.y&2u)>>1u))+.5)/16.;
}
// What mist of a colour sends to the eye. Drops of water scatter every colour alike, so that the light of a fire stays
// orange in blue mist.
fn mist_light(colour:vec3f,shine:vec3f)->vec3f{
    return colour*manner.fill*MIST_FILL+mix(colour,vec3f(weigh(colour)),.65)*shine;
}
// The stretch of a ray with air to see, and the length of the ray to the first surface.
fn air_span(uv:vec2f,dir:vec3f,long:f32)->vec2f{
    var far=depth(uv)*long;
    if room.surface.z>0. {
        let water=basin(dir,far);
        if water.z> -32768. {far=distance(water,room.eye.xyz);}
    }
    let r=segment(dir,far);
    return vec2f(max(r.x,place_air.start),r.y);
}

// The loose column of smoke above a furnace.
fn furnace_smoke(origin:vec3f,dir:vec3f,r:vec2f)->vec3f{
    let t=room.eye.w;
    let top=origin+vec3f(-19.,0.,83.);
    let mid=room.eye.xyz+dir*clamp(dot(top-room.eye.xyz,dir),r.x,r.y);
    let u=mid.z-origin.z;
    let off=mid.xy-top.xy-vec2f(sin(u*.037+t),cos(u*.02+t))*12.;
    let wide=36.+u*.15;
    let smoke=exp2(-dot(off,off)/max(wide*wide,1.))*smoothstep(8.,56.,u)*(1.-smoothstep(151.,330.,u));
    return vec3f(.027,.021,.017)*smoke*(1.+.44*sin(mid.y*.13+t)*sin(u*.064-t*2.));
}

@fragment fn weather(i:Fragment)->@location(0) vec4f {
    let v=ray(i.uv);
    let long=length(v);
    let dir=v/long;
    let shone=textureLoad(air_kept,vec2i(i.pos.xy),0).rgb;
    let r=air_span(i.uv,dir,long);
    if r.y<=r.x {return vec4f(shone,1.);}
    let eye=room.eye.xyz;
    let party=eye+room.sight.xyz;
    let far=eye+dir*r.y;

    // Even haze. It takes over with distance, so that near things stay clear and dark ends fill up.
    var tau=manner.density*place_air.thick*(r.y-r.x+AIR_BEHIND*max(0.,r.y-place_air.party));
    var sent=tau*manner.haze;

    let mu=dot(dir,incoming());
    let key=air_key()*((.76+.52*mu*mu+1.25*pow(max(0.,mu),6.))*MIST_KEY);
    let grain=air_step(i.pos.xy);
    var floor_here=place_air.base;
    if place_air.layers>0. {floor_here=air_floor(far-dir*min(20.,.2*r.y));}
    for(var k=0;k<i32(place_air.layers);k++){
        let l=place_air.layer[k];
        let side=sign(l.depth);
        let h=abs(l.depth);
        // Smoke hangs as a band and thins out towards the ceiling as well.
        let under=select(0.,.35*h,side<0.);
        let level=select(l.level,floor_here,l.level< -30000.);
        let z=(eye.z+dir.z*r.x-level)*side;
        let slope=dir.z*side;
        let path=layer_path(z,slope,r.y-r.x,h,under);
        if path*l.density<.004 {continue;}
        let p=eye+dir*(r.x+layer_at(z,slope,r.y-r.x,h,under,.5));
        // Where the ray enters the upper part of the mist.
        let q=eye+dir*(r.x+layer_at(z,slope,r.y-r.x,h,under,.15));
        let patches=mix(1.,air_patches(p.xy,q.xy,l.drift),l.patches);
        // The party and what it stands on stay clear, and the mist closes in with distance.
        let off=distance(p,party);
        let away=mix(.12,1.,smoothstep(150.,760.,off))*(1.+.5*smoothstep(500.,1500.,off));
        var own=l.density*path*patches*away*select(place_air.thick,place_air.low,side>0.);
        if own<=.002 {continue;}
        own=MIST_MOST*(1.-exp(-own/MIST_MOST));
        var shine=air_lamps(p)*MIST_LAMPS;
        if room.control.w>0. {
            // Four points that lie evenly in the mist, so that the shadow of a roof has a soft edge in it.
            var sun=vec3f(0.);
            for(var n=0;n<4;n++){
                let at=layer_at(z,slope,r.y-r.x,h,under,(f32(n)+grain)*.25);
                sun+=air_sun(eye+dir*(r.x+at));
            }
            shine+=.25*sun*key;
        }
        tau+=own;
        sent+=own*mist_light(l.colour,shine);
    }
    for(var k=0;k<i32(place_air.zones);k++){
        let zone=place_air.zone[k];
        let inv=1./select(dir,vec3f(1e-5),abs(dir)<vec3f(1e-5));
        let a=(zone.lo-eye)*inv;
        let b=(zone.hi-eye)*inv;
        let s=max(max(min(a.x,b.x),min(a.y,b.y)),max(min(a.z,b.z),r.x));
        let e=min(min(max(a.x,b.x),max(a.y,b.y)),min(max(a.z,b.z),r.y));
        if e<=s {continue;}
        // Three points of Gauss follow the soft edges without a visible step.
        var own=0.;
        var sun=vec3f(0.);
        let half=.5*(e-s);
        for(var n=-1;n<=1;n++){
            let p=eye+dir*(s+half+f32(n)*.7745967*half);
            let edge=clamp(min(p-zone.lo,zone.hi-p)/zone.edge,vec3f(0.),vec3f(1.));
            let soft=edge*edge*(3.-2.*edge);
            let smoke=field(p.xy*.021+vec2f(.16,-.11)*room.eye.w+p.z*.017)
                +field(p.xz*.013-vec2f(.05,.23)*room.eye.w+p.y*.011);
            let here=select(.5555556,.8888889,n==0)*soft.x*soft.y*soft.z*smoke;
            own+=here;
            if room.control.w>0. {sun+=here*air_sun(p+dir*((grain-.5)*.6*half));}
        }
        let shine=sun*key/max(own,1e-4);
        own*=half*zone.density*place_air.thick;
        if own<=.002 {continue;}
        let p=eye+dir*(s+half);
        tau+=own;
        sent+=own*mist_light(zone.colour,air_lamps(p)*MIST_LAMPS+shine);
    }
    let through=exp(-tau);
    var light=sent/max(tau,1e-6)*(1.-through)+shone;

    // The air right before a window glows.
    if room.tint.y>0. {
        let eye_wall=wall(eye);
        let dir_wall=wall(dir);
        var sky=0.;
        for(var j=0u;j<u32(room.tint.y);j++){
            let pane=room.panes[j];
            let to=vec3f(pane.x,room.plane.x-16.,pane.y)-eye_wall;
            let s=dot(to,dir_wall);
            let d=to-dir_wall*s;
            let kernel=vec3f(d.x/(pane.z+34.),d.y/61.,d.z/(pane.w+34.));
            sky+=exp2(-1.85*dot(kernel,kernel))*smoothstep(-54.,45.,r.y-s)*smoothstep(-34.,34.,s-r.x);
        }
        light+=air_key()*(sky*.095*room.medium.x);
    }
    // Fire and steam, and the smoke that rises from a furnace.
    let jitter=noise(i.pos.xy+5.588238*place_air.grain);
    for(var j=0u;j<u32(room.extra.w);j++){
        let origin=room.plumes[j];
        if origin.w==4. || (room.medium.w<=0. && origin.w!=5.) {continue;}
        light+=plume_light(origin,dir,r,jitter);
        if origin.w<3. {light+=furnace_smoke(origin.xyz,dir,r)*room.medium.w*room.medium.x;}
    }
    return vec4f(light,through);
}

// One lamp's glow along a stretch of the ray that begins `a` and ends `b` radians from its nearest point. An even step
// of the angle is an even share of the light. A bright crown stands close around the flame.
fn glow_edge(h2:f32,reach:f32)->f32{
    let edge=max(0.,1.-h2/(reach*reach));
    return edge*edge*(.6+1.5*exp2(-h2/1900.));
}
fn glow_power(j:i32)->f32{return strongest(max(lamps.list[j].light,vec3f(0.)))*lamps.list[j].halo;}
fn glow_reach(j:i32)->f32{
    return min(min(60.+110.*sqrt(glow_power(j)),270.),lamps.list[j].reach*.9);
}
fn glow_light(j:i32)->vec3f{
    // Lamps between the eye and the party would fill the whole picture.
    let far=distance(lamps.list[j].at,room.eye.xyz);
    let near=smoothstep(.22,.95,far/max(place_air.party,1.));
    // The glow grows more slowly than the lamp, or a street lamp would fill its street.
    let calm=pow(1.+glow_power(j),-.32);
    return max(lamps.list[j].light,vec3f(0.))*lamps.list[j].halo*(GLOW*calm*place_air.thick*near);
}
// Nearest distance of the ray to a lamp squared, the width of the glow there, and the two angles.
fn glow_angles(j:i32,dir:vec3f,r:vec2f)->vec4f{
    let to=lamps.list[j].at-room.eye.xyz;
    let s=dot(to,dir);
    let h2=max(0.,dot(to,to)-s*s);
    let w=sqrt(h2+pow(lamps.list[j].size+GLOW_HEART,2.));
    return vec4f(h2,w,atan((r.x-s)/w),atan((r.y-s)/w));
}

// Without a sheet to look into, a lamp behind a wall must not shine out in front of it.
fn glow_behind(j:i32,beyond:f32)->f32{
    if f32(j)<lamps.fixed {return 1.;}
    return 1.-smoothstep(8.,60.,beyond);
}

struct GlowVertex {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) lamp: i32,
}
@vertex fn glow_quad(@builtin(vertex_index) n:u32,@builtin(instance_index) index:u32)->GlowVertex {
    let j=i32(index);
    var out=GlowVertex(vec4f(2.,2.,2.,1.),vec2f(0.),j);
    if lamps.list[j].halo<=0. || f32(j)==place_air.close.x || f32(j)==place_air.close.y {return out;}
    let to=lamps.list[j].at-room.eye.xyz;
    let z=dot(to,room.forward.xyz);
    let reach=glow_reach(j);
    if z<-reach || strongest(glow_light(j))<=1e-5 {return out;}
    let corner=vec2f(f32(n&1u),f32((n>>1u)&1u));
    var lo=vec2f(0.);
    var hi=vec2f(1.);
    if z>1.3*reach {
        let scale=1./(z*room.right.w);
        let at=room.image.xy+vec2f(dot(to,room.right.xyz),-dot(to,room.up.xyz))*scale;
        let half=reach/((z-reach)*room.right.w);
        lo=clamp((at-half)/room.image.zw,vec2f(0.),vec2f(1.));
        hi=clamp((at+half)/room.image.zw,vec2f(0.),vec2f(1.));
    }
    if any(hi<=lo) {return out;}
    out.uv=mix(lo,hi,corner);
    out.pos=vec4f(out.uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
    return out;
}
@fragment fn glow(i:GlowVertex)->@location(0) vec4f {
    let v=ray(i.uv);
    let long=length(v);
    let dir=v/long;
    let reach=glow_reach(i.lamp);
    let r=segment(dir,depth(i.uv)*long);
    let g=glow_angles(i.lamp,dir,vec2f(max(r.x,place_air.start),r.y));
    let edge=glow_edge(g.x,reach);
    if edge<=0. || g.w<=g.z {return vec4f(0.);}
    let s=dot(lamps.list[i.lamp].at-room.eye.xyz,dir);
    var seen=0.;
    for(var k=0;k<3;k++){
        let t=s+g.y*tan(mix(g.z,g.w,(f32(k)+.5)/3.));
        let p=room.eye.xyz+dir*t;
        let out=p-lamps.list[i.lamp].at;
        seen+=air_sees(i.lamp,p)*lamp_aim(i.lamp,out*inverseSqrt(dot(out,out)+.01));
    }
    return vec4f(glow_light(i.lamp)*((g.w-g.z)/g.y*edge*seen/3.*glow_behind(i.lamp,s-r.y)),0.);
}

// How much of a shaft reaches a point of it, one in the middle and zero at its edge.
fn shaft_open(s:AirShaft,q:vec3f)->f32{
    let soft=s.soft*(.12+.88*q.z)+.02;
    let side=clamp((1.+.5*soft-abs(q.xy))/soft,vec2f(0.),vec2f(1.));
    var open=side.x*side.x*(3.-2.*side.x)*side.y*side.y*(3.-2.*side.y);
    for(var k=0;k<2;k++){
        if s.bars[k]<=0. {continue;}
        // The distance to the next bar in shares of the gap between two of them.
        let at=(.5+.5*q[k])*(s.bars[k]+1.);
        let off=abs(at-round(at));
        let within=step(.5,at)*step(at,s.bars[k]+.5);
        let blur=soft*(s.bars[k]+1.)*.35;
        open*=1.-within*(1.-smoothstep(.07-.5*blur,.09+blur,off))*(1.-smoothstep(.4,1.3,blur));
    }
    if open<=0. {return 0.;}
    // Dirt on the glass and whatever hangs in the opening draw streaks along the light.
    let streak=smoothstep(.24,.72,field(q.xy*s.size*.016+s.size.yx));
    return open*mix(1.,.35+1.25*streak,1.-.45*q.z);
}
fn shaft_place(s:AirShaft,p:vec3f)->vec3f{
    let v=vec4f(p,1.);
    return vec3f(dot(s.across,v),dot(s.up,v),dot(s.along,v));
}
// A person of the usual height who stands with the party. `way` is where the light goes.
fn party_shade(p:vec3f,way:vec3f)->f32{
    if room.sight.w<=0. {return 1.;}
    let feet=room.eye.xyz+room.sight.xyz;
    let d=feet.xy-p.xy;
    let flat=way.xy;
    // The nearest point towards the light. It must lie behind the point as the light sees it.
    let t=max(0.,-dot(d,flat)/max(dot(flat,flat),1e-3));
    let near=length(d+flat*t);
    let high=p.z-way.z*t-feet.z;
    return 1.-(1.-smoothstep(11.,24.,near))*step(1.,t)*smoothstep(-6.,2.,high)*(1.-smoothstep(92.,108.,high));
}
fn air_dust(p:vec3f)->f32{
    let t=room.eye.w;
    let slow=field(p.xy*.017+vec2f(.031,.017)*t+p.z*.013);
    let fine=field(vec2f(p.x+p.z,p.y-p.z)*.049-vec2f(.043,.071)*t);
    return .45+.75*slow+.35*fine;
}

// Where the light of shaft or beam `j` ends that starts at `q` of the opening, as a share of its length.
fn air_end(j:i32,beam:f32,q:vec2f)->f32{
    // Half a texel of each square stays out of the average, so that neighbours do not mix.
    let at=clamp(.5+.5*q,vec2f(.03125),vec2f(.96875))+vec2f(f32(j),beam);
    return textureSampleLevel(air_ends,bounce_smooth,at*vec2f(.125,.5),0.).x;
}

// Air right before the eye does not light up, so that a shaft does not dazzle when the camera swings through it.
fn before_eye(t:f32)->f32{return smoothstep(.12,.6,t/max(place_air.party,1.));}
// What is left of the light of a shaft when the eye looks through `much` of it.
fn air_full(much:f32)->f32{return AIR_FULL*(1.-exp(-much/AIR_FULL));}

@fragment fn rays(i:Fragment)->@location(0) vec4f {
    let v=ray(i.uv);
    let long=length(v);
    let dir=v/long;
    let r=air_span(i.uv,dir,long);
    if r.y<=r.x {return vec4f(0.);}
    let eye=room.eye.xyz;
    let grain=noise(i.pos.xy+5.588238*place_air.grain);
    let turn=noise(i.pos.yx+13.8+5.588238*place_air.grain);
    var light=vec3f(0.);
    var reach=0.;

    let path=sun_path(dir,r);
    if room.control.w>0. && path.y>path.x {
        let to=incoming();
        let mu=dot(dir,to);
        let phase=.76+.52*mu*mu+1.25*pow(max(0.,mu),6.);
        let count=place_air.steps;
        let ds=(path.y-path.x)/count;
        let angle=turn*6.2831853;
        let cone=vec2f(cos(angle),sin(angle))*room.lower.w*room.slope.zw*1.35;
        var sum=vec3f(0.);
        var far=0.;
        for(var k=0.;k<count;k+=1.){
            let s=path.x+(k+grain)*ds;
            let p=eye+dir*s;
            let q=window(p);
            let shift=cone*(.3+q.z*3.4)*(fract(.618034*k+grain)-.5);
            var came=glazing(q.xy)*visibility(q.xy+shift,q.z)*extinction(p)*exp(-q.z*select(1.5,.28,courtyard()));
            // Under the open sky `extinction` leaves out the air around the party. Light between walls shows there.
            if courtyard() {came*=mix(1.6,1.,smoothstep(165.,1390.,s));}
            sum+=came;
            far+=weigh(came)*s;
        }
        let gain=ds*phase*room.optics.x*select(1.,.8,courtyard())*room.medium.y;
        light+=air_key()*sum*gain;
        reach+=far*gain*weigh(air_key());
    }
    for(var j=0;j<i32(place_air.shafts);j++){
        let s=place_air.shaft[j];
        let o=shaft_place(s,eye);
        let d=vec3f(dot(s.across.xyz,dir),dot(s.up.xyz,dir),dot(s.along.xyz,dir));
        let inv=1./select(d,vec3f(1e-7),abs(d)<vec3f(1e-7));
        // The soft edge reaches a little beyond the opening.
        let wide=vec2f(1.+.5*s.soft);
        let a=(vec3f(-wide,0.)-o)*inv;
        let b=(vec3f(wide,1.)-o)*inv;
        let near=max(max(min(a.x,b.x),min(a.y,b.y)),max(min(a.z,b.z),r.x));
        let end=min(min(max(a.x,b.x),max(a.y,b.y)),min(max(a.z,b.z),r.y));
        if end<=near {continue;}
        let ds=(end-near)/4.;
        var sum=0.;
        var far=0.;
        for(var k=0;k<4;k++){
            let t=near+(f32(k)+fract(grain+.618034*f32(j)))*ds;
            let p=eye+dir*t;
            let q=o+d*t;
            var came=shaft_open(s,q)*exp(-1.1*q.z)*(1.-smoothstep(.8,1.,q.z))*before_eye(t);
            if came<=.001 {continue;}
            came*=air_dust(p)*party_shade(p,s.way)*(1.-smoothstep(4.,30.,(q.z-air_end(j,0.,q.xy))*s.length));
            sum+=came;
            far+=came*t;
        }
        if sum<=0. {continue;}
        let mu=max(0.,-dot(dir,s.way));
        // From within, and along its light, a shaft has no shape to see. It gives way to what it falls on.
        let within=(1.-smoothstep(.8,1.4,max(abs(o.x),abs(o.y))))*(1.-smoothstep(.5,.62,abs(o.z-.5)));
        let clear=(1.-.8*within)*(1.-.8*smoothstep(.6,.97,dot(dir,s.way)));
        let sent=air_full(sum*ds*.0042)*(.75+.35*mu*mu+.9*pow(mu,6.))*clear*place_air.shine;
        light+=s.light*sent;
        reach+=far/sum*sent*weigh(s.light);
    }
    for(var j=0;j<i32(place_air.beams);j++){
        let b=place_air.beam[j];
        let span=beam_span(b,eye,dir,r);
        if span.y<=span.x {continue;}
        let ds=(span.y-span.x)/4.;
        var sum=0.;
        var far=0.;
        for(var k=0;k<4;k++){
            let t=span.x+(f32(k)+fract(grain+.618034*f32(j)))*ds;
            let p=eye+dir*t;
            let q=beam_place(b,p);
            var came=beam_open(b,q)*before_eye(t);
            if came<=.001 {continue;}
            came*=1.-smoothstep(4.,30.,q.z-air_end(j,1.,q.xy)*b.length);
            came*=party_shade(p,normalize(p-b.at));
            // Smoke that the beam makes visible: broad billows against fine wisps.
            let t0=room.eye.w;
            let smoke=field(p.xy*.014+vec2f(.12,.05)*t0+p.z*.009)*field(vec2f(p.x-p.z,p.y+p.z)*.035-vec2f(.21,.13)*t0);
            came*=.6+1.6*smoke;
            sum+=came;
            far+=came*t;
        }
        if sum<=0. {continue;}
        let mu=max(0.,-dot(dir,b.axis));
        let sent=air_full(sum*ds*.0075)*.6*(.7+.3*mu*mu+1.1*pow(mu,5.))*place_air.shine;
        light+=b.light*sent;
        reach+=far/sum*sent*weigh(b.light);
    }
    for(var n=0;n<2;n++){
        let j=i32(place_air.close[n]);
        if j<0 {continue;}
        let g=glow_angles(j,dir,r);
        let edge=glow_edge(g.x,glow_reach(j));
        if edge<=0. || g.w<=g.z {continue;}
        let at=lamps.list[j].at;
        let s=dot(at-eye,dir);
        let slot=lamps.list[j].slot;
        var sum=0.;
        var far=0.;
        for(var k=0;k<4;k++){
            let t=s+g.y*tan(mix(g.z,g.w,(f32(k)+grain)/4.));
            let out=eye+dir*t-at;
            var came=air_sees(j,at+out)*lamp_aim(j,out*inverseSqrt(dot(out,out)+.01));
            // The frame of a lantern does not cut its own glow to pieces.
            if slot>=0. {came*=mix(1.,movers_let_air(j,at+out),.4*min(1.,fract(slot)/.99));}
            sum+=came;
            far+=came*t;
        }
        let glow=glow_light(j)*((g.w-g.z)/g.y*edge*.25*glow_behind(j,s-r.y));
        light+=glow*sum;
        reach+=weigh(glow)*far;
    }
    return vec4f(min(light,vec3f(60.)),reach);
}

// The stretch of a ray inside a cone.
fn beam_span(b:AirBeam,eye:vec3f,dir:vec3f,r:vec2f)->vec2f{
    // The cone begins a little behind the lamp, so that it is as wide as its glass there.
    let back=AIR_GLASS/b.spread;
    let o=eye-b.at+b.axis*back;
    let c=1./(1.+b.spread*b.spread);
    let da=dot(dir,b.axis);
    let oa=dot(o,b.axis);
    // Points on the cone have (v.axis)^2 = c*v.v.
    let qa=da*da-c;
    let qb=da*oa-c*dot(dir,o);
    let qc=oa*oa-c*dot(o,o);
    let root=qb*qb-qa*qc;
    var span=r;
    if root<=0. {
        // Never meets it: all of the ray inside, or none of it.
        if qa<=0. {return vec2f(0.);}
    } else {
        let q=sqrt(root);
        let t0=(-qb-q)/select(qa,1e-6,abs(qa)<1e-6);
        let t1=(-qb+q)/select(qa,1e-6,abs(qa)<1e-6);
        if qa<0. {
            span=vec2f(max(r.x,min(t0,t1)),min(r.y,max(t0,t1)));
        } else if da>0. {
            span.x=max(r.x,max(t0,t1));
        } else {
            span.y=min(r.y,min(t0,t1));
        }
    }
    // Between the lamp and the end of the beam.
    let inv=1./select(da,1e-5,abs(da)<1e-5);
    let s=(back-oa)*inv;
    let e=(back+b.length-oa)*inv;
    return vec2f(max(span.x,min(s,e)),min(span.y,max(s,e)));
}
// Where on the glass the light began that goes through a point, from -1 to 1, and how far along the beam it is.
fn beam_place(b:AirBeam,p:vec3f)->vec3f{
    let v=p-b.at;
    let along=dot(v,b.axis);
    let wide=AIR_GLASS+max(along,0.)*b.spread;
    return vec3f(dot(v,b.right)/wide,dot(v,cross(b.right,b.axis))/wide,along);
}
// Strength of a beam there: with a clear rim, brightest in the middle, and thinner the wider it has become.
fn beam_open(b:AirBeam,q:vec3f)->f32{
    if q.z<=0. || q.z>=b.length {return 0.;}
    let rim=max(0.,1.-dot(q.xy,q.xy));
    let end=1.-q.z/b.length;
    return smoothstep(0.,.38,rim)*(.42+.58*rim)*(26./(17.+AIR_GLASS+q.z*b.spread))*min(1.,2.2*end)*smoothstep(0.,14.,q.z);
}

// Light of shafts and beams on whatever they fall on, for `relit`.
fn air_falls(p:vec3f,n:vec3f)->vec3f{
    var sum=vec3f(0.);
    for(var j=0;j<i32(place_air.shafts);j++){
        let s=place_air.shaft[j];
        let q=shaft_place(s,p);
        if q.z<=0. || q.z>=1. || any(abs(q.xy)>=vec2f(1.+.5*s.soft)) {continue;}
        let facing=max(0.,-dot(n,s.way));
        if facing<=0. {continue;}
        // The squares are coarse, so that a surface may lie a little beyond the end they tell.
        let beyond=smoothstep(14.,34.,(q.z-air_end(j,0.,q.xy))*s.length);
        sum+=s.light*(shaft_open(s,q)*facing*party_shade(p+n*2.,s.way)*(1.-smoothstep(.95,1.,q.z))*(1.-beyond));
    }
    for(var j=0;j<i32(place_air.beams);j++){
        let b=place_air.beam[j];
        let q=beam_place(b,p);
        let way=normalize(p-b.at);
        let came=beam_open(b,q)*max(0.,-dot(n,way));
        if came<=0. {continue;}
        let beyond=smoothstep(14.,34.,q.z-air_end(j,1.,q.xy)*b.length);
        sum+=b.light*(came*party_shade(p+n*2.,way)*(1.-beyond));
    }
    return sum*place_air.shine;
}

// Averages the few steps of `rays` over the neighbouring pixels and the frames before this one. The fourth channel
// counts the frames, so that a fresh spot settles quickly.
@fragment fn settle(i:Fragment)->@location(0) vec4f {
    let px=vec2i(i.pos.xy);
    let size=vec2i(textureDimensions(air_steps));
    var sum=vec4f(0.);
    var square=vec3f(0.);
    var plain=vec3f(0.);
    for(var k=0;k<9;k++){
        let o=vec2i(k%3,k/3)-1;
        let tap=textureLoad(air_steps,clamp(px+o,vec2i(0),size-vec2i(1)),0);
        sum+=tap*.25*exp2(-f32(abs(o.x)+abs(o.y)));
        plain+=tap.rgb;
        square+=tap.rgb*tap.rgb;
    }
    if place_air.kept<=0. {return vec4f(sum.rgb,1.);}
    let v=ray(i.uv);
    let seen=weigh(sum.rgb);
    let far=select(depth(i.uv)*length(v),sum.w/max(seen,1e-9),seen>1e-6);
    let p=room.eye.xyz+normalize(v)*far-place_air.before[0].xyz;
    let z=dot(p,place_air.before[1].xyz);
    let at=(place_air.before[4].xy+vec2f(dot(p,place_air.before[2].xyz),-dot(p,place_air.before[3].xyz))
        /(max(z,1.)*place_air.before[2].w))/place_air.before[4].zw;
    if z<=1. || any(at<=vec2f(0.)) || any(at>=vec2f(1.)) {return vec4f(sum.rgb,1.);}
    let old=textureSampleLevel(air_kept,bounce_smooth,at,0.);
    plain/=9.;
    let spread=sqrt(max(square/9.-plain*plain,vec3f(0.)))*1.1+.02*plain+1e-4;
    let held=clamp(old.rgb,plain-spread,plain+spread);
    let age=min(old.a+1.,14.);
    return vec4f(mix(held,sum.rgb,1./age),age);
}
