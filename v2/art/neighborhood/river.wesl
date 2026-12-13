// River and lake write the same lighting, depth and reflection buffers as
// the surrounding buildings. All distances are in world metres.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip, pbr_fragment::pbr_input_from_standard_material};
@if(PREPASS_PIPELINE)
import bevy_pbr::{deferred::functions::deferred_output, prepass::io::{Vertex, decompress_vertex, VertexOutput, FragmentOutput}};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
        forward_io::{Vertex, decompress_vertex, VertexOutput, FragmentOutput},
        mesh_view_bindings::globals,
        pbr_functions::main_pass_post_lighting_processing,
    };
@if(!PREPASS_PIPELINE)
import kilowatt_tycoon::forward::shade;

// Bevy binds Globals at 1 for shadow and deferred passes and at 11
// in the forward view group.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: bevy_render::globals::Globals;

struct Conditions {
    reach: vec4<f32>,
    air: vec4<f32>,
    sun: vec4<f32>,
    kx: vec4<f32>,
    kz: vec4<f32>,
    rate: vec4<f32>,
    height: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: Conditions;

// Height and exact horizontal derivatives of the same four travelling
// waves that carry the wake in terrain::water::level. Reduce amplitude
// in the lee of the breakwater. The derivative of the envelope matters
// near the narrow line where sheltered and open water meet.
fn wave(p: vec2<f32>, t: f32) -> vec3<f32> {
    let u = saturate((-p.y - 20.) / 31.);
    let shelter = 0.6 + 0.4 * u * u * (3. - 2. * u);
    let reach = -0.4 * 6. * u * (1. - u) / 31.;
    let phase = water.kx*p.x + water.kz*p.y - water.rate*t;
    let height = dot(water.height, sin(phase));
    let d = water.height * shelter * cos(phase);
    return vec3(shelter*height, dot(d, water.kx), dot(d, water.kz) + height*reach);
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let id = input.instance_index;
    let v = decompress_vertex(input, id);
    let model = mesh_functions::get_world_from_local(id);
    var out: VertexOutput;
    let lake = water.reach.w == 0.;
    let p = model * vec4(v.position,1.);
    var delta = vec3(0.);
    if lake {
        delta = wave(p.xz,water.air.x);
    }
    out.world_position = p + vec4(0.,delta.x,0.,0.);
    out.position = position_world_to_clip(out.world_position.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z,1.);
    }
    @if(VERTEX_NORMALS) {
        out.world_normal = normalize(vec3(-delta.y,1.,-delta.z));
    @if(VERTEX_TANGENTS) {
            out.world_tangent = mesh_functions::mesh_tangent_local_to_world(model,v.tangent,id);
    }
    }
    @if(VERTEX_UVS_A) {
        out.uv = v.uv;
    }
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
        out.instance_index = id;
    }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
            var prev = mesh_functions::get_previous_world_from_local(id)*vec4(v.position,1.);
            if lake {
                prev.y += wave(prev.xz,water.air.y).x;
            }
            out.previous_world_position = prev;
    }
    return out;
}

// Value and continuous XZ derivatives of a turbulence octave.
fn seed(p: vec2<f32>) -> f32 {
    let a = fract(p.xyx * vec3<f32>(0.13787, 0.16323, 0.17945));
    let b = a + dot(a, a.yzx + 17.17);
    return fract((b.x + b.z) * b.y);
}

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

// Nearest point on a float in plan, including the rounded transition
// around its end, gives a natural direction for the reflected ripples.
fn edge_vector(p: vec2<f32>, center: vec2<f32>, radius: vec2<f32>) -> vec2<f32> {
    let delta = p - center;
    return delta - clamp(delta, -radius, radius);
}

