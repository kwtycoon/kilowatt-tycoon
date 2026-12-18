//! Small vessel wake. Store the actual path left in the lake, so a turn
//! never swings a rigid white fan through the berth. Foam recedes in place.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::Indices,
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
};
use kilowatt_tycoon::resources::marina::Waves;
use std::collections::VecDeque;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(in crate::live) struct Spindrift {
    #[uniform(100)]
    foam: Vec4,
}

impl MaterialExtension for Spindrift {
    fn fragment_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/wake.wgsl".into()
    }
}

pub(in crate::live) type Surface = ExtendedMaterial<StandardMaterial, Spindrift>;

pub(in crate::live) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Surface>::default())
        .configure_sets(
            PostUpdate,
            bevy::camera::visibility::VisibilitySystems::CheckVisibility
                .before(bevy::pbr::check_entities_needing_specialization::<Surface>),
        );
}

pub(super) fn material() -> Surface {
    Surface {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            perceptual_roughness: 0.34,
            reflectance: 0.46,
            ..default()
        },
        extension: Spindrift {
            foam: vec4(0.69, 0.918, 0.97, 1.),
        },
    }
}

#[derive(Clone, Copy)]
struct Station {
    // Wake emitted from the transom, or the stem when driving astern.
    origin: Vec3,
    right: Vec3,
    when: f32,
    speed: f32,
    travel: f32,
    reverse: bool,
}

#[derive(Default)]
pub(super) struct Wake {
    marks: VecDeque<Station>,
    seconds: f32,
    travelled: f32,
}

const FADE: f32 = 6.15;
const LENGTH: f32 = 18.6;
const MAX_STAMPS: usize = 68;
// Leave room for the live end, direction changes and hard corners while
// keeping the whole trail in view at cruising speed.
const STEP: f32 = 0.31;
const CREEP_INTERVAL: f32 = 0.22;
const STEM: f32 = -1.387;
const STERN: f32 = 4.042;

impl Wake {
    pub fn advance(&mut self, flat: Transform, dt: f32, forward: f32) {
        if dt <= 0. {
            return;
        }
        self.seconds += dt;
        let speed = forward.abs();
        self.travelled += speed * dt;
        while self
            .marks
            .back()
            .is_some_and(|p| self.seconds - p.when >= FADE || self.travelled - p.travel >= LENGTH)
        {
            self.marks.pop_back();
        }
        if speed < 0.085 {
            return;
        }
        let reverse = forward < 0.;
        let z = if reverse { STEM } else { STERN };
        let next = Station {
            origin: flat.transform_point(Vec3::Z * z),
            right: *flat.right(),
            when: self.seconds,
            speed,
            travel: self.travelled,
            reverse,
        };
        if let Some(&last) = self.marks.front()
            && reverse == last.reverse
        {
            if next.origin.distance_squared(last.origin) > 16. {
                self.marks.clear();
            } else if next.when - last.when <= dt + 0.001 {
                self.resample(last, next);
            }
        }
        // Keep an exact, movable end on the transom. Gear changes and
        // pauses lock the previous end in place to let its foam disperse.
        self.marks.push_front(next);
        self.marks.truncate(MAX_STAMPS);
    }

    // Releasing the nearest *frame* to each crest shortens the trail at
    // low fps. Sample exact stations on this frame's segment, retaining
    // the remaining fraction of a step for the next frame. While creeping,
    // also bound the time gap so the drive wash fades progressively.
    fn resample(&mut self, last: Station, next: Station) {
        if self.marks.get(1).is_some_and(|p| {
            p.reverse == last.reverse && last.when - p.when <= CREEP_INTERVAL + 0.001
        }) {
            self.marks.pop_front();
        }
        let ds = next.travel - last.travel;
        let dt = next.when - last.when;
        if ds <= 0. || dt <= 0. {
            return;
        }
        while let Some(&anchor) = self.marks.front() {
            let distance = anchor.travel + STEP;
            let deadline = anchor.when + CREEP_INTERVAL;
            if next.travel <= distance && next.when <= deadline {
                break;
            }
            let u = ((distance - last.travel) / ds)
                .min((deadline - last.when) / dt)
                .clamp(0., 1.);
            let stamp = Station {
                origin: last.origin.lerp(next.origin, u),
                right: last.right.lerp(next.right, u).normalize_or(last.right),
                when: last.when + u * dt,
                speed: last.speed.lerp(next.speed, u),
                travel: last.travel + u * ds,
                reverse: next.reverse,
            };
            if stamp.when <= anchor.when && stamp.travel <= anchor.travel {
                break;
            }
            self.marks.push_front(stamp);
        }
    }

