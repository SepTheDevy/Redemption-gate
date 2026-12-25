// Rooms behind the windows of a street. `windows.rs` finds the glass in the pictures of the walls
// once per level. Here every point of it looks along its own line of sight into a box behind the
// wall: the room. None of it is geometry, so it costs only the pixels that show it.

struct GlassPane {
    // Its middle, and a number between 0 and 1 that everything about the room comes from.
    at:vec4f,
    // Along the wall to the right of who looks in, and half its width. Then the same upwards.
    right:vec4f,
    up:vec4f,
    // Left and right wall, floor and ceiling of the room from the middle of the glass.
    room:vec4f,
    // Panes across and up and half the width of a bar. With rows below zero the panes are round,
    // and a row begins and ends with half a one. With panes across below zero they are diamonds.
    // Without any across the picture shows what holds the glass: lead darker than the third
    // number, or with a one in the second pale lines brighter than it. Below zero there is no
    // glass at all. Last the height of a round top, or -1 where all of the picture is glass.
    hold:vec4f,
    // One if a lamp is lit in the room, two if it is a hearth or a television. How much of its
    // painted colour the glass keeps, whether somebody stands behind it, and how deep the room is.
    life:vec4f,
}
struct GlassPanes {
    // Corner of the grid, and cells per unit.
    grid:vec4f,
    // Cells along each side, none without windows. Then the age: Prague, Vienna, London, New York.
    size:vec4f,
    // Light of the rooms.
    colour:vec4f,
    list:array<GlassPane>,
}
@group(0) @binding(48) var<storage,read> glass_panes:GlassPanes;
// For each cell of the grid where its list starts and, in the lowest eight bits, its length.
@group(0) @binding(49) var<storage,read> glass_cells:array<u32>;

const GLASS_METRE=55.;
const GLASS_BACK=0;
const GLASS_SIDE=1;
const GLASS_FLOOR=2;
const GLASS_CEILING=3;

// The pane that a point of a wall belongs to, or -1.
fn glass_at(p:vec3f,n:vec3f,slack:f32)->i32 {
    let size=glass_panes.size.xyz;
    let cell=floor((p-glass_panes.grid.xyz)*glass_panes.grid.w);
    if any(cell<vec3f(0.)) || any(cell>=size) {return -1;}
    let entry=glass_cells[u32(dot(cell,vec3f(1.,size.x,size.x*size.y)))];
    let first=entry>>8u;
    for(var k=first;k<first+(entry&255u);k++){
        let j=glass_cells[k];
        let d=p-glass_panes.list[j].at.xyz;
        let right=glass_panes.list[j].right;
        let up=glass_panes.list[j].up;
        if abs(dot(d,right.xyz))>right.w || abs(dot(d,up.xyz))>up.w {continue;}
        let out=cross(right.xyz,up.xyz);
        if abs(dot(d,out))<slack && dot(out,n)>.5 {return i32(j);}
    }
    return -1;
}

// A stripe with an edge one pixel wide. One thinner than a pixel fades instead of flickering.
fn glass_stripe(d:f32,half:f32,fine:f32)->f32 {
    return (1.-smoothstep(half-fine,half+fine,d))*min(1.,2.*half/fine);
}
// How far the next stripe of a row is.
fn glass_row(x:f32,step:f32)->f32 {return abs(fract(x/step)-.5)*step;}
// One inside a rectangle.
fn glass_box(q:vec2f,middle:vec2f,half:vec2f,fine:f32)->f32 {
    let d=abs(q-middle)-half;
    return 1.-smoothstep(-fine,fine,max(d.x,d.y));
}

