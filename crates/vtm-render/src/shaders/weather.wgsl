// Rain, snow, ash, sparks, dust, leaves, dripping water and breath, drawn on the finished picture.
// Nothing of them is stored. The place of each one follows from its number and the clock, in
// boxes that hang in the world before the eye and close on themselves.

struct FallKind {
    // Where the wind has carried it by now, and how fast it blows.
    moved: vec2f,
    wind: vec2f,
    colour: vec3f,
    // One of the numbers below.
    kind: f32,
    // Its first number in the draw call, and how many of it there are.
    first: f32,
    count: f32,
    // One when it comes from the sky and ends on the first surface below.
    roofed: f32,
    amount: f32,
}
struct Falling {
    // The map of roofs: its corner, cells per world unit, cells in a row and rows.
    corner: vec2f,
    scale: f32,
    across: f32,
    down: f32,
    // How far it has faded in.
    known: f32,
    // The view stays free up to this distance from the eye.
    clear: f32,
    // How much rain meets the ground.
    rain: f32,
    kinds: array<FallKind,10>,
    // For every mouth its place and turn, then its direction, size and strength.
    breaths: array<vec4f,24>,
}
@group(0) @binding(56) var<uniform> falling: Falling;
// Heights of the first surface below the sky, two in each number.
@group(0) @binding(57) var<storage,read> roofs: array<u32>;
// Where water drips: the spot, the height it leaves and the one it reaches.
@group(0) @binding(58) var<storage,read> drips: array<vec4f>;

const FALL_RAIN=0u;
const FALL_SNOW=1u;
const FALL_ASH=2u;
const FALL_SPARKS=3u;
const FALL_DUST=4u;
const FALL_LEAVES=5u;
const FALL_DROPS=6u;
const FALL_SPLASH=7u;
const FALL_BREATH=8u;
// Sides of the three boxes. The wind repeats after the longest one.
const FALL_BOX=vec3f(720.,1440.,2880.);
// Half the speed that a falling drop gains in a second.
const FALL_PULL=270.;
// Puffs of one breath, how long it takes and how long it hangs in the air.
const FALL_PUFFS=8u;
const FALL_BREATHING=4.3;
const FALL_HANGS=2.6;
// No streak or flake is thinner on the screen. It gets fainter instead.
const FALL_THIN=.6;

fn roof_at(p:vec2f)->f32{
    let c=floor((p-falling.corner)*falling.scale);
    if any(c<vec2f(0.)) || c.x>=falling.across || c.y>=falling.down {return -32768.;}
    let n=u32(c.y)*u32(falling.across)+u32(c.x);
    return f32(i32(roofs[n>>1u]<<(16u*(1u-(n&1u))))>>16u);
}

fn fall_seed(id:u32)->vec4f{
    let n=id*4u;
    return vec4f(shift(n),shift(n+1u),shift(n+2u),shift(n+3u));
}
// The seed of the same number in another of its lives.
fn fall_again(id:u32,life:f32)->vec4f{
    return fall_seed((id+1u)*40503u^(u32(i32(life))*26699u));
}

struct Speck {
    at: vec3f,
    // From there to the end of its streak, zero for a round one.
    tail: vec3f,
    // Half its width, the width over the height as it turns, and its turn on the screen.
    wide: f32,
    lean: f32,
    turn: f32,
    colour: vec3f,
    // How much it hides of what lies behind it, and how much of it is there at all.
    cover: f32,
    share: f32,
    // Light of its own.
    glow: vec3f,
    // How much more light it sends on than back.
    ahead: f32,
    seed: f32,
    age: f32,
    // Depth over which it fades before a surface.
    soft: f32,
}

// A place in a box that hangs before the eye. Four is how far it lies from the edge of the box.
fn fall_box(seed:vec3f,moved:vec3f,side:f32)->vec4f{
    let middle=room.eye.xyz+room.forward.xyz*side*.45;
    let at=fract(seed+(moved-middle)/side+.5)-.5;
    let edge=max(abs(at.x),max(abs(at.y),abs(at.z)));
    return vec4f(middle+at*side,1.-smoothstep(.4,.5,edge));
}
// Shares of the near and of the middle box. The rest falls in the wide one.
fn fall_side(lot:f32,near:f32,middle:f32)->f32{
    if lot<near {return FALL_BOX.x;}
    return select(FALL_BOX.z,FALL_BOX.y,lot<near+middle);
}