    pub fn active(&self) -> bool {
        self.marks.len() > 1
    }

    pub fn mesh(&self, flat: Transform, tilted: Transform, speed: f32, lake_time: Waves) -> Mesh {
        let mut foam = Foam::new(tilted, lake_time);
        let mut start = 0;
        while start < self.marks.len() {
            let reverse = self.marks[start].reverse;
            let mut end = start + 1;
            while end < self.marks.len() && self.marks[end].reverse == reverse {
                end += 1;
            }
            if end - start >= 2 {
                self.traces(&mut foam, start, end - start - 1, reverse);
            }
            start = end;
        }
        let head = self.marks[0];
        let age = self.seconds - head.when;
        let strength = (speed.abs() / 4.).sqrt().clamp(0., 1.);
        if strength > 0.035 {
            self.shoulders(&mut foam, flat, strength, head.reverse);
        }
        if age > 0.01 {
            self.settling(&mut foam, flat, age);
        }
        foam.finish()
    }

    fn traces(&self, foam: &mut Foam, start: usize, n: usize, reverse: bool) {
        // Different sources produce different shapes. The moving pressure
        // points at the bow leave free, spreading wavelets. The jet starts
        // at the transom and follows the track of the actual drive.
        let mut last = self.marks[start];
        for i in 1..=n {
            let mark = self.marks[start + i];
            // Emit by travelled distance, interpolating the instant of
            // release. These crests do not rotate with today's heading.
            let pitch = if reverse { 1.23 } else { 1.92 };
            let mut k = (last.travel / pitch).floor();
            while k * pitch > mark.travel {
                let t = (last.travel - k * pitch) / (last.travel - mark.travel);
                let location = last.origin.lerp(mark.origin, t);
                let right = last.right.lerp(mark.right, t).normalize_or(last.right);
                let dir = if reverse {
                    right.cross(Vec3::Y)
                } else {
                    Vec3::Y.cross(right)
                };
                let bow = location + dir * if reverse { STERN - STEM } else { STERN + 0.908 };
                let age = self.seconds - (last.when + (mark.when - last.when) * t);
                let speed = last.speed + (mark.speed - last.speed) * t;
                let power = (speed / 4.).sqrt().min(1.);
                let d = self.travelled - k * pitch;
                let fade = (1. - age / FADE).max(0.) * (1. - (d / LENGTH).powi(3)).max(0.);
                let growth = (age * 2.9).min(1.);
                for side in SIDES {
                    // A crescent, steepest at its outboard cusp. The two
                    // crests have the same general period but crosswind
                    // modulates the release, dispersion and air entrainment.
                    let phase = k * 2.439 + side * 0.871;
                    let packet = (phase.sin() + 0.56 * (k * 0.92 + 1.83 * side).sin()) * 0.55;
                    let age = (age + packet * 0.107).max(0.);
                    let out = right * side;
                    let half = (0.58 + age * 0.269 + packet * 0.179) * growth;
                    let spread = age * (0.612 + 0.189 * speed.min(4.)) * (1. + 0.079 * packet);
                    let center =
                        bow + out * (0.978 + spread) + dir * (0.196 * age + 0.271 * packet);
                    let energy = fade * power * growth;
                    foam.ribbon(11, RIDGE, |j| {
                        let s = j as f32 / 11. * 2. - 1.;
                        let swell = (1. - s * s).max(0.);
                        let curl = (phase + age * 2.14 + s * 4.14).sin();
                        let white =
                            (s * 0.26 + 0.791 + packet * 0.17 + curl * 0.103) * swell.sqrt();
                        let arc = half * (s * 0.90 - 0.574 * s * s + 0.039 * curl);
                        let normal = (dir + out * (1.15 * s - 0.9)).normalize();
                        Section {
                            center: center + out * (s * half) + dir * arc,
                            axis: normal,
                            width: (0.423 + 0.096 * age) * (0.58 + 0.42 * swell),
                            rise: energy * (0.172 + packet * 0.057) * white,
                            strength: energy * 0.87 * swell.sqrt(),
                            air: white * (0.7 + power * 0.32) * (1. - 0.094 * age),
                            jet: 0.,
                            uv: vec2(k * pitch - age * 0.25, s * half + side * spread),
                        }
                    });
                }
                // The shorter transverse waves are glassy, with broken
                // tips rather than a second set of foamy parallel banks.
                if !reverse && age < 3.8 {
                    let power = fade * power * growth * (1. - age / 3.8);
                    let span = 0.839 + age * 0.44;
                    foam.ribbon(10, RIDGE, |j| {
                        let u = j as f32 * 0.2 - 1.;
                        let swell = (1. - u * u).max(0.);
                        let crest = location + dir * (0.406 * swell + age * 0.264);
                        Section {
                            center: crest + right * (u * span),
                            axis: (dir + right * u * 0.61).normalize(),
                            width: 0.419,
                            rise: 0.092 * power * swell.sqrt(),
                            strength: 0.59 * power * swell.sqrt(),
                            air: 0.289 + 0.397 * u.abs(),
                            jet: 0.,
                            uv: vec2(k * 1.87, u * span),
                        }
                    });
                }
                k -= 1.;
            }
            last = mark;
        }
        // Loosen the sharp change between the straight and the turning
        // stern with a short moving average. Keep the newest mark on the
        // propeller and retain independent traces across a gear change.
        let smooth = |i: usize| {
            let get = |k: usize| self.marks[start + k].origin;
            let r = i.min(n - i).min(3);
            let mut pos = get(i) * (r + 1) as f32;
            for j in 1..=r {
                pos += (get(i - j) + get(i + j)) * (r + 1 - j) as f32;
            }
            pos / ((r + 1) * (r + 1)) as f32
        };
        let jets = |i: usize| {
            let m = self.marks[start + i];
            let age = self.seconds - m.when;
            let d = self.travelled - m.travel;
            let end = ((n - i) as f32 * 0.34).min(1.);
            let tip = if start == 0 {
                1.
            } else {
                (i as f32 * 0.43).min(1.)
            };
            let current = (smooth(i.saturating_sub(1)) - smooth((i + 1).min(n))).cross(Vec3::Y);
            let right = (if reverse { -current } else { current }).normalize_or(m.right);
            let fade = (1. - age / FADE) * (1. - (d / LENGTH).powi(2)) * end * tip;
            let power = (m.speed / 4.).sqrt().min(1.);
            (m, smooth(i), right, age, fade, power)
        };
        // Narrow, restless prop wash. Slower bubbles peel off in
        // counter-rotating eddies that widen and disperse downstream.
        foam.ribbon(n, WASH, |i| {
            let (m, pos, right, t, fade, power) = jets(i);
            let phase = m.travel * 3.16 + t * 2.414;
            let roll = (phase * 0.61).sin() + 0.43 * (phase * 1.92).sin();
            let air = (0.89 + 0.093 * phase.cos() + 0.084 * roll) * (1. - 0.084 * t);
            let width = (0.343 + 0.115 * power + 0.112 * t) * (1. + 0.179 * roll);
            let spiral = (0.067 + 0.074 * t) * roll;
            Section {
                center: pos + right * spiral,
                axis: right,
                width: if reverse { 0.647 * width } else { width },
                rise: (0.044 + 0.03 * phase.cos()) * fade * power,
                strength: fade * power * (1.21 - 0.053 * t),
                air,
                jet: 1.,
                uv: vec2(m.travel + t * 0.479, spiral),
            }
        });
        for side in SIDES {
            foam.ribbon(n, RIDGE, |i| {
                let (m, pos, right, t, fade, power) = jets(i);
                let phase = m.travel * 3.27 + t * 2.14 + side * 1.57;
                let stir =
                    (0.46 + 0.391 * phase.sin() + 0.203 * (phase * 0.449).sin()).clamp(0., 1.);
                let offset = 0.277 + 0.309 * t + 0.229 * stir;
                let drift = 0.471 - 0.27 * phase.cos();
                let strength = stir * power * fade;
                Section {
                    center: pos + right * (side * offset),
                    axis: right * side,
                    width: drift,
                    rise: 0.052 * strength,
                    strength: 0.84 * strength,
                    air: 0.821 + 0.252 * stir,
                    jet: 0.77,
                    uv: vec2(m.travel + t * 0.316, offset * side),
                }
            });
        }
    }