// Plaster and timber. `q` runs along a wall and upwards from its foot, on floor and ceiling
// across and into the room.
fn glass_old_paint(face:i32,q:vec2f,size:vec3f,roll:vec4f,vienna:bool,fine:f32)->vec3f {
    let oak=mix(vec3f(.17,.088,.040),vec3f(.10,.058,.034),f32(vienna))*(.8+.4*field(q*vec2f(.05,.23)));
    if face==GLASS_FLOOR {
        let seam=glass_stripe(glass_row(q.y,15.),.9,fine);
        return vec3f(.24,.135,.066)*(.75+.5*field(q*vec2f(.03,.21)))*(1.-.6*seam);
    }
    if face==GLASS_CEILING {
        let joist=glass_stripe(glass_row(q.x+roll.x*30.,36.),7.,fine);
        return mix(vec3f(.30,.185,.095),oak*.75,joist);
    }
    let ochre=mix(vec3f(.60,.40,.20),vec3f(.56,.33,.19),roll.y);
    let lime=mix(vec3f(.60,.53,.41),vec3f(.52,.47,.40),roll.y);
    var paint=select(ochre,lime,vienna)*(.78+.44*field(q*.05+roll.xy*70.));
    // Soot of many winters under the ceiling.
    paint*=1.-.35*smoothstep(size.z-50.,size.z,q.y);
    var beam=glass_stripe(glass_row(q.x+roll.z*70.,74.),5.5,fine);
    beam=max(beam,glass_stripe(abs(q.y-62.),4.5,fine));
    beam=max(beam,glass_stripe(abs(q.y-size.z+5.),6.,fine));
    paint=mix(paint,oak,beam);
    if face!=GLASS_BACK {return paint;}
    // A cupboard with two doors, or a shelf with jugs and plates.
    let x=size.x*(.25+.5*roll.w);
    if roll.x<.45 {
        let chest=glass_box(q,vec2f(x,46.),vec2f(30.,46.),fine);
        let doors=glass_stripe(abs(q.x-x),.9,fine)+glass_stripe(abs(abs(q.x-x)-28.),1.1,fine)
            +glass_stripe(abs(q.y-88.),1.4,fine)+glass_stripe(abs(q.y-6.),1.1,fine);
        paint=mix(paint,vec3f(.20,.098,.042)*(1.-.75*min(doors,1.)),chest);
    } else {
        for(var k=0;k<2;k++){
            let high=74.+27.*f32(k);
            paint=mix(paint,vec3f(.16,.085,.04),glass_box(q,vec2f(x,high),vec2f(38.,1.7),fine));
            let place=(q.x-x)/11.;
            let id=lattice(vec2i(i32(floor(place)),i32(roll.z*900.)+k));
            let tall=5.+9.*id;
            let jug=glass_box(q,vec2f(x+11.*(floor(place)+.5),high+1.7+tall*.5),vec2f(2.6+1.6*fract(id*7.),tall*.5),fine)
                *step(abs(q.x-x),34.)*step(.22,fract(id*13.));
            paint=mix(paint,mix(vec3f(.36,.17,.07),vec3f(.42,.40,.34),fract(id*31.)),jug);
        }
    }
    return paint;
}

// Wallpaper and pictures in London, bare paint and a door in New York.
fn glass_new_paint(face:i32,q:vec2f,size:vec3f,roll:vec4f,london:bool,fine:f32)->vec3f {
    if face==GLASS_FLOOR {
        let board=glass_stripe(glass_row(q.x,9.),.5,fine);
        let rug=glass_box(q,size.xy*.5,size.xy*.32,fine);
        let wood=vec3f(.25,.15,.085)*(1.-.4*board);
        return mix(wood,mix(vec3f(.24,.05,.045),vec3f(.06,.10,.15),step(.5,roll.y)),rug*step(.35,roll.x));
    }
    if face==GLASS_CEILING {
        let tile=max(glass_stripe(glass_row(q.x,33.),.8,fine),glass_stripe(glass_row(q.y,33.),.8,fine));
        return vec3f(.62,.60,.55)*(1.-.35*tile*f32(!london));
    }
    let x=size.x*(.3+.4*roll.w);
    if london {
        var paper=mix(vec3f(.42,.13,.10),vec3f(.20,.28,.17),step(.36,roll.x));
        paper=mix(paper,vec3f(.52,.42,.24),step(.68,roll.x));
        paper*=.86+.30*step(.5,fract(q.x/11.))*min(1.,4./fine);
        paper*=.92+.16*field(q*.06+roll.xy*50.);
        // Dado below, picture rail above, white under the ceiling.
        paper=mix(paper,vec3f(.30,.19,.11),1.-smoothstep(43.-fine,43.+fine,q.y));
        paper=mix(paper,vec3f(.62,.58,.50),smoothstep(size.z-27.-fine,size.z-27.+fine,q.y));
        let rail=max(glass_stripe(abs(q.y-44.),1.7,fine),glass_stripe(abs(q.y-size.z+27.),1.5,fine));
        paper=mix(paper,vec3f(.16,.09,.05),rail);
        if face!=GLASS_BACK {return paper;}
        for(var k=0;k<2;k++){
            let id=lattice(vec2i(i32(roll.z*900.),k));
            let middle=vec2f(x+(f32(k)-.5)*(46.+20.*id),83.+10.*id);
            let half=vec2f(10.+9.*id,13.-3.*id);
            paper=mix(paper,vec3f(.50,.34,.11),glass_box(q,middle,half,fine));
            let canvas=mix(vec3f(.10,.12,.10),vec3f(.26,.19,.12),field(q*.16+id*40.));
            paper=mix(paper,canvas,glass_box(q,middle,half-2.2,fine));
        }
        return paper;
    }
    var paint=mix(vec3f(.56,.54,.47),vec3f(.40,.50,.47),step(.5,roll.x));
    paint=mix(paint,vec3f(.58,.44,.33),step(.8,roll.x))*(.93+.14*field(q*.04+roll.xy*50.));
    paint=mix(paint,vec3f(.12,.11,.10),1.-smoothstep(6.-fine,6.+fine,q.y));
    if face!=GLASS_BACK {return paint;}
    if roll.z<.5 {
        let frame=glass_box(q,vec2f(x,57.),vec2f(27.,57.),fine);
        let leaf=glass_box(q,vec2f(x,55.),vec2f(23.5,54.),fine);
        paint=mix(paint,vec3f(.70,.68,.62),frame);
        return mix(paint,vec3f(.22,.12,.07)*(1.-.5*glass_stripe(length(q-vec2f(x+18.,54.)),2.,fine)),leaf);
    }
    // Shelves full of books.
    let shelf=glass_box(q,vec2f(x,62.),vec2f(36.,58.),fine);
    let row=floor(q.y/19.);
    let id=lattice(vec2i(i32(floor(q.x/4.2)),i32(row)+i32(roll.w*700.)));
    let spine=.10+.35*vec3f(fract(id*5.),fract(id*11.),fract(id*17.))*vec3f(1.,.62,.48);
    let filled=step(fract(q.y/19.),.55+.35*fract(id*23.))*step(.1,id);
    let books=mix(vec3f(.05,.035,.025),spine,filled*min(1.,3./fine));
    return mix(paint,mix(books,vec3f(.26,.16,.09),glass_stripe(glass_row(q.y+9.5,19.),1.2,fine)),shelf);
}