fn fall_rain(k:FallKind,id:u32)->Speck{
    let seed=fall_seed(id);
    let speed=440.*(.84+.32*seed.w);
    let box=fall_box(seed.xyz,vec3f(k.moved,-speed*room.eye.w),fall_side(shift(id+77031u),.36,.36));
    var s:Speck;
    s.at=box.xyz;
    s.tail=vec3f(-k.wind,speed)*(.040+.018*seed.x);
    s.wide=.15+.09*seed.y;
    // Sheets of heavier rain pass with the wind.
    s.share=box.w*(.35+1.1*smoothstep(.25,.75,field((box.xy-k.moved)*.0042)));
    s.colour=k.colour*.85;
    s.ahead=2.6;
    s.soft=14.;
    return s;
}

fn fall_snow(k:FallKind,id:u32)->Speck{
    let seed=fall_seed(id);
    let lot=shift(id+77031u);
    let side=fall_side(lot,.4,.4);
    let t=room.eye.w;
    // Large flakes are rare and take their time.
    let large=pow(shift(id+90011u),3.);
    let speed=mix(74.,42.,large)*(.85+.3*seed.w);
    let a=t*(.9+.7*seed.x)+6.2831853*seed.w;
    let b=t*(.7+.6*seed.y)+6.2831853*lot*31.;
    let sway=vec3f(sin(a)+.5*sin(2.3*b),cos(b)+.5*cos(1.9*a),.25*sin(a+b))*(6.+9.*large);
    let box=fall_box(seed.xyz,vec3f(k.moved,-speed*t)+sway,side);
    var s:Speck;
    s.at=box.xyz;
    s.wide=.36+.95*large;
    s.lean=.72+.28*cos(a);
    s.turn=b;
    s.colour=k.colour*1.5;
    s.cover=.5;
    s.share=box.w;
    s.ahead=.9;
    s.soft=6.;
    s.seed=seed.w;
    return s;
}

fn fall_ash(k:FallKind,id:u32)->Speck{
    let seed=fall_seed(id);
    let lot=shift(id+77031u);
    let t=room.eye.w;
    let large=shift(id+90011u)*shift(id+90011u);
    let speed=21.+17.*seed.w;
    let a=t*(.5+.5*seed.x)+6.2831853*seed.w;
    let b=t*(.4+.5*seed.y)+197.*lot;
    // It curls through the air instead of falling straight.
    let sway=vec3f(sin(a)+.6*sin(1.7*b),cos(b)+.6*cos(1.4*a),.6*sin(a+.7*b))*(13.+12.*seed.z);
    let box=fall_box(seed.xyz,vec3f(k.moved,-speed*t)+sway,fall_side(lot,.5,.35));
    var s:Speck;
    s.at=box.xyz;
    s.wide=.8+1.9*large;
    // It turns over and shows its thin side twice in every turn.
    s.lean=.3+.7*abs(cos(t*(1.1+1.7*seed.z)+6.2831853*seed.y));
    s.turn=b*1.3;
    s.colour=k.colour*mix(.3,1.9,smoothstep(.3,.6,shift(id+51003u)));
    s.cover=.8;
    s.share=box.w;
    s.ahead=.35;
    s.soft=6.;
    s.seed=seed.w;
    return s;
}

