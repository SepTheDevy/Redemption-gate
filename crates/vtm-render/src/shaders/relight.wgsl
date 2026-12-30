// The light of a place, worked out again from what its surfaces are made of. The light painted
// into the level stays in the tint of the look. On top of it come every lamp with its own
// shadow, sun or moon, the light that walls and floors throw back, and the shine of whatever is
// wet or polished. Takes the place of `illuminate` wherever a look was written.
//
// Linear light: 1 is a white wall in full light. Belongs behind atmosphere, prague, picture,
// manner, people, lamps, sight, bounce and the functions of `surface.rs`.
@group(0) @binding(13) var<storage,read> lamps: Lamps;
@group(0) @binding(14) var lamp_cells: texture_3d<u32>;
@group(0) @binding(18) var lamp_sight: texture_2d<f32>;
@group(0) @binding(42) var lamp_edges: texture_2d<u32>;
@group(0) @binding(19) var<storage,read> bounce: Bounce;
@group(0) @binding(20) var bounce_index: texture_3d<u32>;
@group(0) @binding(21) var bounce_sight: texture_2d<f32>;
@group(0) @binding(22) var bounce_smooth: sampler;

// Painted light above this is no light but a glow added on top.
const FULL=1.15;

// Share of the light of a lamp of a certain spread that a surface sends towards the eye as a
// highlight. Times light and n.l.
fn gloss(n:vec3f,v:vec3f,l:vec3f,rough:f32,mirror:vec3f,spread:f32)->vec3f{
    // The light can be exactly behind a translucent surface. There is no
    // half-vector there, and a NaN would also spoil the surrounding glow.
    let half_way=v+l;
    let h=half_way*inverseSqrt(max(1.e-8,dot(half_way,half_way)));
    let nl=max(dot(n,l),0.);
    let nv=abs(dot(n,v))+1e-4;
    let nh=clamp(dot(n,h),0.,1.);
    let vh=clamp(dot(v,h),0.,1.);
    let a=max(rough*rough,.002);
    let wide=min(1.,a+.5*spread);
    let a2=wide*wide;
    let q=max(a2,(nh*a2-nh)*nh+1.);
    let peak=a2/(q*q)*(a/wide)*(a/wide);
    let seen=.5/max(mix(2.*nl*nv,nl+nv,a),1e-3);
    return (mirror+(1.-mirror)*pow(1.-vh,5.))*min(peak*seen,24.);
}

// How much of what comes from the mirrored side a surface throws towards the eye.
fn fresnel(mirror:vec3f,rough:f32,nv:f32)->vec3f{
    return mirror+(max(vec3f(1.-rough),mirror)-mirror)*pow(1.-clamp(nv,0.,1.),4.);
}

// How deep the grain is that was painted into a surface.
fn carving(kind:u32)->f32{
    switch kind {
        case SURFACE_COBBLE,SURFACE_FLESH: {return 1.25;}
        case SURFACE_STONE,SURFACE_BRICK,SURFACE_EARTH,SURFACE_BONE,SURFACE_RUST: {return 1.;}
        case SURFACE_PLAIN,SURFACE_WOOD,SURFACE_CONCRETE,SURFACE_ASPHALT: {return .75;}
        case SURFACE_PLASTER,SURFACE_METAL,SURFACE_LEATHER,SURFACE_CLOTH,SURFACE_CARPET: {return .45;}
        case SURFACE_SKIN,SURFACE_HAIR,SURFACE_SNOW,SURFACE_FOLIAGE: {return .3;}
        default: {return 0.;}
    }
}

fn height_of(px:vec2i,kind:u32,other:f32)->f32{
    let texel=textureLoad(surface_colour,px,0);
    return select(other,sqrt(weigh(texel.rgb*texel.rgb)),surface_kind(texel.a)==kind);
}

