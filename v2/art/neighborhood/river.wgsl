// Mill River. A wind-driven capillary layer on a slower moving current.
// Work in metres, independent of tile count and camera position.
#import bevy_pbr::{
    pbr_deferred_functions::deferred_output,
    pbr_fragment::pbr_input_from_standard_material,
    prepass_io::{VertexOutput, FragmentOutput},
}

// The deferred prepass uses the compact view layout.
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> globals: Globals;

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> reach: vec4<f32>;

fn seed(p: vec2<f32>) -> f32 {
    let a = fract(p.xyx * vec3<f32>(0.13787, 0.16323, 0.17945));
    let b = a + dot(a, a.yzx + 17.17);
    return fract((b.x + b.z) * b.y);
}

// Value and continuous XZ derivatives of a turbulence octave.
fn swell(p: vec2<f32>) -> vec3<f32> {
    let cell = floor(p);
    let q = fract(p);
    let s = q*q*(3.0-2.0*q);
    let k = 6.0*q*(1.0-q);
    let a = seed(cell);
    let b = seed(cell + vec2(1.,0.));
    let c = seed(cell + vec2(0.,1.));
    let d = seed(cell + vec2(1.,1.));
    let u = mix(a,b,s.x);
    let v = mix(c,d,s.x);
    return vec3(mix(u,v,s.y), k.x*mix(b-a,d-c,s.y), k.y*(v-u));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var surface = pbr_input_from_standard_material(in, front);
    let p = in.world_position.xz;
    let footprint = max(length(dpdx(p)), length(dpdy(p)));
    let bank = reach.y - abs(p.y - reach.x);
    let time = globals.time;
    let race = p - vec2(time*reach.w, 0.);
    let curl = swell(race*vec2(.23, .47)).x;
    let wind = vec2(race.x + .33*race.y, race.y - .24*race.x);
    let chop = swell(wind*vec2(.9,2.3) + vec2(0.,time*.35) + curl);
    let cap = swell((p-vec2(time*.21,time*.07))*vec2(3.4,8.7) + chop.x*.34);
    let ripple = swell((wind+vec2(time*.12,time*.03))*vec2(8.4,21.) - cap.x*.27);
    // Remove unresolved scales before they can turn into shimmer in the overview.
    let fine = 1.0 - smoothstep(.016,.105,footprint);
    let medium = 1.0 - smoothstep(.083,.29,footprint);
    let slope = chop.yz*vec2(.047, .095) + cap.yz*vec2(.053,.104)*medium
              + ripple.yz*vec2(.05,.075)*fine;
    surface.N = normalize(vec3(slope.x,1.,slope.y));
    let grazing = pow(1.0 - saturate(dot(surface.N, surface.V)), 3.);
    let shallows = 1.0 - smoothstep(.1, 3.8, bank + .72*curl);
    let wave = (.74 + .38*curl + .18*chop.x + .16*cap.x*medium);
    let shade = smoothstep(4.7, 8.1, abs(abs(p.x)-reach.z));
    let channel = mix(surface.material.base_color.rgb, vec3(.037,.121,.096), shallows);
    let crest = smoothstep(.63,.96,cap.x*medium + .19*chop.x);
    let edge = 1. - smoothstep(.02,.32,bank + .22*chop.x);
    let glints = .022*crest + edge*(.14 + .18*curl);
    let deep = mix(channel*wave, vec3(.085,.17,.22), grazing);
    surface.material.base_color = vec4((deep+glints)*(.59+.41*shade),1.);
    surface.material.perceptual_roughness = .113 + .043*curl + edge*.24;
    return deferred_output(in, surface);
}