// The way of a spark since it was born.
fn fall_flight(t:f32,wind:vec2f,seed:vec4f)->vec3f{
    let a=6.2831853*seed.xy+t*vec2f(2.6,1.9);
    let curl=vec2f(sin(a.x)+.4*sin(2.7*a.y),cos(a.y)+.4*cos(2.3*a.x))*(3.+7.*t);
    return vec3f(wind*t*(.6+.8*seed.z)+curl,(30.+42.*seed.w)*t-5.*t*t+4.*sin(a.x+a.y));
}
fn fall_sparks(k:FallKind,id:u32)->Speck{
    let lot=fall_seed(id);
    let long=2.2+2.8*lot.x;
    let turn=room.eye.w/long+lot.y;
    let life=floor(turn);
    let age=turn-life;
    let seed=fall_again(id,life);
    let t=age*long;
    let flight=fall_flight(t,k.wind,seed.wzyx);
    let box=fall_box(seed.xyz,flight,select(FALL_BOX.y,FALL_BOX.x,lot.z<.6));
    var s:Speck;
    s.at=box.xyz;
    s.tail=(fall_flight(t-.1,k.wind,seed.wzyx)-flight)*1.5;
    s.wide=.75+.75*lot.w;
    let flicker=.7+.3*sin(room.eye.w*(17.+11.*lot.z)+40.*lot.w);
    // White hot at first, a dull red at the end.
    let hot=mix(vec3f(1.,.62,.27),k.colour,smoothstep(0.,.25,age));
    s.glow=mix(hot,k.colour*vec3f(.8,.22,.07),smoothstep(.35,.95,age))*(11.*(1.-age)*(1.-age)*flicker);
    s.share=box.w*smoothstep(0.,.05,age);
    s.soft=9.;
    return s;
}

fn fall_dust(k:FallKind,id:u32)->Speck{
    let seed=fall_seed(id);
    let lot=shift(id+77031u);
    let t=room.eye.w;
    let a=t*(.17+.16*seed.x)+6.2831853*seed.w;
    let b=t*(.13+.15*seed.y)+197.*lot;
    let sway=vec3f(sin(a)+.4*sin(2.1*b),cos(b)+.4*cos(1.8*a),.8*sin(a+.6*b))*13.;
    let box=fall_box(seed.xyz,vec3f(k.moved,-2.2*t)+sway,select(FALL_BOX.y,FALL_BOX.x,lot<.66));
    var s:Speck;
    s.at=box.xyz;
    s.wide=.36+.44*seed.w*seed.w;
    s.lean=1.;
    // It glints as it turns.
    let glint=.5+.5*sin(t*(.9+1.3*seed.z)+91.*lot);
    s.share=box.w*(.3+.7*glint*glint);
    s.colour=k.colour*2.;
    s.ahead=2.2;
    s.soft=9.;
    return s;
}

fn fall_leaves(k:FallKind,id:u32)->Speck{
    let seed=fall_seed(id);
    let lot=fall_seed(id+77031u);
    let t=room.eye.w;
    let speed=34.+18.*seed.w;
    // A leaf swings from side to side and sinks fastest in the middle of every swing.
    let swing=t*(1.3+.6*lot.x)+6.2831853*lot.y;
    let way=6.2831853*lot.z+.3*t*(lot.w-.5);
    let sway=vec3f(vec2f(cos(way),sin(way))*sin(swing)*(17.+16.*lot.x),6.*cos(2.*swing));
    let box=fall_box(seed.xyz,vec3f(k.moved,-speed*t)+sway,select(FALL_BOX.y,FALL_BOX.x,lot.w<.6));
    var s:Speck;
    s.at=box.xyz;
    s.wide=2.3+2.2*seed.x;
    s.lean=.22+.78*abs(sin(swing*.9+3.*lot.y));
    s.turn=way+.9*sin(swing);
    s.colour=k.colour*mix(vec3f(1.),vec3f(1.45,.62,.3),lot.z)*(.6+.8*seed.y);
    s.cover=1.;
    s.share=box.w;
    s.ahead=.5;
    s.soft=5.;
    s.seed=seed.w;
    return s;
}

