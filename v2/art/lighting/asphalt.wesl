// The same low points darken on both sides of the curb when the rain
// comes in. The source textures store the fully wet state in a 22 m tile.
import bevy_pbr::render::{pbr_fragment::pbr_input_from_standard_material, pbr_types::PbrInput};
@if(PREPASS_PIPELINE)
import bevy_pbr::{deferred::functions::deferred_output, prepass::io::{VertexOutput, FragmentOutput}};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_functions::main_pass_post_lighting_processing,
    };
@if(!PREPASS_PIPELINE)
import kilowatt_tycoon::forward::shade;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> film: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    let a = fract(p.xyx * vec3<f32>(.13787, .16323, .17945));
    let b = a + dot(a, a.yzx + 17.17);
    return fract((b.x + b.z) * b.y);
}

fn noise(uv: vec2<f32>) -> f32 {
    let p = floor(uv);
    let f = fract(uv);
    let t = f*f*(3.-2.*f);
    return mix(
        mix(hash(p),hash(p+vec2(1.,0.)),t.x),
        mix(hash(p+vec2(0.,1.)),hash(p+vec2(1.,1.)),t.x),t.y
    );
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let pbr = pave(in, front);
    @if(PREPASS_PIPELINE) {
        return deferred_output(in, pbr);
    }
    @else {
        var out: FragmentOutput;
        out.color = main_pass_post_lighting_processing(pbr, shade(pbr));
        return out;
    }
}