// How far apart the texture is read for its relief, in its own texels.
const TEXEL:f32=.7;
// The direction of a surface whose texture shows joints and grain: bright parts stand out, dark
// ones lie deep.
fn carved(px:vec2i,uv:vec2f,z:f32,n:vec3f,kind:u32,here:f32)->vec3f{
    let deep=.7*carving(kind);
    if deep<=0. {return n;}
    let r=ray(uv);
    let texel=room.right.w*room.image.zw/vec2f(textureDimensions(surface_colour));
    let side=room.right.xyz*texel.x;
    let down=-room.up.xyz*texel.y;
    let front=dot(n,r);
    if abs(front)<.02 {return n;}
    // The steps to the next pixels along the surface.
    let tx=2.*z*(side-r*(dot(n,side)/front));
    let ty=2.*z*(down-r*(dot(n,down)/front));
    // Between two texels of an old texture its slope stays the same and then jumps. Looking a
    // texel far to either side turns the stripes this draws into a smooth change.
    let wide=clamp(round(2.*TEXEL/vec2f(length(tx),length(ty))),vec2f(1.),vec2f(9.));
    let i=vec2i(i32(wide.x),0);
    let j=vec2i(0,i32(wide.y));
    let dx=(height_of(px+i,kind,here)-height_of(px-i,kind,here))/wide.x;
    let dy=(height_of(px+j,kind,here)-height_of(px-j,kind,here))/wide.y;
    let a=cross(ty,n);
    let b=cross(n,tx);
    let area=dot(tx,a);
    if abs(area)<1e-6 {return n;}
    var slope=(dx*a+dy*b)*(deep/area);
    // Far away the grain is finer than a pixel.
    let coarse=max(dot(tx,tx),dot(ty,ty));
    slope*=1./(1.+coarse*.012);
    slope*=min(1.,.9*inverseSqrt(max(dot(slope,slope),1e-6)));
    return normalize(n-slope);
}

// `n` belongs to the ground itself and `still` to the water that stands on it.
struct Soaked {n:vec3f, still:vec3f, wet:f32, damp:f32, pool:f32}

// Ground after rain. Water stands in the dark joints first and then climbs over the stones.
fn soaked(p:vec3f,flat_n:vec3f,n:vec3f,kind:u32,here:f32)->Soaked{
    let dry=Soaked(n,n,0.,0.,0.);
    if flat_n.z<.6 || max(manner.wet,manner.puddles)<=0. {return dry;}
    if kind>=SURFACE_FOLIAGE || kind==SURFACE_SNOW {return dry;}
    let level_ground=smoothstep(.6,.94,flat_n.z);
    let fine=field(p.xy*.084);
    let broad=field(p.xy*.0125+vec2f(fine*.35,3.7));
    let level=(broad-.5)*1.25+fine*.12+.5*manner.puddles-.36-.15*here;
    // Water only stays where the ground is flat.
    let pool=smoothstep(0.,.13,level)*smoothstep(.975,.995,flat_n.z)*step(.001,manner.puddles);
    let wet=manner.wet*(.55+.45*broad)*level_ground;
    // Even standing water is a little uneven, so a lamp in it has no perfect outline.
    let grain=vec3f(fine-.5,field(p.xy*.17)-.5,0.);
    // Drops draw their rings on it.
    var ring=vec2f(0.);
    if pool>0. {ring=rings(p);}
    return Soaked(normalize(n+.09*grain),normalize(vec3f(ring,1.)+.022*grain),wet,max(wet,pool),pool);
}

// The highlight of wet ground, times n.l. Stones and the water between them shine each in their own
// way: one highlight of middling width would draw a bright line along the edge of every puddle.
fn sheen(skin:Soaked,v:vec3f,l:vec3f,rough:vec2f,mirror:vec3f,spread:f32)->vec3f{
    var sum=vec3f(0.);
    if skin.pool<1. {
        sum=(1.-skin.pool)*max(dot(skin.n,l),0.)*gloss(skin.n,v,l,rough.x,mirror,spread);
    }
    if skin.pool>0. {
        sum+=skin.pool*max(dot(skin.still,l),0.)*gloss(skin.still,v,l,rough.y,mirror,spread);
    }
    return sum;
}

// How far the background lies behind a pixel a few centimetres beside this one: one at the
// upper and side edges of whoever stands in front of it.
fn outline(uv:vec2f,z:f32)->f32{
    let unit=5./(z*room.right.w)/room.image.zw;
    var edge=0.;
    for(var k=0;k<3;k++){
        let side=vec2f(f32(k-1),-1.+.6*abs(f32(k-1)));
        edge=max(edge,smoothstep(14.,46.,depth(uv+side*unit)-z)*(1.-.35*abs(f32(k-1))));
    }
    return edge;
}

