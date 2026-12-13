//! The land beyond the last street. The first strips overlap the square
//! district from below, then transition into three irregular rings of
//! foothills. Adjacent strips and the wraparound share vertices and normals.
use super::{SiteArchetype, water};
use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

// Divisible by eight so all four corners of the street mesh are sampled.
const SLICES: usize = 640;

pub(super) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: SiteArchetype,
    w: f32,
    d: f32,
) {
    parent.spawn((
        Name::new("Distant terrain"),
        Mesh3d(meshes.add(landscape(kind, w, d))),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 1.,
            reflectance: 0.07,
            ..default()
        })),
        NotShadowCaster,
        NotShadowReceiver,
        Pickable::IGNORE,
    ));
}

// Periodic value noise in turns. Each octave meets its other end at north.
fn noise(u: f32, count: i32, seed: u32) -> f32 {
    let sample = |i: i32| {
        let mut a = (i.rem_euclid(count) as u32).wrapping_add(seed.wrapping_mul(0x9e3779b9));
        a = (a ^ (a >> 16)).wrapping_mul(0x7feb352d);
        a = (a ^ (a >> 15)).wrapping_mul(0x846ca68b);
        (a ^ (a >> 16)) as f32 / u32::MAX as f32
    };
    let p = u * count as f32;
    let i = p.floor() as i32;
    let t = p - i as f32;
    let a = sample(i);
    a + (sample(i + 1) - a) * (t * t * (3. - 2. * t))
}

fn linear(rgb: u32) -> Vec3 {
    let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
    vec3(c.red, c.green, c.blue)
}

