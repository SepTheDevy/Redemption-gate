// The lens of a filmed conversation. What lies behind and in front of the
// face in focus is blurred on its own, in a smaller picture: the background
// takes no light from anybody who stands sharp before it, and a shoulder
// close to the lens melts over what is behind it. A last pass over the
// finished image adds the grain of the film and slightly darker corners.
struct Cinema {
    focus: vec4f, // distance, depth that stays sharp on either side, blur far away and the largest one, in pixels
    part: vec4f,  // first and last pixel of the world in this raster
    grid: vec4f,  // pixels per side of one sample, tiles the largest blur can cross
    film: vec4f,  // strength of grain and corners, grain pictures per second, share of the grain, size of a grain
}
@group(0) @binding(60) var<uniform> cinema: Cinema;
@group(0) @binding(61) var filmed: texture_2d<f32>;
@group(0) @binding(62) var lens_smooth: sampler;
// The small picture and how far each of its samples spreads in its own pixels: less than zero before the focus.
@group(0) @binding(63) var small_light: texture_2d<f32>;
@group(0) @binding(64) var small_reach: texture_2d<f32>;
// The largest blur around, before the focus and behind it.
@group(0) @binding(65) var widest: texture_2d<f32>;
// The blurred picture behind, the one in front with its cover, and what part of that light glows by itself.
@group(0) @binding(66) var far_light: texture_2d<f32>;
@group(0) @binding(67) var near_light: texture_2d<f32>;
@group(0) @binding(68) var near_own: texture_2d<f32>;

const LENS_TILE=8;
const LENS_TAPS=48;
// The blur sets in without a visible line where the sharp zone ends.
const LENS_EASE=22.;

// How far a point at distance Z spreads in pixels of this raster.
fn blur_of(z:f32)->f32 {
    let off=z-cinema.focus.x;
    let out=max(0.,abs(off)-cinema.focus.y);
    let wide=cinema.focus.z*out*out/((out+LENS_EASE)*max(z,1.));
    return sign(off)*min(wide,cinema.focus.w);
}
fn blur_at(px:vec2i)->f32 {
    let at=clamp(px,vec2i(cinema.part.xy),vec2i(cinema.part.zw));
    return blur_of(depth((vec2f(at)+.5)/vec2f(textureDimensions(scene_depth))));
}
// How much of the blurred picture shows at a blur of so many of its pixels.
fn softened(c:f32)->f32 {return smoothstep(.3,1.3,abs(c));}

struct Sample {
    @location(0) light: vec4f,
    @location(1) reach: f32,
}
// One sample of the small picture stands for what is most out of focus in it. A sharp cheek
// must not colour the sample of the wall beside it.
@fragment fn lens_split(@builtin(position) pos:vec4f)->Sample {
    let side=i32(cinema.grid.x);
    let corner=vec2i(pos.xy)*side;
    var blur:array<f32,16>;
    var most=0.;
    for(var i=0;i<side*side;i++) {
        blur[i]=blur_at(corner+vec2i(i%side,i/side));
        if abs(blur[i])>abs(most) {most=blur[i];}
    }
    var light=vec4f(0.);
    var whole=0.;
    for(var i=0;i<side*side;i++) {
        let px=clamp(corner+vec2i(i%side,i/side),vec2i(cinema.part.xy),vec2i(cinema.part.zw));
        let seen=textureLoad(filmed,px,0);
        let alike=1.-smoothstep(.3,1.,abs(blur[i]-most)/(1.+.25*abs(most)));
        // A single bright pixel counts for less, or it would flicker as it moves.
        let weight=(alike+.001)/(1.+.5*strongest(seen.rgb));
        light+=weight*seen;
        whole+=weight;
    }
    return Sample(light/whole,most/cinema.grid.x);
}