// The few droplets that jump up where water hits the ground.
fn fall_crown(at:vec3f,age:f32,size:f32,seed:f32)->Speck{
    var s:Speck;
    s.at=at+vec3f(0.,0.,size*.5);
    s.wide=size;
    s.lean=1.;
    s.age=age;
    s.seed=seed;
    s.colour=vec3f(1.6,1.7,1.8);
    s.ahead=1.6;
    s.share=1.-age*age;
    s.soft=2.;
    return s;
}
fn fall_drops(k:FallKind,id:u32)->Speck{
    let d=drips[id];
    let lot=fall_seed(id);
    let period=(1.1+4.6*lot.x*lot.x)/max(.25+k.amount,.3);
    let turn=room.eye.w/period+lot.y;
    let t=fract(turn)*period;
    let long=sqrt(max(d.z-d.w,1.)/FALL_PULL);
    if t>long {
        return fall_crown(vec3f(d.xy,d.w),(t-long)*5.5,2.1,lot.z+floor(turn)*.37);
    }
    let fallen=FALL_PULL*t*t;
    var s:Speck;
    s.at=vec3f(d.xy,d.z-fallen);
    s.tail=vec3f(0.,0.,min(1.4+2.*FALL_PULL*t*.03,fallen+1.));
    s.wide=.17+.08*lot.w;
    s.colour=vec3f(.8,.88,.95);
    s.ahead=2.2;
    s.share=1.3*smoothstep(0.,.08,t);
    s.soft=3.;
    return s;
}
fn fall_splash(k:FallKind,id:u32)->Speck{
    let lot=fall_seed(id);
    let turn=room.eye.w*(4.6+2.*lot.x)+lot.y;
    let life=floor(turn);
    let seed=fall_again(id,life);
    let side=920.;
    let box=fall_box(vec3f(seed.xy,.5),vec3f(0.),side);
    var at=vec3f(box.xy,roof_at(box.xy));
    var s:Speck;
    // It has to lie on the surface that the eye sees there. The map alone has steps on a slope.
    let seen=fall_screen(at);
    if at.z< -32000. || seen.z<50. {return s;}
    let uv=seen.xy/room.image.zw;
    let there=room.eye.xyz+ray(uv)*depth(uv);
    if distance(there,at)>20. {return s;}
    s=fall_crown(there,turn-life,2.+1.6*seed.z,seed.w);
    let edge=max(abs(box.x-room.eye.x-room.forward.x*side*.45),abs(box.y-room.eye.y-room.forward.y*side*.45));
    s.share*=.8*(1.-smoothstep(.36,.5,edge/side));
    return s;
}

fn fall_breath(id:u32)->Speck{
    let mouth=falling.breaths[(id/FALL_PUFFS)*2u];
    let way=falling.breaths[(id/FALL_PUFFS)*2u+1u];
    let part=f32(id%FALL_PUFFS);
    let turn=room.eye.w/FALL_BREATHING+mouth.w;
    let t=fract(turn)*FALL_BREATHING-part*.13;
    var s:Speck;
    if t<=0. || t>=FALL_HANGS {return s;}
    let lot=fall_again(id,floor(turn));
    let age=t/FALL_HANGS;
    let on=(11.+4.*lot.x)*(1.-exp(-2.1*t));
    let drift=(lot.yz-.5)*7.*age;
    s.at=mouth.xyz+vec3f(way.xy*on+drift,-1.2*on*.3+7.*t*t*.4)*way.z;
    s.wide=(1.3+7.*sqrt(age))*way.z;
    s.lean=1.;
    s.turn=6.2831853*lot.w+age;
    s.age=age;
    s.seed=lot.x;
    s.colour=vec3f(.82,.86,.92);
    s.cover=.6;
    s.share=.34*way.w*smoothstep(0.,.05,age)*pow(1.-age,1.6);
    s.ahead=.9;
    s.soft=9.;
    return s;
}

// Place on the screen in pixels, and the depth.
fn fall_screen(p:vec3f)->vec3f{
    let d=p-room.eye.xyz;
    let z=dot(d,room.forward.xyz);
    let focal=1./(max(z,1.)*room.right.w);
    return vec3f(room.image.xy+vec2f(dot(d,room.right.xyz),-dot(d,room.up.xyz))*focal,z);
}