fn landscape(kind: SiteArchetype, w: f32, d: f32) -> Mesh {
    // Atmospheric perspective past the normal fog distance. Use ordinary
    // lit colours so a storm still softens the hills, and night darkens them.
    let (heights, colors) = match kind {
        SiteArchetype::Frostpeak => ([28., 46., 68.], [0x808fa7, 0x9faec4, 0xceddec]),
        SiteArchetype::Dirtworks => ([14., 21., 30.], [0x785742, 0x726452, 0x756f66]),
        SiteArchetype::Marina => ([5., 10., 19.], [0x193936, 0x294444, 0x45606a]),
        SiteArchetype::ParkingLot | SiteArchetype::Curbside => {
            ([7., 19., 35.], [0x354037, 0x3d4e4c, 0x4a5962])
        }
        SiteArchetype::GasStation => ([11., 28., 53.], [0x1f3431, 0x2a4148, 0x3e5161]),
        SiteArchetype::FleetDepot => ([9., 26., 49.], [0x5f4938, 0x644f43, 0x72615c]),
        // Let the towers define the city's profile on the delta.
        SiteArchetype::ScooterHub => ([0.; 3], [0x656868; 3]),
    };
    let [near, middle, far] = colors.map(linear);
    let asphalt = linear(0x5e5954);
    let shoulder = linear(if kind == SiteArchetype::FleetDepot {
        0xaf8058
    } else {
        0x687344
    });
    let river = linear(0x2a5960);
    let desert = kind == SiteArchetype::FleetDepot;
    let flat = kind == SiteArchetype::ScooterHub;
    let slices = if flat { SLICES / 4 } else { SLICES };
    let vertices = slices * if flat { 4 } else { 31 };
    let mut positions = Vec::with_capacity(vertices);
    let mut tints = Vec::with_capacity(vertices);
    let edge = water::LIMIT;
    let forest = kind == SiteArchetype::GasStation;
    // The lowest photo orbit can place the camera ~200 m beyond the
    // selection on the larger maps. Start the steeper slopes beyond it.
    let toe = 276_f32.max(w.hypot(d) + 203.);
    for slice in 0..slices {
        let u = slice as f32 / slices as f32;
        let (dx, dz) = (u * std::f32::consts::TAU).sin_cos();
        let mut vertex = |radius: f32, height: f32, color: Vec3| {
            positions.push([dx * radius, height, dz * radius]);
            tints.push(color.extend(1.).to_array());
        };
        let perimeter = edge / dx.abs().max(dz.abs());
        let stream = if kind == SiteArchetype::Marina {
            ((-dz * perimeter - 8.) / 6.).clamp(0., 1.)
        } else if forest {
            let dist = (dz * perimeter + d + 8. + water::WIDTH * 0.5).abs();
            ((water::WIDTH * 0.5 + 8. - dist) / 6.).clamp(0., 1.)
        } else {
            0.
        };
        // Vary the edge of the asphalt behind the last buildings. At
        // Mill River keep the full channel below the water, including
        // the two cut ends. The riverbanks taper into the first valley.
        let verge = perimeter
            - 15. * noise(u, 43, 43)
            - if forest {
                39. * (1. - stream) * noise(u, 17, 45)
            } else {
                0.
            };
        // Let the hills overlap the planted parcels and gravel shoulders.
        // Keep the open water below the surface and the quarry rim intact.
        let land = if kind == SiteArchetype::Dirtworks {
            0.
        } else {
            1. - stream
        };
        let ground = asphalt
            .lerp(shoulder * (0.68 + noise(u, 127, 55) * 0.35), land)
            .lerp(river, stream);
        let relief = if flat {
            0.
        } else {
            land * noise(u, 67, 48) * 1.9
        };
        vertex(verge - 5., -1.9, ground);
        vertex(
            verge,
            -0.28 + 0.54 * land + (water::LEVEL - 0.12) * stream,
            ground,
        );
        vertex(
            perimeter + 1.,
            0.33 - 1.54 * stream + relief,
            ground.lerp(near, 0.55 * land),
        );
        if flat {
            vertex(555., 0.2, near);
            continue;
        }
        // Broken tree lines at the edge of the valley and low, sandy
        // fans below the mountains. Colour varies along and across each
        // crown, not in a single broad wash across the entire ridge.
        let mut low = 0.;
        let mut base = near;
        for step in 1..=4 {
            let mass = noise(u, 29, 65 + step);
            let grain = noise(u, 391, 95 + step);
            let patch = noise(u, 107, 107 + step);
            let f = step as f32 * 0.25;
            let r = (perimeter + 1.) * (1. - f) + toe * f;
            let cover = if forest { 1. } else { 0.58 };
            let lift = 0.61 * mass + 0.39 * grain;
            low = 0.41 + 4.44 * cover * lift - (1. - f) * 1.42 * stream;
            base = near.lerp(river, stream * (1. - f));
            vertex(r, low, base * (0.52 + patch * 0.45 + grain * 0.38));
        }
        let mut start = toe;
        for (index, (height, color)) in heights.into_iter().zip([near, middle, far]).enumerate() {
            let seed = 131 + 24 * index as u32;
            let crest = [302., 389., 495.][index] + (noise(u, 14, seed) - 0.5) * 32.;
            let end = [341., 439., 561.][index] + (noise(u, 9, seed + 1) - 0.5) * 18.;
            let saddle = [2.4, 7.1, -6.][index];
            // Pull two rows right up against the ridge so highlights stop
            // at a broken crest rather than rolling over a broad cylinder.
            // Warp the channels by different amounts along their descent.
            let warp = noise(u, 8, seed + 2) - 0.5;
            for (step, slope) in [-0.81_f32, -0.56, -0.32, -0.15, -0.017, 0., 0.19, 1.]
                .into_iter()
                .enumerate()
            {
                let radius = if slope < 0. {
                    crest + slope * (crest - start)
                } else {
                    crest + slope * (end - crest)
                };
                let a = u + slope * 0.046 * warp;
                let broad = noise(a, 7, seed + 3);
                let mass = noise(a, 19, seed + 4);
                let fault = noise(a, 49, seed + 5);
                let fold = noise(a, 102, seed + 6);
                let fine = noise(a, 205, seed + 7);
                let grain = noise(a, 473, seed + 8);
                let edge = noise(a, 341, seed + 9);
                let relief = if desert {
                    // Sharp watersheds between steep, branching gullies.
                    let ridge = |t: f32| 1. - (2. * t - 1.).abs();
                    0.035
                        + 0.265 * broad
                        + 0.205 * mass
                        + 0.215 * ridge(fault)
                        + 0.156 * ridge(fold)
                        + 0.098 * fine
                        + 0.055 * grain
                        + 0.052 * edge
                } else {
                    // Soft continental undulations, with smaller tree-sized
                    // projections retained along the crest and shoulders.
                    0.21 + 0.36 * broad
                        + 0.22 * mass
                        + 0.096 * fault
                        + 0.053 * fold
                        + 0.039 * fine
                        + 0.045 * grain
                        + 0.02 * edge
                };
                let t = 1. - slope.abs();
                let bottom = if slope <= 0. { low } else { saddle };
                let y = bottom + t * (height * relief - bottom);
                let tint = base.lerp(color, ((step + 1) as f32 * 0.37).min(1.));
                let speckle = noise(u, 281, seed + 10 + step as u32);
                // Keep mineral streaks continuous down the faces of the
                // gullies. Airborne dust softens the far range.
                let exposure = if desert {
                    let shadow = (2. * fault - 1.).abs();
                    0.55 + 0.41 * fold + 0.34 * grain + 0.25 * speckle - 0.19 * shadow
                } else {
                    0.49 + 0.43 * fold + 0.28 * grain + 0.26 * speckle
                };
                vertex(radius, y, tint * exposure);
            }
            start = end;
            low = saddle;
            base = color;
        }
    }

    let stride = positions.len() / slices;
    let mut indices = Vec::with_capacity(6 * slices * (stride - 1));
    for i in 0..slices {
        for j in 0..stride - 1 {
            let a = (i * stride + j) as u16;
            let b = (((i + 1) % slices) * stride + j) as u16;
            indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, tints)
    .with_inserted_indices(Indices::U16(indices));
    mesh.compute_smooth_normals();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn district_edges_are_skirted_and_all_slopes_face_up() {
        use SiteArchetype::*;
        for (kind, w, d) in [
            (ParkingLot, 32., 26.),
            (GasStation, 32., 26.),
            (FleetDepot, 60., 42.),
            (ScooterHub, 60., 42.),
        ] {
            let mesh = landscape(kind, w, d);
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let normals = mesh
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .unwrap()
                .as_float3()
                .unwrap();
            let stride = if kind == ScooterHub { 4 } else { 31 };
            for column in points.chunks_exact(stride) {
                let edge = |p: [f32; 3]| p[0].abs().max(p[2].abs());
                assert!(edge(column[0]) < water::LIMIT && column[0][1] < water::LEVEL);
                assert!(edge(column[2]) > water::LIMIT);
                if kind == GasStation && (-d - 8. - water::WIDTH..=-d - 8.).contains(&column[2][2])
                {
                    assert!(column[2][1] < water::LEVEL);
                }
                for &p in column {
                    assert!(edge(p) < 590. && p[1].is_finite());
                    if kind == ScooterHub {
                        assert!(p[1] < 0.5);
                    } else if Vec3::from_array(p).xz().length() < w.hypot(d) + 200. {
                        assert!(p[1] < 5.);
                    }
                }
            }
            assert_eq!(normals.len(), points.len());
            for &n in normals {
                let normal = Vec3::from_array(n);
                assert!(normal.is_normalized() && normal.y > 0.);
            }
            let indices = mesh.indices().unwrap();
            assert_eq!(indices.len(), 6 * (points.len() / stride) * (stride - 1));
            assert!(indices.len() < 120_000);
        }
    }
}
