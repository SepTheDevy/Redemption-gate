// Every lamp of the place, filled in by lights.rs. A shader that wants them declares
//   var<storage,read> lamps: Lamps;
//   var lamp_cells: texture_3d<u32>;
// and walks through the few that can reach a point:
//   var walk=lamps_near(p);
//   for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)) { ... lamps.list[j] ... }
struct Lamp {
    at: vec3f,
    // Nothing is lit beyond this distance.
    reach: f32,
    // Colour, strength and flicker of this frame. Below zero it darkens.
    light: vec3f,
    halo: f32,
    // Where a cone points, and the cosine at its rim. Below -1 the lamp shines all round.
    axis: vec3f,
    rim: f32,
    core: f32,
    spill: f32,
    beam: f32,
    // Its shadow map, below zero for none. Behind the point stands how far it has faded in.
    slot: f32,
    // Flicker of this frame around zero.
    breath: f32,
    // Above zero for a light that is gone in a moment and gets by with a rough shadow. Below zero
    // for one that falls on nothing but people.
    brief: f32,
    fall: f32,
    // Radius of the flame, the bulb or the pane.
    size: f32,
}
struct Lamps {
    corner: vec3f,
    // Cells per world unit.
    scale: f32,
    cells: vec3f,
    fixed: f32,
    moving: f32,
    // The sheet of sight.rs: width of a square, squares in a row and how far it has faded in.
    sight_side: f32,
    sight_across: f32,
    sight_share: f32,
    // How far the bounced light has faded in.
    bounce_share: f32,
    spare_a: f32,
    spare_b: f32,
    spare_c: f32,
    list: array<Lamp>,
}

struct LampWalk {
    // Eight two-byte numbers, strongest lamp first. Zero ends them.
    named: vec4u,
    // Where a crowded cell keeps its other eight, x below zero for none.
    rest: vec3i,
    moving: i32,
}
fn lamps_near(p:vec3f)->LampWalk{
    let at=floor((p-lamps.corner)*lamps.scale);
    if any(at<vec3f(0.)) || any(at>=lamps.cells) {return LampWalk(vec4u(0u),vec3i(-1),0);}
    let cell=vec3i(at)*vec3i(2,1,1);
    let named=textureLoad(lamp_cells,cell,0);
    return LampWalk(named,select(vec3i(-1),cell+vec3i(1,0,0),named.w>65535u),0);
}
// The next lamp of a walk, or -1. The moving ones come last.
fn lamp_next(walk:ptr<function,LampWalk>)->i32{
    var named=(*walk).named;
    if named.x==0u && (*walk).rest.x>=0 {
        named=textureLoad(lamp_cells,(*walk).rest,0);
        (*walk).rest.x=-1;
    }
    let number=i32(named.x&65535u);
    if number>0 {
        (*walk).named=(named>>vec4u(16u))|vec4u(named.yzw<<vec3u(16u),0u);
        return number-1;
    }
    let moving=(*walk).moving;
    if moving>=i32(lamps.moving) {return -1;}
    (*walk).moving=moving+1;
    return i32(lamps.fixed)+moving;
}

// How much of lamp j arrives at a squared distance, one at the lamp and zero at its reach.
fn lamp_fade(j:i32,d2:f32)->f32{
    let reach=lamps.list[j].reach;
    let q=d2/(reach*reach);
    let edge=max(0.,1.-q);
    let fade=edge*edge/(1.+lamps.list[j].fall*q);
    // The moving lamps end a hair earlier. Nobody sees it, but it keeps the graphics driver from
    // folding both kinds into one path, which costs a street full of lamps a tenth of its light pass.
    return select(fade,fade-.0001,f32(j)>=lamps.fixed);
}
// What its cone lets through towards v, a unit vector away from the lamp.
fn lamp_aim(j:i32,v:vec3f)->f32{
    let rim=lamps.list[j].rim;
    if rim< -1. {return 1.;}
    let along=dot(v,lamps.list[j].axis);
    return lamps.list[j].spill+lamps.list[j].beam*smoothstep(rim,lamps.list[j].core,along);
}
// The light a scene keeps for faces. Neither the air nor the ground shows it.
fn lamp_for_faces(j:i32)->bool{return lamps.list[j].brief<0.;}
// Light from all sides at a point in the air, without shadows: for rain, snow and smoke.
fn lamps_at(p:vec3f)->vec3f{
    var sum=vec3f(0.);
    var walk=lamps_near(p);
    for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)){
        if lamp_for_faces(j) {continue;}
        let d=p-lamps.list[j].at;
        let d2=dot(d,d);
        let fade=lamp_fade(j,d2);
        if fade>0. {sum+=lamps.list[j].light*fade*lamp_aim(j,d*inverseSqrt(d2+.01));}
    }
    return sum;
}
