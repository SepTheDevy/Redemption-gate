// Depth maps of the six strongest lamps with walls and people in them, drawn anew for every
// frame: the shadows of the old light. Belongs behind atmosphere. In places with a look of their
// own movers.wgsl takes the place of this file.
@group(0) @binding(4) var lanterns: texture_depth_2d;

const WICK=9.0;
fn near_wick(i:u32)->f32 {return select(WICK,22.,lantern(i));}
fn distance_clip(z:f32,i:u32)->f32{
    let r=room.colours[i].w;
    let clip=near_wick(i);
    return (z-clip)*(r/(r-clip));
}
@vertex fn local_caster(@location(0) p:vec3f,@builtin(instance_index) index:u32)->@builtin(position) vec4f{
    let l=index/6u;
    let v=cube(p-room.lamps[l].xyz,index%6u);
    return vec4f(v.xy,distance_clip(v.z,l),v.z);
}
fn local_vis(j:u32,d:vec3f,rough:f32)->f32{
    if f32(j)>=room.tint.w{return 1.;}
    let a=abs(d);
    var face=select(0u,1u,d.x<0.);
    if a.y>a.x {face=select(2u,3u,d.y<0.);}
    if a.z>max(a.x,a.y){face=select(4u,5u,d.z<0.);}
    let v=cube(d,face);
    if v.z<near_wick(j)+1.{return 1.;}
    let uv=0.5+0.5*vec2f(v.x,-v.y)/v.z;
    let size=vec2f(textureDimensions(lanterns));
    let side=size.x/6.;
    let bias=0.65+v.z*(0.005+rough*0.003);
    let z=max(v.z-bias,near_wick(j));
    let depth_ref=distance_clip(z,j)/z;
    let offset=side*vec2f(f32(face),f32(j));
    let at=uv*side;
    let border=vec2f(side-0.65);
    let base=offset+clamp(at,vec2f(0.65),border);
    if rough <= 0.1 {return textureSampleCompareLevel(lanterns,compare,base/size,depth_ref);}
    var sum=0.;
    let spread=rough*(0.18+v.z*0.001);
    for(var k=0;k<4;k++){
        let o=vec2f(f32(k&1),f32(k>>1))*2.-1.;
        let px=offset+clamp(at+o*spread,vec2f(0.65),border);
        sum+=textureSampleCompareLevel(lanterns,compare,px/size,depth_ref);
    }
    return sum*0.25;
}