    fn shoulders(&self, foam: &mut Foam, flat: Transform, power: f32, reverse: bool) {
        let source = if reverse { STEM } else { STERN };
        let at = |z| flat.transform_point(Vec3::Z * z);
        for side in SIDES {
            let dir = *flat.right() * side;
            // Break at the waterline, not at the highest part of the
            // flared bow. The short pressure ridge hugs the chines.
            foam.ribbon(44, BREAKER, |i| {
                let t = i as f32 / 44.;
                let z = STEM + (STERN - STEM) * t;
                let wing = if reverse {
                    t.powi(4)
                } else {
                    (-39. * (t - 0.127).powi(2)).exp()
                };
                let flutter = (t * 41.7 - self.seconds * 5.71 + side * 1.91).sin();
                let spread = 0.179 + power * (0.121 + wing * (0.302 + 0.073 * flutter));
                let beam = waterline(z);
                let edge = beam + 0.048 + wing * 0.247 + 0.053 * flutter * power;
                let fade = (t * 22.).min(1.);
                Section {
                    center: at(z) + dir * edge,
                    axis: dir,
                    width: spread,
                    rise: power * fade * (0.046 + wing * 0.214 + 0.037 * flutter),
                    strength: power * fade * (0.431 + 0.73 * wing + 0.145 * flutter),
                    air: 0.68 + 0.48 * wing + 0.19 * flutter,
                    jet: 0.58,
                    uv: vec2(self.travelled + (z - source).abs(), side * edge),
                }
            });
        }

        // Reverse puts the blunt transom, rather than the fine stem,
        // into the oncoming water. A short roller curls around each side.
        if reverse {
            foam.ribbon(19, BREAKER, |i| {
                let x = i as f32 / 19. * 2. - 1.;
                let arc = 1. - x * x;
                let dir = flat.rotation * vec3(x * 0.77, 0., 1.).normalize();
                Section {
                    center: flat.transform_point(vec3(x * 1.083, 0., STERN + arc * 0.241)),
                    axis: dir,
                    width: 0.41,
                    rise: power * 0.143,
                    strength: power * (arc * 1.66).min(1.),
                    air: 1.,
                    jet: 0.7,
                    uv: vec2(self.travelled + x, 0.),
                }
            });
        }
    }

