// Prague daylight. World-space metres are 55 units. The sun, cloud breaks
// and sky reflections share the shadow camera's direction and the same wind.
fn open_sky(uv:vec2f)->bool {
    let size=vec2i(textureDimensions(scene_depth));
    let px=clamp(vec2i(uv*vec2f(size)),vec2i(0),size-vec2i(1));
    return stored(px)>=.9999999;
}

fn lattice(cell:vec2i)->f32{
    let id=bitcast<vec2u>(cell);
    var n=id.x*0x85ebca6bu + id.y*0xc2b2ae35u + 0x9e3779b9u;
    n=(n^(n>>16u))*0x7feb352du;
    n=(n^(n>>15u))*0x846ca68bu;
    return f32(n^(n>>16u))*2.3283064e-10;
}

fn field(p:vec2f)->f32{
    let cell=vec2i(floor(p));
    let f=fract(p);
    let u=f*f*(3.-2.*f);
    return mix(mix(lattice(cell),lattice(cell+vec2i(1,0)),u.x),
               mix(lattice(cell+vec2i(0,1)),lattice(cell+vec2i(1)),u.x),u.y);
}

fn octave(p:vec2f)->vec2f{
    return vec2f(1.71*p.x+1.23*p.y,1.71*p.y-1.23*p.x)+vec2f(12.41,-5.7);
}

fn hills(p:vec2f)->f32{
    let v=octave(p);
    return .55*field(p)+.29*field(v)+.16*field(octave(v));
}

fn vapour(v:vec2f)->f32{
    let p=octave(octave(octave(v)));
    return .84*hills(v)+.16*hills(p);
}

fn cloud_plane(p:vec3f,d:vec3f)->vec2f{
    let offset=(1.-p.z/24000.)/max(.105,d.z+.105);
    return vec2f(2.95,2.4)*(p.xy/24000.+d.xy*offset)+vec2f(4.61,8.7)
            +room.eye.w*vec2f(.0085,-.0024);
}

fn cloud_light(p:vec3f,s:vec3f)->f32{
    let v=cloud_plane(p,s);
    let veil=hills(v)+.52*(room.weather.x-.76);
    return (1.-.68*smoothstep(.47,.73,veil))*(1.-.17*room.weather.x);
}

// Altostratus seen from below. Sample the facing flank toward the sun
// separately to light the ridges of the lower cloud layer.
fn sky_light(d:vec3f,s:vec3f)->vec3f {
    let h=max(d.z,0.);
    let align=max(0.,dot(d,s));
    let low=exp(-h*6.);
    let cloud=room.weather.x;
    let rim=pow(align,9.);
    let bright=room.upper.w;
    let key=sun();
    let warmth=room.tint.x*smoothstep(.85,.99,.99-s.z*.16);
    let horizon=mix(vec3f(.70,.751,.80),vec3f(1.,.718,.4),warmth*.64+rim*.27);
    let blue=mix(vec3f(.062,.21,.369),vec3f(.091,.194,.265),cloud);
    let clear=mix(blue,horizon,low);
    let v=cloud_plane(room.eye.xyz,d);
    let streak=v*vec2f(.69,2.67)+.5*field(v*.40)+12.;
    let silk=smoothstep(.52,.75,hills(streak));
    let drape=vec2f(field(v*1.73),field(v+54.2))*.46;
    let core=vapour(v+drape);
    let offset=.59*(cloud-.706);
    let mask=smoothstep(.36,.58,core+offset)*smoothstep(0.,.26,cloud);
    let thick=smoothstep(.37,.84,core+offset);
    let ahead=vapour(v+drape+.115*s.xy);
    let lip=clamp(.15+(core-ahead)*2.5,0.,1.);
    let soft=mix(vec3f(.65,.708,.77),vec3f(.105,.163,.231),thick);
    let facing=key*(.06+.29*rim+.42*lip)*(1.-.69*thick)*bright;
    let overcast=soft+facing;
    let cloud_colour=mix(overcast,horizon,.65*low);
    let light=mix(clear+.084*silk,cloud_colour,mask);
    let disc=smoothstep(.999954,.999987,align);
    let glow=.25*rim+.46*pow(align,62.)+.97*pow(align,680.)+6.*disc;
    return light*(.56+.42*min(1.36,bright))+
        bright*key*glow*(1.-.963*mask*thick);
}

