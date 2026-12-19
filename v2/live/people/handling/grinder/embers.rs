//! A small, reproducible shower of incandescent chips. A flying chip is
//! sampled by its birth time, so pausing, seeking and frame skips preserve
//! the same arc. The luminous point and fading tail share one upload.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};
use std::collections::VecDeque;

const N: usize = 360;
const INTERVAL: f32 = 0.58;
const POINTS: usize = 6;

fn unit(i: u32) -> f32 {
    let a = i.wrapping_mul(0x7feb352d);
    let b = (a ^ (a >> 15)).wrapping_mul(0x846ca68b);
    (b ^ (b >> 16)) as f32 / u32::MAX as f32
}

fn intensity(time: f32) -> f32 {
    let beat = (time * 5.7).sin() + 0.56 * (time * 15.6).sin() + 0.31 * (time * 31.).sin();
    0.40 + 0.60 * ease(beat, -1.24, 0.44)
}

pub(super) fn empty() -> Mesh {
    let mut indices = Vec::with_capacity(24 * N);
    for i in 0..N {
        let v = (POINTS * i) as u32;
        for k in 0..4 {
            let a = v + 2 + k;
            let b = v + 2 + (k + 1) % 4;
            indices.extend([v, a, b, v + 1, b, a]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.; 3]; POINTS * N])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; POINTS * N])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.; 4]; POINTS * N])
    .with_inserted_indices(Indices::U32(indices))
}

// A short skip off the paving cools the second arc substantially.
fn flight(v: Vec3, t: f32, h: f32) -> (Vec3, f32) {
    let impact = (v.y + (v.y * v.y + 19.62 * h).sqrt()) / 9.81;
    let fall = |v: Vec3, dt: f32| v * dt - Vec3::Y * (4.905 * dt * dt);
    if t < impact {
        return (fall(v, t), 1.);
    }
    let bounce = (v * 0.43).with_y(0.29 * (9.81 * impact - v.y));
    let next = fall(bounce, t - impact);
    (fall(v, impact) + next, if next.y > 0. { 0.53 } else { 0. })
}

// Keep launched chips in the frame where they were born as the tool
// vibrates and feeds through the cable. Retain only one lifetime of poses.
#[derive(Default)]
struct Trail(VecDeque<(f32, Vec3)>);

impl Trail {
    fn record(&mut self, time: f32, offset: Vec3) {
        self.0.push_back((time, offset));
        while self.0.len() > 1 && self.0[1].0 < time - INTERVAL {
            self.0.pop_front();
        }
    }

    fn origin(&self, birth: f32) -> Option<Vec3> {
        let &(last, _) = self.0.back()?;
        if birth > last || birth < self.0[0].0 {
            return None;
        }
        let i = self.0.partition_point(|&(t, _)| t < birth);
        let (end, b) = self.0[i];
        let (start, a) = self.0[i.saturating_sub(1)];
        Some(a.lerp(b, (birth - start) / (end - start).max(1e-6)))
    }
}