    fn settling(&self, foam: &mut Foam, flat: Transform, age: f32) {
        // Propagate two residual waves away from a stopped keel. Their
        // energy and the earlier trail decay even after tying up.
        for delay in [0., 0.974] {
            let t = age - delay;
            if !(0.0..FADE).contains(&t) {
                continue;
            }
            let energy = (1. - t / FADE) * (t * 2.48).min(1.) * (1. - age / FADE);
            foam.ribbon(48, RIDGE, |i| {
                let a = TAU * i as f32 / 48.;
                let (s, c) = a.sin_cos();
                let n = vec3(c, 0., s * 0.421).normalize();
                let ray = flat.rotation * n;
                let q = flat.transform_point(vec3(c * 1.03, 0., 1.31 + s * 2.79));
                Section {
                    center: q + ray * (t * 0.723 + 0.028 * (a * 7. + t).sin()),
                    axis: ray,
                    width: 0.34 + t * 0.062,
                    rise: energy * 0.062,
                    strength: energy * 0.83,
                    air: 0.265,
                    jet: 0.,
                    uv: vec2(a * 2., t * 0.33),
                }
            });
        }
    }
}

fn waterline(z: f32) -> f32 {
    // Invert the bow rake with two fixed-point iterations. The waterline
    // runs beneath the gunwale by up to 42 cm close to the stem.
    let rake = |s: f32| 0.428 * ((0.24 - s) / 2.06).clamp(0., 1.).powi(3);
    let station = z - rake(z - rake(z));
    0.868 * hull::beam(station)
}

