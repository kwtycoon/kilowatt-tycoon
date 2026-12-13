// Store masked foliage in the same G-buffer and shadow map as the street.
// The forward path applies the identical surface response on WebGL.
import bevy_pbr::render::{pbr_fragment::pbr_input_from_standard_material, pbr_functions::alpha_discard};
@if(PREPASS_PIPELINE)
import bevy_pbr::{deferred::functions::deferred_output, prepass::io::{VertexOutput, FragmentOutput}};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_functions::main_pass_post_lighting_processing,
    };
@if(!PREPASS_PIPELINE)
import kilowatt_tycoon::forward::shade;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Conditions {
    climate: vec4<f32>,
    sun: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> air: Conditions;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    @if(VISIBILITY_RANGE_DITHER) {
        visibility_range_dither(in.position, in.visibility_range_dither);
    }
    var pbr = pbr_input_from_standard_material(in,front);
    let pigment = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let rain = air.climate.z;
    var colour = pigment.rgb;
    if air.climate.x > 0.5 {
        // Reduce the hard change at the back of a folded twig. The leaf
        // normal map still breaks up the light within each individual blade.
        let up = vec3(0.,1.,0.);
        let outward = normalize(in.world_normal);
        let oriented = select(-pbr.N,pbr.N,dot(pbr.N,outward)>0.);
        let n = normalize(0.70*oriented + 0.30*outward + 0.17*up);
        pbr.N = normalize(n+up*(0.11-0.20*min(n.y,0.)));
        pbr.world_normal = n;
        let back = pow(saturate(-dot(air.sun.xyz,pbr.V)),2.8);
        let transmit = saturate(0.44-0.52*dot(n,air.sun.xyz));
        let thin = smoothstep(0.035,0.45,max(colour.r,colour.g));
        // A small diffuse transmission term through the uppermost sprays.
        // Use the actual sun rather than making night foliage self-luminous.
        let through = (0.042+0.115*back+0.114*transmit)*air.sun.w*(0.5+0.5*thin);
        pbr.material.emissive = vec4(colour*vec3(1.04,1.,0.72)*through,0.);
        let energy=dot(colour,vec3(0.32,0.57,0.11));
        colour = mix(colour,vec3(energy),0.052)*(0.90-0.116*rain);
        pbr.material.reflectance=vec3(0.19+0.15*rain);
        pbr.material.perceptual_roughness=0.88-0.24*rain;
    } else {
        colour = min(colour,vec3(0.81))*(1.-0.29*rain);
        pbr.material.perceptual_roughness=0.93-0.21*rain;
    }
    pbr.material.base_color=vec4(colour,pigment.a);
    @if(PREPASS_PIPELINE) {
        return deferred_output(in,pbr);
    }
    @else {
        var out: FragmentOutput;
        out.color=main_pass_post_lighting_processing(pbr,shade(pbr));
        return out;
    }
}