// The skyline wraps continuously in azimuth. Groups of slate roofs follow
// the far ridge, punctuated by square belfries and a few taller spires.
// Work in angular units so the distant silhouette holds on camera pans.
fn belfry(x:f32,h:f32,width:f32)->f32{
    let side=abs(x)/width;
    let roof=clamp(1.-side*.98,0.,1.);
    let pinnacle=max(0.,1.-abs(side-.81)*6.);
    let top=h+.105*roof+.029*pinnacle;
    return select(-1.,top,side<1.04);
}

fn city_horizon(a:vec2f,z:f32,high:f32)->f32{
    let turns=fract(atan2(a.y,a.x)*.15915494+1.);
    let district=turns*8.;
    let i=i32(floor(district));
    let r=lattice(vec2i(i,31));
    let x=fract(district)-.27-.42*r;
    let knoll=smoothstep(.15,.55,field(a*4.3+2.67));
    let axis=(f32(i)+.27+.42*r)*.785398;
    let base=vec2f(cos(axis),sin(axis));
    let site=.086+.141*hills(base*4.9+7.61)+knoll*(.032+.046*r);
    let houses=turns*163.+.30*field(a*12.);
    let tile=fract(houses);
    let seed=lattice(vec2i(i32(floor(houses)),35));
    let shape=abs(2.*tile-1.);
    let height=mix(.005,.023,seed);
    let peak=height*(1.-max(0.,shape-select(.55,.02,seed>.42)));
    let pot=select(0.,.008,abs(tile-.72)<.066 && seed>.37);
    let angle=(floor(houses)+.5)*.038547;
    let floor_z=.063+.150*hills(vec2f(cos(angle),sin(angle))*4.9+7.61);
    let gable=max(high,floor_z+knoll*(.006+.033*seed+peak+pot));
    let tower=belfry(x,site,.021+.015*r);
    let parish=belfry(x+.071+.019*r,site-.035+.036*r,.014+.01*r);
    let abbey=select(tower,max(tower,parish),r>.42);
    let nave=select(-1.,site-.029+.010*clamp(1.-abs(x+.045)*22.,0.,1.),abs(x+.044)<.057);
    let town=max(gable,max(abbey,nave));
    let edge=max(.0014,1.3*room.right.w);
    return 1.-smoothstep(town-edge,town+edge,z);
}

fn skyline(d:vec3f,s:vec3f)->vec3f{
    var colour=sky_light(d,s);
    if d.z>.45 { return colour; }
    // Successive ridges stay in the same compass direction on an orbit.
    let a=normalize(d.xy);
    let high=.060+.150*hills(a*4.9+7.61)+.012*field(a*83.);
    let near=.018+.152*hills(a*5.7+13.82)+.01*field(a*111.);
    let trees=.012*hills(a*422.);
    let warm=.22*pow(max(dot(d,s),0.),4.);
    let fog=vec3f(.35,.394,.43)+sun()*warm;
    let edge=max(.001,room.right.w);
    let town=city_horizon(a,d.z,high);
    let grain=field(a*117.+d.z*5.);
    let pale=field(a*27.+.23);
    let block=field(a*195.);
    let roof=smoothstep(.010,.016,d.z-high+.017*(grain-.52));
    let plaster=mix(vec3f(.312,.25,.19),vec3f(.135,.119,.10),pale);
    let tiles=mix(vec3f(.103,.116,.126),vec3f(.133,.093,.058),block);
    let outer=fract(atan2(a.y,a.x)*25.942);
    let window=fract(vec2f(outer*3.,d.z*96.));
    let detail=(1.-smoothstep(.0,.004,room.right.w))*(1.-roof)*
        (1.-smoothstep(.13,.41,length(window-.5)));
    let material=mix(plaster,tiles,roof)*(1.-.56*detail);
    let slate=mix(fog,material,.47+.14*block);
    let town_haze=1.-smoothstep(-.032,.073,d.z-high);
    let stone=mix(slate,fog,.10+.48*town_haze);
    colour=mix(colour,stone,town);
    // Keep cloud patterns behind the hills. Valley haze increases toward
    // the foot of the ridge, with one nearer line of wooded silhouettes.
    let ridge=mix(fog,vec3f(.118,.133,.154),.33+.19*pale+.08*grain);
    let hollow=1.-smoothstep(-.107,.018,d.z-high);
    colour=mix(mix(ridge,fog,.58*hollow),colour,smoothstep(high-edge,high+edge,d.z));
    let dark=hills(vec2f(atan2(a.y,a.x)*36.,d.z*23.)+grain*.38);
    let pine=mix(vec3f(.049,.082,.084),vec3f(.122,.142,.118),dark);
    let wood=mix(pine,fog,.34+.43*(1.-smoothstep(-.132,.034,d.z-near)));
    colour=mix(wood,colour,smoothstep(near+trees-edge,near+trees+edge,d.z));
    return mix(colour,fog,.19*(1.-smoothstep(.0,.13,d.z)));
}

