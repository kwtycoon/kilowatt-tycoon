// Direction-space shading on the inside of the sky cube. Output scene-linear
// values so the sky shares the world camera's exposure, bloom and tonemap.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::{view, globals}};
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> air: vec4<f32>;

fn cloud_seed(cell: vec2<f32>) -> f32 {
    let a = fract(cell.xyx*vec3(.1735,.1397,.1511));
    let b = a + dot(a,a.yzx+23.61);
    return fract((b.x+b.z)*b.y);
}

fn density(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let xy = fract(p);
    let q = xy*xy*(3.-2.*xy);
    let lower = mix(cloud_seed(i),cloud_seed(i+vec2(1.,0.)),q.x);
    let upper = mix(cloud_seed(i+vec2(0.,1.)),cloud_seed(i+vec2(1.,1.)),q.x);
    return mix(lower,upper,q.y);
}

fn cumulus(p: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(vec2(1.8,.93),vec2(-.93,1.8));
    var q = p;
    var result = 0.;
    var weight = .51;
    for(var i=0; i<6; i++) {
        result += weight*density(q);
        weight *= .5;
        q=turn*q+vec2(4.73,1.24);
    }
    return result;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    let toward = saturate(dot(dir,sun.xyz));
    let height = max(dir.y,0.);
    let day = sun.w;
    let sunset = air.x * day;
    let overcast = air.y;
    let moisture = air.w;
    let dusk = 4.*day*(1.-day);
    let glow = pow(toward,3.);
    let blue = mix(vec3(.002,.006,.023),vec3(.064,.265,.68),day);
    let zenith = mix(blue, vec3(.035,.108,.32),dusk*.43);
    let plain = mix(vec3(.021,.045,.106),vec3(.73,.91,1.21),day);
    let edge = mix(plain,vec3(1.21,.486,.241),saturate((sunset*.34+dusk*.72)*(.37+.63*glow)));
    let horizon = exp(-height*(4.7-moisture));
    var light = mix(zenith,edge,horizon);
    light = mix(light, vec3(.014,.022,.046)+day*vec3(.32,.376,.455),overcast*.89);
    let wind = vec2(globals.time*.009,globals.time*.002);
    let plane = dir.xz/(.066+height)*(1.48+moisture*.52)+wind;
    let n = cumulus(plane);
    let rim = cumulus(plane+sun.xz*.061);
    let vapor = smoothstep(.593-air.z*.32,.735-air.z*.31,n);
    let opacity = vapor * smoothstep(.003,.091,height);
    let silver = saturate(.32 + 4.6*(n-rim));
    let tint = mix(vec3(.48,.58,.719),vec3(1.02,.99,.91),silver);
    let cloud = vec3(.029,.041,.084) + tint*day*(1.17-overcast*.67)
              + vec3(1.,.274,.087)*dusk*glow*silver;
    let halo = vec3(1.,.66,.34)*(pow(toward,16.)*.46+pow(toward,721.)*3.3);
    light += (halo + vec3(5.,4.15,3.)*smoothstep(.99988,.99997,toward)) * day*(1.-overcast);
    return vec4(mix(light,cloud,opacity*.91),1.);
}