struct Section {
    center: Vec3,
    axis: Vec3,
    width: f32,
    rise: f32,
    strength: f32,
    air: f32,
    jet: f32,
    uv: Vec2,
}

// Crosswise metres in half-widths, displaced height, and breaking
// foam. Profiles are asymmetric to give sunlight a rolling highlight.
type Profile = &'static [(f32, f32, f32)];
const BREAKER: Profile = &[
    (-1., 0., 0.),
    (-0.45, 0.376, 0.427),
    (-0.103, 0.906, 0.929),
    (0.074, 1., 1.),
    (0.268, 0.674, 0.768),
    (0.68, 0.187, 0.158),
    (1., 0., 0.),
];
const RIDGE: Profile = &[
    (-1., 0., 0.),
    (-0.378, 0.346, 0.268),
    (0.095, 1., 0.858),
    (0.44, 0.529, 0.274),
    (1., 0., 0.),
];
const WASH: Profile = &[
    (-1., 0., 0.),
    (-0.56, 0.785, 0.601),
    (-0.23, 0.482, 0.926),
    (0., 1., 0.792),
    (0.24, 0.481, 0.957),
    (0.59, 0.684, 0.652),
    (1., 0., 0.),
];

// One dynamic forward mesh per moving hull. All positions are water-
// locked and transformed back to object space after pitch and heel.
struct Foam {
    root: Vec3,
    inverse: Quat,
    clock: Waves,
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    triangles: Vec<u32>,
}

impl Foam {
    fn new(pose: Transform, clock: Waves) -> Self {
        Self {
            root: pose.translation,
            inverse: pose.rotation.inverse(),
            clock,
            points: Vec::with_capacity(3280),
            normals: Vec::with_capacity(3280),
            uv: Vec::with_capacity(3280),
            colors: Vec::with_capacity(3280),
            triangles: Vec::with_capacity(16680),
        }
    }

    fn ribbon(&mut self, n: usize, profile: Profile, at: impl Fn(usize) -> Section) {
        let count = profile.len() as u32;
        for i in 0..=n {
            let s = at(i);
            for (j, &(x, crest, content)) in profile.iter().enumerate() {
                let transverse = s.width * x;
                let mut p = s.center + s.axis * transverse;
                p.y = self.clock.level(p) + 0.012 + s.rise * crest;
                let lo = profile[j.saturating_sub(1)];
                let hi = profile[(j + 1).min(profile.len() - 1)];
                let steep = (hi.1 - lo.1) * s.rise / ((hi.0 - lo.0) * s.width);
                let normal = (Vec3::Y - s.axis * steep).normalize();
                let a = self.points.len() as u32;
                let fade = ((1. - x.abs()) * 1.88).min(1.);
                self.points
                    .push((self.inverse * (p - self.root)).to_array());
                self.normals.push((self.inverse * normal).to_array());
                self.uv.push([s.uv.x, s.uv.y + transverse]);
                self.colors.push([
                    (s.air * content).clamp(0., 1.),
                    crest,
                    s.jet,
                    (fade * s.strength).clamp(0., 1.),
                ]);
                if i > 0 && j > 0 {
                    self.triangles
                        .extend([a - count - 1, a - count, a, a - count - 1, a, a - 1]);
                }
            }
        }
    }