// Soft wood smoke along a rising column. Evaluate the ray at its closest
// approach to a leaning plume, then displace the column in the cloud wind.
// The sky and the walls share this test so a roof can occlude the smoke.
fn chimney_smoke(d:vec3f,far:f32,background:vec3f)->vec3f{
    var shade=background;
    let wind=vec3f(-.37,.115,1.);
    let drift=normalize(wind);
    let dot_ray=dot(d,drift);
    for(var j=0u;j<u32(room.extra.w);j++){
        let origin=room.plumes[j];
        if origin.w!=4. {continue;}
        let delta=origin.xyz-room.eye.xyz;
        let t=dot(delta,d-dot_ray*drift)/max(.001,1.-dot_ray*dot_ray);
        if t<0. || t>far+30. {continue;}
        let v=d*t-delta;
        let h=v.z;
        if h<0. || h>335. {continue;}
        let radius=7.+h*.21;
        let centre=v.xy-wind.xy*h;
        if dot(centre,centre)>11.*radius*radius {continue;}
        let age=h*.017-room.eye.w*1.1+origin.x*.013;
        let plume=centre/radius+vec2f(.48*sin(age*1.33),.33*cos(age));
        let curl=hills(plume*.61+vec2f(age*.35,age*.59));
        let mass=exp2(-dot(plume,plume)*1.12)*(1.-smoothstep(41.,333.,h));
        let alpha=mass*(.20+.31*curl)*smoothstep(0.,15.,h)*smoothstep(-30.,1.,far-t);
        let smoke=mix(vec3f(.073,.064,.058),vec3f(.536,.50,.454),curl);
        shade=mix(shade,smoke,alpha);
    }
    return shade;
}

fn map_cell(xy:vec2f)->vec4f {
    let size=vec2i(textureDimensions(streets));
    let uv=(xy-room.lower.xy)/(room.upper.xy-room.lower.xy);
    if any(uv<vec2f(0)) || any(uv>=vec2f(1)){
        return vec4f(-32768.,0.,-32768.,-32768.);
    }
    return vec4f(textureLoad(streets,vec2i(uv*vec2f(size)),0));
}

// Occlusion by buildings beyond the screen. In particular, a wet patch in a
// narrow alley sees the eaves and one strip of sky, not a bright blue plane.
fn visible_roofs(p:vec3f,d:vec3f)->f32{
    var hit=0.;
    var t=24.;
    for(var i=0;i<11;i++){
        let at=p+d*t;
        let h=map_cell(at.xy).z;
        hit=max(hit,smoothstep(.008,.11,(h-at.z-9.)/t));
        t=t*1.5+16.;
    }
    return 1.-hit;
}

fn open_street(p:vec3f)->f32{
    var total=0.;
    var side=vec2f(.98,.198);
    for(var i=0;i<6;i++) {
        let wall=map_cell(p.xy+side*89.).z;
        let far_wall=map_cell(p.xy+side*297.).z;
        let horizon=max((wall-p.z)*.0112,(far_wall-p.z)*.00337);
        total+=smoothstep(.19,1.8,horizon);
        side=vec2f(.5*side.x-.8660254*side.y,.8660254*side.x+.5*side.y);
    }
    return 1.-total/6.;
}

fn reflected_light(p:vec3f,d:vec3f,s:vec3f,rough:f32)->vec3f{
    let v=visible_roofs(p,d);
    let facing=max(dot(d,s),0.);
    let roofs=vec3f(.049,.05,.058)+vec3f(.061,.039,.018)*facing;
    let blue=mix(vec3f(.514,.584,.622),vec3f(.20,.29,.385),max(d.z,0.));
    let sunlit=pow(facing,mix(550.,13.,rough))*mix(1.8,.21,rough);
    return mix(roofs,blue+sun()*room.upper.w*(.14*facing+sunlit),v);
}

