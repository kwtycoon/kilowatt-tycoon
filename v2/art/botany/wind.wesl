// All parts of a street tree share one bending field in world space,
// including the shadow pass. Only leaf tips receive high frequency motion.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, decompress_vertex, VertexOutput};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{forward_io::{Vertex, decompress_vertex, VertexOutput}, mesh_view_bindings::globals};

// Bevy binds Globals at 1 for shadow and deferred passes and at 11
// in the forward view group.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: bevy_render::globals::Globals;

struct Conditions {
    // leaf flag, breeze strength, rain amount, spare
    climate: vec4<f32>,
    sun: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> air: Conditions;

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
fn vertex(input: Vertex) -> VertexOutput {
    let id = input.instance_index;
    let v = decompress_vertex(input, id);
    let model=mesh_functions::get_world_from_local(id);
    var out: VertexOutput;
    var tex=vec2(0.);
    @if(VERTEX_UVS_A) {
        tex=v.uv;
        out.uv=tex;
    }
    let p=model*vec4(v.position,1.);
    let bend=sway(p,tex,globals.time);
    out.world_position=p+vec4(bend,0.);
    out.position=position_world_to_clip(out.world_position.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth=out.position.z;
        out.position.z=min(out.position.z,1.);
    }
    @if(VERTEX_NORMALS) {
        let normal=mesh_functions::mesh_normal_local_to_world(v.normal,id);
        out.world_normal=normalize(normal+bend.yzx*air.climate.x*0.74);
    @if(VERTEX_TANGENTS) {
            out.world_tangent=mesh_functions::mesh_tangent_local_to_world(model,v.tangent,id);
    }
    }
    @if(VERTEX_COLORS) {
        out.color=v.color;
    }
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
        out.instance_index=id;
    }
    @if(VISIBILITY_RANGE_DITHER) {
        out.visibility_range_dither=mesh_functions::get_visibility_range_dither_level(id,model[3]);
    }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
            let prev=mesh_functions::get_previous_world_from_local(id)*vec4(v.position,1.);
            out.previous_world_position=prev+vec4(sway(prev,tex,globals.time-globals.delta_time),0.);
    }
    return out;
}