// Blended glass has the depth and normal of what is behind it. Use the
// glass mask itself for the rim so a moving figure cannot draw an edge on it.
fn glass_rim(px:vec2i)->f32{
    let last=vec2i(textureDimensions(surface_colour))-1;
    var edges=0.;
    for(var k=0;k<4;k++){
        let offset=select(vec2i(1,0),vec2i(0,1),k>=2)*select(-1,1,k%2==0);
        let tag=textureLoad(surface_colour,clamp(px+offset,vec2i(0),last),0).a;
        if surface_kind(tag)!=SURFACE_GLASS {edges+=.5;}
    }
    return min(edges,1.);
}

fn finished(light:vec3f,mist:vec4f)->vec4f{
    // What stands in the way of the view stays dark, and the mist before it is left out. A lamp
    // there still burns, or it would look as if somebody had put it out. It keeps its whole
    // colour: the part above the paint alone has lost its red and would turn a flame green.
    let burns=smoothstep(.05,.6,strongest(beacon)/max(strongest(light),1e-4));
    let quiet=mix(light,vec3f(weigh(light)),mix(.3,1.,room.calm.x))*mix(.25,.7,room.calm.x);
    let dim=mix(light,mix(quiet,light*.7,burns),aside);
    let all=dim*mix(mist.a,1.,aside)+mist.rgb*(1.-aside);
    let glowing=strongest(beacon)*mist.a*(1.-aside)/max(strongest(all),1e-4);
    return vec4f(clamp(all*manner.exposure,vec3f(0.),vec3f(1000.)),clamp(glowing,0.,1.));
}

// Trodden earth under the same night, which the mist takes further out.
fn bare_ground(uv:vec2f,z:f32,mist:vec4f,moon:vec3f)->vec3f{
    let v=ray(uv);
    var light=vec3f(0.);
    if v.z<0. {
        let p=room.eye.xyz+v*z;
        let earth=.035+.11*hills(p.xy*.035);
        light=earth*(manner.fill+.12+moon*max(incoming().z,0.)*sunlight(p));
    }
    return (light*mist.a+mist.rgb)*manner.exposure;
}

