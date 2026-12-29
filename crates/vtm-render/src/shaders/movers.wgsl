// The shadows of people and of everything else that moves. The walls come from the sight maps, so
// this sheet holds only what stands in the light of the strongest lamps: one tile for each side
// of the cube round a lamp where something is to be seen, cut down to the part of the side that
// it fills. A texel keeps the reciprocal distance of what the lamp sees there and that it sees
// anything at all. Both may be averaged, so the smaller copies of the sheet give the soft edge
// behind a wide flame in a few reads. A lamp that is carried about has no sight map and gets the
// walls into its tiles as well.
//
// Takes the place of lanterns.wgsl in places with a look of their own. Belongs behind atmosphere,
// lamps and sight. movers.rs plans the sheet, wgpu_device/shadows.rs has it drawn.
struct MoverTile {
    lamp: vec3f,
    // Reciprocal distance of the nearest thing along the axis of the side.
    nearest: f32,
    // Where the tile begins on the side, and its reciprocal width there.
    corner: vec2f,
    scale: f32,
    // Texels along it. Zero: nothing is to be seen on this side.
    side: f32,
    // Where it begins in the sheet, in texels.
    place: vec2f,
}
struct Footprint {
    centre: vec3f,
    opacity: f32,
    scale: vec2f,
}
struct Movers {
    // Six sides for each lamp with a slot.
    tiles: array<MoverTile,192>,
    feet: array<Footprint,16>,
}
@group(0) @binding(43) var mover_sheet: texture_2d<f32>;
@group(0) @binding(44) var<uniform> movers: Movers;
@group(0) @binding(45) var mover_smooth: sampler;

// A soft contact follows this pose. Bound its height so it cannot paint a
// shadow on a wall or another storey. Neighbours share the darkest contact.
fn footing(p:vec3f)->f32{
    var shade=0.;
    for(var k=0;k<16;k++){
        let foot=movers.feet[k];
        if foot.opacity<=0. {break;}
        let d=(p-foot.centre)*vec3f(foot.scale,.065);
        let amount=max(0.,1.-dot(d,d));
        shade=max(shade,amount*amount*foot.opacity);
    }
    return shade;
}

// Large tiles in the sheet, and copies of it at half the size of the last.
const MOVER_SHEET=vec2f(8.,4.);
const MOVER_COPIES=5.;
// What is nearer to a flame than this belongs to its candle.
const MOVER_NEAR=9.;
// No edge of a shadow gets wider than this, as the tangent of an angle at the lamp.
const MOVER_WIDE=.25;

struct MoverCast {
    @builtin(position) at: vec4f,
    @location(0) far: f32,
}
@vertex fn mover(@location(0) p:vec3f,@builtin(instance_index) index:u32)->MoverCast {
    let tile=movers.tiles[index];
    let v=cube(p-tile.lamp,index%6u);
    let at=(v.xy-tile.corner*v.z)*tile.scale;
    return MoverCast(vec4f(2.*at.x-v.z,v.z-2.*at.y,v.z-MOVER_NEAR,v.z),v.z);
}
@fragment fn mover_distance(i:MoverCast)->@location(0) vec2f {return vec2f(1./i.far,1.);}

struct MoverCopy {
    @builtin(position) at: vec4f,
    @location(0) @interpolate(flat) corner: vec2f,
}
@vertex fn mover_tile(@builtin(vertex_index) n:u32,@builtin(instance_index) place:u32)->MoverCopy {
    let corner=vec2f(f32(place%8u),f32(place/8u));
    let step=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(0,1),vec2f(1,0),vec2f(1,1))[n];
    let at=(corner+step)/MOVER_SHEET;
    return MoverCopy(vec4f(2.*at.x-1.,1.-2.*at.y,0.,1.),corner);
}
// The next smaller copy of a tile. Here `mover_sheet` is the last one.
@fragment fn mover_shrink(i:MoverCopy)->@location(0) vec2f {
    let size=vec2f(textureDimensions(mover_sheet));
    let low=i.corner/MOVER_SHEET*size+.5;
    let high=(i.corner+1.)/MOVER_SHEET*size-.5;
    var sum=vec2f(0.);
    for(var k=0;k<4;k++){
        let o=vec2f(f32(k&1),f32(k>>1u))*1.5-.75;
        let at=clamp(i.at.xy*2.+o,low,high);
        sum+=textureSampleLevel(mover_sheet,mover_smooth,at/size,0.).xy;
    }
    return sum*.25;
}