@fragment fn lens_tiles(@builtin(position) pos:vec4f)->@location(0) vec2f {
    let corner=vec2i(pos.xy)*LENS_TILE;
    let last=vec2i(textureDimensions(small_reach))-1;
    var most=vec2f(0.);
    for(var i=0;i<LENS_TILE*LENS_TILE;i++) {
        let c=textureLoad(small_reach,min(corner+vec2i(i%LENS_TILE,i/LENS_TILE),last),0).x;
        most=max(most,vec2f(-c,c));
    }
    return most;
}
// Carries the largest blur on to all tiles it can reach.
@fragment fn lens_spread(@builtin(position) pos:vec4f)->@location(0) vec2f {
    let last=vec2i(textureDimensions(widest))-1;
    let way=i32(cinema.grid.y);
    let side=2*way+1;
    var most=vec2f(0.);
    for(var i=0;i<side*side;i++) {
        let at=vec2i(pos.xy)+vec2i(i%side,i/side)-way;
        most=max(most,textureLoad(widest,clamp(at,vec2i(0),last),0).xy);
    }
    return most;
}

struct Blurred {
    @location(0) behind: vec4f,
    @location(1) before: vec4f,
    @location(2) own: f32,
}
// Lights far out of focus stand out as discs. They count for a little more than their area.
fn shine(light:vec3f)->f32 {return 1.+.6*min(strongest(light),4.);}

// The sample K of all that fill a disc evenly, as whole pixels.
fn in_disc(k:i32,wide:f32)->vec2i {
    let away=wide*sqrt((f32(k)+.5)/f32(LENS_TAPS));
    let angle=2.3999632*f32(k);
    return vec2i(round(away*vec2f(cos(angle),sin(angle))));
}
// Every sample is read as it is. One in between two would mix a face into the wall behind it.
@fragment fn lens_gather(@builtin(position) pos:vec4f)->Blurred {
    let px=vec2i(pos.xy);
    let first=vec2i(cinema.part.xy/cinema.grid.x);
    let last=vec2i(cinema.part.zw/cinema.grid.x);
    let here=textureLoad(small_light,px,0);
    let c=textureLoad(small_reach,px,0).x;
    let around=textureSampleLevel(widest,lens_smooth,pos.xy/(f32(LENS_TILE)*vec2f(textureDimensions(widest))),0.).xy;
    var out=Blurred(here,vec4f(0.),0.);

    // Behind. A sample that is sharp or in front itself finds out what the wall beside it looks
    // like, so that the edge of a figure can be laid over it.
    let blurred=c>.2;
    let front=c< -.2;
    let wide=select(select(around.y,around.x,front),c,blurred);
    if wide>.2 {
        var sum=vec4f(0.);
        var whole=0.;
        for(var k=0;k<LENS_TAPS;k++) {
            let way=in_disc(k,wide);
            let at=clamp(px+way,first,last);
            let there=textureLoad(small_reach,at,0).x;
            var weight=smoothstep(.1,.6,there);
            if front {weight=smoothstep(-.6,-.1,there);}
            else if blurred {weight*=saturate(there-length(vec2f(way))+.5);}
            if weight<=0. {continue;}
            let light=textureLoad(small_light,at,0);
            let counts=weight*shine(light.rgb);
            sum+=counts*light;
            whole+=counts;
        }
        if whole>.02 {out.behind=sum/whole;}
    }

    // In front. Each sample spreads over a disc of its own size and covers a part of what is there.
    if around.x>.3 {
        var sum=vec4f(0.);
        var whole=0.;
        var cover=0.;
        var own=vec2f(0.);
        for(var k=0;k<LENS_TAPS;k++) {
            let way=in_disc(k,around.x);
            let at=clamp(px+way,first,last);
            let there=-textureLoad(small_reach,at,0).x;
            let off=length(vec2f(way));
            let cut=softened(max(there,0.));
            own+=saturate(-c-off+.5)*vec2f(cut,1.);
            let weight=saturate(there-off+.5)*cut;
            if weight<=0. {continue;}
            let light=textureLoad(small_light,at,0);
            let spread=around.x/max(there,.5);
            let counts=weight*shine(light.rgb);
            sum+=counts*light;
            whole+=counts;
            cover+=weight*min(spread*spread,8.);
        }
        if whole>0. {
            // At a straight edge one half is covered, so it fades alike to both sides. A place in
            // front that few of the wide samples meet knows its cover from its own disc.
            var part=cover/f32(LENS_TAPS);
            if front && own.y>0. {part=max(part,own.x/own.y);}
            let covered=smoothstep(0.,1.,part*1.1);
            let light=sum/whole;
            out.before=vec4f(light.rgb,1.)*covered;
            out.own=light.a*covered;
        }
    }
    return out;
}
// Fills the gaps between the samples of a disc.
@fragment fn lens_fill(@builtin(position) pos:vec4f)->Blurred {
    let unit=1./vec2f(textureDimensions(far_light));
    var out=Blurred(vec4f(0.),vec4f(0.),0.);
    for(var i=0;i<4;i++) {
        let at=(pos.xy+vec2f(f32(i%2),f32(i/2))-.5)*unit;
        out.behind+=.25*textureSampleLevel(far_light,lens_smooth,at,0.);
        out.before+=.25*textureSampleLevel(near_light,lens_smooth,at,0.);
        out.own+=.25*textureSampleLevel(near_own,lens_smooth,at,0.).x;
    }
    return out;
}
// The sharp picture, softened where it is out of focus, and what is in front of the focus on top.
@fragment fn lens_join(i:Fragment)->@location(0) vec4f {
    let px=vec2i(i.pos.xy);
    let seen=textureLoad(filmed,px,0);
    let at=i.pos.xy/(cinema.grid.x*vec2f(textureDimensions(far_light)));
    // The outline of a sharp figure passes into the blur over one pixel, or it would show steps.
    var amount=softened(blur_at(px)/cinema.grid.x)*.5;
    for(var k=0;k<4;k++) {
        let step=vec2i(select(0,k*2-1,k<2),select(k*2-5,0,k<2));
        amount+=softened(blur_at(px+step)/cinema.grid.x)*.125;
    }
    var light=seen;
    if amount>0. {light=mix(seen,textureSampleLevel(far_light,lens_smooth,at,0.),amount);}
    let front=textureSampleLevel(near_light,lens_smooth,at,0.);
    if front.a>0. {
        let own=textureSampleLevel(near_own,lens_smooth,at,0.).x;
        light=light*(1.-front.a)+vec4f(front.rgb,own);
    }
    return light;
}

