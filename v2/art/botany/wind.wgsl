// All parts of a street tree share one bending field in world space,
// including the shadow pass. Only leaf tips receive high frequency motion.
#import bevy_pbr::{mesh_functions, view_transformations::position_world_to_clip}
#ifdef PREPASS_PIPELINE
#import bevy_pbr::prepass_io::{Vertex, VertexOutput}
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> globals: Globals;
#else
#import bevy_pbr::{forward_io::{Vertex, VertexOutput}, mesh_view_bindings::globals}
#endif

struct Conditions {
    // leaf flag, breeze strength, rain amount, spare
    climate: vec4<f32>,
    sun: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> air: Conditions;

fn sway(p: vec4<f32>, uv: vec2<f32>, time: f32) -> vec3<f32> {
    let phase = dot(p.xz,vec2(0.193,0.119));
    let gust = 0.67 + 0.33*sin(time*0.71-phase*0.60);
    let wave = sin(time*1.59-phase+p.y*0.32) + 0.34*sin(time*2.48+phase*1.38);
    let flex = pow(saturate((p.y-0.39)*0.117),1.77);
    let drive = (0.44+0.76*wave)*gust*flex;
    var delta = vec3(0.078*drive, -0.004*abs(drive),0.036*drive);
    if air.climate.x > 0.5 {
        var along = 1.0-fract(uv.y*4.0);
        if uv.x<0.25 && uv.y<0.03125 {
            along=saturate((uv.x*2048.-76.)/416.);
        }
        let tip = smoothstep(0.09,0.97,along);
        let flurry = dot(p.xyz,vec3(2.04,-1.59,3.27));
        let flutter = sin(6.72*time+flurry) + 0.46*sin(11.18*time-flurry*1.079);
        let ripple = sin(3.66*time-phase*2.19+0.61*flurry);
        delta += vec3(0.020*ripple,0.012*flutter,0.014*(flutter-ripple))
            * gust*tip*smoothstep(0.23,2.17,p.y);
    }
    return delta*air.climate.y;
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    let id=v.instance_index;
    let model=mesh_functions::get_world_from_local(id);
    var out: VertexOutput;
    var tex=vec2(0.);
#ifdef VERTEX_UVS_A
    tex=v.uv;
    out.uv=tex;
#endif
    let p=model*vec4(v.position,1.);
    let bend=sway(p,tex,globals.time);
    out.world_position=p+vec4(bend,0.);
    out.position=position_world_to_clip(out.world_position.xyz);
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth=out.position.z;
    out.position.z=min(out.position.z,1.);
#endif
#ifdef VERTEX_NORMALS
    let normal=mesh_functions::mesh_normal_local_to_world(v.normal,id);
    out.world_normal=normalize(normal+bend.yzx*air.climate.x*0.74);
#ifdef VERTEX_TANGENTS
    out.world_tangent=mesh_functions::mesh_tangent_local_to_world(model,v.tangent,id);
#endif
#endif
#ifdef VERTEX_COLORS
    out.color=v.color;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index=id;
#endif
#ifdef VISIBILITY_RANGE_DITHER
    out.visibility_range_dither=mesh_functions::get_visibility_range_dither_level(id,model[3]);
#endif
#ifdef PREPASS_PIPELINE
#ifdef MOTION_VECTOR_PREPASS
    let prev=mesh_functions::get_previous_world_from_local(id)*vec4(v.position,1.);
    out.previous_world_position=prev+vec4(sway(prev,tex,globals.time-globals.delta_time),0.);
#endif
#endif
    return out;
}
