@if(!NO_ARRAY_TEXTURES_SUPPORT)
import bevy_pbr::render::pbr_functions::apply_pbr_lighting;
import bevy_pbr::render::pbr_types::PbrInput;

// Share local lamp lighting between the compact station program and
// the custom water shaders. Native keeps the complete lighting path.
@if(NO_ARRAY_TEXTURES_SUPPORT)
import bevy_pbr::render::{
        mesh_view_bindings::{view, lights, clustered_lights},
        mesh_view_types::POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE,
        clustered_forward as clusters,
    };

// Keep the actual lamp positions, cones, weather and night schedule.
// Local lights contribute diffuse light without per-light shadows or BRDFs.
@if(NO_ARRAY_TEXTURES_SUPPORT)
fn lamp_light(position: vec4<f32>, normal: vec3<f32>, pixel: vec2<f32>, ortho: bool) -> vec3<f32> {
        let depth = (view.view_from_world * position).z;
        let index = clusters::view_fragment_cluster_index(pixel, depth, ortho);
        let range = clusters::unpack_clusterable_object_index_ranges(index);
        var light = vec3(0.);
        for (var i = range.first_point_light_index_offset; i < range.first_rect_light_index_offset; i++) {
            let lamp = &clustered_lights.data[clusters::get_clusterable_object_id(i)];
            let delta = (*lamp).position_radius.xyz - position.xyz;
            let d2 = max(dot(delta, delta), 0.01);
            let dir = delta * inverseSqrt(d2);
            let color = (*lamp).color_inverse_square_range;
            let f = d2 * color.a;
            var fade = saturate(1. - f*f);
            if i >= range.first_spot_light_index_offset {
                let cone = (*lamp).light_custom_data;
                let y = sqrt(max(0., 1. - dot(cone.xy, cone.xy)));
                let down = ((*lamp).flags & POINT_LIGHT_FLAGS_SPOT_LIGHT_Y_NEGATIVE) != 0u;
                let axis = vec3(cone.x, select(y, -y, down), cone.y);
                fade *= saturate(dot(-dir, axis) * cone.z + cone.w);
            }
            light += color.rgb * (fade * fade * saturate(dot(normal, dir)) / d2);
        }
        return light * (view.exposure * 0.31831);
    }

@if(NO_ARRAY_TEXTURES_SUPPORT)
fn shade(p: PbrInput) -> vec4<f32> {
        let base = p.material.base_color;
        let n = p.N;
        let gloss = 1.0 - saturate(p.material.perceptual_roughness);
        let metal = p.material.metallic;
        // The offscreen portrait and workbench cameras have their own layers.
        // A broad key and cool fill keep the parts readable from either side.
        var direction = normalize(vec3(-0.45, 0.78, 0.54));
        var key = vec3(.42, .39, .35);
        var fill = vec3(0.56, 0.62, 0.74);
        if lights.n_directional_lights > 0u {
            direction = lights.directional_lights[0].direction_to_light;
            let sunlight = lights.directional_lights[0].color.rgb * view.exposure;
            let day = saturate(sunlight.r * 0.24);
            fill = mix(vec3(.135, .17, .26), vec3(.48, .55, .66), day);
            key = sunlight * 0.31831;
        }
        let diffuse = max(dot(n, direction), 0.0);
        let halfway = normalize(direction + p.V);
        let spec = pow(saturate(dot(n, halfway)), 6.0 + 100.0 * gloss * gloss);
        let fresnel = pow(1.0 - saturate(dot(n, p.V)), 4.0);
        let reflectance = mix(0.08 * p.material.reflectance, base.rgb, metal);
        let sky = fill * (0.68 + 0.32 * n.y);
        let body = base.rgb * (sky + diffuse * key + lamp_light(p.world_position, p.N, p.frag_coord.xy, p.is_orthographic)) * (1.0 - 0.42 * metal);
        let highlight = reflectance * (key * spec * (0.42 + gloss * 2.2) + sky * gloss);
        let emission = p.material.emissive.rgb * mix(1., view.exposure, p.material.emissive.a);
        return vec4((body + highlight) * p.diffuse_occlusion + fresnel * gloss * sky * 0.36 + emission, base.a);
    }

@if(!NO_ARRAY_TEXTURES_SUPPORT)
fn shade(p: PbrInput) -> vec4<f32> {
        return apply_pbr_lighting(p);
    }