// Somebody who looks out: how much of the room he hides. `q` from the ground he stands on.
fn glass_someone(q:vec2f,cloak:bool,fine:f32)->f32 {
    let head=length((q-vec2f(0.,91.))*vec2f(1.,select(.76,.70,cloak)))-select(5.6,7.4,cloak);
    let slope=smoothstep(84.,68.,q.y);
    let wide=4.+10.5*slope*slope+select(1.5,9.,cloak)*smoothstep(72.,0.,q.y);
    let body=max(abs(q.x)-wide,q.y-86.);
    return 1.-smoothstep(-fine,fine,min(head,body));
}

// A fire under a hood of plaster against the back wall. `q` from its middle and from the floor. The
// last number tells how much of the wall it takes up, and `flames` shines by itself.
struct GlassHearth {
    paint:vec4f,
    flames:vec3f,
}
fn glass_hearth(q:vec2f,top:f32,seed:f32,fine:f32)->GlassHearth {
    let clock=room.eye.w;
    let mouth=max(abs(q.x)-26.,q.y-31.-13.*sqrt(max(0.,1.-q.x*q.x/676.)));
    let inner=1.-smoothstep(-fine,fine,mouth);
    let frame=1.-smoothstep(7.-fine,7.+fine,mouth);
    let slope=clamp((q.y-58.)/max(top-58.,1.),0.,1.);
    let hood=(1.-smoothstep(-fine,fine,abs(q.x)-mix(43.,24.,slope)))*smoothstep(58.-fine,58.+fine,q.y);
    let beam=glass_box(q,vec2f(0.,56.),vec2f(46.,3.),fine);
    var paint=vec4f(vec3f(.52,.42,.29)*(.85+.3*field(q*.07+seed*90.)),hood);
    paint=mix(paint,vec4f(vec3f(.40,.35,.28)*(.7+.5*field(q*vec2f(.16,.22)+seed*50.)),1.),frame);
    paint=mix(paint,vec4f(.12,.065,.030,1.),beam);
    paint=mix(paint,vec4f(.030,.017,.010,1.),inner);
    var fire=0.;
    for(var k=0;k<3;k++){
        let j=f32(k);
        let high=27.+7.*sin(clock*(3.7+1.3*j)+seed*40.+2.*j)-5.*abs(j-1.);
        let x=q.x-(j-1.)*11.-.09*q.y*sin(clock*(2.9+.8*j)+q.y*.16+3.*j);
        let wide=6.5*sqrt(max(0.,1.-q.y/high))+.01;
        fire=max(fire,1.-smoothstep(.25,1.,abs(x)/wide));
    }
    fire*=inner*smoothstep(3.,7.,q.y);
    let logs=glass_box(q,vec2f(0.,5.),vec2f(19.,2.6),fine)*inner;
    return GlassHearth(mix(paint,vec4f(.05,.02,.01,1.),logs),
        vec3f(2.6,1.15,.22)*fire+vec3f(1.3,.24,.03)*logs*(.35+.65*field(q*.3+vec2f(0.,clock*.4))));
}

