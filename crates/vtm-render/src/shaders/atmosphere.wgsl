// The volume is evaluated in world space. A volume sample and an opaque
// surface both use the same portal mask and moving directional shadow map.
struct Room {
    eye: vec4f,     // xyz, clock
    forward: vec4f, // xyz, q
    right: vec4f,   // xyz, inverse focal length
    up: vec4f,      // xyz, near*q
    image: vec4f,   // optical centre in this raster, size of the finished image
    plane: vec4f,   // wall y, left edge, upper edge, far distance
    slope: vec4f,   // dx/dy, dz/dy and reciprocal window span
    lower: vec4f,   // room bounds and penumbra
    upper: vec4f,   // room bounds and sun power
    medium: vec4f,  // density, shaft strength, low mist, fire
    tone: vec4f,    // exposure, moon, light count, steps
    tint: vec4f,    // cool to warm, windows, projection kind, shadow cube count
    grade: vec4f,   // base material tint and default floor height
    fog: vec4f,     // colour of dispersed light and density coefficient
    optics: vec4f,  // scattering, convent, stained glass, multi-storey floor
    control: vec4f, // azimuth, elevation, height scale, receives daylight
    extra: vec4f,   // local controls, mine, mask of visible wicks, emitter count
    contact: vec4f, // ambient occlusion strength, radius, traced visibility, far
    clip: vec4f,    // world viewport in pixels of the finished image
    weather: vec4f, // cloud cover, dampness, street type (-1 snowy, 1 Prague day), enclosed lamp mask
    surface: vec4f, // diffuse fill, film strength, water layer count, step of the grain or 0 without DLSS
    water: array<vec4f,2>,   // surveyed elevations of the largest basins
    plumes: array<vec4f,4>,   // xyz, kind (hearth, campfire, brazier, chimney, steam)
    panes: array<vec4f,8>,
    lamps: array<vec4f,16>,   // xyz, intensity
    colours: array<vec4f,16>, // rgb, radius
    beams: array<array<vec4f,2>,16>, // axis + outer cosine, inner cosine + spill + gain
    sight:vec4f, // tactical observer relative to eye, range
    horizon:array<vec4f,64>,
    calm:vec4f, // one where no enemy is left under the open sky: far places lose only their colour
}
@group(0) @binding(0) var<uniform> room: Room;
@group(0) @binding(1) var scene_depth: texture_depth_2d;
@group(0) @binding(2) var shadows: texture_depth_2d;
@group(0) @binding(3) var compare: sampler_comparison;
@group(0) @binding(5) var ground: texture_2d<i32>;
@group(0) @binding(6) var streets: texture_2d<i32>;
@group(0) @binding(7) var backdrop: texture_2d<f32>;
@group(0) @binding(8) var air: texture_2d<f32>;
@group(0) @binding(9) var nearby: texture_2d<f32>;
@group(0) @binding(10) var traced_visibility: texture_2d<f32>;
@group(0) @binding(11) var soft: sampler;


fn prague()->bool {return room.weather.z>0.;}
fn courtyard()->bool {return room.tint.z==3.;}
fn closed()->bool {return room.extra.x>0.;}
fn classic()->bool {return room.optics.y>0.;}

fn wall(p:vec3f)->vec3f{
    if room.tint.z==1.{return vec3f(p.y,-p.x,p.z);}
    if room.tint.z>=2.{return p.xzy;}
    return p;
}
fn world(p:vec3f)->vec3f{
    if room.tint.z==1.{return vec3f(-p.y,p.x,p.z);}
    if room.tint.z>=2.{return p.xzy;}
    return p;
}
fn incoming()->vec3f{
    return normalize(world(vec3f(room.slope.x,1.,room.slope.y)));
}

fn window(p:vec3f)->vec3f {
    let v=wall(p);
    let d=room.plane.x-v.y;
    let xz=v.xz+d*room.slope.xy;
    return vec3f((xz.x-room.plane.y)*room.slope.z,(room.plane.z-xz.y)*room.slope.w,d/room.plane.w);
}
fn shadow_vertex(p:vec3f)->vec4f {
    let q=window(p);
    return vec4f(2.0*q.x-1.0,1.0-2.0*q.y,q.z,1.0);
}
@vertex fn aperture(@location(0) p:vec3f)->@builtin(position) vec4f {
    return vec4f(shadow_vertex(p).xy,1.0,1.0);
}
@vertex fn caster(@location(0) p:vec3f)->@builtin(position) vec4f {
    return shadow_vertex(p);
}
// The same major-axis projection is used to write the six shadow faces
// and to sample visibility at a moving character, a surface or a fog sample.
fn cube(p:vec3f,f:u32)->vec3f{
    switch f{
        case 0u:{return p.yzx;}
        case 1u:{return vec3f(-p.y,p.z,-p.x);}
        case 2u:{return vec3f(-p.x,p.z,p.y);}
        case 3u:{return vec3f(p.x,p.z,-p.y);}
        case 4u:{return p;}
        default:{return vec3f(p.x,-p.y,-p.z);}
    }
}
fn lantern(i:u32)->bool {return prague() && (u32(room.weather.w) & (1u<<i))!=0u;}

fn height_above(p:vec3f)->f32{
    var floor_z=room.grade.w;
    if room.optics.w>0. {
        let size=vec2i(textureDimensions(ground));
        let uv=(p.xy-room.lower.xy)/(room.upper.xy-room.lower.xy);
        let floors=vec4f(textureLoad(ground,clamp(vec2i(uv*vec2f(size)),vec2i(0),size-vec2i(1)),0));
        for(var i=0;i<4;i++){
            let h=floors[i];
            if h<=p.z+10. && h> -32768. {floor_z=h;break;}
        }
    }
    return max(0.,p.z-floor_z);
}