@fragment fn relit(i:Fragment)->@location(0) vec4f {
    let px=vec2i(i.pos.xy);
    let nothing=surround(i.uv,open_sky(i.uv));
    let dark=matte(i.uv);
    if nothing && room.calm.x<=0. {return vec4f(dark*dark,1.);}
    let z=depth(i.uv);
    let dir=normalize(ray(i.uv));
    let mist=upsample(i.uv,z);
    let key=incoming();
    var moon=sun()*room.upper.w*select(1.80,.86,courtyard());
    if manner.has_key>0. {moon=manner.key*manner.key_power;}
    if nothing {return vec4f(mix(dark*dark,bare_ground(i.uv,z,mist,moon),room.calm.x),0.);}
    let seen=shown(i.uv,z);
    let p=seen.xyz;
    let water=seen.w>0.;
    let q=window(p);
    var source=textureLoad(backdrop,px,0).rgb;
    if courtyard() && !inside(q) {
        // The sky and the land beyond the walls.
        let s=source*source;
        let along=max(0.,dot(dir,key));
        let disc=.39*pow(along,24.)+3.1*smoothstep(.99962,.99979,along);
        beacon=moon*disc;
        return finished(mix(s,weigh(s)*manner.tint,manner.lean)+beacon,mist);
    }

    // What is seen here: which way it faces, its own colour and the light painted onto it.
    let stored=textureLoad(surface_normal,px,0).xyz;
    let made=textureLoad(surface_colour,px,0);
    let kind=surface_kind(made.a);
    let traits=surface_traits(kind);
    let someone=surface_figure(made.a);
    if !someone {aside=in_the_way(p,z);}
    var bare=1.;
    if someone {bare=bare_metal(made);}
    var n=vec3f(0.,0.,1.);
    if !water {
        if dot(stored,stored)>.25 && !surface_covers(made.a) {
            n=normalize(stored);
        } else {
            let step=2.0/vec2f(textureDimensions(scene_depth));
            let across=cross(tangent(i.uv,vec2f(0,step.y),p,z),tangent(i.uv,vec2f(step.x,0),p,z));
            n=across*inverseSqrt(max(1.e-10,dot(across,across)));
        }
        n=select(n,-n,dot(n,dir)>0.);
    }
    var snow=0.;
    if room.weather.z<0. && n.z>.58 && !water {
        let h=abs(map_cell(p.xy).xyz-p.z);
        snow=1.-smoothstep(2.,6.,min(h.x,min(h.y,h.z)));
        // A blue wash is already painted into the snow.
        let blue=smoothstep(.03,.23,source.b-source.r);
        let ice=dot(source,vec3f(.22,.62,.16))*vec3f(.91,1.,1.092);
        source=mix(source,ice*(.97+.06*field(p.xy*.18)),snow*(.26+.66*blue));
    }
    let s=source*source;
    let coat=made.rgb;
    var a=max(coat*coat,vec3f(DARKEST));
    if min(coat.r,min(coat.g,coat.b))>.998 {
        // Drawn without a picture of its own. Take it for something of middling brightness.
        a=clamp(s*(.32/max(weigh(s),.06)),vec3f(DARKEST),vec3f(.8));
    }
    // Eight bits are coarse in the dark, so black grain takes the hue of the whole texel.
    let bright=weigh(s)/max(weigh(a),1e-4);
    let paint=min((s+.0006*bright)/(a+.0006),vec3f(FULL));
    // What is brighter than this paint can be shines by itself. It has the hue of the whole texel:
    // what is left of a flame before a red wall would be green.
    var own=s*strongest(max(s-a*FULL,vec3f(0.)))/max(strongest(s),1e-4);
    if surface_glows(made.a) {own=max(own,s*(.55+1.3*strongest(s)));}
    beacon=own;
    // A newly chosen character flashes white from head to foot. If he blazed like a lamp of his
    // size, he would hide everybody who stands beside him.
    if someone && surface_covers(made.a) {
        own/=1.+.8*strongest(own);
        beacon=own*.4;
    }
    // The painters lit with a blue moon and warm lamps. Each half takes the hue the look has for it.
    // Blue counts for more here than it does to the eye, or the moon would fade with its colour.
    let top=max(strongest(paint),1e-4);
    let level=mix(weigh(paint),top,.5);
    let cold=smoothstep(.04,.34,(paint.b-paint.r)/top);
    var night=vec3f(.56,.78,1.);
    if manner.has_key>0. {night=manner.key/max(strongest(manner.key),1e-4);}
    let lean=manner.lean*select(1.,.45,someone);
    var old=mix(mix(paint,level*manner.tint,lean),level*night,cold*select(1.,.6,someone));
    // Dull cloth sends less of it back, and people must not sink into the dark for that.
    old*=select(manner.keep,manner.keep_people*mix(1.25,1.,bare),someone);
    if manner.contrast!=0. {
        old*=pow(max(level,1e-4)/manner.pivot,manner.contrast*select(1.,.4,someone));
    }
    // The moon and the lamps still come on top, so painted light must not reach white alone.
    old/=1.+max(0.,strongest(old)-.8)*.7;

    let ao=ambient_visibility(i.uv,z);
    let flat_n=n;
    let here=sqrt(weigh(a));
    if !water {n=carved(px,i.uv,z,n,kind,here);}
    var skin=Soaked(n,n,0.,0.,0.);
    if water {
        let ripples=film(p,n,true);
        skin=Soaked(ripples.xyz,ripples.xyz,ripples.w,ripples.w,ripples.w);
    } else if !someone {
        skin=soaked(p,flat_n,n,kind,here);
    }
    // Water in the pores of stone and earth swallows light, and little comes back out of a pool.
    // Neighbouring tiles of one street count as different stuff: wet, they must not differ.
    let street=smoothstep(.6,.94,flat_n.z)*step(1e-4,skin.damp);
    let thirst=mix(traits.z,.6,street);
    if !water {a*=1.-(.25+.75*thirst)*mix(.50*skin.damp,.62,skin.pool);}
    let metal=select(traits.y,.78*bare,someone)*(1.-skin.pool);
    let grain=surface_grain(traits,someone,bare);
    // How rough the ground is, and the water on it.
    let both=vec2f(mix(mix(grain,.72,street),.36,skin.wet*.8),select(.10,.14,water));
    let rough=mix(both.x,both.y,skin.pool);
    let level_n=normalize(mix(skin.n,skin.still,skin.pool));
    // Standing water shows more of the sky than it does in truth, or it would read as a stain.
    var mirror=vec3f(mix(.04,.09,skin.pool));
    if metal>0. {mirror=mix(mirror,metal_colour(kind,a),metal);}
    let gleams=rough<.72 || metal>0.;
    let glass=kind==SURFACE_GLASS && !someone && !water;
    var nearest=1.e10;
    var flash=vec3f(0.);
    var through=vec3f(0.);
    if traits.w>0. && !water && !surface_covers(made.a) {
        through=transmission(kind,traits.w,here);
    }
    let thin=through.r>0.;

    // Every lamp that reaches this far.
    let v=-dir;
    let start=p+flat_n*1.5;
    // Dark wood would swallow a candle whole, and pale plaster next to it would burn out.
    let body=a*pow(max(weigh(a),.004)/.12,-.3);
    let luma=weigh(source);
    var lit=vec3f(0.);
    var shine=vec3f(0.);
    var breath=1.;
    // Colour of the lamp a shining surface belongs to, and how close it is.
    var hue=vec3f(0.);
    var close=0.;
    var walk=lamps_near(start);
    for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)){
        let to=lamps.list[j].at-p;
        let d2=dot(to,to);
        let fade=lamp_fade(j,d2);
        if fade<=.0004 {continue;}
        let far=sqrt(d2+.01);
        let l=to/far;
        let came=fade*lamp_aim(j,-l);
        breath+=min(came,1.)*lamps.list[j].breath*.7;
        var light=lamps.list[j].light;
        // The glass of a lantern and whatever else stands within the flame.
        lit+=light*exp2(-d2/252.)*(.06+.94*smoothstep(.1,.4,luma));
        let beside=exp2(-d2/4900.);
        hue+=max(light,vec3f(0.))*beside;
        close+=beside;
        // Light creeps round cloth and skin. A hard edge would turn them into plastic.
        var soft=clamp(lamps.list[j].size/far,0.,.5);
        if someone {soft=max(soft,.45+.2*traits.w);}
        let nl=dot(n,l);
        let facing=max(0.,(nl+soft)/(1.+soft));
        var response=vec3f(facing);
        if thin && nl<.32 {response+=scattered(n,v,l,through);}
        if response.r*came<=.0004 {continue;}
        let open=lamp_open(j,p,select(flat_n,l,someone || (thin && nl<0.)),someone,i.pos.xy);
        // Fire turns redder the farther it has to shine.
        let reach=lamps.list[j].reach;
        light*=mix(vec3f(1.),abs(light)/max(strongest(abs(light)),1e-5),.4*d2/(reach*reach));
        light*=came*open;
        lit+=light*response;
        if gleams {
            shine+=max(light,vec3f(0.))*sheen(skin,v,l,both,mirror,lamps.list[j].size/far);
            if glass && d2<nearest && open>.1 {
                nearest=d2;
                let point=max(0.,dot(reflect(-l,n),v));
                flash=max(light,vec3f(0.))*pow(min(1.,point),96.);
            }
        }
    }
    // What shafts and beams of the look leave on walls and floors.
    lit+=air_falls(p,select(flat_n,v,someone));
    lit*=manner.lamp_power;
    shine*=manner.lamp_power;
    // The glass of a lantern shows its own flame, whatever colour it was painted in. Neon and
    // seals are colourful enough to keep theirs.
    if surface_glows(made.a) && close>.05 {
        let vivid=1.-min(own.r,min(own.g,own.b))/max(strongest(own),1e-4);
        let takes=min(close*1.8,1.)*(1.-smoothstep(.55,.85,vivid));
        // Bright glass loses its colour on the way to the screen, so it starts with more of it.
        let deep=pow(hue/max(strongest(hue),1e-4),vec3f(1.6));
        own=mix(own,strongest(own)*deep,takes);
    }
    // Light that is painted here already does not come a second time.
    let given=max(lit,vec3f(0.));
    lit=min(lit,vec3f(0.))+given*max(0.,1.-.8*weigh(old)*(1.-cold)/max(weigh(given),1e-4));

    // Sun or moon, then the light that comes from everywhere. The light painted into a street
    // already shows where the moon falls, so the moon adds most of its light there.
    // Most of what faces away from it gets by without a look at its shadows.
    let turn=select(.1,.35,someone);
    var clear=0.;
    if thin || skin.pool>0. || max(dot(n,key)+turn,dot(skin.n,key))>0. {clear=sunlight(p);}
    var direct=vec3f(0.);
    if clear>0. {
        direct=moon*glazing(q.xy)*clear;
        if manner.has_key>0. {direct*=mix(.25,1.,smoothstep(.03,.24,level));}
        if gleams {shine+=direct*sheen(skin,v,key,both,mirror,.01);}
        var response=vec3f(max(0.,(dot(n,key)+turn)/(1.+turn)));
        if thin {response+=scattered(n,v,key,through);}
        direct*=response;
    }
    let share=lamps.bounce_share;
    let near=bounce_near(start,n,v);
    let thrown=bounce_from(near,n);
    let sky=manner.fill*(.5+.5*n.z);
    var around=mix(sky,thrown.rgb+sky*.4,thrown.w*share);
    // Whoever plays has to find the party in the dark.
    if someone {
        around+=manner.fill*(.50+.18*max(dot(n,v),0.));
        // Coloured light would rob their clothes of all colour but its own.
        around=mix(around,vec3f(weigh(around)),.6);
        direct=mix(direct,vec3f(weigh(direct)),.6);
        old=mix(old,vec3f(weigh(old)),.4);
    }
    let even=a*(old*max(breath,0.)*ao+direct)+body*(around*ao+lit*mix(1.,ao,.4));
    var light=(1.-.7*metal)*even+own;

    if water {
        var mirrored=room.fog.rgb*skin.damp*(.14+.24*(1.+dir.z))*ao;
        let bank=reflected_bank(p,dir,skin.n);
        let grazing=1.-clamp(-dot(dir,skin.n),0.,1.);
        let weight=skin.damp*bank.w*(.22+.60*grazing*grazing);
        mirrored*=mix(.67,1.33,clamp(dot(skin.n.xy,vec2f(2.3,-2.7))+.5,0.,1.));
        light*=1.-weight;
        shine*=max(1.,manner.streaks*1.5);
        beacon+=shine;
        light+=mix(mirrored,bank.xyz+room.fog.rgb*.12,weight)+shine;
    } else if gleams {
        // What a wet, polished or metal surface shows of the room or the sky above the street.
        let turned=reflect(dir,level_n);
        let above=room.fog.rgb*mix(1.,.3,clamp(turned.z,0.,1.))+moon*.05*skin.pool*clear;
        let room_light=bounce_from(near,turned);
        var mirrored=mix(above,room_light.rgb+above*.15,room_light.w*share);
        if skin.pool>.2 {
            let bank=reflected_bank(p,dir,level_n);
            mirrored=mix(mirrored,bank.xyz,bank.w*smoothstep(.2,1.,skin.pool));
        }
        light+=mirrored*fresnel(mirror,rough,dot(level_n,v))*ao*select(1.,.66*bare,someone);
        if someone {
            shine*=1.1*bare/(1.+2.*strongest(shine));
        } else {
            // Feet have dulled a dry floor. It shows a lamp as a faint sheen that follows the grain, not as a ball.
            let dry=(1.-skin.damp)*(1.-metal);
            shine*=mix(1.,(.25+1.1*smoothstep(.03,.35,here))/(1.+3.*strongest(shine)),dry);
            if glass {
                let rim=glass_rim(px);
                shine+=rim*ao*(mirrored*.12+around*.16)+manner.lamp_power*.42*flash/(1.+strongest(flash));
            }
        }
        shine*=mix(1.,max(1.,manner.streaks*1.5),skin.damp);
        // A lamp in a puddle is a glint, not a second lamp.
        shine/=1.+1.5*skin.pool*strongest(shine);
        beacon+=shine;
        light+=shine;
    }
    if !someone && !water && flat_n.z>.7 && room.contact.x>0. {
        // Ambient occlusion already takes part of this light away.
        light*=1.-min(.70,.62*room.contact.x*footing(p))*ao;
    }
    if someone && strongest(manner.rim)>0. {
        // The light behind them slides over a shoulder and fades. It never draws a line.
        let edge=pow(1.-clamp(dot(flat_n,v),0.,1.),3.);
        light+=manner.rim*edge*(.35+.65*outline(i.uv,z))*(.6+.4*n.z)*(a*1.5+.008)*1.5;
    }
    // People are shown by the shading painted onto them, as before the new light. The place lends
    // them its colour and a little of its lamps. All of it, on their low shapes, cut faces in two
    // along the edges of shadows and window panes.
    if someone && !surface_covers(made.a) {
        let painted=s*(1.+.45*(1.-smoothstep(.02,.41,weigh(source))))*mix(1.,ao,.6);
        let lent=max(around+lit*.5,vec3f(0.));
        let tone=select(vec3f(1.),clamp(lent/max(weigh(lent),1e-4),vec3f(.5),vec3f(1.7)),weigh(lent)>1e-4);
        light=mix(painted*mix(vec3f(1.),tone,.22),light,.18+.14*bare);
    }
    if kind==SURFACE_CLOTH {light*=1.+cloth_edge(dot(flat_n,v));}
    if snow>0. {
        let cold=smoothstep(.026,.22,light.b-max(light.r,light.g));
        let grey=dot(light,vec3f(.21,.62,.17));
        light=mix(light,grey*vec3f(.84,.98,1.19),.67*cold*snow);
    }

    // Church windows: light spilling along the wall beside the panes, and the panes themselves.
    let wp=wall(p);
    if room.tint.y>0. && wp.y>room.plane.x-170.0 {
        var spill=0.;
        for(var j=0u;j<u32(room.tint.y);j++){
            let pane=room.panes[j];
            let beside=max(vec2f(0.),abs(wp.xz-pane.xy)-pane.zw);
            let d=vec3f(beside,wp.y-room.plane.x);
            spill+=exp2(-dot(d,d)*0.00029);
        }
        light+=moon*a*spill*select(.15,.045,room.optics.z>0.);
        let glass=1.-smoothstep(0.65,2.1,abs(wp.y-room.plane.x));
        let on_pane=window(world(vec3f(wp.x,room.plane.x,wp.z)));
        if glass>0.0 && inside(on_pane) {
            var glow=glazing(on_pane.xy)*(.045+s*1.74);
            if room.optics.z>0. {
                let ink=1.-exp(-source*31.);
                glow=(ink*.73+.0025)*vec3f(2.2,1.55,1.);
            }
            glow*=moon*glass*visibility(on_pane.xy,0.0005);
            beacon+=glow;
            light+=glow;
        }
    }
    // Embers of the hearths.
    for(var j=0u;j<u32(room.extra.w);j++){
        let emitter=room.plumes[j];
        if emitter.w>=3.{continue;}
        let d=p-emitter.xyz;
        let k=vec3f(d.xy/49.,d.z/26.);
        let far=dot(k,k);
        if far>8. {continue;}
        let t=room.eye.w;
        let ember=exp2(-1.72*far);
        let crust=sin(dot(d.xy,vec2f(.4,.13))+.33*t)*sin(dot(d.xy,vec2f(.3,-.24))-.15*t);
        let heat=vec3f(1.45,.232,.021)*room.medium.w*ember*(.73+.54*crust+.085*sin(t*4.2));
        beacon+=heat;
        light+=heat;
    }
    if !someone && !water && flat_n.z<.7 {
        light=behind_glass(light,shine,p,z,dir,flat_n,n,coat,kind,near);
    }
    if magic.count.x>0. {return spellbound(light,mist,p,someone);}
    return finished(light,mist);
}

