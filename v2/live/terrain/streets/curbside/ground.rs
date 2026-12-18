//! The quayside parks are permanent. The courtyards and median gardens
//! follow the build grid so installing equipment clears its exact footprint.
use super::*;
use surface::{Surface, linear};

#[derive(Default)]
pub(in crate::live::terrain) struct Gardens {
    turf: Surface,
    flags: Surface,
}

fn patch(mesh: &mut Surface, lo: Vec2, hi: Vec2, y: f32, color: u32) {
    let p = |x, z| vec3(x, y, z);
    mesh.quad(
        [p(lo.x, lo.y), p(lo.x, hi.y), p(hi.x, hi.y), p(hi.x, lo.y)],
        [linear(color); 4],
    );
}

// Modulate the fine lawn texture in world space. The larger swathes run
// through tile edges, with softer, darker turf along the planting strips.
fn meadow(turf: &mut Surface, lo: Vec2, hi: Vec2, step: f32, shade: impl Fn(Vec2) -> f32) {
    let size = hi - lo;
    let n = (size / step).ceil().as_ivec2();
    let pitch = size / n.as_vec2();
    let point = |i, j| {
        let v = lo + vec2(i as f32, j as f32) * pitch;
        vec3(v.x, LAWN_TOP, v.y)
    };
    let shade_at = |p: Vec3| {
        let broad = (p.x * 0.31 + (p.z * 0.43).sin()).sin() * (p.z * 0.24).cos();
        let grain = (p.x * 1.36 + p.z * 0.79).sin();
        let green =
            vec3(0.55, 0.86, 0.87).lerp(vec3(1.1, 1.04, 0.76), 0.47 + 0.41 * broad + 0.12 * grain);
        green * (1. - 0.46 * shade(p.xz()).clamp(0., 1.))
    };
    for i in 0..n.x {
        for j in 0..n.y {
            let corners = [
                point(i, j),
                point(i, j + 1),
                point(i + 1, j + 1),
                point(i + 1, j),
            ];
            turf.quad(corners, corners.map(shade_at));
        }
    }
}

