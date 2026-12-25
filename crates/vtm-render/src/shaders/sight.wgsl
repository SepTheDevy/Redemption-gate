// Whether the walls let the light of a lamp through, from the sheets that sight.rs fills in.
// A shader that wants it declares, besides `lamps`,
//   var lamp_sight: texture_2d<f32>;
//   var lamp_edges: texture_2d<u32>;
// Each texel of lamp_sight holds the plane of the wall that the lamp sees there: the product of
// xyz with any point of the plane, counted from the lamp, is one. The size of w is zero, or for a
// texel near a rim one more than the distance of the next wall behind that one. There lamp_edges
// tells how the light fades across the texel, on the one wall and on the other. W is below zero
// where the texels to the right, below and between say the same, and at least one in size there.
fn sight_fold(d:vec3f)->vec2f{
    let flat=d.xy/max(abs(d.x)+abs(d.y)+abs(d.z),1e-9);
    if d.z>=0. {return flat;}
    return (1.-abs(flat.yx))*select(vec2f(-1.),vec2f(1.),flat>=vec2f(0.));
}
// The other way round. Beyond an edge the sphere goes on at the mirrored place.
fn sight_unfold(e:vec2f)->vec3f{
    var o=e;
    if abs(o.x)>1. {o=vec2f(sign(o.x)*2.-o.x,-o.y);}
    if abs(o.y)>1. {o=vec2f(-o.x,sign(o.y)*2.-o.y);}
    let z=1.-abs(o.x)-abs(o.y);
    let fall=max(-z,0.);
    return normalize(vec3f(o-select(vec2f(-fall),vec2f(fall),o>=vec2f(0.)),z));
}
// Where the square of lamp j starts in the sheet, inside its rim.
fn sight_square(j:i32)->vec2f{
    // The card divides whole numbers far more slowly than these.
    let row=floor((f32(j)+.5)/lamps.sight_across);
    return vec2f(f32(j)-row*lamps.sight_across,row)*lamps.sight_side+1.;
}
// Light on a wall at `far` in the strip where a rim throws its shadow, `off` texels away from
// the middle of one. The rim is this share of the way to the wall away. Nearer to it the strip
// is narrower, and in front of it there is none.
fn sight_step(bits:u32,off:vec2f,rim:f32,far:f32,long:f32)->f32{
    let q=(vec3f(vec3u(bits,bits>>9u,bits>>18u)&vec3u(511u))-256.)/255.;
    let across=q*abs(q)*8.;
    var grown=1.;
    if rim>0. {grown=clamp((1.-rim*far/long)/max(1.-rim,1e-4),0.,1.);}
    let line=(across.x+dot(across.yz,off))/max(grown,.02);
    let lit=clamp(1.03/(1.+exp(min(-4.*line,40.)))-.015,0.,1.);
    return mix(1.,lit,smoothstep(.02,.1,grown));
}
// Ground may bend by this much on the way before it shades a point, less under a low lamp.
const RISE:f32=3.;
// How far a point `d` away from the lamp stands in front of a wall.
fn sight_gap(wall:vec3f,d:vec3f)->f32{return (1.-dot(d,wall))/max(length(wall),1e-6);}
// What one texel says about a point `d` away from the lamp on a surface facing along n. `cell` is
// its place in the sheet and `wall` what stands there, `middle` its middle on the unfolded square
// from -1 to 1, `off` how far the point is from there in texels.
fn sight_texel(cell:vec2i,wall:vec4f,middle:vec2f,off:vec2f,d:vec3f,n:vec3f)->f32{
    let behind=dot(d,wall.xyz)-1.>min(RISE*length(wall.xyz),.1);
    // No rim shades a marked texel.
    if !behind && wall.w<=0. {return 1.;}
    let way=sight_unfold(middle);
    let long=length(d);
    // Height of the lamp above the surface.
    let high=-dot(d,n);
    let slope=dot(way,n);
    let far=1./max(dot(way,wall.xyz),1e-6);
    // The wall hides the point if it stands out from the plane of the surface as well.
    if !behind || far*slope+high<=min(RISE,.1*max(high,0.)) {
        if wall.w<=0. {return 1.;}
        let bits=textureLoad(lamp_edges,cell,0).xy;
        let rim=f32((bits.x>>27u)+(bits.y>>27u)*32u)/1023.;
        return sight_step(bits.x,off,rim,far,long);
    }
    let next=abs(wall.w)-1.;
    if next<=0. {return 0.;}
    // Along a line that never meets the plane the point itself has to do.
    let meets=min(select(long,-high/min(slope,-1e-3),slope<-1e-3),long*2.);
    if meets*.98-8.>next {return 0.;}
    return sight_step(textureLoad(lamp_edges,cell,0).y,off,far/next,next,long);
}
// Share of the light of lamp j that gets past the walls to a point on a surface facing along n, and
// how far the point stands in front of the wall that the lamp sees there.
fn lamp_sees(j:i32,p:vec3f,n:vec3f)->vec2f{
    if lamps.sight_side<=0. || f32(j)>=lamps.fixed {return vec2f(1.,0.);}
    let d=p-lamps.list[j].at;
    let inner=lamps.sight_side-2.;
    let at=(sight_fold(d)*.5+.5)*inner-.5;
    let base=floor(at);
    let part=at-base;
    let corner=vec2i(sight_square(j)+base);
    let first=textureLoad(lamp_sight,corner,0);
    var gap=sight_gap(first.xyz,d);
    // Mostly the first of the four texels around the point can speak for all of them.
    if first.w<0. {
        let past=dot(d,first.xyz)-1.;
        if past<=min(RISE*length(first.xyz),.1) {return vec2f(1.,gap);}
        // The wall hides the point if it stands out from the plane of the surface as well.
        if first.w==-1. {
            let high=-dot(d,n);
            let hidden=high*past>min(RISE,.1*max(high,0.))*(past+1.);
            return vec2f(select(1.,1.-lamps.sight_share,hidden),gap);
        }
    }
    var open=0.;
    for(var k=0;k<4;k++){
        let step=vec2f(f32(k&1),f32(k>>1u));
        let sides=abs(1.-step-part);
        let share=sides.x*sides.y;
        let cell=corner+vec2i(step);
        var wall=first;
        if k>0 {wall=textureLoad(lamp_sight,cell,0);}
        if all(sides>=vec2f(.5)) {gap=sight_gap(wall.xyz,d);}
        open+=share*sight_texel(cell,wall,(base+step+.5)/inner*2.-1.,part-step,d,n);
    }
    return vec2f(mix(1.,open,lamps.sight_share),gap);
}
// The same share for a point in the air, without the soft edges.
fn lamp_sees_air(j:i32,p:vec3f)->f32{
    if lamps.sight_side<=0. || f32(j)>=lamps.fixed {return 1.;}
    let d=p-lamps.list[j].at;
    let inner=lamps.sight_side-2.;
    let at=clamp((sight_fold(d)*.5+.5)*inner,vec2f(0.),vec2f(inner-.001));
    let wall=textureLoad(lamp_sight,vec2i(sight_square(j)+at),0).xyz;
    let behind=dot(d,wall)-1.>min(RISE*length(wall),.1);
    return mix(1.,select(1.,0.,behind),lamps.sight_share);
}
