// Light that walls and floors throw on, kept by probes in the air. bounce.rs fills it in and
// holds the same sums for the processor. A shader that wants it declares
//   var<storage,read> bounce: Bounce;
//   var bounce_index: texture_3d<u32>;
//   var bounce_sight: texture_2d<f32>;
//   var bounce_smooth: sampler;
struct BounceProbe {
    home: vec4f,
    // Mean light from all sides (w) and the direction it comes from (xyz).
    red: vec4f,
    green: vec4f,
    blue: vec4f,
}
struct Bounce {
    corner: vec3f,
    cell: f32,
    // Points of the grid along each axis, zero without any probe.
    size: vec3f,
    // Distance maps side by side in the sight texture.
    columns: f32,
    list: array<BounceProbe>,
}
const BOUNCE_SIDE=8.;

fn bounce_arriving(row:vec4f,n:vec3f)->f32{
    let far=length(row.xyz);
    let share=min(far/max(row.w,1e-6),1.);
    let half=.5+.5*dot(row.xyz,n)/max(far,1e-6);
    let power=1.+2.*share;
    let even=(1.-share)/(1.+share);
    return row.w*(even+(1.-even)*(power+1.)*pow(max(half,0.),power));
}
fn bounce_step(from_:f32,to:f32,x:f32)->f32{
    let t=clamp((x-from_)/(to-from_),0.,1.);
    return t*t*(3.-2.*t);
}
fn bounce_fold(d:vec3f)->vec2f{
    let flat=d.xy/max(abs(d.x)+abs(d.y)+abs(d.z),1e-9);
    if d.z>=0. {return flat;}
    return (1.-abs(flat.yx))*select(vec2f(-1.),vec2f(1.),flat>=vec2f(0.));
}
// Whether a probe sees a point, between zero and one.
fn bounce_sees(number:u32,p:vec3f)->f32{
    let d=p-bounce.list[number].home.xyz;
    let long=length(d);
    let far=long/bounce.cell;
    let place=(bounce_fold(d/max(long,1e-9))*.5+.5)*(BOUNCE_SIDE-2.)+1.;
    // The card divides whole numbers far more slowly than these.
    let row=floor((f32(number)+.5)/bounce.columns);
    let tile=vec2f(f32(number)-row*bounce.columns,row)*BOUNCE_SIDE;
    let uv=(tile+place)/vec2f(textureDimensions(bounce_sight));
    let seen=textureSampleLevel(bounce_sight,bounce_smooth,uv,0.).xy;
    if far<=seen.x {return 1.;}
    let spread=max(seen.y-seen.x*seen.x,.01);
    let share=spread/(spread+(far-seen.x)*(far-seen.x));
    return share*share*share;
}
// The light at a place, blended from the probes around it.
struct BounceHere {
    red: vec4f,
    green: vec4f,
    blue: vec4f,
    // Zero where no probe can tell.
    known: f32,
}
// `n` is the way the surface faces and `v` the direction it is seen from.
fn bounce_near(p:vec3f,n:vec3f,v:vec3f)->BounceHere{
    let start=p+(n*.15+v*.1)*bounce.cell;
    let q=(start-bounce.corner)/bounce.cell;
    let base=floor(q);
    let part=q-base;
    var total=0.;
    var red=vec4f(0.);
    var green=vec4f(0.);
    var blue=vec4f(0.);
    for(var i=0u;i<8u;i++){
        let step=vec3f(f32(i&1u),f32((i>>1u)&1u),f32(i>>2u));
        let at=base+step;
        if any(at<vec3f(0.)) || any(at>=bounce.size) {continue;}
        let number=textureLoad(bounce_index,vec3i(at),0).x;
        if number==0u {continue;}
        let probe=bounce.list[number-1u];
        let shares=mix(1.-part,part,step);
        // A probe behind the surface knows nothing about its light.
        let facing=dot(n,normalize(probe.home.xyz-p));
        var weight=.01+.99*bounce_step(-.25,.25,facing);
        weight*=bounce_sees(number-1u,start);
        if weight<.2 {weight*=weight*weight*25.;}
        weight*=shares.x*shares.y*shares.z+1e-3;
        red+=probe.red*weight;
        green+=probe.green*weight;
        blue+=probe.blue*weight;
        total+=weight;
    }
    if total<=1e-6 {return BounceHere(vec4f(0.),vec4f(0.),vec4f(0.),0.);}
    return BounceHere(red/total,green/total,blue/total,1.);
}
// What of it comes from around the direction n.
fn bounce_from(here:BounceHere,n:vec3f)->vec4f{
    return vec4f(bounce_arriving(here.red,n),bounce_arriving(here.green,n),
        bounce_arriving(here.blue,n),here.known);
}
// Light that arrives on a surface facing n, seen from the direction v. The last number is zero
// where no probe can tell.
fn bounce_at(p:vec3f,n:vec3f,v:vec3f)->vec4f{
    return bounce_from(bounce_near(p,n,v),n);
}