// Trace a reflection through the visible depth buffer. The bank may
// leave the screen, so taper back to the mapped horizon at the edges.
fn bank_reflection(p:vec3f,d:vec3f,far_colour:vec3f)->vec3f{
    var t=14.;
    var last=0.;
    let bias=room.right.w*distance(p,room.eye.xyz);
    for(var k=0;k<21;k++){
        let v=p+max(2.,bias)*vec3f(0.,0.,1.)+d*t-room.eye.xyz;
        let z=dot(v,room.forward.xyz);
        if z<8.{break;}
        let xy=room.image.xy+vec2f(dot(v,room.right.xyz),-dot(v,room.up.xyz))/(z*room.right.w);
        if !in_view(xy){break;}
        let uv=xy/room.image.zw;
        let gap=depth(uv)-z;
        if gap<0. && last>0. {
            let edge=min(xy-room.clip.xy,room.clip.zw-xy);
            let surface=behind(xy);
            let bank=surface*surface*vec3f(.64,.76,.83)+vec3f(.027,.051,.056);
            let confidence=smoothstep(0.,31.,min(edge.x,edge.y))*
                (1.-smoothstep(.06,.32,-gap/t));
            return mix(far_colour,bank,confidence*.87);
        }
        last=gap;
        t=1.27*t+7.;
    }
    return far_colour;
}

fn river(p:vec3f,d:vec3f,key:vec3f,source:vec3f)->vec3f {
    let t=room.eye.w;
    let at=p.xy*vec2f(.032,.086)+.44*field(p.xy*.015);
    let wave=field(at+vec2f(.12*t,.34*t))-.5;
    let ripple=field(at*1.95-vec2f(.25*t,.38*t))-.5;
    let n=normalize(vec3f(.089*wave+.103*ripple,.204*wave+.185*ripple,1.));
    let reflected=reflect(d,n);
    let sheen=.157+.58*pow(1.-clamp(abs(dot(d,n)),0.,1.),3.);
    let water=vec3f(.021,.067,.068)*(.72+.21*source.b+wave*.75+ripple*.41);
    let far_colour=mix(vec3f(.054,.085,.092),sky_light(reflected,key),.39);
    let face=bank_reflection(p,reflected,far_colour);
    let glint=room.upper.w*pow(clamp(dot(reflected,key),0.,1.),550.);
    return mix(water,face,sheen)+1.4*sun()*glint;
}

fn river_surface(d:vec3f,far:f32)->vec3f{
    // Match the water polygon when the old translucent surface did not
    // write depth. The mask excludes the river banks and bridge piers.
    if d.z<-.02 {
        let t=(-376.-room.eye.z)/d.z;
        let q=room.eye.xyz+t*d;
        // Depth samples and output rays have different centres under
        // upscaling. Bound the intersection error by one depth texel and
        // the D16 quantisation interval at the water's actual range.
        let stride=room.image.z/f32(textureDimensions(scene_depth).x);
        let tolerance=max(2.,t*room.right.w*stride/max(.03,-d.z)+t*t*.0000011);
        if t>=0. && t<far+tolerance && abs(map_cell(q.xy).w-q.z)<2.{
            return q;
        }
    }
    return vec3f(0.,0.,-32768.);
}

// Reconstruct a normal using the actual DLSS depth grid. This prevents
// alternate rows of a flat road shading as if they were tilted.
fn daylight_normal(pixel:vec2f,fallback:vec3f)->vec3f{
    let v=contact_sample(pixel);
    let cell=v.z*room.right.w;
    let quant=v.z*v.z/(65535.*room.up.w);
    let width=clamp(2.*quant/cell,2.4,6.);
    let a=contact_axis(pixel,vec2f(width,0.),v,quant+.16*cell);
    let b=contact_axis(pixel,vec2f(0.,width),v,quant+.16*cell);
    let normal=cross(b,a);
    let nn=dot(normal,normal);
    if nn<1.e-10 {return fallback;}
    let c=normal*inverseSqrt(nn);
    let n=room.right.xyz*c.x-room.up.xyz*c.y+room.forward.xyz*c.z;
    return select(-n,n,dot(c,v)<0.);
}