// What the tactical view hides behind the corners around the party.
fn fall_hidden(p:vec3f)->f32{
    if room.sight.w<=0. {return 0.;}
    let offset=p.xy-room.eye.xy-room.sight.xy;
    let far=length(offset);
    let bin=atan2(offset.y,offset.x)*40.743665+256.;
    let i=i32(floor(bin));
    var hidden=0.;
    for(var k=0;k<2;k++){
        let n=u32(i+k);
        let open=room.horizon[(n/4u)%64u][n%4u];
        let near=select(fract(bin),1.-fract(bin),k==0);
        hidden+=near*smoothstep(18.,clamp(far*.19,90.,175.),far-open);
    }
    return max(hidden,.56*smoothstep(1.,1.94,far/room.sight.w));
}

// The light of shafts and beams at a point, as far as they reach.
fn fall_shafts(p:vec3f,toward:vec3f,ahead:f32)->vec3f{
    var sum=vec3f(0.);
    for(var j=0;j<i32(place_air.shafts);j++){
        let s=place_air.shaft[j];
        let q=shaft_place(s,p);
        if q.z<=0. || q.z>=1. || any(abs(q.xy)>=vec2f(1.+.5*s.soft)) || q.z>air_end(j,0.,q.xy) {continue;}
        let on=max(dot(s.way,toward),0.);
        sum+=s.light*(shaft_open(s,q)*(.5+ahead*on*on*on));
    }
    for(var j=0;j<i32(place_air.beams);j++){
        let b=place_air.beam[j];
        let q=beam_place(b,p);
        let open=beam_open(b,q);
        if open<=0. || q.z>air_end(j,1.,q.xy)*b.length {continue;}
        let on=max(dot(normalize(p-b.at),toward),0.);
        sum+=b.light*(open*(.5+ahead*on*on*on));
    }
    return sum*place_air.shine;
}

// The light that meets a drop or a flake: the strongest lamps around it with their shadows, the
// ones that move, shafts and beams, sun or moon and a little from everywhere. A solid flake
// takes more of that than a drop one can see through.
fn fall_light(p:vec3f,ahead:f32,solid:bool)->vec3f{
    let toward=normalize(room.eye.xyz-p);
    var sum=manner.fill*select(.45,1.1,solid)+fall_shafts(p,toward,ahead);
    if room.control.w>0. {
        let on=max(-dot(incoming(),toward),0.);
        sum+=air_sun(p)*air_key()*(select(.32,.6,solid)+.4*ahead*on*on*on*on);
    }
    var walk=lamps_near(p);
    var fixed=0;
    for(var j=lamp_next(&walk);j>=0;j=lamp_next(&walk)){
        if lamp_for_faces(j) || (f32(j)<lamps.fixed && fixed>=3) {continue;}
        let d=p-lamps.list[j].at;
        let d2=dot(d,d);
        let way=d*inverseSqrt(d2+.01);
        let came=lamp_fade(j,d2)*lamp_aim(j,way);
        if came<=.004 {continue;}
        fixed+=1;
        let on=max(dot(way,toward),0.);
        let sent=came*(.5+ahead*on*on*on)*manner.lamp_power;
        sum+=max(lamps.list[j].light,vec3f(0.))*sent*lamp_open_air(j,p);
    }
    return sum;
}

struct Flake {
    @builtin(position) clip: vec4f,
    @location(0) local: vec2f,
    // Finished colour, already weighed by how much of it is there, and how much it hides.
    @location(1) colour: vec4f,
    @location(2) away: f32,
    // Kind, seed, age and softness.
    @location(3) @interpolate(flat) nature: vec4f,
}