// A television on its table before the back wall, in the same way.
fn glass_screen(q:vec2f,cut:f32,fine:f32)->GlassHearth {
    let cabinet=glass_box(q,vec2f(0.,60.),vec2f(22.,17.5),fine);
    let table=max(glass_box(q,vec2f(0.,39.5),vec2f(34.,2.5),fine),
        glass_box(vec2f(abs(q.x),q.y),vec2f(29.,18.),vec2f(2.,19.),fine));
    let d=(q-vec2f(0.,61.5))/vec2f(17.5,13.);
    let glass=1.-smoothstep(1.-fine*.07,1.+fine*.07,pow(dot(d*d*d,d*d*d),.1667));
    // Faces and places that no one could name, only light and dark.
    let shows=.55+1.1*field(d*vec2f(1.3,.9)+vec2f(cut*7.3,cut*3.1))*(1.1-.35*dot(d,d));
    var paint=mix(vec4f(0.),vec4f(.11,.065,.04,1.),table);
    paint=mix(paint,vec4f(.045,.043,.045,1.),cabinet);
    return GlassHearth(paint,vec3f(shows)*glass);
}

struct GlassSeen {
    light:vec3f,
    // The part of it that shines into the mist of the street.
    glow:vec3f,
    // What thick or painted glass, which one cannot quite look through, gets from behind, and how
    // much of that no shutter and nobody keeps from it.
    soft:vec3f,
    free:f32,
}

