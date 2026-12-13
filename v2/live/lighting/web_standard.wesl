// The station uses the same compact program for stock meshes, ground
// and trees. Read the existing material bindings directly so the WebGL
// linker doesn't have to specialize Bevy's entire PBR fragment library.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    pbr_bindings::{material, base_color_texture, base_color_sampler, emissive_texture, emissive_sampler},
    pbr_types::{STANDARD_MATERIAL_FLAGS_UNLIT_BIT, STANDARD_MATERIAL_FLAGS_EMISSIVE_TEXTURE_BIT, STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK, STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS},
    mesh_view_bindings::{lights, view},
};

import kilowatt_tycoon::forward::lamp_light;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var color = material.base_color;
    @if(VERTEX_COLORS) {
        color *= in.color;
    }
    var uv = vec2(0.);
    @if(VERTEX_UVS_A) {
        uv = (material.uv_transform * vec3(in.uv, 1.)).xy;
        color *= textureSample(base_color_texture, base_color_sampler, uv);
    }
    @if(VERTEX_UVS_B) {
        // The second set of coordinates on a stall is in metres from its centre.
        let p = in.uv_b;
        let badge = 1. - smoothstep(.92, .99, length(p * vec2(1.084, 1.) + vec2(0., .351)));
        let stripe = smoothstep(.97, 1.03, p.y);
        color = vec4(color.rgb * mix(vec3(1.), vec3(.30,1.19,.99), max(.8*badge, stripe)), color.a);
    }
    let flags = material.flags;
    if (flags & STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS) == STANDARD_MATERIAL_FLAGS_ALPHA_MODE_MASK && color.a < material.alpha_cutoff {
        discard;
    }
    if (flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u {
        return color;
    }
    var direction = normalize(vec3(-.45, .78, .54));
    var key = vec3(.42, .39, .35);
    var fill = vec3(.56, .62, .74);
    if lights.n_directional_lights > 0u {
        direction = lights.directional_lights[0].direction_to_light;
        key = lights.directional_lights[0].color.rgb * (view.exposure * .31831);
        fill = mix(vec3(.17, .21, .32), vec3(.48, .55, .66), saturate(key.r * .75));
    }
    let n = normalize(select(-in.world_normal, in.world_normal, front));
    let eye = normalize(view.world_position - in.world_position.xyz);
    let gloss = 1. - saturate(material.perceptual_roughness);
    let spec = pow(saturate(dot(n, normalize(direction + eye))), 6. + 100.*gloss*gloss);
    let sky = fill * (.68 + .32*n.y);
    let lamps = lamp_light(in.world_position, n, in.position.xy, view.clip_from_view[3].w == 1.);
    let body = color.rgb * (sky + lamps + max(dot(n, direction), 0.) * key) * (1. - .42*material.metallic);
    let reflectance = mix(.08 * material.reflectance, color.rgb, material.metallic);
    let highlight = reflectance * (key * spec * (.42 + gloss * 2.2) + sky * gloss);
    var emission = material.emissive.rgb * mix(1., view.exposure, material.emissive.a);
    @if(VERTEX_UVS_A) {
        // The LCD backlight is modulated by the page, including its dark pixels.
        // Applying the tint alone blows out the whole panel and card reader.
        if (flags & STANDARD_MATERIAL_FLAGS_EMISSIVE_TEXTURE_BIT) != 0u {
            emission *= textureSample(emissive_texture, emissive_sampler, uv).rgb;
        }
    }
    let lit = body + highlight + emission;
    return vec4(lit * 1.35 / (1. + .52 * lit), color.a);
}