@vertex fn fall_quad(@builtin(vertex_index) n:u32,@builtin(instance_index) index:u32)->Flake{
    let none=Flake(vec4f(-2.,-2.,0.,1.),vec2f(0.),vec4f(0.),0.,vec4f(0.));
    var i=0u;
    while i<9u && f32(index)>=falling.kinds[i].first+falling.kinds[i].count {i++;}
    let k=falling.kinds[i];
    let kind=u32(k.kind);
    let id=index-u32(k.first);
    var s:Speck;
    switch kind {
        case FALL_RAIN: {s=fall_rain(k,id);}
        case FALL_SNOW: {s=fall_snow(k,id);}
        case FALL_ASH: {s=fall_ash(k,id);}
        case FALL_SPARKS: {s=fall_sparks(k,id);}
        case FALL_DUST: {s=fall_dust(k,id);}
        case FALL_LEAVES: {s=fall_leaves(k,id);}
        case FALL_DROPS: {s=fall_drops(k,id);}
        case FALL_SPLASH: {s=fall_splash(k,id);}
        default: {s=fall_breath(id);}
    }
    // The last ones come and go softly when their number changes.
    if kind!=FALL_DROPS && kind!=FALL_BREATH {
        s.share*=clamp((k.count-f32(id))/max(k.count*.06,1.),0.,1.);
    }
    let head=fall_screen(s.at);
    let start=max(falling.clear,55.);
    s.share*=smoothstep(start,start*select(2.4,5.,dot(s.tail,s.tail)>0.),head.z);
    let focal=1./(max(head.z,1.)*room.right.w);
    let margin=vec2f((length(s.tail)+s.wide)*focal+4.);
    if s.share<=.003 || any(head.xy< -margin) || any(head.xy>room.image.zw+margin) {return none;}
    let uv=head.xy/room.image.zw;
    let behind=depth(uv);
    if behind+length(s.tail)+s.wide<head.z {return none;}
    // Splashes lie on the ground below the sky already.
    if k.roofed>0. {s.share*=falling.known;}
    if k.roofed>0. && kind!=FALL_SPLASH {
        if falling.known<=0. || s.at.z<roof_at(s.at.xy)-1. {return none;}
        // The view into a house goes through a roof that is not drawn. What falls on it stays out of sight.
        let floor_there=room.eye.xyz+ray(uv)*behind;
        let roof=roof_at(floor_there.xy);
        if floor_there.z<roof-60. && s.at.z>roof {
            let part=(s.at.z-roof)/(s.at.z-floor_there.z);
            if roof_at(mix(s.at.xy,floor_there.xy,part))>roof-30. {return none;}
        }
    }
    s.share*=1.-fall_hidden(s.at);

    // Finer than a pixel it gets fainter, and close to the eye it blurs.
    var radius=s.wide*focal;
    let streak=dot(s.tail,s.tail)>0.;
    let fine=min(1.,radius/FALL_THIN);
    s.share*=select(fine*fine,fine,streak);
    if kind!=FALL_BREATH {s.share*=min(1.,select(5.,2.4,streak)/radius);}
    radius=max(radius,FALL_THIN);

    let end=f32(n>>1u);
    let beside=f32(n&1u)*2.-1.;
    var px=head.xy;
    var local=vec2f(beside,end*2.-1.);
    var place=s.at;
    if streak {
        let tail=fall_screen(s.at+s.tail).xy-head.xy;
        let long=max(length(tail),.01);
        let along=tail/long;
        local=vec2f(beside,end);
        place+=s.tail*end;
        px+=tail*end+radius*1.6*(vec2f(-along.y,along.x)*beside+along*(end*2.-1.)*.5);
    } else {
        let c=cos(s.turn);
        let d=sin(s.turn);
        let flat_side=vec2f(local.x,local.y*s.lean);
        px+=vec2f(c*flat_side.x-d*flat_side.y,d*flat_side.x+c*flat_side.y)*(radius+.5);
    }
    // Far from every lamp they stay dark. What shines out is the air under the lamps.
    let met=fall_light(place,s.ahead,s.cover>0.);
    let strong=max(met.r,max(met.g,met.b))*manner.exposure;
    let light=(met*s.colour*(strong/(strong+select(.12,.03,s.cover>0.)))+s.glow)*manner.exposure;
    var colour=vec4f(lamplight_colour(light),s.cover);
    // What only shines adds little to a bright picture and shows best before the dark.
    if s.cover<=0. {colour=vec4f(lamplight_colour(light+.012)-.10954451,0.);}
    let clip=px/room.image.zw*vec2f(2.,-2.)+vec2f(-1.,1.);
    return Flake(vec4f(clip,0.,1.),local,colour*s.share,head.z,vec4f(k.kind,s.seed,s.age,s.soft));
}