// The slope of the painted detail over a distance on the screen, in whole
// pixels of the drawn scene. A longer step counts for no more than it covers.
fn relief(pixel:vec2f,scale:f32)->vec2f{
    let res=vec2i(textureDimensions(backdrop));
    let px=vec2i(pixel);
    let width=scale*f32(res.x)/room.image.z;
    let reach=max(1.,round(width));
    let dx=vec2i(i32(reach),0);
    let dy=dx.yx;
    let luma=vec3f(.25,.62,.13);
    let hi=res-1;
    let x=textureLoad(backdrop,clamp(px+dx,vec2i(0),hi),0).rgb
         -textureLoad(backdrop,clamp(px-dx,vec2i(0),hi),0).rgb;
    let y=textureLoad(backdrop,clamp(px+dy,vec2i(0),hi),0).rgb
         -textureLoad(backdrop,clamp(px-dy,vec2i(0),hi),0).rgb;
    return clamp(vec2f(dot(x,luma),dot(y,luma))*(width/reach),vec2f(-.125),vec2f(.125));
}

// Leaves and broken straw lie on the surveyed street plane. Each cell has
// one rotated, curled leaf and its occluding edge, with density determined
// by the windrows. At a distance they merge back into the worn ground.
fn litter(xy:vec2f,base:vec3f,density:f32,size:f32,pitch:f32)->vec3f{
    let p=xy/size;
    let id=vec2i(floor(p));
    let seed=lattice(id);
    if seed>density || pitch>1.45 {return base;}
    let v=vec2f(lattice(id+vec2i(81,-87)),lattice(id+vec2i(-3,411)));
    let rot=6.28*lattice(id+vec2i(317,57));
    let sc=vec2f(cos(rot),sin(rot));
    let d=fract(p)-.5-(v-.5)*.51;
    let leaf=vec2f(dot(sc,d),dot(vec2f(-sc.y,sc.x),d))/(.112+.129*v.x);
    let straw=v.y<.24;
    let shape=abs(leaf.x);
    let spine=leaf.y+.19*leaf.x*leaf.x-.08;
    let width=select(.47*(1.-pow(min(shape,1.),1.56))*(.83+.17*cos(13.*leaf.x)),.086,straw);
    let aa=.03+pitch*2.7/size;
    let edge=max(shape-1.,abs(spine)-width);
    let mask=1.-smoothstep(-aa,aa,edge);
    let occlusion=1.-smoothstep(-aa,aa+.34,edge);
    let rust=mix(vec3f(.29,.094,.035),vec3f(.85,.51,.134),v.y);
    let hue=select(rust,vec3f(.74,.52,.276),straw);
    let crease=.72+.31*smoothstep(-.05,.05,spine)+.20*exp(-abs(spine)*23.);
    let fade=(1.-smoothstep(.45,1.45,pitch))*.89;
    return mix(base*(1.-occlusion*.44*fade),hue*crease,mask*fade);
}

// The cart path bends round the market stalls on the way to the tower.
// Two wheels press narrow, broken ruts and bank clay along each lip.
fn wheel_path(xy:vec2f,grain:f32,rough:f32)->vec2f{
    let y=xy.y;
    let track=1010.+495.*smoothstep(80.,865.,y)-182.*smoothstep(975.,1860.,y)
            +8.*sin(y*.018);
    let fade=smoothstep(220.,555.,y)*(1.-smoothstep(1450.,1760.,y));
    let wear=hills(xy*vec2f(.046,.016));
    let x=abs(xy.x-track+4.*(grain-.5))-37.;
    let w=2.9+wear*3.+rough;
    let groove=(1.-smoothstep(.24*w,1.52*w,abs(x)))*smoothstep(.27,.62,wear+.18*grain);
    let ridge=(1.-smoothstep(0.,3.4,abs(x-w)))*smoothstep(.18,.69,wear);
    return vec2f(groove,ridge)*fade;
}