    fn finish(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.triangles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cruise(reverse: bool) -> (Wake, Transform) {
        let mut wake = Wake::default();
        let mut flat = Transform::from_xyz(6., 0., -34.);
        let speed = if reverse { -3. } else { 4. };
        for _ in 0..116 {
            flat.translation.z -= speed * 0.04;
            wake.advance(flat, 0.04, speed);
        }
        (wake, flat)
    }

    fn points(mesh: &Mesh) -> impl Iterator<Item = Vec3> + '_ {
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .copied()
            .map(Vec3::from_array)
    }

    #[test]
    fn a_cruising_trail_keeps_its_full_length_across_frame_rates() {
        for fps in [8, 12, 25, 60, 120] {
            let mut wake = Wake::default();
            let dt = 1. / fps as f32;
            let mut boat = Transform::IDENTITY;
            for i in 1..=fps * 5 {
                boat.translation.z = -4. * i as f32 * dt;
                wake.advance(boat, dt, 4.);
            }
            let stern = boat.transform_point(Vec3::Z * STERN);
            assert_eq!(wake.marks[0].origin, stern);
            let span = wake.marks.back().unwrap().origin.distance(stern);
            assert!(
                (LENGTH - STEP - 0.001..=LENGTH + 0.001).contains(&span),
                "{fps} fps retained {span} m"
            );
            for (a, b) in wake.marks.iter().zip(wake.marks.iter().skip(1)) {
                assert!(a.origin.distance(b.origin) <= STEP + 0.001);
                assert!(a.when > b.when && a.travel > b.travel);
            }
            let mesh = wake.mesh(boat, boat, 4., default());
            assert!(mesh.count_vertices() < 4250);
        }
    }

    #[test]
    fn wake_runs_outboard_and_the_leading_wave_changes_end_in_reverse() {
        for reverse in [false, true] {
            let speed = if reverse { -3. } else { 4. };
            let (wake, flat) = cruise(reverse);
            let mesh = wake.mesh(flat, flat, speed, default());
            let mut height = 0.;
            let mut tip = 0.;
            let mut span = 0.;
            for p in points(&mesh) {
                let rise = p.y - Waves::default().level(flat.transform_point(p));
                if rise > height {
                    height = rise;
                    tip = p.z;
                }
                let behind = if reverse { STEM - p.z } else { p.z - STERN };
                if (5.0..8.3).contains(&behind) && rise > 0.014 {
                    span = f32::max(span, p.x.abs());
                }
            }
            assert!(height > 0.14 && span > 3.1, "height={height}, span={span}");
            assert!(if reverse {
                tip > STERN - 0.61
            } else {
                tip < -0.17
            });
            assert!(mesh.count_vertices() < 4250);
        }
    }

    #[test]
    fn gear_changes_leave_wash_in_place_then_foam_fades_at_rest() {
        let (mut wake, mut flat) = cruise(true);
        let old = wake.marks[8].origin;
        for _ in 0..6 {
            flat.translation.z -= 0.06;
            wake.advance(flat, 0.06, 1.);
        }
        assert!(wake.marks.iter().any(|p| p.origin == old && p.reverse));
        assert!(!wake.marks[0].reverse);
        let mesh = wake.mesh(flat, flat, 1., default());
        let vertices: Vec<_> = points(&mesh).collect();
        for (a, b) in mesh
            .indices()
            .unwrap()
            .iter()
            .zip(mesh.indices().unwrap().iter().skip(1))
            .enumerate()
            .filter_map(|(k, edge)| (k % 3 != 2).then_some(edge))
        {
            assert!(
                vertices[a].distance(vertices[b]) < 1.7,
                "foam stretched across gear change"
            );
        }
        wake.advance(flat, 0.6, 0.);
        let settled = wake.mesh(
            flat,
            flat,
            0.,
            Waves {
                seconds: 0.2,
                ..default()
            },
        );
        assert!(points(&settled).any(|p| p.z.abs() < 0.30 && p.x.abs() > 1.1));
        wake.advance(flat, FADE, 0.);
        assert!(!wake.active());
    }
}