fn animate(mesh: &mut Mesh, height: f32, time: f32, trail: &Trail) {
    let mut points = vec![[0.; 3]; POINTS * N];
    let mut colors = vec![[0.; 4]; POINTS * N];
    for i in 0..N {
        // The smallest fragments incandesce briefly right at the edge.
        // Keep a core of these visible even against sunlit concrete.
        let fleck = i % 5 == 0;
        let interval = if fleck { 0.14 } else { INTERVAL };
        let phase = (i as f32 + unit(i as u32)) / N as f32 * interval;
        let age = (time - phase).rem_euclid(interval);
        let birth = time - age;
        let Some(origin) = trail.origin(birth) else {
            continue;
        };
        let seed = ((birth / interval).round() as u32)
            .wrapping_mul(N as u32)
            .wrapping_add(i as u32);
        let noise = |key: u32| unit(seed.wrapping_mul(23).wrapping_add(key));
        let spray = intensity(birth);
        if noise(0) > spray {
            continue;
        }
        let long = noise(1);
        let life = if fleck {
            0.042 + 0.058 * long
        } else {
            0.065 + 0.48 * long * long
        };
        if age > life {
            continue;
        }
        // The exposed rim travels toward the rear aisle. Mostly a narrow
        // tangential fan with a few short fragments kicked out sideways.
        let spread = if fleck { 1.21 } else { 0.58 };
        let yaw = -0.83 + spread * (noise(2) + noise(3) - 1.);
        let speed = if fleck {
            0.41 + 1.12 * noise(5)
        } else {
            0.81 + 2.35 * noise(5) + 0.86 * long
        };
        let launch = vec3(yaw.cos(), -0.94 + 1.22 * noise(4), yaw.sin()).normalize() * speed;
        let (tip, loss) = flight(launch, age, height + origin.y);
        if loss == 0. {
            continue;
        }
        let dt = 0.009 + 0.031 * noise(6);
        let (tail, _) = flight(launch, (age - dt).max(0.), height + origin.y);
        let light = (1. - age / life).sqrt() * loss;
        let axis = (tip - tail).normalize_or(Vec3::X);
        let spin = Quat::from_axis_angle(axis, age * (16. + 41. * noise(7)) + TAU * noise(9));
        let split = spin * axis.any_orthonormal_vector();
        let width = (0.00145 + 0.0025 * noise(8)) * (0.52 + 0.48 * light);
        let u = split * width;
        let v = axis.cross(u) * (0.54 + 0.36 * noise(10));
        let c = tip.lerp(tail, 0.23);
        let glow = [
            1.,
            0.055 + 0.62 * light * light,
            0.012 + 0.19 * light.powi(4),
            light,
        ];
        let j = POINTS * i;
        points[j..j + POINTS].copy_from_slice(
            &[tip, tail, c + u, c + v, c - u, c - v].map(|p| (p + origin).to_array()),
        );
        colors[j..j + POINTS].fill(glow);
        colors[j] = [1., 0.61 + 0.34 * light, 0.37 * light, light];
        colors[j + 1] = [0.82, 0.042, 0.001, 0.];
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

pub(super) struct Shower {
    id: Entity,
    mesh: Handle<Mesh>,
    light: Entity,
    anchor: Option<Transform>,
    trail: Trail,
    prior: f32,
}

impl Shower {
    pub(super) fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        finish: Handle<StandardMaterial>,
    ) -> Self {
        let mesh = meshes.add(empty());
        let id = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(finish),
                Visibility::Hidden,
                Pickable::IGNORE,
                bevy::light::NotShadowCaster,
                bevy::camera::visibility::NoFrustumCulling,
            ))
            .id();
        let light = commands
            .spawn((
                PointLight {
                    intensity: 0.,
                    ..default()
                },
                Visibility::Hidden,
            ))
            .id();
        Self {
            id,
            mesh,
            light,
            anchor: None,
            trail: default(),
            prior: f32::NEG_INFINITY,
        }
    }

    pub(super) fn remove(&self, commands: &mut Commands) {
        for id in [self.id, self.light] {
            commands.entity(id).try_despawn();
        }
    }

    pub(super) fn update(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        time: f32,
        active: Option<Transform>,
    ) {
        if time == self.prior {
            return;
        }
        self.prior = time;
        if let Some(contact) = active {
            let anchor = *self.anchor.get_or_insert(contact);
            self.trail.record(time, local(anchor, contact.translation));
        }
        let Some(anchor) = self.anchor else { return };
        if self
            .trail
            .0
            .back()
            .is_none_or(|&(t, _)| time - t > INTERVAL)
        {
            self.anchor = None;
            self.trail.0.clear();
            commands.entity(self.id).insert(Visibility::Hidden);
            commands.entity(self.light).insert(Visibility::Hidden);
            return;
        }
        if let Some(mut mesh) = meshes.get_mut(&self.mesh) {
            animate(
                &mut mesh,
                (anchor.translation.y - 0.06).max(0.1),
                time,
                &self.trail,
            );
        }
        let hot = active
            .unwrap_or(anchor)
            .mul_transform(Transform::from_xyz(0.033, -0.018, 0.032));
        let visible = if active.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        commands.entity(self.light).insert((
            hot,
            GlobalTransform::from(hot),
            visible,
            PointLight {
                color: lot::color(0xffb04b),
                intensity: 148. * intensity(time) * (1.1 + 0.26 * (time * 85.7).sin()),
                range: 1.14,
                radius: 0.065,
                ..default()
            },
        ));
        commands.entity(self.id).insert((
            anchor,
            GlobalTransform::from(anchor),
            Visibility::Inherited,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chips_stay_at_the_origin_of_their_own_stroke() {
        let mut trail = Trail::default();
        trail.record(1., Vec3::ZERO);
        trail.record(1.25, Vec3::X * 0.01);
        let old = trail.origin(1.125).unwrap();
        trail.record(1.5, Vec3::X * 0.035);
        assert!(old.abs_diff_eq(Vec3::X * 0.005, 1e-6));
        assert_eq!(trail.origin(1.125), Some(old));
        assert_eq!(trail.origin(1.51), None);
    }

    #[test]
    fn airborne_metal_is_clocked_and_stops_at_the_paving() {
        let mut mesh = empty();
        let mut trail = Trail::default();
        trail.record(1., Vec3::ZERO);
        trail.record(3.1, Vec3::ZERO);
        animate(&mut mesh, 0.80, 3.1, &trail);
        let points = |m: &Mesh| {
            m.attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .to_vec()
        };
        let one = points(&mesh);
        assert!(one.iter().any(|p| p[0] > 0.2));
        assert!(one.iter().all(|p| p[1] >= -0.805));
        animate(&mut mesh, 0.80, 3.1, &trail);
        assert_eq!(points(&mesh), one);
        animate(&mut mesh, 0.80, 3.8, &trail);
        assert!(points(&mesh).iter().all(|p| *p == [0.; 3]));
    }
}