// Film. Soft grains wander from one picture into the next, so that nothing flickers and nothing
// ever stands still like dirt on a pane.
fn grain_seed(p:vec2i,n:i32)->f32 {
    var h=u32(p.x)*1597334677u ^ u32(p.y)*3812015801u ^ u32(n)*2912667907u;
    h=(h^(h>>15u))*2246822519u;
    h=(h^(h>>13u))*3266489917u;
    return f32((h^(h>>16u))&0xffffu)/65535.-.5;
}
fn grain_picture(pos:vec2f,n:i32)->f32 {
    // Every picture lies on another grid.
    let at=pos/cinema.film.w+97.*vec2f(grain_seed(vec2i(n,7),3),grain_seed(vec2i(n,11),5));
    let cell=floor(at);
    let part=at-cell;
    let p=vec2i(cell);
    let blend=part*part*(3.-2.*part);
    return mix(mix(grain_seed(p,n),grain_seed(p+vec2i(1,0),n),blend.x),
        mix(grain_seed(p+vec2i(0,1),n),grain_seed(p+vec2i(1,1),n),blend.x),blend.y);
}
// What the finished image is multiplied with, less three quarters. The blending adds these.
@fragment fn lens_film(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let clock=room.eye.w*cinema.film.y;
    let part=fract(clock);
    let n=i32(floor(clock))&0xffff;
    let grain=(grain_picture(pos.xy,n)*(1.-part)+grain_picture(pos.xy,n+1)*part)
        /sqrt((1.-part)*(1.-part)+part*part);
    let half_size=max((room.clip.zw-room.clip.xy)*.5,vec2f(1.));
    let out=length((pos.xy-room.clip.xy)/half_size-1.)*.70710678;
    let corner=smoothstep(.45,1.05,out);
    return vec4f(vec3f(.25+cinema.film.x*(cinema.film.z*grain-.075*corner)),0.);
}
