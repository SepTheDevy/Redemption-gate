// Material response for the light pass. Inputs and outputs are in linear light.
// One old model texture may cover the face, armour and clothes. Keep the paint
// on a figure matte except where bright bare metal was positively identified.
fn surface_grain(traits:vec4f,figure:bool,bare:f32)->f32 {
    return select(traits.x,mix(.95,max(traits.x,.36),bare),figure);
}

// Metals return coloured light even straight on. Keep the colour of the paint
// and allow the lit room to show in the dark parts of a blade or brass fitting.
fn metal_colour(kind:u32,a:vec3f)->vec3f {
    let peak=max(a.r,max(a.g,a.b));
    let tint=a/max(peak,1.e-4);
    if kind==SURFACE_GOLD {
        return vec3f(.94,.63,.24)*mix(vec3f(1.),tint,.38)*mix(.38,1.,smoothstep(.015,.38,peak));
    }
    if kind==SURFACE_STEEL {
        return mix(vec3f(.61,.65,.69),tint*.64,.30)*mix(.30,1.,smoothstep(.015,.40,peak));
    }
    return clamp(a*2.2,vec3f(.08),vec3f(.95));
}

// The light that leaves the shaded side of a thin object. The brighter
// parts of a painted texture stand for thinner material. Skin and flesh
// scatter red farther than blue. Clear glass has its own response.
fn transmission(kind:u32,share:f32,value:f32)->vec3f {
    let thin=share*mix(.24,1.,smoothstep(.08,.72,value));
    switch kind {
        case SURFACE_SKIN,SURFACE_FLESH: {return vec3f(1.,.32,.19)*thin;}
        case SURFACE_WAX: {return vec3f(1.,.75,.42)*thin;}
        case SURFACE_CLOTH,SURFACE_FOLIAGE,SURFACE_PAPER: {return vec3f(thin);}
        default: {return vec3f(0.);}
    }
}

// A broad highlight on the side *away* from the light. Keep the ordinary
// front lighting and let the penumbra take a little of the transmitted hue.
fn scattered(n:vec3f,v:vec3f,l:vec3f,through:vec3f)->vec3f {
    let back=clamp(dot(v,-(l+.3*n)),0.,1.);
    let side=1.-smoothstep(-.4,.32,dot(n,l));
    let square=back*back;
    return through*side*(.21+.95*square*square);
}

// Cloth fibres lift the diffuse colour at a grazing angle only. There
// is no specular lobe and the edge goes dark with the fabric.
fn cloth_edge(nv:f32)->f32 {
    let edge=1.-clamp(nv,0.,1.);
    return .25*edge*edge*edge;
}
