//! A small, reproducible shower of incandescent chips. A flying chip is
//! sampled by its birth time, so pausing, seeking and frame skips preserve
//! the same arc. The luminous point and fading tail share one upload.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};

const N: usize = 258;
const INTERVAL: f32 = 0.58;
const POINTS: usize = 6;

fn unit(i: u32) -> f32 {
    let a = i.wrapping_mul(0x7feb352d);
    let b = (a ^ (a >> 15)).wrapping_mul(0x846ca68b);
    (b ^ (b >> 16)) as f32 / u32::MAX as f32
}

fn intensity(time: f32) -> f32 {
    let beat = (time * 6.91).sin() + 0.62 * (time * 15.6).sin() + 0.23 * (time * 61.3).sin();
    0.61 + 0.39 * ease(beat, -1.32, 0.24)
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

fn animate(mesh: &mut Mesh, height: f32, time: f32, first: f32, last: f32) {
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
        if birth < first || birth > last {
            continue;
        }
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
        let yaw = -0.48 + 0.59 * (noise(2) + noise(3) - 1.);
        let speed = if fleck {
            0.96 + 1.41 * noise(5)
        } else {
            0.81 + 2.35 * noise(5) + 0.86 * long
        };
        let launch = vec3(yaw.cos(), -1.03 + 1.51 * noise(4), yaw.sin()).normalize() * speed;
        let (tip, loss) = flight(launch, age, height);
        if loss == 0. {
            continue;
        }
        let dt = 0.009 + 0.031 * noise(6);
        let (tail, _) = flight(launch, (age - dt).max(0.), height);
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
            &[tip, tail, c + u, c + v, c - u, c - v].map(|p| (p + Vec3::X * 0.014).to_array()),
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
    emission: Option<(Transform, f32, f32)>,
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
            emission: None,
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
        if let Some(anchor) = active {
            let state = self.emission.get_or_insert((anchor, time, time));
            state.0 = anchor;
            state.2 = time;
        }
        let Some((anchor, first, last)) = self.emission else {
            return;
        };
        if time == self.prior {
            return;
        }
        self.prior = time;
        if time - last > INTERVAL {
            self.emission = None;
            commands.entity(self.id).insert(Visibility::Hidden);
            commands.entity(self.light).insert(Visibility::Hidden);
            return;
        }
        if let Some(mesh) = meshes.get_mut(&self.mesh) {
            animate(
                mesh,
                (anchor.translation.y - 0.06).max(0.1),
                time,
                first,
                last,
            );
        }
        let hot = anchor.mul_transform(Transform::from_xyz(0.062, 0.043, 0.046));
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
                intensity: 192. * intensity(time) * (1.1 + 0.26 * (time * 85.7).sin()),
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
    fn airborne_metal_is_clocked_and_stops_at_the_paving() {
        let mut mesh = empty();
        animate(&mut mesh, 0.80, 3.1, 1., 3.1);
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
        animate(&mut mesh, 0.80, 3.1, 1., 3.1);
        assert_eq!(points(&mesh), one);
        animate(&mut mesh, 0.80, 3.8, 1., 3.1);
        assert!(points(&mesh).iter().all(|p| *p == [0.; 3]));
    }
}