impl Gardens {
    pub(in crate::live::terrain) fn draw(
        self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: &AssetServer,
    ) {
        for (mesh, name, size) in [(self.turf, "lawn", 5.7), (self.flags, "stone", 3.1)] {
            if !mesh.is_empty() {
                parent.spawn((
                    Mesh3d(meshes.add(mesh.mesh(size))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        perceptual_roughness: 0.96,
                        ..masonry(server, name)
                    })),
                    Pickable::IGNORE,
                ));
            }
        }
    }

    // Staggered granite setts with narrow recessed joints and a dark
    // double border at the transition from paving to planted ground.
    fn square(&mut self, p: Vec2, rng: &mut StdRng) {
        let lo = p - Vec2::splat(2.);
        patch(
            &mut self.flags,
            lo,
            lo + Vec2::splat(4.),
            LAWN_TOP - 0.006,
            0x524e48,
        );
        for row in 0..8 {
            let stagger = (row % 2) as f32 * 0.5;
            for col in 0..=4 {
                let x = col as f32 - stagger;
                if x >= 4. {
                    continue;
                }
                let z = row as f32 * 0.5;
                let stone = [0xa5a79f, 0xa6a19a, 0x969e9e, 0xbbb4a9, 0x9a9589, 0x9ca5a5]
                    [rng.random_range(0..6)];
                patch(
                    &mut self.flags,
                    lo + vec2(x.max(0.) + 0.012, z + 0.012),
                    lo + vec2((x + 1.).min(4.) - 0.012, z + 0.488),
                    LAWN_TOP,
                    stone,
                );
            }
        }
        for s in [-1., 1.] {
            for (off, width, tint) in [(1.82, 0.13, 0x515d60), (1.63, 0.045, 0xd4c8aa)] {
                let a = p + vec2(-2., s * off - width * 0.5);
                patch(
                    &mut self.flags,
                    a,
                    a + vec2(4., width),
                    LAWN_TOP + 0.009,
                    tint,
                );
            }
        }
    }

    pub(in crate::live::terrain) fn tile(
        &mut self,
        b: &mut Block,
        grid: &SiteGrid,
        i: i32,
        j: i32,
        p: Vec3,
    ) {
        let edge = i.min(grid.width - 1 - i);
        let mut rng = StdRng::seed_from_u64((i * 97 + j * 7919) as u64);
        let v = p.xz();
        // The two crosswalks meet public footways. Link the rear entrances
        // of each shop row to the same paved apron at both street ends.
        if j == 0 || j == grid.entry_pos.1 - 1 || (edge == 0 && j % 3 == 1) {
            self.square(v, &mut rng);
            return;
        }
        let (shift, depth) = lawn_span(grid, i, j);
        let middle = v + Vec2::Y * shift;
        let half = vec2(2., depth * 0.5);
        let side = if i < grid.width / 2 { -1. } else { 1. };
        let median = edge >= 11;
        // Short cross paths break up the long green strip between blocks.
        if median && j % 4 == 2 {
            self.square(v, &mut rng);
            return;
        }
        let toward = if median {
            if i % 8 == 3 { 1. } else { -1. }
        } else {
            side
        };
        meadow(&mut self.turf, middle - half, middle + half, 0.8, |q| {
            ((q.x - v.x) * toward + 0.5) * 0.5
        });
        if depth < 3.95 {
            return;
        }
        if edge == 0 {
            let a = v + vec2(-1.04, -2.);
            patch(
                &mut self.flags,
                a,
                a + vec2(2.08, 4.),
                LAWN_TOP + 0.008,
                0x636563,
            );
            for k in 0..5 {
                let u = a + vec2(0.09, 0.8 * k as f32 + 0.025);
                patch(
                    &mut self.flags,
                    u,
                    u + vec2(1.90, 0.75),
                    LAWN_TOP + 0.016,
                    0xaba69a,
                );
            }
        }
        let bed = if median {
            p + Vec3::X * toward * 1.14
        } else if edge == 0 {
            p - Vec3::X * side * 1.54
        } else {
            p - Vec3::Z * 1.31
        };
        let along = if edge == 0 || median {
            Vec3::Z
        } else {
            Vec3::X
        };
        if edge != 0 && !median && j == 1 {
            // A flagstone path from the corner sidewalk to the cafe terrace.
            let a = v - vec2(2., 0.82);
            for k in 0..4 {
                let u = a + vec2(k as f32 + 0.017, 0.);
                patch(
                    &mut self.flags,
                    u,
                    u + vec2(0.966, 1.64),
                    LAWN_TOP + 0.01,
                    0xbcb5a4,
                );
            }
        }
        let radius = if edge == 0 { 0.34 } else { 0.50 };
        for k in -1..=1 {
            let base = bed + along * (k as f32 * 1.15) + Vec3::Y * LAWN_TOP;
            let height = rng.random_range(0.28..0.57);
            shrubs(b, &mut rng, base, radius, height);
        }
        for _ in 0..9 {
            let at = p + vec3(
                rng.random_range(-1.78..1.78),
                LAWN_TOP + 0.023,
                rng.random_range(-1.78..1.78),
            );
            b.foliage.maple(
                at,
                rng.random_range(0.0..std::f32::consts::TAU),
                rng.random_range(0.09..0.19),
                FALL[1][rng.random_range(2..6)],
            );
        }
    }
}

