// A mallard's crown can look nearly black from one direction and green
// from another. Shift the short wavelengths along the vane, using both
// the geometry of each tract and the individual barbs in the normal map.
// No separate lighting pass. Portraits and the station use the same inputs.
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(PREPASS_PIPELINE)
import bevy_pbr::{deferred::functions::deferred_output, prepass::io::{VertexOutput, FragmentOutput}};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_functions::main_pass_post_lighting_processing,
    };
@if(!PREPASS_PIPELINE)
import kilowatt_tycoon::forward::shade;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> response: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    @if(VISIBILITY_RANGE_DITHER) {
        visibility_range_dither(in.position, in.visibility_range_dither);
    }
    var pbr = pbr_input_from_standard_material(in, front);
    if response.w > 0.0 {
        let normal = normalize(mix(pbr.world_normal, pbr.N, 0.68));
        let viewing = abs(dot(normal, pbr.V));
        // The tangent frame runs across the shaft. The perpendicular follows
        // the barbs towards the rounded end, including on the back of the neck.
        var angle = viewing;
        @if(VERTEX_TANGENTS) {
            let lay = cross(pbr.world_normal, in.world_tangent.xyz) * in.world_tangent.w;
            angle = clamp(viewing + 0.19 * dot(lay, pbr.V), 0.0, 1.0);
        }
        let green = smoothstep(0.22, 0.81, angle);
        let blue = vec3(0.72, 0.75, 1.21);
        // Tract colours overlap freely and share the same structural shift.
        // Keep neighbouring crowns and side vanes close in luminance, even
        // when the camera light falls directly along a bright green shaft.
        let crown = 1.0 - smoothstep(0.83, 0.90, response.w);
        let colour = mix(vec3(.84, 1.08, .96), response.rgb, .25);
        let hue = mix(blue, colour, green);
        let sheen = smoothstep(0.14, 0.63, angle) * (1.0-smoothstep(0.84, 1.0, angle));
        let layer = hue * (0.86 + 0.34 * sheen);
        let pigment = pbr.material.base_color;
        let tract = mix(vec3(0.96, 0.97, 1.05),vec3(1.10, 1.27, 0.92),crown);
        pbr.material.base_color = vec4(pigment.rgb * tract * mix(vec3(1.0), layer, response.w), pigment.a);
        pbr.material.reflectance *= mix(vec3(0.79), hue, 0.49 * sheen);
    }
    @if(PREPASS_PIPELINE) {
        return deferred_output(in, pbr);
    }
    @else {
        var out: FragmentOutput;
        out.color = main_pass_post_lighting_processing(pbr, shade(pbr));
        return out;
    }
}