// People and beasts (`someone`) get the sun and the sky alone: no carved stone, no soot, no leaves.
fn daylight(i:Fragment,p:vec3f,face:vec3f,source:vec3f,ao:f32,light:f32,key:vec3f,someone:bool)->vec3f {
    let dir=normalize(ray(i.uv));
    let dist=distance(room.eye.xyz,p);
    let water=river_surface(dir,dist);
    if water.z> -32768. {
        return river(water,dir,key,source);
    }
    var n=face;
    if !FAST_LIGHTING && !someone {n=daylight_normal(i.uv*room.image.zw,face);}
    let heights=map_cell(p.xy);
    let reach=1.-smoothstep(600.,2300.,dist);
    let level=abs(p.z-heights.x);
    let floor_mask=(1.-smoothstep(2.5,8.+.003*dist,level))*smoothstep(.47,.80,n.z);
    let floor_kind=i32(heights.y);
    let luminance=vec3f(.25,.62,.13);
    let luma=dot(source,luminance);
    let weather=room.weather;
    let clouds=cloud_light(p,key);
    let sunshine=room.upper.w*light*clouds;
    var ink=mix(vec3f(luma),source,1.04);
    var sky=1.;
    var specular=vec3f(0.);
    var slope=n;
    var texture_bump=select(.52,0.,someone);
    var warm=.0;
    let centre=room.eye.xyz;
    let aspect=clamp(-dot(dir,n),0.,1.);
    let detail=relief(i.pos.xy,clamp(round(1.6-.002*dist),1.,2.));
    let ridge=room.right.xyz*detail.x-room.up.xyz*detail.y;
    if someone {
        sky=1.;
    }else if FAST_LIGHTING {
        // Keep the street anchored to its plane as the camera turns. One layer of
        // leaves and a sky tint in damp patches replace the reflection march.
        if floor_mask>.001 && floor_kind>0 {
            let at=centre.xy+dir.xy*(heights.x-centre.z)/min(-.04,dir.z);
            let xy=mix(p.xy,at,smoothstep(.70,.97,n.z)*smoothstep(.07,.24,-dir.z));
            let patches=.62*field(xy*.009)+.38*field(xy*.037);
            let wet=weather.y*(1.-smoothstep(.24,.74,patches));
            let soil=select(0.,1.,floor_kind==1 || floor_kind==6);
            let clay=vec3f(.84,.66,.49)*mix(.40,luma,.52);
            var base=mix(ink,clay,soil*.84);
            if floor_kind==4 {base=mix(base,vec3f(.61,.70,.41)*luma,.85);}
            base*=(.73+.43*patches)*(1.-.52*wet);
            let pixel=dist*room.right.w/max(aspect,.32);
            let leaves=litter(xy,base,.12+.71*smoothstep(.39,.75,patches),19.,pixel);
            ink=mix(ink,leaves,floor_mask);
            warm=.26*soil*floor_mask;
            specular=vec3f(.17,.22,.28)*wet*wet*(1.-.82*aspect)*floor_mask;
        }
    }else if floor_mask>.001 && floor_kind>0 {
        // Anchor small features on the actual plane instead of quantised
        // depth bands. Distorted, overlapping scales break the grid of UVs.
        let at=centre.xy+dir.xy*(heights.x-centre.z)/min(-.04,dir.z);
        let xy=mix(p.xy,at,smoothstep(.70,.97,n.z)*smoothstep(.07,.24,-dir.z));
        let bend=vec2f(field(xy*.0101),field(xy*.015-14.4))-.5;
        let v=xy+26.*bend;
        let broad=hills(v*.0055+17.9);
        let patches=hills(v*.0205);
        let grain=hills(xy*.147);
        let rough=field(xy*.50)-.5;
        let detail_fade=1.-smoothstep(.39,1.7,dist*room.right.w);
        let body=clamp((broad-.5)*1.3+(patches-.5)*.81+(grain-.5)*.4+.5,0.,1.);
        let green=clamp(20.*(source.g-source.r)+.13,0.,1.);
        var soil=0.;
        var grass=0.;
        var tracks=vec2f(0.);
        if floor_kind==1 || floor_kind==6 {soil=1.;}
        if floor_kind==6 {tracks=wheel_path(xy,grain,rough);}
        if floor_kind==2 {
            soil=smoothstep(.015,.095,source.r-source.b);
            grass=green;
        }
        if floor_kind==4 {grass=1.;}
        let leaves=select(0.,1.,floor_kind==5);
        // The clay track is part buried under grit. Let patches of the
        // original cobbles show through in higher, drier places.
        let exposed=smoothstep(.35,.68,.67*patches+.33*broad+.13*(grain-.5));
        let crust=mix(.22,.88,exposed);
        let dust=.407+.155*(grain-.5)+.061*rough*detail_fade;
        let soil_ink=mix(vec3f(.705,.524,.381),vec3f(.964,.801,.635),body)
            *mix(dust,luma,crust);
        let variation=mix(.72,1.16,body)*(.94+.12*grain+.11*rough*detail_fade);
        var albedo=mix(ink,soil_ink,soil*.9);
        albedo=mix(albedo,mix(vec3f(.52,.61,.388),vec3f(.854,.748,.416),patches)
            *mix(luma,.32,.27),grass*.94);
        albedo=mix(albedo,albedo*vec3f(1.04,.89,.73),leaves*.73);
        albedo*=mix(variation,variation*variation,.28*soil);
        // Patchy accumulation favours low soil and sheltered joints.
        let damp=(1.-.91*grass)*(1.-.74*leaves)*weather.y;
        let hollows=.54*broad+.35*patches+.11*grain+.09*(luma-.36)-.06*tracks.x;
        let rim_noise=.015*rough*detail_fade;
        let wet=damp*(1.-smoothstep(.21,.76,hollows));
        let limit=.14+.399*damp;
        let pool=(1.-smoothstep(limit-.018,limit+.023,hollows+rim_noise))
            *smoothstep(.05,.4,damp)*smoothstep(.79,.94,n.z)*reach;
        let ring=(1.-smoothstep(.006,.036,abs(hollows-limit)))*damp;
        albedo*=1.-.42*wet-.18*pool-.16*ring;
        albedo*=1.-.30*tracks.x+.18*tracks.y;
        let cover=open_street(p);
        let windrow=smoothstep(.43,.73,patches+.15*(.53-cover)+.35*grass+.4*leaves);
        let pixel=dist*room.right.w/max(aspect,.32);
        let scattered=litter(xy,albedo,.14+.78*windrow,19.,pixel);
        albedo=litter(xy-46.3,scattered,.06+.71*windrow,9.3,pixel);
        sky=mix(1.,cover,floor_mask);
        texture_bump=mix(.61,1.75,floor_mask*(1.-.83*pool))*mix(1.,crust,soil);
        warm=.26*soil*floor_mask;
        ink=mix(ink,albedo,floor_mask);
        let ripple=vec2f(grain-.5,rough*.43);
        let reflect_n=normalize(mix(n,vec3f(0.,0.,1.),smoothstep(.86,.96,n.z))+
            vec3f(ripple*(.048-.022*pool),0.)-ridge*(.65-.58*pool));
        let water_light=reflected_light(p,reflect(dir,reflect_n),key,.31-.20*pool);
        let fresnel=.052+.765*pow(1.-aspect,4.);
        specular=water_light*(fresnel*(pool+.30*wet)+.039*wet)*floor_mask;
        slope=normalize(mix(n,vec3f(0.,0.,1.),.89*smoothstep(.70,.96,n.z)*floor_mask));
    }else if dist>105. && abs(n.z)<.54 {
        // Subtle lime, soot and damp at the foot of the facades.
        let top=heights.x;
        let high=clamp(p.z-top,0.,360.);
        let drip=field(p.xy*.044+p.z*.0013);
        let stain=hills((p.xy+vec2f(.52,.72)*p.z)*.011);
        let low=(1.-smoothstep(4.,38.+drip*40.,high))*smoothstep(0.,.48,stain);
        ink*=mix(vec3f(.91,.957,1.01),vec3f(1.08,1.027,.952),stain);
        ink*=1.-low*(.18+.16*room.weather.y);
    }
    let relief_n=normalize(slope-texture_bump*ridge*reach);
    let facing=clamp(dot(relief_n,key),0.,1.);
    // Cloth and skin let the light run a little way round.
    let lambert=select(.11+.89*facing,.14+.80*clamp((dot(relief_n,key)+.3)/1.3,0.,1.),someone);
    let fill=vec3f(.374,.578,.823)*(.75+.43*sky)*(.99+.11*max(0.,n.z));
    let indirect=ink*ink*fill*(1.12-.13*room.weather.x);
    let bounce=ink*vec3f(.060,.054,.044)*(1.+warm)*(1.-.65*max(0.,n.z));
    let shade=(indirect+bounce)*ao;
    let diffuse=(ink*.58+.56*ink*ink)*(.72+.28*luma);
    let sunlit=diffuse*sun()*sunshine*lambert*1.87;
    let falloff=1.+.11*(1.-smoothstep(.02,.24,luma));
    return (shade+sunlit)*falloff+specular*(.37+.63*ao);
}