// What the line of sight `way` finds in the room behind a pane from the point `o` of its glass. Here
// x runs along the wall, y into the house and z upwards.
fn glass_room(pane:GlassPane,o:vec3f,way:vec3f,z:f32)->GlassSeen {
    let age=i32(glass_panes.size.w);
    let old=age<2;
    let prague=age<1;
    let hearth=pane.life.x>1.5;
    let seed=pane.at.w;
    let roll=fract(seed*vec4f(7.31,13.73,29.17,61.9)+vec4f(.13,.37,.71,.91));
    let half=vec2f(pane.right.w,pane.up.w);
    let low=pane.room.xz;
    let high=pane.room.yw;
    let thick=select(10.,22.,old);
    let back=thick+pane.life.w;
    let size=vec3f(high.x-low.x,pane.life.w,high.y-low.y);
    let over=1./way;
    let onward=way.xz>vec2f(0.);

    // The line leaves through the thickness of the wall, or ends at the side of it.
    let edge=(select(-half,half,onward)-o.xz)*over.xz;
    var t=min(edge.x,edge.y);
    let reveal=t<thick*over.y;
    var n=select(vec3f(0.,0.,-sign(way.z)),vec3f(-sign(way.x),0.,0.),edge.x<edge.y);
    var face=GLASS_SIDE;
    if !reveal {
        let ends=(select(low,high,onward)-o.xz)*over.xz;
        t=min(back*over.y,min(ends.x,ends.y));
        if t<min(ends.x,ends.y) {
            n=vec3f(0.,-1.,0.);
            face=GLASS_BACK;
        } else if ends.x<ends.y {
            n=vec3f(-sign(way.x),0.,0.);
        } else {
            n=vec3f(0.,0.,-sign(way.z));
            face=select(GLASS_CEILING,GLASS_FLOOR,way.z<0.);
        }
    }
    var at=o+way*t;
    let pixel=room.right.w;
    var fine=max((z+t)*pixel,.15);

    // A candle on a table, a lamp that hangs from the ceiling, or a tube below it. A hearth and a
    // television shine from the back wall.
    var lamp=vec3f(mix(low.x,high.x,.32+.36*roll.y),thick+size.y*(.40+.2*roll.z),low.y+62.);
    if age==2 {lamp.z=high.y-33.;}
    if age==3 {lamp.z=high.y-7.;}
    let clock=room.eye.w;
    var fire=1.;
    var hue=vec3f(1.);
    // Which picture the television shows.
    let cut=floor(clock*.6+seed*40.);
    if hearth {
        lamp.y=back-select(30.,20.,old);
        lamp.z=low.y+select(61.,24.,old);
        if old {
            fire=1.25+.14*sin(clock*2.1+seed*50.)+.10*sin(clock*5.3+seed*90.)+.07*sin(clock*12.7+seed*70.);
            hue=vec3f(1.,.74,.52);
        } else {
            let scene=lattice(vec2i(i32(cut),i32(seed*900.)));
            fire=.34+.46*scene+.05*sin(clock*7.9+seed*30.);
            hue=mix(vec3f(.13,.40,1.30),vec3f(.36,.72,1.15),fract(scene*7.));
        }
    } else if old {
        fire=1.+.07*sin(clock*6.3+seed*50.)+.05*sin(clock*11.7+seed*90.)+.04*sin(clock*23.+seed*70.);
    } else {
        // Bulbs in one house, tubes in the next.
        hue=mix(vec3f(1.06,.92,.70),vec3f(.90,1.02,1.),step(.62,roll.y)*f32(age==3));
    }
    var glow=glass_panes.colour.rgb*fire*hue;
    // Next to a television the colour of the lamps does not matter.
    if hearth && !old {glow=strongest(glass_panes.colour.rgb)*fire*hue;}

    var paint=vec3f(0.);
    var shines=vec3f(0.);
    if reveal {
        paint=select(vec3f(.55,.53,.48),vec3f(.46,.36,.24),old);
    } else {
        let deep=at.y-thick;
        var q=vec2f(at.x-low.x,at.z-low.y);
        if face==GLASS_SIDE {q.x=deep;} else if face!=GLASS_BACK {q.y=deep;}
        if old {paint=glass_old_paint(face,q,size,roll,age==1,fine);}
        else {paint=glass_new_paint(face,q,size,roll,age==2,fine);}
        if hearth && face==GLASS_BACK {
            let spot=vec2f(at.x-lamp.x,at.z-low.y);
            var here:GlassHearth;
            if old {here=glass_hearth(spot,size.z,seed,fine);} else {here=glass_screen(spot,cut,fine);}
            paint=mix(paint,here.paint.rgb,here.paint.a);
            shines=here.flames*select(mix(glow,vec3f(strongest(glow)),.3)*2.4,vec3f(fire),old);
        }
    }

    // Tables stand under the candles of the old towns.
    var shade=1.;
    if old && !hearth {
        let desk=vec2f(36.,23.);
        if face==GLASS_FLOOR && !reveal {
            let d=max(vec2f(0.),abs(at.xy-lamp.xy)-desk*.8);
            shade=1.-.75*exp2(-dot(d,d)/160.);
        }
        let reach=(low.y+43.-o.z)*over.z;
        let on=o+way*reach;
        if way.z<0. && reach<t && on.y>thick {
            let d=abs(on.xy-lamp.xy)-desk;
            let seen=1.-smoothstep(-fine,fine,max(d.x,d.y));
            if seen>.5 {
                t=reach;
                at=on;
                n=vec3f(0.,0.,1.);
                shade=1.;
                face=GLASS_CEILING;
                let grain=glass_stripe(glass_row(on.y-lamp.y,11.),.6,fine);
                paint=vec3f(.34,.19,.09)*(1.-.45*grain);
                // A plate, and a loaf or a book beside it.
                let plate=length(on.xy-lamp.xy-vec2f(17.*sign(roll.x-.5),-7.));
                paint=mix(paint,vec3f(.50,.46,.38)*(1.-.35*glass_stripe(abs(plate-5.),.6,fine)),glass_stripe(plate,7.5,fine));
            }
        }
    }

    // Soft light that falls off with the distance, a little from everywhere, and dark corners.
    var source=lamp;
    if age==3 && !hearth {source.x=clamp(at.x,lamp.x-34.,lamp.x+34.);}
    let to=source-at;
    let d2=dot(to,to);
    let facing=clamp(dot(n,to)*inverseSqrt(d2)*.85+.15,0.,1.);
    let gaps=vec3f(min(at.x-low.x,high.x-at.x),min(at.y-thick,back-at.y),min(at.z-low.y,high.y-at.z))+abs(n)*900.;
    let corner=1.-.42*exp2(-max(min(gaps.x,min(gaps.y,gaps.z)),0.)/9.);
    var falls=(facing*select(6200.,7200.,old)/(d2+900.)+.09)*corner*shade;
    // Nothing burns out beside the lamp, and what lies far from it sinks into the dark, most of
    // all where a single candle has to do.
    falls*=falls/((falls+select(.16,.55,prague))*(1.+select(.40,.22,old)*falls));
    if reveal {falls=.10+.55*smoothstep(0.,thick,at.y);}
    var light=paint*glow*falls;
    // What a flame lights is golden beside it and brown in the corners.
    if old {
        let ember=select(vec3f(1.02,.68,.40),vec3f(.98,.55,.28),prague);
        light*=mix(ember,vec3f(1.,1.08,1.05),smoothstep(.10,select(1.50,1.25,prague),falls));
    }

    // The lamp itself, and the air around it.
    let beside=(lamp.y-o.y)*over.y;
    let d=o.xz+way.xz*beside-lamp.xz;
    let r2=dot(d,d);
    // Glass that scatters shows the lamp near where it stands, so it wanders only half as far.
    let veil=o.xz+way.xz*beside*.4-lamp.xz;
    let v2=dot(veil,veil);
    let soft=glow*(.07+.85*exp2(-v2/420.)+.55*exp2(-v2/2400.));
    var free=1.;
    if beside<t+4. && !reveal {
        let haze=.20*exp2(-r2/420.)+.07*exp2(-r2/3000.);
        shines+=glow*haze;
        let pure=glow/max(strongest(glow),1e-4);
        if hearth {
            // Its flames and its picture are painted on the wall behind it.
        } else if old {
            let wax=glass_box(d,vec2f(0.,-11.),vec2f(1.7,7.5),fine);
            light=mix(light,vec3f(.80,.62,.40)*glow*mix(.25,1.1,smoothstep(-19.,-4.,d.y)),wax);
            let body=vec2f(d.x*.62,d.y-1.2*step(0.,d.y))*vec2f(1.,select(.75,.36,d.y>0.));
            shines+=pure*vec3f(3.4,2.9,2.4)*fire*exp2(-dot(body,body)*1.1)*min(1.,2.2/fine);
        } else if age==2 {
            // A shade of cloth, bright from within, on its cord.
            let wide=mix(17.,9.,clamp((d.y+8.)/16.,0.,1.));
            let cloth=glass_box(vec2f(d.x*13./wide,d.y),vec2f(0.),vec2f(13.,8.),fine);
            shines+=mix(pure,vec3f(1.),.25)*cloth*(1.05-.03*abs(d.x));
            light*=1.-.8*glass_box(d,vec2f(0.,20.),vec2f(.5,12.),fine);
        } else {
            // A tube in its tray.
            light*=1.-.8*glass_box(d,vec2f(0.,4.),vec2f(36.,2.6),fine);
            let tube=glass_box(d,vec2f(0.),vec2f(33.,1.7),fine);
            shines+=mix(pure,vec3f(1.),.5)*tube*2.2;
        }
    }

    // Somebody stands before the light.
    if pane.life.z>0. {
        let stands=thick+20.;
        let reach=(stands-o.y)*over.y;
        let x=clamp(half.x*.35*sign(roll.x-.5),low.x+18.,high.x-18.);
        if reach<t && !reveal {
            let q=vec2f(o.x+way.x*reach-x,o.z+way.z*reach-low.y);
            let hides=glass_someone(q,old,fine);
            light=mix(light,glow*vec3f(.030,.022,.018),hides);
            shines*=1.-hides;
            free=1.-.85*hides;
        }
    }

    // What hangs before the room: a shutter, curtains or a blind, lit from behind.
    let hangs=select(thick-2.,3.,age==3)*over.y;
    if hangs<=t {
        let q=o.xz+way.xz*hangs;
        fine=max((z+hangs)*pixel,.15);
        let gone=vec3f(q.x,thick,q.y)-lamp;
        let behind=glow*(.22+2600./(dot(gone,gone)+2600.))*select(1.,1.7,hearth);
        var covers=0.;
        var cloth=vec3f(0.);
        if old {
            if roll.w<.30 {
                // One leaf of a shutter is closed. Light comes through the cracks between its boards.
                let turned=q.x*sign(roll.w-.15);
                covers=smoothstep(-fine,fine,turned+half.x*.08);
                let crack=glass_stripe(glass_row(q.x,9.5),.45,fine);
                let bar=glass_stripe(abs(abs(q.y)-half.y*.6),3.,fine);
                cloth=behind*(vec3f(.045,.026,.013)*(1.-.5*bar)+.75*crack*(1.-bar));
            }
        } else if age==2 {
            if roll.w<.8 {
                var gap=half.x*(.30+.55*roll.z);
                // One in five is drawn, but never quite.
                if roll.w<.16 {gap=2.2;}
                let edge=abs(q.x-half.x*.1*(roll.x-.5))+3.*sin(q.y*.045+seed*9.);
                covers=smoothstep(gap-fine,gap+fine,edge);
                let fold=.62+.38*sin(q.x*.62+1.7*sin(q.x*.17+seed*40.));
                let dye=mix(mix(vec3f(.62,.13,.08),vec3f(.60,.47,.24),step(.4,roll.y)),vec3f(.19,.32,.17),step(.75,roll.y));
                cloth=behind*dye*fold*.62;
            }
        } else if roll.w<.78 {
            let down=half.y*(1.-2.*(.12+.8*roll.z));
            covers=smoothstep(down-fine,down+fine,q.y);
            let slat=smoothstep(.15,.6,fract(q.y/4.6))*min(1.,2.5/fine)+.5*(1.-min(1.,2.5/fine));
            let foot=glass_stripe(abs(q.y-down),1.3,fine);
            let dye=select(vec3f(.60,.55,.46),vec3f(.58),hearth);
            cloth=behind*dye*(.28+.50*slat)*(1.-.7*foot);
        }
        light=mix(light,cloth,covers);
        shines*=1.-covers;
        free*=1.-covers;
    }
    return GlassSeen(light+shines,shines+light*.35,soft,free);
}

