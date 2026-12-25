// What the surfaces of the picture are made of, and the paint of people without the shine that was
// painted into it. The daylight of Prague and the light of every look both build on it.
@group(0) @binding(16) var surface_normal: texture_2d<f32>;
@group(0) @binding(17) var surface_colour: texture_2d<f32>;

// No paint is blacker than this.
const DARKEST=.0004;

fn weigh(c:vec3f)->f32 {return dot(c,vec3f(.25,.64,.11));}
fn strongest(c:vec3f)->f32 {return max(c.r,max(c.g,c.b));}

// The share of a figure's pixel that looks like bare metal. One picture covers a body from head to
// foot, cloth, skin and mail, and its shine is painted in. So nothing on it gleams but this.
fn bare_metal(made:vec4f)->f32{
    let top=max(strongest(made.rgb),1e-3);
    let grey=1.-smoothstep(.10,.28,1.-min(made.r,min(made.g,made.b))/top);
    return surface_traits(surface_kind(made.a)).y*grey*smoothstep(.25,.60,top);
}