fn mover_side(d:vec3f)->u32{
    let a=abs(d);
    if a.z>=max(a.x,a.y) {return select(5u,4u,d.z>0.);}
    if a.y>=a.x {return select(3u,2u,d.y>0.);}
    return select(1u,0u,d.x>0.);
}
// Mean over a disc of this radius on a tile. Places and lengths count in widths of the tile.
fn mover_blur(tile:MoverTile,at:vec2f,wide:f32)->vec2f{
    let size=vec2f(textureDimensions(mover_sheet));
    let level=clamp(log2(wide*tile.side*.5),0.,MOVER_COPIES);
    let rim=.5*exp2(ceil(level))/tile.side;
    let first=clamp(at,vec2f(rim),vec2f(1.-rim));
    var sum=textureSampleLevel(mover_sheet,mover_smooth,(tile.place+first*tile.side)/size,level).xy;
    var o=vec2f(.49,.2)*wide;
    for(var k=0;k<4;k++){
        let t=clamp(at+o,vec2f(rim),vec2f(1.-rim));
        sum+=textureSampleLevel(mover_sheet,mover_smooth,(tile.place+t*tile.side)/size,level).xy;
        o=vec2f(-o.y,o.x);
    }
    return sum*.2;
}
// Share of a disc on a tile where something stands in front of a surface, and the reciprocal
// distance of that. `own` is the one of the surface at `at`, `slope` how it changes across a tile.
fn mover_ahead(tile:MoverTile,at:vec2f,wide:f32,own:f32,slope:vec2f,turn:vec2f,taps:i32)->vec2f{
    let size=vec2f(textureDimensions(mover_sheet));
    let rim=1./tile.side;
    var way=turn;
    var sum=vec2f(0.);
    for(var k=0;k<taps;k++){
        let t=clamp(at+way*wide*sqrt((f32(k)+.5)/f32(taps)),vec2f(rim),vec2f(1.-rim));
        way=vec2f(-.7373688*way.x-.6754902*way.y,.6754902*way.x-.7373688*way.y);
        let seen=textureGather(0,mover_sheet,mover_smooth,(tile.place+t*tile.side)/size);
        let px=t*tile.side-.5;
        let part=fract(px);
        let off=(floor(px)+.5)/tile.side-at;
        let limit=own+slope.x*(off.x+vec4f(0.,1.,1.,0.)*rim)+slope.y*(off.y+vec4f(1.,1.,0.,0.)*rim);
        let share=vec4f(1.-part.x,part.x,part.x,1.-part.x)*vec4f(part.y,part.y,1.-part.y,1.-part.y)
            *select(vec4f(0.),vec4f(1.),seen>limit);
        sum+=vec2f(dot(share,vec4f(1.)),dot(share,seen));
    }
    return sum/vec2f(f32(taps),max(sum.x,1e-6));
}
// Share of the light of lamp j that people and things let through to a point on a surface facing
// along n, and for a lamp on the move the walls. The edge of a shadow is as wide as the lamp
// makes it: sharp at the feet, softer the farther it falls. `before` tells how far the point
// stands in front of the wall behind it. `px` turns the pattern from pixel to pixel while DLSS
// smooths it out.
fn movers_let(j:i32,p:vec3f,n:vec3f,someone:bool,px:vec2f,before:f32)->f32{
    let d=p-lamps.list[j].at;
    let side=mover_side(d);
    let tile=movers.tiles[u32(lamps.list[j].slot)*6u+side];
    if tile.side<=0. {return 1.;}
    let v=cube(d,side);
    if v.z<=MOVER_NEAR || v.z*tile.nearest<=1. {return 1.;}
    var own=1./v.z;
    let at=(v.xy*own-tile.corner)*tile.scale;
    if any(at<=vec2f(0.)) || any(at>=vec2f(1.)) {return 1.;}
    let texel=1./tile.side;
    let size=lamps.list[j].size*tile.scale;
    let most=MOVER_WIDE*tile.scale;
    let widest=clamp(size*(tile.nearest-own),1.5*texel,most);
    // The walls are not in the tiles of a fixed lamp, so all that is there and nearer throws its
    // shadow on them. People and things are, and what is close before them is their own front.
    if f32(j)<lamps.fixed {
        var met=mover_blur(tile,at,widest);
        if met.y<=.002 {return 1.;}
        let wide=clamp(size*(met.x/met.y-own),1.5*texel,most);
        if wide<.9*widest {met=mover_blur(tile,at,wide);}
        // How far in front of the surface that is, or behind it.
        let gap=v.z-met.y/max(met.x,1e-9);
        let least=select(select(0.,4.,abs(before)>3.),8.,someone);
        return 1.-met.y*smoothstep(least,2.5*least+1.5,gap);
    }
    // The walls must not shade themselves either. Bodies have few and flat faces.
    var slope=vec2f(0.);
    var least=1.5*texel;
    if someone {
        own=1./max(v.z-8.,MOVER_NEAR);
        least=max(least,2.*own*tile.scale);
    } else {
        let facing=cube(n,side);
        let off=dot(facing,v);
        slope=facing.xy/min(off,-.05*v.z)/tile.scale;
        own+=1.5*own*own;
    }
    var angle=0.;
    if room.surface.w>0. {angle=6.2831853*moving_noise(px+3.7);}
    let turn=vec2f(cos(angle),sin(angle));
    // What is gone in a moment gets by with two reads and no second look for the width of the edge.
    if lamps.list[j].brief>0. {return 1.-mover_ahead(tile,at,max(widest*.6,least),own,slope,turn,2).x;}
    // The small tiles of the weaker lamps on the move are soft enough with fewer reads.
    let large=tile.side*MOVER_SHEET.x>=f32(textureDimensions(mover_sheet).x);
    let first=mover_ahead(tile,at,max(widest,least),own,slope,turn,select(4,6,large));
    if first.x<=0. {return 1.;}
    let wide=clamp(size*(first.y-own),least,max(least,most));
    return 1.-mover_ahead(tile,at,wide,own,slope,turn,select(6,10,large)).x;
}
// Share of the light of lamp j that reaches a point on a surface facing along n, past walls,
// people and things. People have no smooth normals, for them `n` is the way to the lamp.
fn lamp_open(j:i32,p:vec3f,n:vec3f,someone:bool,px:vec2f)->f32{
    let slot=lamps.list[j].slot;
    var open=1.;
    var before=0.;
    if f32(j)<lamps.fixed {
        let seen=lamp_sees(j,p,n);
        open=seen.x;
        before=seen.y;
    }
    if slot<0. || open<=0. {return open;}
    return open*mix(1.,movers_let(j,p,n,someone,px,before),fract(slot)/.99);
}
// The same for a point in the air, in a single read for the walls and one for the rest.
fn movers_let_air(j:i32,p:vec3f)->f32{
    let d=p-lamps.list[j].at;
    let side=mover_side(d);
    let tile=movers.tiles[u32(lamps.list[j].slot)*6u+side];
    if tile.side<=0. {return 1.;}
    let v=cube(d,side);
    if v.z<=MOVER_NEAR || v.z*tile.nearest<=1. {return 1.;}
    let at=(v.xy/v.z-tile.corner)*tile.scale;
    if any(at<=vec2f(0.)) || any(at>=vec2f(1.)) {return 1.;}
    // The tiles of a lamp on the move have no smaller copies.
    let level=select(0.,1.,f32(j)<lamps.fixed);
    let place=clamp(at*tile.side,vec2f(1.),vec2f(tile.side-1.));
    let uv=(tile.place+place)/vec2f(textureDimensions(mover_sheet));
    let met=textureSampleLevel(mover_sheet,mover_smooth,uv,level).xy;
    return 1.-select(0.,met.y,met.x*(v.z-1.5)>met.y);
}
fn lamp_open_air(j:i32,p:vec3f)->f32{
    let slot=lamps.list[j].slot;
    var open=1.;
    if f32(j)<lamps.fixed {open=lamp_sees_air(j,p);}
    if slot<0. || open<=0. {return open;}
    return open*mix(1.,movers_let_air(j,p),fract(slot)/.99);
}

// The same for the j-th lamp of the room and a point `d` away from it.
fn local_vis(j:u32,d:vec3f,rough:f32)->f32{
    let number=i32(room.beams[j][1].w)-1;
    if number<0 {return 1.;}
    return lamp_open_air(number,room.lamps[j].xyz+d);
}