// The small pane of a window that a point of its glass belongs to.
struct GlassPiece {
    // Whether lead or a bar lies there.
    lead:f32,
    // Where the point is from its middle, -1 to 1 both ways, as far as one can tell from here.
    place:vec2f,
    // How it hangs in its lead, a little different from all others.
    lean:vec2f,
}
fn glass_piece(q:vec2f,half:vec2f,hold:vec4f,seed:f32,fine:f32)->GlassPiece {
    let cell=2.*half/abs(hold.xy);
    let at=(q+half)/cell;
    let least=min(cell.x,cell.y);
    var id=floor(at);
    var place=vec2f(0.);
    var lead=0.;
    if hold.y<0. {
        id.x=round(at.x);
        place=(at-id-vec2f(0.,.5))*2.;
        let r=length(place)*.5*least;
        let edge=.5*least-hold.z;
        lead=glass_stripe(abs(r-edge),hold.z,fine);
        // Small flat pieces fill the gaps between the round ones.
        if r>edge {
            id=floor(at+vec2f(0.,.5))+vec2f(0.,77.);
            place=vec2f(0.);
        }
    } else if hold.x<0. {
        let turned=vec2f(at.x+at.y,at.x-at.y);
        id=floor(turned);
        let gap=min(turned-id,1.-turned+id)/length(1./cell);
        lead=glass_stripe(min(gap.x,gap.y),hold.z,fine);
        let middle=id+.5;
        place=(at-vec2f(middle.x+middle.y,middle.x-middle.y)*.5)*2.;
    } else {
        let line=round(at);
        let bars=1.-smoothstep(vec2f(hold.z-fine),vec2f(hold.z+fine),abs(at-line)*cell);
        let within=vec2f(line>vec2f(.5))*vec2f(line<hold.xy-.5);
        lead=max(bars.x*within.x,bars.y*within.y);
        place=(at-id-.5)*2.;
    }
    let own=lattice(vec2i(id)+vec2i(i32(seed*9000.),0));
    let shows=1.-smoothstep(.15,.45,fine/least);
    return GlassPiece(lead,place*shows,(vec2f(own,fract(own*91.7))*2.-1.)*shows);
}