impl Gardens {
    pub(in crate::live::terrain) fn district(&mut self, b: &mut Block, w: f32, d: f32) {
        let mut rng = StdRng::seed_from_u64(39846);
        for s in [-1., 1.] {
            let inner = w + 19.5;
            let outer = water::LIMIT;
            if inner >= outer {
                continue;
            }
            let start = -d + 8.;
            let end = d + 4.;
            let path = |t: f32| {
                let rise = (std::f32::consts::PI * t).sin();
                // Meet the sidewalk at right angles so the innermost
                // paving stones never fold across the path entrance.
                let arc = rise * (19. + 6. * (t * 7. + s).sin());
                let along = t * t * (3. - 2. * t);
                vec2(
                    s * (inner + arc.min((outer - inner) * 0.75)),
                    start + 4. + along * (end - start - 8.),
                )
            };
            let strip = |inset: f32, north, south| {
                let (a, c) = if s > 0. {
                    (inset, outer)
                } else {
                    (-outer, -inset)
                };
                (vec2(a, north), vec2(c, south))
            };
            // Groups of trees echo the quay without continuing its regular
            // planting rhythm. Darken the ground beneath each crown.
            let mut grove = Vec::new();
            for k in 0..13 {
                let t = (k as f32 + 0.5) / 13.;
                let p = path(t);
                for offset in [-6., 7., 17.5, 37.] {
                    let at = p + vec2(
                        s * (offset + rng.random_range(-2.0..2.)),
                        rng.random_range(-1.6..1.6),
                    );
                    if !(inner + 2.5..outer - 2.).contains(&at.x.abs()) || rng.random_bool(0.21) {
                        continue;
                    }
                    let h = rng.random_range(5.5..11.5);
                    let base = vec3(at.x, LAWN_TOP, at.y);
                    distant_tree(b, &mut rng, base, h, SiteArchetype::ParkingLot);
                    grove.push(at);
                }
            }
            let (lo, hi) = strip(inner, start, end);
            meadow(&mut self.turf, lo, hi, 2.15, |q| {
                grove
                    .iter()
                    .map(|v| 1. - v.distance_squared(q) / 20.)
                    .fold(0., f32::max)
            });
            if outer - inner > 32. {
                self.walk(path);
            }
            // Carry the grass up to the stone river wall, and beyond the last
            // houses on the opposite bank. Leave the two bridge approaches open.
            let far = -d - FAR_QUAY;
            let bank = w + 50.1;
            for (inset, north, south, pitch) in [
                (inner, -d - 4., -d, 2.6),
                (inner, -outer, far - 17., 5.2),
                (bank, far - 17., far - 0.4, 2.6),
                (bank, -d - 7.6, -d - 4., 2.6),
                (w + 47.5, d + 12.7, d + 42., 3.8),
                (inner, d + 42., outer, 5.2),
            ] {
                if inset < outer {
                    let (a, c) = strip(inset, north, south);
                    meadow(&mut self.turf, a, c, pitch, |_| 0.);
                }
            }
            if outer > bank {
                for k in 0..12 {
                    let x = s * (bank + (k as f32 + 0.5) * (outer - bank) / 12.);
                    let z = far - rng.random_range(4.0..14.);
                    let h = rng.random_range(5.5..10.4);
                    distant_tree(
                        b,
                        &mut rng,
                        vec3(x, LAWN_TOP, z),
                        h,
                        SiteArchetype::ParkingLot,
                    );
                }
            }
        }
    }

    fn walk(&mut self, path: impl Fn(f32) -> Vec2) {
        // Joined ribbons follow the bend. The edge stones and gravel share
        // each cross-section, avoiding gaps on the outside of a turn.
        let at = |i: i32, offset: f32| {
            let t = i as f32 / 64.;
            let normal = if i == 0 || i == 64 {
                Vec2::Y * (path(t + 0.003).x - path(t - 0.003).x).signum()
            } else {
                (path(t + 0.003) - path(t - 0.003)).normalize().perp()
            };
            let q = path(t) + normal * offset;
            vec3(q.x, LAWN_TOP + 0.018, q.y)
        };
        for i in 0..64 {
            for (a, c, color) in [
                (-1.52, -1.31, 0x726a60),
                (-1.31, 1.31, 0xb7a083),
                (1.31, 1.52, 0x726a60),
            ] {
                let corners = [at(i, a), at(i, c), at(i + 1, c), at(i + 1, a)];
                self.flags.quad(corners, [linear(color); 4]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canal_park_paths_face_up_and_stop_at_the_sidewalk_and_water() {
        for (w, d) in [(32., 28.), (32., 36.), (48., 44.), (80., 44.)] {
            let mut parks = Gardens::default();
            parks.district(&mut Block::default(), w, d);
            for batch in [parks.turf, parks.flags] {
                for triangle in batch.mesh(3.).triangles().unwrap() {
                    let [a, b, c] = triangle.vertices;
                    assert!((b - a).cross(c - a).y > 0., "flipped surface {triangle:?}");
                    for q in [a, b, c] {
                        assert!(q.x.abs() >= w + 19.49);
                        assert!(q.z < -d - FAR_QUAY || q.z >= -d - 8.);
                        assert!(q.z <= d + 4.001 || q.z >= d + 12.69);
                    }
                }
            }
        }
    }

    #[test]
    fn canal_granite_stays_within_its_tile_and_meets_the_walkable_height() {
        let mut yards = Gardens::default();
        yards.square(Vec2::ZERO, &mut StdRng::seed_from_u64(18));
        for triangle in yards.flags.mesh(3.1).triangles().unwrap() {
            for q in triangle.vertices {
                assert!(q.xz().abs().max_element() <= 2.);
                assert!((q.y - LAWN_TOP).abs() < 0.01);
            }
        }
    }
}