fn fall_shape(kind:u32,at:vec2f,seed:f32,age:f32)->f32{
    let r2=dot(at,at);
    switch kind {
        case FALL_RAIN: {
            return exp2(-3.2*at.x*at.x)*smoothstep(0.,.1,at.y)*(1.-smoothstep(.35,1.,at.y));
        }
        case FALL_SNOW: {return 1.-smoothstep(.1,1.,sqrt(r2));}
        case FALL_ASH: {
            let a=atan2(at.y,at.x);
            let rim=.82+.12*sin(2.*a+50.*seed)+.06*sin(5.*a-90.*seed);
            return 1.-smoothstep(rim-.45,rim,sqrt(r2));
        }
        case FALL_SPARKS: {
            // A hot head, and behind it a tail that gets thin and dies down.
            let thin=at.x/(1.-.65*at.y);
            let last=1.-at.y;
            return exp2(-13.*thin*thin)*smoothstep(0.,.14,at.y)*last*last;
        }
        case FALL_LEAVES: {
            let half_width=.44*(1.-at.x*at.x);
            let rib=.75+.25*smoothstep(0.,.1,abs(at.y));
            return rib*(1.-smoothstep(half_width-.12,half_width,abs(at.y)));
        }
        case FALL_SPLASH: {
            // A ring that runs outwards on the ground, and droplets on their way up and out.
            let ring=length(vec2f(at.x,(at.y-.45)*1.3))-.12-.6*age;
            var sum=.55*exp2(-220.*ring*ring)*(1.-age);
            for(var k=0;k<4;k++){
                let side=(f32(k)-1.5)*.55+.3*sin(40.*seed+f32(k)*2.4);
                let high=.8+.5*sin(70.*seed+f32(k)*3.1);
                let d=at-vec2f(side*(.25+.7*age),.45-high*4.6*age*(1.-age));
                sum+=exp2(-70.*dot(d,d));
            }
            return min(sum,1.);
        }
        case FALL_BREATH: {
            let soft=max(0.,1.-r2);
            let wisp=field(at*(1.6+age)+vec2f(37.*seed,2.*age+11.*seed));
            return soft*soft*(.35+1.1*wisp);
        }
        default: {return max(0.,exp2(-4.9*r2)-.034);}
    }
}
@fragment fn fallen(i:Flake)->@location(0) vec4f{
    let clear=smoothstep(0.,i.nature.w,depth(i.clip.xy/room.image.zw)-i.away);
    var kind=u32(i.nature.x);
    // A drop that has landed is drawn like a splash, and one that still falls like rain.
    if kind==FALL_DROPS {kind=select(FALL_RAIN,FALL_SPLASH,i.nature.z>0.);}
    let there=clear*fall_shape(kind,i.local,i.nature.y,i.nature.z);
    // Where a spark gets thin it is red, as iron that cools.
    if kind==FALL_SPARKS {return i.colour*pow(vec4f(there),vec4f(.8,1.3,2.,1.));}
    return i.colour*there;
}

// Rings that drops draw on standing water: how far the surface leans at a point.
fn rings(p:vec3f)->vec2f{
    if falling.rain<=0. || p.z<roof_at(p.xy)-24. {return vec2f(0.);}
    var lean=vec2f(0.);
    for(var n=0;n<8;n++){
        // Two grids of cells. In each of them the four around the point.
        let grid=n>>2u;
        let cell=13.+6.*f32(grid);
        let q=p.xy/cell+vec2f(.37,.61)*f32(grid);
        let home=floor(q-.5)+vec2f(f32(n&1),f32((n>>1u)&1));
        let id=u32(i32(home.x)*7919+i32(home.y)*104729+grid*15485863);
        let lot=fall_seed(id);
        let turn=room.eye.w*(1.05+.5*lot.x)+lot.y;
        let life=floor(turn);
        let age=turn-life;
        let seed=fall_again(id,life);
        if seed.z>falling.rain {continue;}
        let d=(q-home-.5-(seed.xy-.5)*.7)*cell;
        let r=length(d)+.01;
        // A short train of waves runs outwards and dies down.
        let x=r-13.*age;
        let wave=sin(2.1*x)*exp2(-.35*x*x)*(1.-age)*(1.-age)*smoothstep(0.,.08,age);
        lean+=d/r*wave;
    }
    return lean;
}