// Native Fast. Keep surfaces, the sun and the final shading at full resolution.
fn fast_normal(px:vec2i,uv:vec2f,water:bool)->vec3f {
    let stored=textureLoad(surface_normal,px,0).xyz;
    let raw=select(vec3f(0.,0.,1.),stored,dot(stored,stored)>.25 && !water);
    return select(raw,-raw,dot(raw,ray(uv))>0.);
}

// The filtered contact image needs only its first component for occlusion in this
// mode. Share the other three between every 2 by 2 pixels for the nearby lamps.
@fragment fn lamp_contacts(i:Fragment)->@location(0) vec4f {
    let px=vec2i(i.uv*vec2f(textureDimensions(surface_normal)));
    let seen=shown(i.uv,depth(i.uv));
    let p=seen.xyz;
    let n=fast_normal(px,i.uv,seen.w>0.);
    var occlusion=0.;
    if room.contact.x>0. {occlusion=contact_occlusion(i).x;}
    // Use the shadow maps already sampled by the moving fog for each nearby lamp.
    var lamps_here=vec3f(0.);
    var walk=lamps_near(p);
    for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)){
        let to=lamps.list[j].at-p;
        let d2=dot(to,to);
        let fade=lamp_fade(j,d2);
        if fade<=.002 {continue;}
        let l=to*inverseSqrt(d2+.01);
        let facing=max(0.,.16+.84*dot(n,l));
        let strength=facing*fade*lamp_aim(j,-l);
        if strength>0.002 {lamps_here+=strength*lamps.list[j].light*lamp_open_air(j,p+n*1.6);}
    }
    return vec4f(occlusion,lamps_here);
}