fn shoreline(p: vec2<f32>) -> vec2<f32> {
    // 6 x 1.84 m fingers at 12 m centres plus the yacht club pontoons.
    let finger = 12.*clamp(round((p.x+32.19)/12.), 0., 5.) - 32.19;
    let jetty = edge_vector(p, vec2(finger,-16.07), vec2(.92,4.05));
    let index = clamp(round((abs(p.x)-40.7)/8.8), select(0.,1.,p.x<0.), 5.);
    let pier = (40.7+index*8.8)*select(-1.,1.,p.x>=0.);
    let dock = edge_vector(p,vec2(pier,-18.26),vec2(.724,6.055));
    let near = select(jetty, dock, dot(jetty,jetty)>dot(dock,dock));
    let quay = vec2(0., min(p.y+12.,0.));
    return select(near, quay, dot(near,near)>dot(quay,quay));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var surface = pbr_input_from_standard_material(in, front);
    let p = in.world_position.xz;
    let footprint = max(length(dpdx(p)), length(dpdy(p)));
    let reach = water.reach;
    if reach.w == 0. {
        let time = water.air.x;
        let day = water.sun.w;
        let clouds = water.air.z;
        let rain = water.air.w;
        let sun = water.sun.xyz;
        let shore = shoreline(p);
        let range = length(shore);
        let outward = shore/max(range,.01);
        let depth = max(-p.y - 12.,0.);
        let offshore = smoothstep(3., 42., depth);
        let fetch = (.64 + .36*offshore) * (.74 + .26*smoothstep(.12,2.17,range));
        let fine = 1. - smoothstep(.009,.052,footprint);
        let middle = 1. - smoothstep(.048,.185,footprint);
        let large = 1. - smoothstep(.18,.63,footprint);

        // Long broken crests. Carry the ripples along their wave fronts
        // and refract the shorter crests by the changing long-wave slope.
        let wind = vec2(.57,.8216);
        let across = vec2(wind.y,-wind.x);
        let q = vec2(dot(p,across), dot(p,wind));
        let gust = swell(q*vec2(.142,.32) - vec2(.035,.247)*time);
        let patches = swell(vec2(.089,-.186)*q.y + vec2(.146,.037)*q.x
            + vec2(-.033,.077)*time + vec2(10.94,48.73));
        let gusting = smoothstep(.08,.85,.41*gust.x+.59*patches.x);
        let strength = (.61+.69*gusting)*fetch*(1.+.38*rain);
        let drift = sin(q.x*vec2(.936,2.11) + q.y*vec2(.364,-.85) - time*vec2(1.85,2.34));
        let advect = q + drift*.143 + in.world_normal.xz*1.17 + vec2(patches.x,gust.x)*.63;
        let ridges = swell(advect*vec2(.394,.748)-vec2(.124,.431)*time);
        let drift2 = sin(q.x*1.293 - q.y*1.917 - time*3.246);
        let a = advect.x*vec4(-1.811,4.37,-1.886,13.25)
              + advect.y*vec4(4.56,6.38,10.41,7.937)
              - time*vec4(6.94,8.71,10.18,12.31)
              + vec4(6.29,2.15,-3.416,5.64)*ridges.x
              + vec4(-2.45,6.61,2.8,1.75)*gust.x
              + vec4(.62,-.27,.34,.74)*drift2;
        // Steepen the upwind face of each wave and flatten the lee.
        // The offset between crossing wave trains breaks their crests
        // into short crescents instead of regular rows of parallel lines.
        let arc = sin(a);
        let c = cos(a)*(1.+.47*arc) * vec4(.085*large,.079*large,.076*middle,.044*middle);
        let turn = vec2(dot(c,vec4(-.369,.565,-.178,.858)),dot(c,vec4(.929,.825,.984,.514)));
        let glass = advect + .063*arc.yx + .044*arc.wz;
        let chop = swell(glass*vec2(2.62,5.11) - vec2(-.53,1.85)*time);
        let ripple = swell((p-vec2(.037,.283)*time)*vec2(12.6,17.3) + 1.35*chop.x);
        let wavelets = turn + chop.yz * vec2(.068,.097)*middle
            + ripple.yz * vec2(.047,.066)*fine;
        let capillary = (wavelets.x*across + wavelets.y*wind)*strength;

        // Backwash and the raised meniscus at the concrete and timber.
        // No bright contour around the whole marina. Only patches of the
        // waterline catch the light as the edge crests turn over.
        let eddy = 1.-smoothstep(.05,1.37,range);
        let phase = range*17.4 - time*6.3 + ridges.x*3.2 + chop.x;
        let lift = eddy*.051*cos(phase)*middle + .116*exp(-range*22.);
        let normal = in.world_normal.xz - capillary + lift*outward;
        surface.N = normalize(vec3(normal.x,1.,normal.y));
        let ray = reflect(-surface.V, surface.N);
        let ndv = saturate(dot(surface.N,surface.V));
        let fresnel = .021 + .979*pow(1.-ndv,5.);
        let towards = saturate(dot(ray,sun));
        let daylight = day*(1.-clouds*.91);

        // Suspended green light over the limestone shelf drops out as
        // the water deepens toward the islands. Darken the water beside
        // the floating concrete, including below the overhanging boards.
        let sand = swell(p*vec2(.088,.13)).x;
        let deep = smoothstep(.7,26.,depth + sand*4.1 + gust.x*.66);
        let color = mix(vec3(.009,.057,.059), vec3(.0028,.022,.037), deep);
        let occlusion = 1.-.57*exp(-range*1.93);
        let height = (in.world_position.y + .48)*2.83;
        let lift_small = dot(arc, vec4(.15,.113,.077,.046))*large;
        let crest = height + lift_small*strength;
        let scatter = (.69 + .26*sand + .094*gust.x + .196*ridges.x)*occlusion;
        let water_light = color*scatter*max(.42,.92+crest);
        let froth = eddy*middle*smoothstep(.69,.99,chop.x*.77+gust.x*.25)
            * smoothstep(.53,.946,cos(phase)) * (1. - smoothstep(.01,.34,range));

        // Deferred SSR provides the real hulls and navigation lights. Fill
        // misses with a horizon gradient and the actual sky's solar halo,
        // so oblique angles still work in the WebGL forward pass.
        let sunset = day*(1.-smoothstep(.32,.62,sun.y));
        let warm = mix(vec3(1.,.923,.794),vec3(1.,.462,.183),sunset);
        let altitude = max(0.,ray.y);
        let horizon = exp(-altitude*5.8);
        let vapour = swell(ray.xz/(.17+altitude)*1.813 + .009*time).x;
        let sky = mix(vec3(.025,.103,.219),vec3(.433,.579,.666),horizon)
            + smoothstep(.365,.94,vapour)*vec3(.183,.224,.258);
        let halo = pow(towards,22.)*.224 + pow(towards,185.)*.63;
        let tint = mix(sky, vec3(.106,.142,.175), clouds)
            + warm*(halo*daylight + sunset*horizon*pow(towards,4.)*.195);
        let rim = smoothstep(.018,.25,-dot(normal,surface.V.xz));
        let sky_fill = tint*(.032+fresnel*.81)*(.041+.959*day)*occlusion;
        // The pale underside of a breaking crest transmits more of the
        // skylight. Keep these broken slivers out of the deep troughs.
        let silver = rim*smoothstep(-.112,.353,crest)*(.32+.68*gusting);
        let transmitted = vec3(.067,.142,.157)*silver*daylight*occlusion;
        surface.material.base_color = vec4(water_light*(1.-.48*fresnel) + .105*froth,1.);
        surface.material.emissive = vec4(sky_fill + transmitted,0.);
        surface.material.reflectance = vec3(.365 + .032*offshore);
        surface.material.perceptual_roughness = .115 + .024*gusting + .009*(1.-middle)
            + .009*rain + .096*froth + .011*rim;
    } else {
        // Preserve the bridge shadows and slower river current upstream.
        let time = globals.time;
        let bank = reach.y - abs(p.y - reach.x);
        let race = p - vec2(time*reach.w, 0.);
        let curl = swell(race*vec2(.23, .47)).x;
        let wind = vec2(race.x + .33*race.y, race.y - .24*race.x);
        let chop = swell(wind*vec2(.9,2.3) + vec2(0.,time*.35) + curl);
        let cap = swell((p-vec2(time*.21,time*.07))*vec2(3.4,8.7) + chop.x*.34);
        let ripple = swell((wind+vec2(time*.12,time*.03))*vec2(8.4,21.) - cap.x*.27);
        let fine = 1.0 - smoothstep(.016,.105,footprint);
        let medium = 1.0 - smoothstep(.083,.29,footprint);
        let slope = chop.yz*vec2(.047, .095) + cap.yz*vec2(.053,.104)*medium
                  + ripple.yz*vec2(.05,.075)*fine;
        surface.N = normalize(vec3(slope.x,1.,slope.y));
        let grazing = pow(1.0 - saturate(dot(surface.N, surface.V)), 3.);
        let shallows = 1.0 - smoothstep(.1, 3.8, bank + .72*curl);
        let wave_tint = (.74 + .38*curl + .18*chop.x + .16*cap.x*medium);
        let shade = smoothstep(4.7, 8.1, abs(abs(p.x)-reach.z));
        let river = mix(surface.material.base_color.rgb, vec3(.037,.121,.096), shallows);
        let crest = smoothstep(.63,.96,cap.x*medium + .19*chop.x);
        let edge = 1. - smoothstep(.02,.32,bank + .22*chop.x);
        let glints = .022*crest + edge*(.14 + .18*curl);
        let deep = mix(river*wave_tint, vec3(.085,.17,.22), grazing);
        surface.material.base_color = vec4((deep+glints)*(.59+.41*shade),1.);
        surface.material.perceptual_roughness = .113 + .043*curl + edge*.24;
    }
    @if(PREPASS_PIPELINE) {
        return deferred_output(in, surface);
    }
    @else {
        var out: FragmentOutput;
        out.color = main_pass_post_lighting_processing(surface, shade(surface));
        return out;
    }
}