fn pave(in: VertexOutput, front: bool) -> PbrInput {
    var pbr = pbr_input_from_standard_material(in, front);
    let xz = in.world_position.xz;
    let footprint = max(length(dpdx(xz)),length(dpdy(xz)));
    let rough = pbr.material.perceptual_roughness;
    // Invert the .52 - .37 * wet term from the material bake. This restores
    // the brighter, rougher dry aggregate without adding three more maps.
    let hollow = saturate((.525 - rough) / .38);
    let strata = noise(xz*.133 + vec2(16.3,53.7));
    let wear = noise(xz*.647);
    let wet = film.x * (.72 + .41*strata);
    let grain = (hash(floor(xz*94.))-0.5) * (1. - smoothstep(.006,.039,footprint));
    // Beyond the kerb, the same rain soaks into the soil. The two extra
    // dimensions are the extents of this site, independent of tile counts.
    if film.z >= 4. {
        let grade = noise(xz*.0508 + vec2(-31.,12.));
        let field = (.42*grade+.34*strata+.24*wear) - .5;
        let lee = .5*noise(xz*2.9) + .5*noise(xz*10.7);
        var ground = pbr.material.base_color.rgb;
        if film.z == 4. {
            // A pair of fading service tracks curves around the edge of
            // the reserve. Use a signed distance to keep both ruts parallel
            // through each bend. The pressed ballast catches less sunlight.
            let edge = vec2(abs(xz.x), xz.y) - vec2(film.y-7.7,film.w-6.92);
            let corner = edge + vec2(10.72);
            let trail = length(max(corner,vec2(0.))) + min(max(corner.x,corner.y),0.) - 10.72;
            let drift = .7*(grade-.5) + .34*(strata-.5) + .17*(wear-.5) + .03*grain;
            let d = trail + drift;
            let track = abs(abs(d)-.934);
            let wheel = 1.-smoothstep(.10,.37+footprint*.36,track);
            let seam = 1.-smoothstep(.022,.11+footprint*.36,abs(track-.122));
            let shoulder = 1.-smoothstep(1.3,2.95,abs(d));
            let crushed = (.31*wheel+.115*seam+.13*shoulder) * (.4+.65*lee+.24*wear);
            let drag = sin(xz.x*2.73+drift*2.4) * .046 + sin(xz.x*12.04+drift*3.1)*.018;
            let mineral = field * vec3(1.03,.96,.72) + .056*(lee-.5) + .21*grain;
            ground *= vec3(.93,.95,.96) + mineral + drag - crushed;
            pbr.material.perceptual_roughness = .915 - .29*crushed - .125*wet;
        } else {
            // Broad mowing passes with drier grass along the street edge.
            let crown = sin(1.621*xz.x+.115*strata);
            let cut = .043*smoothstep(-.21,.21,crown);
            let border = min(film.y-abs(xz.x),film.w-abs(xz.y));
            let straw = (1.-smoothstep(.04,1.24,border+.62*(wear-.5))) *
                smoothstep(.0,.86,lee) + .18*smoothstep(.03,.23,field);
            ground *= vec3(.97) + field*vec3(.90,.69,.54) + cut + .11*grain;
            ground += vec3(.073,.013,-.005)*straw;
        }
        pbr.material.base_color = vec4(max(ground,vec3(.001))*(1.-.25*wet),1.);
        return pbr;
    }
    let restore = 1. + hollow * (1.-wet) * (0.82 + .24*hollow);
    let variation = .902 + .14*strata + .068*wear + .19*grain;
    let dust = film.y * (1.-wet) * (.64 + .57*wear);
    let tone = pbr.material.base_color.rgb * (vec3(1.) + dust*vec3(.84,.49,.08));
    pbr.material.base_color = vec4(tone * restore * variation,1.);
    let dry = .715 + .075*wear + .053*strata - .062*hollow;
    pbr.material.perceptual_roughness = mix(dry, max(.135,1.075*rough),saturate(wet));
    @if(VERTEX_UVS_B) {
        // Only the charging stalls supply this second, metric projection. Local
        // +y faces the cabinet even when the row is approached from the north.
        let p = in.uv_b;
        let span = abs(p.x);
        let fleet = film.z == 2.;
        let alley = film.z == 3.;
        let abrasion = noise(3.76*xz);
        let salt = noise(19.3*xz);
        let ragged = (.55*salt + .45*abrasion - .5) * .075;
        let aa = clamp(footprint,.002,.085);

        // Two sweeps of the steering wheel and a strip of rubber laid down on
        // the straight. On the scooter apron the centre track gets most use.
        let swerve = (.074 + .185*wear) * pow(saturate(-p.y * .47),2.);
        let tread = abs(span - select(.731,1.013,fleet) + swerve + .034*ragged);
        let cycle = 1. - smoothstep(.065,.283,abs(p.x + .16*strata - .092));
        var tyres = .57 * (1.-smoothstep(.06,.225,tread)) + .43 * (1.-smoothstep(.08,.465,tread));
        tyres = select(tyres, max(.49*tyres,.96*cycle),alley);
        tyres *= smoothstep(.09,.58,film.w - p.y) * (.41 + .45*abrasion + .22*salt);
        let polishing = tyres * (.24 + .76*smoothstep(-2.65,-.07,p.y));

        // Scuffed mineral seal coat, with a stronger line under the bumper.
        // Different aggregate stays visible through the film in each district.
        var pigment = vec3(.30,1.19,.99);
        if film.z == 1. { pigment = vec3(.25,1.32,1.13); }
        if fleet { pigment = vec3(1.65,1.07,.40); }
        if alley { pigment = vec3(.20,1.41,1.42); }
        let bar = smoothstep(-aa,aa, p.y - 1.004 + ragged) * .43;
        let edge = smoothstep(1.486-aa,1.486+aa,span + ragged)
            * smoothstep(-aa,aa, p.y - .141 + ragged);
        let shield = 1.-smoothstep(.961-aa,.961+aa,length(p*vec2(1.084,1.)+vec2(0.,.351)) + ragged);
        let coat = saturate(max(max(bar,edge),shield*.80) + select(.074,.02,fleet));
        let wear_through = (.23 + .24*polishing + .09*wear)
            * smoothstep(.37,.83, .45*salt + .55*abrasion + .67*grain);
        let paint = coat * (1.-wear_through);
        // Deposit in the joint and soft contact falloff under the sloping stop.
        let gap = length(max(vec2(span-1.144,abs(p.y-film.w)-.117),vec2(0.)));
        let contact = .36*exp(-gap*24.) + .27*exp(-gap*7.8);
        let tint = mix(vec3(1.),pigment,paint);
        let grime = 1. - contact - .26*polishing - .08*tyres;
        let bed = pbr.material.base_color.rgb * tint * grime;
        pbr.material.base_color = vec4(bed,1.);
        let polish = .092*polishing + .068*paint;
        pbr.material.perceptual_roughness = max(.128,pbr.material.perceptual_roughness - polish*(1.-wet));
    }
    return pbr;
}