struct Fragment {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn screen(@builtin(vertex_index) n:u32)->Fragment {
    let uv=vec2f(f32((n<<1u)&2u),f32(n&2u));
    return Fragment(vec4f(uv*vec2f(2,-2)+vec2f(-1,1),0,1),uv);
}
// The depth as the scene left it, 0 near and 1 far.
fn stored(px:vec2i)->f32 {return textureLoad(scene_depth,px,0);}
fn depth(uv:vec2f)->f32 {
    let size=vec2i(textureDimensions(scene_depth));
    let px=clamp(vec2i(uv*vec2f(size)),vec2i(0),size-vec2i(1));
    let d=stored(px);
    let z=room.up.w/max(0.0001,room.forward.w-d);
    if d>=.9999999 && bare() {return min(z,underfoot(uv));}
    return z;
}
// Under a house and past the end of a level nothing is built. In a calm place bare ground goes on
// there, as high as the feet of the hero.
fn bare()->bool {return room.calm.x>0. && room.sight.w>0. && !prague();}
fn underfoot(uv:vec2f)->f32 {
    let z=(room.sight.z-52.)/min(ray(uv).z,-1e-4);
    return select(1e9,z,z>0.);
}
fn ray(uv:vec2f)->vec3f {
    let xy=(uv*room.image.zw-room.image.xy)*room.right.w;
    return room.forward.xyz+xy.x*room.right.xyz-xy.y*room.up.xyz;
}
// Restrict integration to the visible segment inside the building.
// The tactical camera can be behind an open, backface-culled wall.
fn segment(dir:vec3f,far:f32)->vec2f {
    let inv=1.0/select(dir,vec3f(0.00001),abs(dir)<vec3f(0.00001));
    let a=(room.lower.xyz-room.eye.xyz)*inv;
    let b=(room.upper.xyz-room.eye.xyz)*inv;
    let s=min(a,b); let e=max(a,b);
    return vec2f(max(max(s.x,s.y),max(s.z,0.0)),min(min(e.x,e.y),min(e.z,far)));
}
fn visibility(uv:vec2f,d:f32)->f32 {
    return textureSampleCompareLevel(shadows,compare,uv,max(d,0.00001));
}
fn inside(q:vec3f)->bool {
    return all(q>=vec3f(0)) && all(q<=vec3f(1));
}
fn sun()->vec3f {
    if prague(){
        return mix(vec3f(.55,.79,1.12),vec3f(1.2,.756,.404),room.tint.x);
    }
    if room.extra.y>0. {return vec3f(.48,.72,1.08);}
    if courtyard() && room.tone.y<0.5 {
        return mix(vec3f(0.54,0.77,1.10),vec3f(1.13,0.81,0.51),room.tint.x);
    }
    return mix(vec3f(0.30,0.57,1.0),vec3f(1.10,0.715,0.315),room.tint.x);
}
fn glazing(q:vec2f)->vec3f{
    if room.optics.z<0.5{return vec3f(1.);}
    // Radial panes, tracery and the lead between the rose's petals.
    let p=2.*(q-.5);
    let r=length(p);
    let angle=atan2(p.y,p.x);
    let rim=1.-smoothstep(.93,.975,r);
    let a=angle-round(angle*1.27323954)*.78539816;
    let leaf=length((vec2f(cos(a),sin(a))*r-vec2f(.59,0.))*vec2f(3.43,5.9));
    let lead=1.-.86*(1.-smoothstep(.018,.054,min(abs(1.-leaf),abs(r-.24)*2.)));
    let jewel=mix(vec3f(.23,.49,.93),vec3f(1.11,.22,.15),smoothstep(.51,.89,leaf));
    let gold=vec3f(1.26,.81,.28);
    let colour=mix(gold*.75,jewel,smoothstep(.22,.27,r));
    let edge=smoothstep(.88,.9,r);
    return rim*lead*mix(colour,gold,edge);
}
fn wick(i:u32)->bool {return (u32(room.extra.z)&(1u<<i))!=0u;}
fn flicker(i:u32)->f32 {
    if !wick(i){return 1.;}
    let seed=select(dot(room.lamps[i].xyz,vec3f(.014,.081,.013)),f32(i)*17.1,classic());
    let t=room.eye.w*3.1+seed;
    return 1.0+0.052*sin(t)+0.029*sin(t*3.73);
}
fn noise(v:vec2f)->f32 {return fract(52.982*fract(dot(v,vec2f(0.06711056,0.00583715))));}
// Another arrangement of the same grain in every frame that DLSS averages. It stands still without DLSS.
fn moving_noise(v:vec2f)->f32 {return noise(v+5.588238*room.surface.w);}
const FIRE=vec3f(1.0,0.39,0.11);
fn cone_gain(j:u32,v:vec3f)->f32{
    let profile=room.beams[j][1];
    if profile.z==0. {return 1.;}
    let axis=room.beams[j][0];
    let cosine=dot(v,axis.xyz)*inverseSqrt(dot(v,v)+.01);
    return profile.y+profile.z*smoothstep(axis.w,profile.x,cosine);
}
fn lamp_colour(i:u32)->vec3f{
    let base=room.colours[i].rgb;
    if closed(){
        return base*mix(vec3f(.87,.99,1.26),vec3f(1.12,1.,.72),room.tint.x);
    }
    return base;
}


// Clip to the swept volume of the windows in light space. Steps spent
// outside it would contribute nothing, especially when looking down a hall.
fn sun_path(dir:vec3f,r:vec2f)->vec2f{
    let p=window(room.eye.xyz+dir*r.x);
    let delta=window(room.eye.xyz+dir*r.y)-p;
    let inv=1.0/select(delta,vec3f(1e-6),abs(delta)<vec3f(1e-6));
    let a=-p*inv;
    let b=(1.0-p)*inv;
    let s=min(a,b); let e=max(a,b);
    let span=vec2f(max(max(s.x,s.y),max(s.z,0.0)),min(min(e.x,e.y),min(e.z,1.0)));
    return r.x+span*(r.y-r.x);
}
fn extinction(p:vec3f)->f32{
    let t=room.eye.w;
    let eddy=sin(dot(p,vec3f(0.023,0.011,-0.009))+0.14*t)*sin(dot(p,vec3f(-0.013,0.027,0.024))-0.07*t);
    let low=exp2(-height_above(p)*0.024/room.control.z)*(1.0+0.53*eddy);
    let optical=room.fog.w*room.medium.x*(0.76+1.3*room.medium.z*low+0.19*eddy);
    // Keep detail in foreground silhouettes under open sky.
    if prague(){
        return optical*mix(.19,.89,smoothstep(90.,1220.,distance(p,room.eye.xyz)));
    }
    if courtyard(){
        return optical*mix(.075,.52,smoothstep(165.,1390.,distance(p,room.eye.xyz)));
    }
    return optical;
}

// Integrate only the part of each plume between the eye and the first
// opaque surface. Fire has a bright base with several narrower, rising
// tongues. Green braziers have a cooler spiral of luminous vapour instead.
fn plume_light(origin:vec4f,dir:vec3f,r:vec2f,jitter:f32)->vec3f {
    let steam=origin.w==5.;
    let alchemy=origin.w==3.;
    let outside=origin.w==2.;
    let size=select(select(select(1.,1.16,outside),.6,alchemy),1.47,steam);
    let extent=97.*size;
    let centre=origin.xyz+vec3f(0.,0.,48.*size);
    let along=dot(centre-room.eye.xyz,dir);
    let span=vec2f(max(along-extent,r.x),min(along+extent,r.y));
    let nearest=clamp(along,r.x,r.y);
    if span.y<=span.x || distance(room.eye.xyz+dir*nearest,centre)>extent{return vec3f(0.);}
    let time=room.eye.w+.017*origin.x+.003*origin.y;
    let count=select(27u,15u,room.tone.w<30.);
    let ds=(span.y-span.x)/f32(count);
    var heat=vec3f(0.);
    for(var k=0u;k<count;k++){
        let q=(room.eye.xyz+dir*(span.x+(jitter+f32(k))*ds)-origin.xyz)/size;
        let a=q.z/82.;
        if a<-.19 || a>1.71{continue;}
        let t1=.117*q.z-time*5.2;
        let t2=.196*q.z-time*7.9;
        let swirl=vec2f(sin(t1+q.y*.107),cos(t2+q.x*.12));
        let eddy=sin(t2*.83+q.y*.205)*sin(t1*.71+q.x*.31);
        if steam {
            let gust=vec2f(sin(.047*q.z-1.42*time),cos(.063*q.z-1.12*time));
            let wisp=q.xy-vec2f(.14,-.07)*q.z-(2.+7.*a)*gust;
            let r2=dot(wisp,wisp);
            let density=exp2(-r2/max(18.,42.+358.*a*a))*smoothstep(-.09,.12,a)*(1.-smoothstep(.36,1.62,a));
            let veil=field(vec2f(.05*(q.x+q.y),.056*q.z-1.72*time));
            heat+=mix(room.fog.rgb,vec3f(.52,.63,.66),.54)*density*(.16+.56*veil);
        }else if alchemy {
            let spiral=vec2f(cos(5.*a-time*1.1),sin(6.*a-time*1.34));
            let wisp=q.xy-(a*12.+6.)*spiral-.27*swirl;
            let falloff=exp2(-dot(wisp,wisp)/max(38.,80.+68.*a+57.*eddy));
            let curl=smoothstep(-.17,.23,a)*(1.-smoothstep(.15,1.66,a));
            let cool=mix(vec3f(.03,.61,.32),vec3f(.21,.41,.69),clamp(a,0.,1.));
            heat+=cool*falloff*curl*(.37+.29*eddy)*room.medium.x;
        }else{
            let s=q.xy+swirl*(2.5+14.*a)+vec2f(a*5.,a*2.);
            let d=length(s/vec2f(32.,43.));
            let body=(1.-smoothstep(.28,1.12,d+max(0.,a)*1.6+.27*eddy));
            let tip=length(vec2f(abs(s.x)-12.,s.y-11.*sin(s.x*.085+time*2.))/vec2f(10.,17.));
            let lick=(1.-smoothstep(.1,1.2,tip+.59*a+.37*eddy))*(1.-smoothstep(.43,1.14,a));
            let burn=max(body*body,lick)*smoothstep(-.18,.05,a);
            let tint=mix(vec3f(2.4,.15,.007),vec3f(3.2,1.43,.25),burn);
            heat+=tint*burn;
        }
    }
    if steam {return heat*(ds/size)*.012*room.medium.x;}
    return heat*(ds/size)*select(.030,.022,alchemy)*room.medium.w;
}

// Match formerly transparent canals to the actual basin under this ray.
// Depth still wins over the water when an actor, walkway or grate intervenes.
fn basin(d:vec3f,far:f32)->vec3f{
    var hit=vec3f(0.,0.,-32768.);
    if d.z >= -.035 || room.surface.y<=0. {return hit;}
    var near=far+1.5;
    for(var i=0u;i<u32(room.surface.z);i++){
        let level=room.water[i/4u][i%4u];
        let t=(level-room.eye.z)/d.z;
        if t<=0. || t>=near {continue;}
        let q=room.eye.xyz+t*d;
        if abs(map_cell(q.xy).w-level)<1.5 {
            hit=q;
            near=t;
        }
    }
    return hit;
}

// xyz is a micro-normal. W is the water film on this surface. Wind only
// moves open water. Damp stone breaks a reflected lamp into still patches.
fn film(p:vec3f,n:vec3f,water:bool)->vec4f {
    let dry=vec4f(n,0.);
    if room.surface.y<=0. || n.z<.64 {return dry;}
    let t=room.eye.w;
    if water {
        let w=p.xy*.037;
        let tide=vec2f(t*.24,-t*.16);
        let swell=field(w*.65+tide);
        let flow=w+vec2f(1.7,-2.1)*swell;
        let a=field(flow*vec2f(.84,2.1)+tide);
        let b=field(vec2f(.73*flow.x-.62*flow.y,.51*flow.x+flow.y)*2.5-tide*1.38);
        let ripple=vec2f(a-.5,b-.5)*vec2f(.167,.223);
        return vec4f(normalize(vec3f(ripple,1.)),sqrt(room.surface.y));
    }
    if room.weather.z<0. {return dry;}
    let h=abs(map_cell(p.xy).xyz-p.z);
    let error=min(h.x,min(h.y,h.z));
    if error>6. {return dry;}
    let rough=field(p.xy*.084);
    let pool=smoothstep(.20,.87,field(p.xy*.017)*.79+rough*.36);
    let mask=room.surface.y*mix(.11,.87,pool)*(1.-smoothstep(2.,6.,error))*smoothstep(.64,.95,n.z);
    let grain=vec2f(rough-.5,field(p.xy*.17)-.5);
    return vec4f(normalize(n+vec3f(.17*grain,0.)),mask);
}

// The scene before any added light at a pixel of the finished image.
fn behind(pixel:vec2f)->vec3f {
    let scale=vec2f(textureDimensions(backdrop))/room.image.zw;
    return textureLoad(backdrop,vec2i(pixel*scale),0).rgb;
}

// Short screen-space trace against opaque scene depth. The result is a pixel,
// the distance to it and a weight. A miss leaves the room or sky reflection alone.
fn reflected_hit(start:vec3f,reflected:vec3f,water:bool)->vec4f {
    if reflected.z<.02 {return vec4f(0.);}
    let origin=vec3f(dot(start,room.right.xyz),-dot(start,room.up.xyz),dot(start,room.forward.xyz));
    let axis=vec3f(dot(reflected,room.right.xyz),-dot(reflected,room.up.xyz),dot(reflected,room.forward.xyz));
    var last=0.;
    var in_front=true;
    let reach=select(12,18,room.tone.w>=36.);
    for(var k=1;k<=reach;k++){
        var distance=select(2.+1.5*f32(k*k),6.+2.7*f32(k*k),water);
        var q=origin+distance*axis;
        if q.z<12. {break;}
        var px=room.image.xy+q.xy/(q.z*room.right.w);
        let leaves=!in_view(px);
        if leaves {
            if water {break;}
            // The step may cross a wall before it leaves the picture. End it at the
            // border, where the fade is soft, or the steps cut stairs into the image.
            var inside=last;
            for(var b=0;b<7;b++){
                let mid=(inside+distance)*.5;
                let v=origin+axis*mid;
                if in_view(room.image.xy+v.xy/(v.z*room.right.w)) {inside=mid;}
                else {distance=mid;}
            }
            distance=inside;
            q=origin+distance*axis;
            px=room.image.xy+q.xy/(q.z*room.right.w);
        }
        let past=q.z-depth(px/room.image.zw);
        // Far behind what the screen shows there, the ray only passes behind
        // somebody in the foreground. It goes on to the bank itself.
        if past>0. && (water || in_front) && past<1.3*(distance-last)+29. {
            var lo=last;
            var hi=distance;
            var hit=px;
            var error=past;
            for(var b=0;b<4;b++){
                let mid=(lo+hi)*.5;
                let v=origin+axis*mid;
                let uv=room.image.xy+v.xy/(v.z*room.right.w);
                let d=v.z-depth(uv/room.image.zw);
                if d>0. { hi=mid;hit=uv;error=d; }
                else {lo=mid;}
            }
            let edge=min(hit-room.clip.xy,room.clip.zw-hit);
            let border=smoothstep(3.,46.,min(edge.x,edge.y));
            var fade=border*(1.-smoothstep(5.,29.,error))*smoothstep(5.,27.,hi)*(1.-smoothstep(310.,875.,hi));
            if !water {
                // A coarse step can pass behind foreground furniture. Fade at
                // that discontinuity instead of stamping a repeated silhouette.
                let end=1.5*f32(reach*reach);
                // The room goes on past the picture, so let its image thin out
                // well before the border.
                let soft=smoothstep(3.,.2*(room.clip.w-room.clip.y),min(edge.x,edge.y));
                fade=soft*(1.-smoothstep(1.5,7.,error))*smoothstep(1.5,8.,hi)*(1.-smoothstep(.6*end,end,hi));
            }
            return vec4f(hit,hi,fade);
        }
        if leaves {break;}
        in_front=past<=0.;
        last=distance;
    }
    return vec4f(0.);
}

// Open water reflects the bank as it was drawn before the lighting pass.
fn reflected_bank(p:vec3f,dir:vec3f,normal:vec3f)->vec4f {
    let n=normalize(mix(vec3f(0.,0.,1.),normal,.27));
    let start=p-room.eye.xyz+vec3f(0.,0.,1.4);
    let hit=reflected_hit(start,reflect(dir,n),true);
    if hit.w<=0. {return vec4f(0.);}
    let bank=behind(hit.xy);
    return vec4f(bank*bank*room.grade.rgb,hit.w);
}

fn glint(f:vec4f,eye:vec3f,light:vec3f)->f32{
    let h=eye+light;
    let v=max(0.,dot(f.xyz,h)*inverseSqrt(dot(h,h)+.0001));
    let grazing=1.-clamp(dot(f.xyz,eye),0.,1.);
    let fresnel=.20+.59*grazing*grazing;
    return f.w*fresnel*pow(v,mix(15.,58.,f.w))*smoothstep(-.1,.29,dot(f.xyz,light));
}

// Single scattering with Beer-Lambert extinction. Steps adapt to the actual
// visible path. Low mist drifts across the floor in world coordinates.
@fragment fn integrate(i:Fragment)->@location(0) vec4f {
    let v=ray(i.uv);
    let dir=normalize(v);
    var far=depth(i.uv)*length(v);
    if prague() {
        let water=river_surface(dir,far);
        if water.z> -32768. { far=distance(water,room.eye.xyz); }
    } else if room.surface.z>0. {
        let water=basin(dir,far);
        if water.z> -32768. { far=distance(water,room.eye.xyz); }
    }
    let r=segment(dir,far);
    if r.y<=r.x {return vec4f(0,0,0,1);}
    let dens=room.medium.x;
    if dens<=0.0 && room.extra.w==0. {return vec4f(0,0,0,1);}
    let jitter=moving_noise(i.pos.xy);
    // Extinction changes slowly even in the floor mist. Integrate along
    // the whole segment independently of the light's position.
    var mean=0.0;
    for(var k=0u;k<12u;k++){
        mean+=extinction(room.eye.xyz+dir*mix(r.x,r.y,(f32(k)+0.5)/12.0));
    }
    mean/=12.0;
    let trans=exp(-mean*(r.y-r.x));
    let lamp_dir=incoming();
    let mu=dot(dir,lamp_dir);
    let phase=0.76+0.52*mu*mu+1.25*pow(max(0.0,mu),6.0);
    let path=sun_path(dir,r);
    var glow=vec3f(0.);
    if room.control.w>0. && path.y>path.x && room.upper.w*room.medium.y>0.0{
        let ds=(path.y-path.x)/room.tone.w;
        let angle=moving_noise(i.pos.yx+13.8)*6.2831853;
        let cone=vec2f(cos(angle),sin(angle))*room.lower.w*room.slope.zw*1.35;
        let num=u32(room.tone.w);
        for(var k=0u;k<num;k++){
            let s=path.x+(f32(k)+jitter)*ds;
            let p=room.eye.xyz+dir*s;
            let q=window(p);
            let penumbra=cone*(0.3+q.z*3.4)*(fract(0.618034*f32(k)+jitter)-0.5);
            let vis=visibility(q.xy+penumbra,q.z);
            glow+=glazing(q.xy)*vis*extinction(p)*exp(-mean*(s-r.x)-q.z*select(1.5,0.28,courtyard()));
        }
        glow*=ds;
    }
    // Integrate the part of each light sphere in front of the nearest
    // surface. A pillar occludes the glow as well as the direct light.
    var fires=vec3f(0.);
    for(var j=0u;j<u32(room.tone.z);j++){
        let l=room.lamps[j];
        let to=l.xyz-room.eye.xyz;
        let s=dot(to,dir);
        let delta=to-dir*s;
        let d2=dot(delta,delta);
        let rgb=lamp_colour(j)*l.w*flicker(j);
        if classic(){
            let radial=max(0.0,1.0-d2/9800.0);
            let clip=smoothstep(-36.,36.,r.y-s)*smoothstep(-36.,36.,s-r.x);
            fires+=rgb*clip*radial*radial/(1.0+0.0019*d2)*0.102;
        }else{
            let radius=room.colours[j].w;
            let spot=room.beams[j][1].z>0. && !wick(j);
            let share=radius*select(.50,.83,spot);
            let h2=share*share-d2;
            if h2<=0. {continue;}
            let h=sqrt(h2);
            let span=vec2f(max(s-h,r.x),min(s+h,r.y));
            if span.y<=span.x{continue;}
            let stride=(span.y-span.x)/6.;
            var energy=0.;
            for(var k=0;k<6;k++){
                let depth_ray=span.x+(f32(k)+0.34+0.32*jitter)*stride;
                let v0=dir*depth_ray-to;
                let distance2=dot(v0,v0);
                let attenuation=1.-distance2/(share*share);
                let mask=local_vis(j,v0,0.)*cone_gain(j,v0);
                energy+=mask*attenuation*attenuation/(1.+distance2*0.00024);
            }
            let clip=smoothstep(-17.,18.,r.y-s)*smoothstep(-17.,18.,s-r.x);
            let near=select(0.,clip*exp2(-0.0040*d2),wick(j));
            fires+=rgb*(energy*stride*select(select(.000084,.000167,spot),.00030,wick(j))+near*0.16)*room.medium.y
                *exp(-mean*max(0.,s-r.x));
        }
    }
    var lit=sun()*room.upper.w*room.medium.y*glow*phase*room.optics.x*select(1.,.51,courtyard());
    if prague() {
        lit*=cloud_light(room.eye.xyz+dir*mix(r.x,r.y,.63),lamp_dir);
    }
    var sky=0.;
    let eye=wall(room.eye.xyz);
    let dv=wall(dir);
    for(var j=0u;j<u32(room.tint.y);j++){
        let pane=room.panes[j];
        let to=vec3f(pane.x,room.plane.x-16.,pane.y)-eye;
        let s=dot(to,dv);
        let d=to-dv*s;
        let kernel=vec3f(d.x/(pane.z+34.),d.y/61.,d.z/(pane.w+34.));
        let clip=smoothstep(-54.,45.,r.y-s)*smoothstep(-34.,34.,s-r.x);
        sky+=exp2(-1.85*dot(kernel,kernel))*clip;
    }
    var haze=room.fog.rgb*(1.0-trans)+sun()*room.upper.w*dens*sky*0.095;
    if prague() {
        haze=(1.-trans)*mix(vec3f(.138,.22,.266),vec3f(.48,.345,.216),
            .45*pow(max(0.,mu),4.)*room.tint.x);
    }
    for(var j=0u;j<u32(room.extra.w);j++){
        let origin=room.plumes[j];
        if origin.w==4. || (room.medium.w<=0. && origin.w!=5.) {continue;}
        haze+=plume_light(origin,dir,r,jitter);
        if origin.w>=3.{continue;}
        // A loose, convecting column of smoke above the surveyed furnace.
        let top=origin.xyz+vec3f(-19.,0.,83.);
        let at=clamp(dot(top-room.eye.xyz,dir),r.x,r.y);
        let mid=room.eye.xyz+dir*at;
        let u=mid.z-origin.z;
        let plume=mid.xy-top.xy-vec2f(sin(u*0.037+room.eye.w),cos(u*0.02+room.eye.w))*12.;
        let sig=36.+u*.15;
        let smoke=exp2(-dot(plume,plume)/max(sig*sig,1.))*smoothstep(8.,56.,u)*(1.-smoothstep(151.,330.,u));
        let shift=sin(mid.y*.13+room.eye.w)*sin(u*.064-room.eye.w*2.);
        haze+=vec3f(.027,.021,.017)*smoke*(1.+.44*shift)*room.medium.w*dens;
    }
    return vec4f(lit+haze+fires*(room.medium.w*dens),trans);
}

// How deep the four samples of the mist lie that meet at the corner MID of
// their grid, in the order of a gather. In front of DLSS the contact pass has
// looked it up for the same grid, unless it is switched off or the mist is
// coarser. In a full-size picture a sample can lie exactly between two pixels,
// and there the choice between them stays the one this filter always made.
fn mist_depths(mid:vec2f,size:vec2f)->vec4f {
    if room.surface.w>0. && room.contact.x>0. &&
        all(textureDimensions(nearby)==textureDimensions(air)) {
        return textureGather(1,nearby,soft,mid/size);
    }
    let a=clamp(mid-.5,vec2f(.5),size-.5)/size;
    let b=clamp(mid+.5,vec2f(.5),size-.5)/size;
    return vec4f(depth(vec2f(a.x,b.y)),depth(b),depth(vec2f(b.x,a.y)),depth(a));
}
// Cross-bilateral reconstruction keeps the reduced-resolution volume from
// bleeding over Christof, enemies, and foreground walls. A compact Gaussian
// footprint of sixteen samples smooths interleaved march jitter.
fn upsample(uv:vec2f,z:f32)->vec4f {
    if FAST_LIGHTING {return textureSampleLevel(air,soft,uv,0.);}
    let size=vec2f(textureDimensions(air));
    let at=uv*size;
    let first=floor(at-.5);
    var sum=vec4f(0.);
    var weight=0.;
    for(var k=0;k<4;k++){
        let mid=first+2.*vec2f(f32(k&1),f32(k>>1));
        let x=at.x-mid.x+vec4f(.5,-.5,-.5,.5);
        let y=at.y-mid.y+vec4f(-.5,-.5,.5,.5);
        let d=mist_depths(mid,size)-z;
        // Reject samples across material silhouettes before normalising.
        let w=exp2(-.84*(x*x+y*y))/(1.+d*d*.005);
        let total=w.x+w.y+w.z+w.w;
        // One filtered tap can weigh four samples when their weights are the
        // products of a column and a row, as they are on a single surface.
        let share=vec2f(w.y+w.z,w.x+w.y)/total;
        if abs(w.x*w.z-w.y*w.w)<.01*total*total {
            sum+=total*textureSampleLevel(air,soft,(mid-.5+share)/size,0.);
        } else {
            let p=mid/size;
            sum+=vec4f(dot(w,textureGather(0,air,soft,p)),dot(w,textureGather(1,air,soft,p)),
                dot(w,textureGather(2,air,soft,p)),dot(w,textureGather(3,air,soft,p)));
        }
        weight+=total;
    }
    return sum/weight;
}

fn sunlight(p:vec3f)->f32{
    if room.control.w==0. {return 0.;}
    let q=window(p);
    if !inside(q){return 0.;}
    if FAST_LIGHTING {
        let step=room.slope.zw*room.lower.w*.62;
        let s=vec2f(step.x,-step.y);
        let d=q.z-(1.15+.68*room.lower.w)/room.plane.w;
        return .25*(visibility(q.xy+step,d)+visibility(q.xy-step,d)+visibility(q.xy+s,d)+visibility(q.xy-s,d));
    }
    let span=room.lower.w*select((0.32+q.z*4.2),1.25,courtyard());
    var light=0.;
    let bias=(1.15+span*0.54)/room.plane.w;
    for(var x=-1;x<=1;x++){
        for(var y=-1;y<=1;y++){
            let o=vec2f(f32(x),f32(y))*room.slope.zw*span;
            light+=visibility(q.xy+o,q.z-bias);
        }
    }
    return light*(1./9.);
}

// Reconstruct from the least discontinuous pair. Using a central
// derivative on D16 directly quantises grazing light across the floor.
fn tangent(uv:vec2f,delta:vec2f,p:vec3f,z:f32)->vec3f{
    let a=depth(uv+delta);
    let b=depth(uv-delta);
    let va=room.eye.xyz+ray(uv+delta)*a-p;
    let vb=p-room.eye.xyz-ray(uv-delta)*b;
    let d=abs(a-z)-abs(b-z);
    return mix(va,vb,smoothstep(-1.5,1.5,d));
}

// Contact AO is evaluated in camera space. Working with differences keeps
// the floor of a large map as well conditioned as a close view of a hand.
// Snap rays to actual depth samples, also with odd image sizes and DLSS.
fn contact_sample(pixel:vec2f)->vec3f{
    let res=vec2f(textureDimensions(scene_depth));
    let coord=clamp(floor(pixel*res/room.image.zw),vec2f(0.),res-1.);
    let at=(coord+.5)*room.image.zw/res;
    let d=stored(vec2i(coord));
    let z=room.up.w/max(.000001,room.forward.w-d);
    return vec3f((at-room.image.xy)*room.right.w*z,z);
}
fn contact_axis(pixel:vec2f, axis:vec2f, p:vec3f, unit:f32)->vec3f{
    let a=contact_sample(pixel+axis)-p;
    let b=p-contact_sample(pixel-axis);
    // Use both neighbours on a continuous surface and the near side
    // alone at depth discontinuities. unit includes one D16 depth step.
    let cutoff=max(2.*unit,.22*(abs(a.z)+abs(b.z)));
    return mix(a,b,smoothstep(-cutoff,cutoff,abs(a.z)-abs(b.z)));
}
fn in_view(pixel:vec2f)->bool {
    return all(pixel>=room.clip.xy) && all(pixel<room.clip.zw);
}
// Each direction contributes only the largest occluded angle. Bias follows
// the actual precision of the perspective depth buffer. Constant screen-space
// offsets or one fixed depth bias would draw stripes on distant sloping paths.
@fragment fn contacts(i:Fragment)->@location(0) vec4f {
    return contact_occlusion(i);
}
fn contact_occlusion(i:Fragment)->vec4f {
    let pixel=i.uv*room.image.zw;
    let p=contact_sample(pixel);
    let z=p.z;
    let radius=room.contact.y;
    let cell=z*room.right.w;
    let quant=z*z/(65535.*room.up.w);
    let fade=1.-smoothstep(.055,.20,quant/radius);
    if !in_view(pixel) || z>=room.contact.w*.999 || fade<=0. {
        return vec4f(0.,min(z,65000.),0.,0.);
    }
    let stride=clamp(1.7*quant/cell,2.,7.);
    let a=contact_axis(pixel,vec2f(stride,0.),p,quant+.16*cell);
    let b=contact_axis(pixel,vec2f(0.,stride),p,quant+.16*cell);
    let normal=cross(b,a);
    let n=normal*inverseSqrt(max(1.e-10,dot(normal,normal)));
    let facing=abs(dot(n,p)/z);
    let bias=.12+quant*facing;
    let reach=min(radius/cell,.23*room.image.w);
    // Fixed interleaving avoids idle shimmer. The taps are denser near the
    // centre, where moving feet and the base of furniture touch the floor.
    let phase=noise(i.pos.xy);
    let directions=select(8,4,FAST_LIGHTING);
    let steps=select(5,3,FAST_LIGHTING);
    let angle=phase*select(.78539816,1.57079633,FAST_LIGHTING);
    var dir=vec2f(cos(angle),sin(angle));
    var total=0.;
    for(var k=0;k<directions;k++){
        var horizon=0.;
        let jitter=fract(phase*3.13+f32(k)*.618034);
        for(var s=0;s<steps;s++){
            let t=(f32(s)+.25+.65*jitter)/f32(steps);
            let at=pixel+dir*(1.15+reach*t*t);
            if !in_view(at){break;}
            let delta=contact_sample(at)-p;
            let d2=dot(delta,delta);
            let slope=(dot(delta,n)-bias)*inverseSqrt(max(d2,1.e-6));
            let falloff=max(0.,1.-d2/(radius*radius));
            horizon=max(horizon,(slope-.065)*falloff*falloff);
        }
        total+=horizon;
        dir=select(vec2f(dir.x-dir.y,dir.x+dir.y)*.70710678,vec2f(-dir.y,dir.x),FAST_LIGHTING);
    }
    // Store depth and the slope of the local tangent plane for the
    // edge-preserving filter. Limit the extrapolation at grazing angles.
    let slope=clamp(n.xy/max(.14,facing),vec2f(-4.),vec2f(4.));
    return vec4f(total*select(1.55/8.,1.84/4.,FAST_LIGHTING)*fade,z,slope);
}
fn ambient_visibility(uv:vec2f,z:f32)->f32{
    if room.contact.x<=0. || z>=room.contact.w*.999 {return 1.;}
    if FAST_LIGHTING && room.contact.z<=0. {
        return 1.-min(.82,room.contact.x*textureSampleLevel(nearby,soft,uv,0.).x);
    }
    let res=vec2f(textureDimensions(nearby));
    let at=uv*res-.5;
    let base=floor(at+.5);
    let cell=z*room.right.w;
    let quant=z*z/(65535.*room.up.w);
    let span=.24+cell*2.15+quant*1.35;
    var sum=0.;
    var weight=0.;
    for(var k=0;k<9;k++){
        let q=clamp(base+vec2f(f32(k%3),f32(k/3))-1.,vec2f(0.),res-1.);
        let tap=textureLoad(nearby,vec2i(q),0);
        let offset=at-q;
        let predicted=tap.y+dot(tap.zw,offset*room.image.zw/res)*cell;
        let diff=(predicted-z)/span;
        let w=exp2(-1.13*dot(offset,offset))/(1.+diff*diff);
        sum+=w*tap.x;
        weight+=w;
    }
    // A subpixel sliver may have no matching neighbours. Never pull the
    // background's occlusion across it. The ray estimate also sees hidden
    // surfaces. Use one bounded attenuation for the two overlapping estimates.
    var loss=sum/max(.19,weight);
    if room.contact.z>0. {
        let size=vec2f(textureDimensions(traced_visibility));
        let ray_vis=textureLoad(traced_visibility,vec2i(uv*size),0).y;
        loss=max(loss,1.-ray_vis*ray_vis);
    }
    return 1.-min(.82,room.contact.x*loss);
}

// Desaturate distant ground after all local colours have been applied.
// The neutral surround is used only where no indoor surface was drawn.
fn matte(uv:vec2f)->vec3f {
    let v=uv-vec2f(.5);
    return vec3f(.018,.014,.022)+vec3f(.031,.026,.032)*(1.-smoothstep(.03,.46,dot(v,v)));
}
// How deep a place lies behind the corners around the tactical observer, in
// this frame or in the one before. OFFSET leads from him to the place.
fn veil(offset:vec2f,before:bool)->f32 {
    let dist=length(offset);
    if dist<0.01 {return 0.;}
    let bin=atan2(offset.y,offset.x)*40.743665+256.;
    let i=i32(floor(bin));
    var veil=0.;
    let reach=clamp(dist*.19,90.,175.);
    // A soft penumbra around corners keeps the silhouette legible
    // while orbiting. Never brighten the space behind a solid wall.
    for (var k=-4;k<=5;k++) {
        let w=5.-abs(f32(k)-fract(bin));
        let n=u32(i+k);
        let row=(n/4u)%64u;
        let r=select(room.horizon[row],past.horizon[row],before)[n%4u];
        veil+=w*smoothstep(18.,reach,dist-r);
    }
    return veil*.04;
}
fn scouting(colour:vec3f,p:vec3f,uv:vec2f)->vec3f {
    if room.sight.w<=0. {return colour;}
    let offset=p.xy-room.eye.xy-room.sight.xy;
    let d=length(offset)/room.sight.w;
    let grey=dot(colour,vec3f(.2126,.7152,.0722));
    // Where enemies may stand, what the party cannot see sinks into the dark. In a calm place it
    // is only black and white.
    let dark=1.-room.calm.x;
    let behind=veil(offset,false);
    let base=mix(colour,vec3f(grey),max(smoothstep(.72,1.,d),behind*room.calm.x))*(1.-.56*dark*smoothstep(1.,1.94,d));
    return mix(base,matte(uv),behind*dark);
}

// Whether the neutral surround of the tactical view covers this pixel.
fn surround(uv:vec2f,open:bool)->bool {
    return open && room.sight.w>0. && (!prague() || normalize(ray(uv)).z< -0.12) && in_view(uv*room.image.zw);
}
// The surface seen at this pixel. W is one where water covers the ground drawn there.
fn shown(uv:vec2f,z:f32)->vec4f {
    let v=ray(uv);
    if room.surface.z>0. && in_view(uv*room.image.zw) {
        let surface=basin(normalize(v),length(v)*z);
        if surface.z> -32768. {return vec4f(surface,1.);}
    }
    return vec4f(room.eye.xyz+v*z,0.);
}
// Linear light with the exposure applied, as the finished picture takes it.
fn exposed(light:vec3f)->vec4f {
    return vec4f(clamp(light*room.tone.x,vec3f(0.),vec3f(1000.)),1.);
}

// The game stores lit, gamma-encoded colour. Decode it for the light
// calculation and keep the engraved wood and stone detail under the
// highlights. The tone curve follows in picture.wgsl.
@fragment fn illuminate(i:Fragment)->@location(0) vec4f {
    let source=textureLoad(backdrop,vec2i(i.pos.xy),0);
    let open=open_sky(i.uv);
    let nothing=surround(i.uv,open);
    let dark=matte(i.uv);
    if nothing && room.calm.x<=0. {return vec4f(dark*dark,1.);}
    let z=depth(i.uv);
    let dir=normalize(ray(i.uv));
    if nothing || prague() && open {
        // Haze closes the view beyond the last ground of a calm place.
        var far:vec3f;
        if prague() {far=chimney_smoke(dir,1.e6,skyline(dir,incoming()));}
        else {let mist=upsample(i.uv,z); far=.05*room.fog.rgb*mist.a+mist.rgb;}
        let lit=exposed(far);
        if !nothing {return lit;}
        return vec4f(mix(dark*dark,lit.rgb,room.calm.x),1.);
    }
    let seen=shown(i.uv,z);
    let p=seen.xyz;
    let water=seen.w>0.;
    let step=2.0/vec2f(textureDimensions(scene_depth));
    let norm=cross(tangent(i.uv,vec2f(0,step.y),p,z),tangent(i.uv,vec2f(step.x,0),p,z));
    var n=norm*inverseSqrt(max(1.e-10,dot(norm,norm)));
    n=select(-n,n,dot(n,room.eye.xyz-p)>0.);
    if water {n=vec3f(0.,0.,1.);}
    let film_layer=film(p,n,water);
    let key=incoming();
    let incidence=0.25+0.75*max(0.,dot(n,key));
    let light=sunlight(p);
    let mist=upsample(i.uv,z);
    var rgb=source.rgb;
    // The shine painted onto people glitters in the sun as well, and their bodies are round.
    let made=textureLoad(surface_colour,vec2i(i.pos.xy),0);
    let someone=surface_figure(made.a);
    let flat_n=n;
    if someone {
        let round=textureLoad(surface_normal,vec2i(i.pos.xy),0).xyz;
        if dot(round,round)>.25 && !surface_covers(made.a) {n=normalize(round);}
        n=select(-n,n,dot(n,room.eye.xyz-p)>0.);
    }
    var snow=0.;
    if room.weather.z<0. && n.z>.58 && !water {
        let h=abs(map_cell(p.xy).xyz-p.z);
        snow=1.-smoothstep(2.,6.,min(h.x,min(h.y,h.z)));
        // A blue wash is already painted into the snow. Neutralise it
        // under moonlight, preserving the amber pools at street lamps.
        let blue=smoothstep(.03,.23,rgb.b-rgb.r);
        let ice=dot(rgb,vec3f(.22,.62,.16))*vec3f(.91,1.,1.092);
        rgb=mix(rgb,ice*(.97+.06*field(p.xy*.18)),snow*(.26+.66*blue));
    }
    let luma=dot(rgb,vec3f(0.25,0.64,0.11));
    var result=rgb*rgb*room.grade.rgb;
    var diffuse=(rgb*0.88+0.074)*(0.55+0.45*luma);
    if !classic(){
        diffuse=mix((rgb*1.25+.014)*(.9+.10*luma),diffuse,smoothstep(.045,.5,luma));
        // A shared toe for shadow adaptation. Painted stone, skin and cloth
        // brighten together in low light. No object is treated as emissive.
        let shade=1.-smoothstep(.02,.41,luma);
        let moon=courtyard() && room.tone.y>0.;
        let dim=select(.45,1.56,moon);
        result*=1.+shade*select(dim,2.1,room.extra.y>0.);
    }
    // Occlude ambient illumination. The sun and flames have their own
    // visibility, and glazing, airborne particles and mist emit or scatter.
    let ambient=ambient_visibility(i.uv,z);
    result*=ambient;
    let q=window(p);
    let direct=select(1.80,0.86,courtyard());
    result+=sun()*room.upper.w*light*diffuse*incidence*direct*glazing(q.xy);
    if prague(){
        result=daylight(i,p,n,rgb,ambient,light,key,someone);
    }
    if closed() {
        let tone=mix(vec3f(0.78,0.9,1.10),vec3f(1.14,0.98,0.76),room.tint.x);
        result*=tone*room.upper.w;
    }
    if !classic(){
        let low=1.-smoothstep(8.,128.,height_above(p));
        result+=room.fog.rgb*diffuse*(.085+.123*low)*room.upper.w*ambient;
    }
    if room.surface.x>0. {
        // Old lightmaps have already attenuated the material in the colour
        // buffer. Recover reflected illumination in shade without lighting
        // black texels, ignoring occluders or giving actors a personal halo.
        let shade=1.-smoothstep(.035,.46,luma);
        let sky=.82+.29*n.z;
        let hue=mix(vec3f(1.),normalize(room.fog.rgb)*1.71,.56);
        let indirect=room.surface.x*(.52+3.26*shade)*sky;
        result+=rgb*hue*indirect*ambient*room.upper.w;
    }
    var reflection=vec3f(0.);
    if film_layer.w>0. {
        result*=1.-.13*film_layer.w;
        reflection+=room.fog.rgb*film_layer.w*(.14+.24*(1.+dir.z))*ambient;
        if water {
            let bank=reflected_bank(p,dir,film_layer.xyz);
            let grazing=1.-clamp(-dot(dir,film_layer.xyz),0.,1.);
            let weight=film_layer.w*bank.w*(.22+.60*grazing*grazing);
            // The flat, painted water has no normal map. Break the
            // reflected sky into ripples at shallow viewing angles.
            let sky=clamp(dot(film_layer.xy,vec2f(2.3,-2.7))+.5,0.,1.);
            reflection*=mix(.67,1.33,sky);
            result*=1.-weight;
            reflection=mix(reflection,bank.xyz+room.fog.rgb*.12,weight);
        }
        if room.control.w>0. {
            reflection+=sun()*room.upper.w*light*glint(film_layer,-dir,key)*.77;
        }
    }
    var bounce=vec3f(0.);
    for(var j=0u;j<u32(room.tone.z);j++){
        let lamp=room.lamps[j];
        let delta=lamp.xyz-p;
        let d2=dot(delta,delta);
        let radius=room.colours[j].w;
        if d2>=radius*radius{continue;}
        let attenuation=max(0.,1.0-d2/(radius*radius));
        let lambert=max(0.,dot(n,delta)*inverseSqrt(d2+0.01));
        // A step off the surface, or the coarse lamp shadows draw stripes on it.
        let vis=local_vis(j,flat_n*(1.+.012*sqrt(d2))-delta,room.lower.w);
        if lantern(j) {
            // Light the glass without bleaching its dark lead frame.
            let core=exp2(-dot(delta,delta)/252.);
            let glass=smoothstep(.115,.345,luma);
            result+=lamp_colour(j)*room.medium.w*lamp.w*core*(.14+2.42*glass);
        }
        let power=lamp.w*flicker(j)*attenuation*attenuation*cone_gain(j,-delta);
        let falloff=select(12.0/(radius*radius),0.0007,classic());
        let response=select(.16+.84*lambert,.28+.72*lambert,classic());
        bounce+=lamp_colour(j)*power*vis*response/(1.+d2*falloff);
        if film_layer.w>0. {
            let spec=glint(film_layer,-dir,delta*inverseSqrt(d2+.01));
            reflection+=lamp_colour(j)*power*vis*spec*room.medium.w*1.38/(1.+d2*falloff*.26);
        }
    }
    result+=reflection+bounce*room.medium.w*diffuse*select(1.46,0.70,classic());
    // Vienna’s icy cobbles share the cold fill on the snow banks.
    // Compress only the blue excess after direct lighting, so warm lamps
    // and objects above the snow keep their own colour.
    if snow>0. {
        let cold=smoothstep(.026,.22,result.b-max(result.r,result.g));
        let grey=dot(result,vec3f(.21,.62,.17));
        result=mix(result,grey*vec3f(.84,.98,1.19),.67*cold*snow);
    }
    let wp=wall(p);
    if room.tint.y>0. && wp.y>room.plane.x-170.0 {
        var spill=0.;
        for(var j=0u;j<u32(room.tint.y);j++){
            let pane=room.panes[j];
            let delta=max(vec2f(0.),abs(wp.xz-pane.xy)-pane.zw);
            let d=vec3f(delta,wp.y-room.plane.x);
            spill+=exp2(-dot(d,d)*0.00029);
        }
        result+=sun()*room.upper.w*diffuse*spill*select(.15,.045,room.optics.z>0.);
        let glass=1.-smoothstep(0.65,2.1,abs(wp.y-room.plane.x));
        let on_pane=window(world(vec3f(wp.x,room.plane.x,wp.z)));
        if glass>0.0 && inside(on_pane) {
            let colour=glazing(on_pane.xy);
            var glow=colour*(.045+rgb*rgb*1.74);
            if room.optics.z>0. {
                // Lift the actual painted rose on the wall. Retain the dark
                // leadwork instead of replacing its design with the shaft mask.
                let ink=1.-exp(-rgb*31.);
                glow=(ink*.73+.0025)*vec3f(2.2,1.55,1.);
            }
            result+=sun()*room.upper.w*glass*visibility(on_pane.xy,0.0005)*glow;
        }
    }
    if courtyard() && !prague() && !inside(q){
        let dir=normalize(ray(i.uv));
        let alignment=max(0.,dot(dir,key));
        let rim=pow(alignment,24.);
        let disk=smoothstep(.99962,.99979,alignment);
        result=rgb*rgb+sun()*room.upper.w*(0.39*rim+3.1*disk);
    }
    for(var j=0u;j<u32(room.extra.w);j++){
        let emitter=room.plumes[j];
        if emitter.w>=3.{continue;}
        let d=p-emitter.xyz;
        let k=vec3f(d.xy/49.,d.z/26.);
        let t=room.eye.w;
        let ember=exp2(-1.72*dot(k,k));
        let crust=sin(dot(d.xy,vec2f(.4,.13))+.33*t)*sin(dot(d.xy,vec2f(.3,-.24))-.15*t);
        result+=vec3f(1.45,.232,.021)*room.medium.w*ember*(.73+.54*crust+.085*sin(t*4.2));
    }
    if prague() {return exposed(chimney_smoke(dir,distance(p,room.eye.xyz),result*mist.a+mist.rgb));}
    return exposed(result*mist.a+mist.rgb*vec3f(1.05,1.0,1.0));
}

// Tiny specks are seeded in the room, never on the camera. The light
// can move independently. Only motes between the window, the eye and
// the nearest occluder can contribute.
struct DustVertex {
    @builtin(position) clip:vec4f,
    @location(0) local:vec2f,
    @location(1) shadow:vec3f,
    @location(2) view:vec2f,
    @location(3) tint:vec4f,
}
fn shift(x:u32)->f32{
    var a=x*747796405u+2891336453u;
    a=((a>>((a>>28u)+4u))^a)*277803737u;
    return f32((a>>22u)^a)*2.3283064e-10;
}
@vertex fn mote(@builtin(instance_index) index:u32,@builtin(vertex_index) n:u32)->DustVertex{
    let id=index*4u;
    let seed=vec3f(shift(id),shift(id+1u),shift(id+2u));
    let power=shift(id+3u);
    let t=room.eye.w*(0.2+0.08*seed.y)+power*91.;
    let drift=vec3f(13.*sin(t),9.*cos(1.34*t),12.*sin(0.82*t));
    // Motes in the large exterior map live in a world-space repeating
    // volume. Its edge fades before wrapping to avoid particles following
    // the camera. The convent retains the original seed distribution.
    let extent=vec3f(1740.,1740.,1260.);
    let local=fract(seed-room.eye.xyz/extent+vec3f(.5))-.5;
    var at=local*extent+room.eye.xyz+drift;
    var tint=sqrt(sun());
    var vis=1.;
    var gain=1.;
    var aspect=1.;
    var width=0.42+0.7*power;
    if index>=8192u {
        let start=room.plumes[(index-8192u)/256u];
        // Hot particles leave the coals, slow, curl and cool. Fainter,
        // floating sparks last longer than the small incandescent flecks.
        let age=fract(room.eye.w*(.34+.42*seed.z)+seed.x);
        let lift=age*(1.62-.62*age);
        let arc=seed.y*6.2831853;
        let radial=(.23+power)*36.;
        let swirl=vec2f(cos(arc+1.6*age),sin(arc+age*2.7));
        let drift_x=age*(-53.-37.*power)+10.*age*sin(3.*t);
        let rise=lift*(86.+156.*seed.z);
        at=start.xyz+vec3f(radial*swirl+vec2f(drift_x,8.*sin(t+age)),rise);
        tint=mix(vec3f(1.25,0.90,0.34),vec3f(1.,0.21,0.025),smoothstep(.15,.83,age));
        gain=room.medium.w*(.34+.66*power)*(1.-smoothstep(.36,1.,age))*smoothstep(0.,.04,age);
        gain*=0.74+.26*sin(t*7.+age*13.);
        aspect=1.+(1.-age)*1.8;
        width=.74+1.13*power;
        if start.w>=4.{gain=0.;}
        else if start.w==2.{
            gain*=.71;
            if (index%256u)>98u{gain=0.;}
        }else if start.w==3.{
            let phase=fract(room.eye.w*(.14+.24*seed.z)+seed.x);
            let around=arc+4.4*phase;
            at=start.xyz+vec3f(vec2f(sin(around),cos(around))*radial*(.29+.48*phase),phase*92.);
            tint=mix(vec3f(.22,1.,.51),vec3f(.31,.56,.98),phase);
            aspect=1.18;
            gain=.43*room.medium.w*smoothstep(0.,.26,phase)*(1.-smoothstep(.25,1.,phase));
            if (index%256u)>76u{gain=0.;}
        }
        vis=0.;
    }else if classic(){
        at=mix(room.lower.xyz,vec3f(room.upper.xy,281.),seed)+drift;
        if at.z<2.{gain=0.;}
    }else if room.weather.z<0. {
        // Snow drifts in world space. Wrap at the outer edge of a cell around the view.
        let fall=vec3f(8.+power*5.,-3.,-34.-power*27.)*room.eye.w;
        let wrap=fract(seed+(fall-room.eye.xyz)/extent+vec3f(.5))-.5;
        at=room.eye.xyz+wrap*extent+drift*0.68;
        tint=vec3f(.76,.84,1.);
        vis=0.;
        width=.46+.52*power;
        aspect=1.+power*.38;
        gain=.57*(1.-smoothstep(.38,.5,max(max(abs(wrap.x),abs(wrap.y)),abs(wrap.z))));
    }else if closed() || (room.tone.z>0. && index<1024u) {
        vis=0.;
        if room.tone.z>0. {
            let lamp_id=index%u32(max(1.,room.tone.z));
            let lamp=room.lamps[lamp_id];
            vis=-1.-f32(lamp_id);
            let offset=(seed-.5)*room.colours[lamp_id].w*1.35;
            at=lamp.xyz+offset+drift;
            tint=sqrt(room.colours[lamp_id].xyz);
            gain=lamp.w*room.medium.w*(1.-smoothstep(.18,.65,length(seed-.5)))*0.17;
        }else{gain=0.;}
    }else{
        gain=1.-smoothstep(.37,.5,max(max(abs(local.x),abs(local.y)),abs(local.z)));
    }
    let q=window(at);
    let delta=at-room.eye.xyz;
    let z=dot(delta,room.forward.xyz);
    if (vis>0. && !inside(q))||z<=24.||gain<=0.||any(at<room.lower.xyz)||any(at>room.upper.xyz){
        return DustVertex(vec4f(-2.,-2.,0.,1.),vec2f(0),vec3f(0),vec2f(0),vec4f(0));
    }
    let focal=1./(z*room.right.w);
    let px=room.image.xy+vec2f(dot(delta,room.right.xyz),-dot(delta,room.up.xyz))*focal;
    let corner=array<vec2f,6>(vec2f(-1,-1),vec2f(-1,1),vec2f(1,1),vec2f(-1,-1),vec2f(1,1),vec2f(1,-1))[n];
    let radius=clamp(width*focal,1.3,4.0);
    let clip=(px+corner*radius*vec2f(1.,aspect))/room.image.zw*vec2f(2,-2)+vec2f(-1,1);
    var alpha=gain*(0.15+power*0.85)*smoothstep(24.,104.,z)*(0.80+0.20*sin(t*3.4));
    if index<8192u && room.weather.z>=0.{
        alpha*=min(0.62,room.medium.x*room.medium.y*room.upper.w*0.29);
    }
    var lookup=q;
    if vis<0.{lookup=at-room.lamps[u32(-vis-1.)].xyz;}
    return DustVertex(vec4f(clip,0,1),corner,lookup,vec2f(z,alpha),vec4f(tint,vis));
}
@fragment fn dust(i:DustVertex)->@location(0) vec4f{
    var vis=1.;
    if i.tint.w>0.{vis=visibility(i.shadow.xy,i.shadow.z);}
    if i.tint.w<0.{vis=local_vis(u32(round(-i.tint.w-1.)),i.shadow,0.);}
    let fade=smoothstep(0.,5.,depth(i.clip.xy/room.image.zw)-i.view.x);
    let disk=max(0.,exp2(-4.9*dot(i.local,i.local))-0.034);
    return vec4f(i.tint.rgb,i.view.y*vis*fade*disk);
}