@fragment fn fast_relit(i:Fragment)->@location(0) vec4f {
    let px=vec2i(i.pos.xy);
    let nothing=surround(i.uv,open_sky(i.uv));
    let dark=matte(i.uv);
    if nothing && room.calm.x<=0. {return vec4f(dark*dark,1.);}
    let z=depth(i.uv);
    let mist=upsample(i.uv,z);
    let key=incoming();
    let moon=select(sun()*room.upper.w*select(1.80,.86,courtyard()),manner.key*manner.key_power,manner.has_key>0.);
    if nothing {return vec4f(mix(dark*dark,bare_ground(i.uv,z,mist,moon),room.calm.x),0.);}
    let seen=shown(i.uv,z);
    let p=seen.xyz;
    let q=window(p);
    let source=textureLoad(backdrop,px,0).rgb;
    let s=source*source;
    if courtyard() && !inside(q) {return finished(mix(s,weigh(s)*manner.tint,manner.lean),mist);}
    let made=textureLoad(surface_colour,px,0);
    let actor=surface_figure(made.a);
    let n=fast_normal(px,i.uv,seen.w>0.);
    let a=max(made.rgb*made.rgb,vec3f(DARKEST));
    let pigment=select(a,s,min(made.r,min(made.g,made.b))>.998);
    let amount=clamp(weigh(s)/max(weigh(pigment),.01),.02,1.2);
    let through=select(mix(s,manner.tint*amount*pigment,manner.lean)*manner.keep,s*1.14,actor);
    let contact=textureSampleLevel(nearby,soft,i.uv,0.);
    let ao=1.-min(.82,room.contact.x*contact.x);
    var sunlit=vec3f(0.);
    if room.control.w>0. && inside(q) {
        let v=sunlight(p);
        sunlit=moon*v*max(0.,.20+.80*dot(n,key))*glazing(q.xy);
    }
    let lamps_here=contact.yzw+air_falls(p,n);
    var light=(through+pigment*(manner.fill*(.6+.4*n.z)))*ao;
    let body=pigment*inverseSqrt(.5+4.8*weigh(pigment));
    light+=body*(sunlit+lamps_here*manner.lamp_power)*select(1.,.26,actor);
    if !actor {
        aside=in_the_way(p,z);
        if n.z>.7 && room.contact.x>0. {light*=1.-min(.7,.62*room.contact.x*footing(p));}
    }
    if room.tint.y>0. {
        let wp=wall(p);
        if abs(wp.y-room.plane.x)<2.1 {
            let win=window(world(vec3f(wp.x,room.plane.x,wp.z)));
            if inside(win) {
                beacon=moon*(.045+s*1.74)*glazing(win.xy)*visibility(win.xy,.0005);
                light+=beacon;
            }
        }
    }
    if seen.w>0. {
        let sheen=1.-abs(dot(normalize(ray(i.uv)),n));
        light=mix(light,vec3f(.033,.07,.092)+moon*.13,.43+.39*sheen);
    }
    if surface_glows(made.a) {beacon=s;light+=beacon;}
    if magic.count.x>0. {return spellbound(light,mist,p,actor);}
    return finished(light,mist);
}
