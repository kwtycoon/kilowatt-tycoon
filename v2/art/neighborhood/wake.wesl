// Lake Ontario. One translucent, lit forward draw per moving boat.
// UVs follow the path left in the water. The vertex channels encode air
// content, relative crest height, prop turbulence and envelope opacity.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import kilowatt_tycoon::forward::shade;
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> foam: vec4<f32>;

fn eddy_seed(p: vec2<f32>) -> f32 {
    let h = fract(p.xyx * vec3(.1537,.1131,.1171));
    let g = h + dot(h, h.yxz + 17.13);
    return fract((g.x + g.y)*g.z);
}

// Continuous value and derivatives for the reflective facets on each lip.
fn eddy(p: vec2<f32>) -> vec3<f32> {
    let k = floor(p);
    let r = fract(p);
    let f = r*r*(3.-2.*r);
    let slope = 6.*r*(1.-r);
    let a = eddy_seed(k);
    let b = eddy_seed(k + vec2(1.,0.));
    let c = eddy_seed(k + vec2(0.,1.));
    let d = eddy_seed(k + 1.);
    let u = mix(a,b,f.x);
    let v = mix(c,d,f.x);
    return vec3(mix(u,v,f.y),slope.x*mix(b-a,d-c,f.y),slope.y*(v-u));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, front);
    let p = in.world_position.xz;
    let metres = max(length(dpdx(p)),length(dpdy(p)));
    let near = 1.-smoothstep(.01,.057,metres);
    let resolved = 1.-smoothstep(.05,.24,metres);
    var drift = p;
    @if(VERTEX_UVS_A) {
        drift = in.uv;
    }
    let attr = pbr.material.base_color;
    let jet = attr.b;
    let crest = attr.g;
    let pool = eddy(drift * vec2(1.64,2.15));
    let slip = p + vec2(.114*pool.z, .127*pool.y);
    // Curl the aerated streaks in a world-space cross-current so they
    // break up behind a turn instead of wrapping around the transom.
    let crosswind = eddy(slip*vec2(2.8,3.9) + pool.x*.73);
    let vortices = drift + vec2(.183*crosswind.x, .102*pool.y + .048*crosswind.y);
    let streak = eddy(vortices * vec2(3.35,9.3+jet*3.1));
    let lace = eddy((p+vortices*.35)*19.2 + streak.x*1.44);
    let curd = 1.-smoothstep(.027,.254,abs(lace.x-.56));
    let granules = mix(.50,.63*curd+.37*lace.x,near);
    let bubbles = mix(.5,.32*pool.x+.42*streak.x+.26*crosswind.x,resolved);
    let air = smoothstep(.521,.865, .53*bubbles + .26*granules
       + .55*attr.r + .13*crosswind.x - .21);
    let filaments = smoothstep(.59,.91,bubbles+.21*granules) * attr.r;
    let white = saturate(air + .23*filaments);
    let depth = mix(vec3(.009,.069,.081),vec3(.047,.217,.212),crest);
    let n = normalize(in.world_normal);
    let relief = crosswind.yz*.079 + lace.yz*(.081*near);
    pbr.N = normalize(n + vec3(relief.x,0.,relief.y) * (.51+.49*white));
    pbr.world_normal = n;
    let grazing = pow(1.-saturate(dot(pbr.N,pbr.V)),3.);
    let water = depth * (.68+.47*bubbles) + vec3(.11,.164,.206)*grazing;
    let tint = mix(water,foam.rgb*(.78+.25*granules),white);
    let coverage = (.26+.22*crest+.47*white+.11*filaments) * (.57+.79*bubbles);
    pbr.material.base_color = vec4(tint,saturate(attr.a*coverage*foam.a));
    pbr.material.reflectance = vec3(.48-.24*white);
    pbr.material.perceptual_roughness = .122+.479*white;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, shade(pbr));
    return out;
}