// The street opposite as it stands in a window: dark roofs under the sky, which is brightest just
// above them.
fn glass_mirrors(way:vec3f,street:vec3f)->vec3f {
    let side=atan2(way.y,way.x)*4.1;
    let house=floor(side);
    let across=side-house-.5;
    let id=lattice(vec2i(i32(house),31));
    let gable=(.5-abs(across))*.46*step(.35,id);
    let chimney=.11*step(abs(across-.6*fract(id*7.)+.3),.05);
    let high=way.z/max(length(way.xy),.02)-.12-.26*fract(id*13.)-max(gable,chimney);
    let sky=room.fog.rgb*(.55+1.25*exp2(-max(high,0.)*1.7));
    return mix(street,sky,smoothstep(-.02,.02,high));
}

// The light of a point of a wall as it was, or what the glass there shows of a room and of the
// street before it.
fn behind_glass(light:vec3f,shine:vec3f,p:vec3f,z:f32,dir:vec3f,flat_n:vec3f,n:vec3f,coat:vec3f,kind:u32,near:BounceHere)->vec3f {
    let j=glass_at(p,flat_n,1.5+.002*z);
    if j<0 {return light;}
    let pane=glass_panes.list[j];
    let out=cross(pane.right.xyz,pane.up.xyz);
    let half=vec2f(pane.right.w,pane.up.w);
    let d=p-pane.at.xyz;
    let q=vec2f(dot(d,pane.right.xyz),dot(d,pane.up.xyz));
    let fine=max(z*room.right.w,.1);

    var open=1.;
    if pane.hold.w<0. {
        open=f32(kind==SURFACE_GLASS);
    } else {
        let rim=half-abs(q);
        open=smoothstep(0.,fine*1.5,min(rim.x,rim.y));
        if pane.hold.w>0. {
            let round=vec2f(q.x/half.x,max(0.,(q.y-half.y+pane.hold.w)/pane.hold.w));
            open*=1.-smoothstep(.94,1.,length(round));
        }
    }
    if open<=0. {return light;}

    // Only the glass between the bars and the lead. Old glass is thick in the middle and hangs
    // askew, so every small pane shows another part of the room and of the sky.
    let old=glass_panes.size.w<2.;
    let lit=pane.life.x>0.;
    let bright=strongest(coat);
    let grain=n-flat_n;
    var lead=0.;
    var sheen=1.;
    var bend=grain*select(.07,.22,old);
    var facet=grain*select(.10,.35,old);
    if pane.hold.x!=0. {
        if pane.hold.z>=0. {
            let piece=glass_piece(q,half,pane.hold,pane.at.w,fine);
            lead=piece.lead;
            var turn=piece.lean*.012;
            var swell=vec2f(0.);
            if old {
                turn=piece.lean*.050;
                swell=piece.place*select(.04,.16,pane.hold.y<0.);
            }
            bend+=pane.right.xyz*(turn.x-swell.x)+pane.up.xyz*(turn.y-swell.y);
            facet+=pane.right.xyz*(turn.x+swell.x*.5)+pane.up.xyz*(turn.y+swell.y*.5);
            if old {sheen=1.+.30*piece.lean.x;}
        }
    } else {
        lead=smoothstep(pane.hold.z*.7,pane.hold.z*1.3,bright);
        lead=select(1.-lead,lead,pane.hold.y>0.);
    }

    // Glass mirrors the street before it, the more the flatter one looks at it. Before a lit room
    // the eye hardly sees that, in a dark one there is nothing else to see.
    let facing=clamp(dot(-dir,out),0.,1.);
    let turned=reflect(dir,normalize(out+facet));
    let street=bounce_from(near,turned);
    let edge=mix(select(select(.22,.17,old),.035,lit),1.,pow(1.-facing,select(3.,4.5,lit)));
    var mirrored=glass_mirrors(turned,street.rgb*street.w*lamps.bounce_share)*edge*sheen+shine;
    if pane.hold.z<0. {mirrored=vec3f(0.);}

    var seen=GlassSeen(vec3f(.0025,.0032,.0045)+room.fog.rgb*.02,vec3f(0.),vec3f(0.),0.);
    if lit {
        let eye=normalize(dir+bend);
        var way=vec3f(dot(eye,pane.right.xyz),max(-dot(eye,out),.02),dot(eye,pane.up.xyz));
        way=select(way,vec3f(1e-3),abs(way)<vec3f(1e-3));
        seen=glass_room(pane,vec3f(q.x,0.,q.y),way,z);
        // Clear glass keeps a little of its colour. Nobody can look through a painted picture, but
        // the lamp behind it still moves when one walks by.
        let ink=coat*coat;
        let tint=mix(vec3f(1.),ink/max(bright*bright,1e-4)*(.45+.75*bright),pane.life.y);
        // The glass of the old towns is thick and full of bubbles, and keeps some of the light.
        if old && pane.hold.z>=0. {
            let veil=seen.soft*mix(vec3f(1.,.62,.30),vec3f(1.,.90,.62),clamp(strongest(seen.soft),0.,1.));
            seen.light=mix(seen.light,veil,select(.10,.17,glass_panes.size.w<1.)*seen.free);
        }
        seen.light*=tint;
        seen.glow*=tint;
        if pane.life.y>=1. {
            let white=mix(seen.soft,vec3f(strongest(seen.soft)),.55);
            seen.light=ink*(white+.10*glass_panes.colour.rgb)*2.4;
            seen.glow=seen.light*.35;
            lead=0.;
            mirrored*=smoothstep(.02,.14,bright);
        }
    }
    beacon=mix(beacon,seen.glow+shine,open*(1.-lead));
    // Lead is dark and grey, whatever the picture shows there.
    let dark=strongest(light)/max(bright*bright,.02)*vec3f(.013,.013,.014);
    return mix(light,mix(seen.light*(1.-edge*step(0.,pane.hold.z))+mirrored,dark,lead),open);
}
