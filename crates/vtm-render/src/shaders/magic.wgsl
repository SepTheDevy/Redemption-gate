// Veils of dark magic: soft balls in the room that take light and colour away. They come last, after every lamp
// and after the air, so that all light obeys them.

struct Veil {
    at:vec3f, reach:f32,
    // What the grey leans to, and how much light the middle takes.
    hue:vec3f, dark:f32,
    // How far colours go to grey, how far the dark reaches out in fingers, and a number that sets it apart from others.
    drain:f32, arms:f32, seed:f32, spare:f32,
}
struct Magic {
    // How many veils there are, and three spare numbers.
    count:vec4f,
    veils:array<Veil,6>,
}
@group(0) @binding(52) var<uniform> magic:Magic;

// What always stays of the light on walls and on people. Whoever fights in the dark must be found in it.
const REST:f32=.34;
const REST_ON_PEOPLE:f32=.6;

// Slow unrest between minus one and one, so that no edge is a circle.
fn unrest(q:vec3f,t:f32)->f32 {
    return .45*sin(1.9*q.x+1.1*q.y+.8*t)+.33*sin(2.7*q.y-1.6*q.z-.6*t)+.22*sin(4.1*q.x-2.3*q.y+1.7*q.z+1.3*t);
}

// Long fingers of dark that turn and feel their way over the ground, between minus one and one.
fn fingers(d:vec2f,far:f32,t:f32)->f32 {
    let a=atan2(d.y,d.x+1e-4);
    return .6*sin(5.*a+2.6*far-.5*t)+.4*sin(8.*a-3.9*far+.8*t);
}

// Thickness of a ball along the way to `s`, counted from the point next to its middle. `h2` is the square of half the
// way through it. The ball is thickest in the middle and thins out to nothing at its edge.
fn depth_of_ball(h2:f32,s:f32)->f32 {
    return s*(h2*h2-s*s*(.66667*h2-.2*s*s));
}

// The surface and the air before it, as they look through the veils.
fn spellbound(seen:vec3f,haze:vec4f,p:vec3f,someone:bool)->vec4f {
    let eye=room.eye.xyz;
    let far=max(length(p-eye),1e-3);
    let dir=(p-eye)/far;
    var stays=1.;
    var clear=1.;
    var edge=0.;
    var grey=0.;
    var lean=vec3f(0.);
    for(var j=0u;j<min(u32(magic.count.x),6u);j++) {
        let v=magic.veils[j];
        let to=v.at-eye;
        let along=dot(to,dir);
        let beside=dot(to,to)-along*along;
        let r2=v.reach*v.reach;
        if beside>1.7*r2 || abs(along-.5*far)>.5*far+1.3*v.reach {continue;}
        let h2=r2-beside;
        if h2>0. && v.dark>.005 {
            let h=sqrt(h2);
            let start=max(-h,-along);
            let end=min(h,far-along);
            if end>start {clear*=exp(-1.5*v.dark*(depth_of_ball(h2,end)-depth_of_ball(h2,start))/(r2*r2*v.reach));}
        }
        let d=(p-v.at)/v.reach;
        var size=length(d);
        // Neither the ball nor its edge gets as far as this, however long its fingers are.
        if size>1.5+.4*v.arms {continue;}
        let t=room.eye.w+v.seed*3.7;
        size+=.08*unrest(p*.018+vec3f(v.seed),t);
        if v.arms>0. {size-=.27*v.arms*fingers(d.xy,size,t)*smoothstep(.1,.5,size);}
        let inside=1.-smoothstep(mix(.2,.45,v.arms),1.,size);
        stays*=1.-v.dark*inside;
        edge=max(edge,v.dark*exp2(-39.*(size-1.12)*(size-1.12)));
        let pull=v.drain*inside;
        grey=max(grey,pull);
        lean+=v.hue*pull;
    }
    // What glows by itself, such as a flame or a bolt, shines through half of it.
    let burns=smoothstep(.2,.8,strongest(beacon)/max(strongest(seen),1e-4));
    var rest=stays*mix(1.,clear,.6);
    rest=mix(rest,1.,max(.5*burns,select(0.,.5,someone)));
    rest=max(rest,select(REST,REST_ON_PEOPLE,someone));
    // The light that the dark pushes away gathers in a thin line around it.
    rest*=1.+select(.16,0.,someone)*edge;
    beacon*=rest;
    var light=seen;
    var air=haze.rgb;
    if grey>0. {
        let hue=lean/max(dot(lean,vec3f(.3333)),1e-4);
        // Blood keeps its red.
        let blood=smoothstep(.5,.85,1.-max(seen.g,seen.b)/max(seen.r,1e-4));
        let pull=grey*select(1.,.4,someone)*(1.-.85*max(blood,burns));
        light=mix(light,weigh(light)*hue,pull);
        air=mix(air,weigh(air)*hue,.8*grey);
    }
    return finished(light*rest,vec4f(air*mix(1.,clear,.8),haze.a));
}
