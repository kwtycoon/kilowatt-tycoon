//! Electric runabout. One unit = 1 m. The origin is on the pontoon
//! datum, at the centre of the leading tile. Bow -Z, starboard +X.
//! All panels, seats and deck fittings use the same coordinates as the
//! crew and lead animation. No car scaling or road shadows apply here.
use super::DriverSeat;
use bevy::{light::NotShadowCaster, prelude::*};
use kilowatt_tycoon::resources::marina::{CANT, INLET};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod cockpit;
mod fittings;
mod hull;
mod mooring;
mod motion;
mod shapes;
mod wake;
pub(in crate::live) use motion::{Fenders, animate};
use shapes::Yard;
pub(in crate::live) use wake::install;

pub(in crate::live) const HALF_WIDTH: f32 = 1.25;
pub(in crate::live) const BOUNDS: (f32, f32, f32) = (-1.84, 4.62, 2. * HALF_WIDTH);
pub(in crate::live) const SILL: Vec3 = vec3(1., 0.104, 0.948);
pub(in crate::live) const GROUND: Vec3 = vec3(1.72, 0., 0.948);
pub(in crate::live) const GRAB: Vec3 = vec3(0.965, 0.615, 0.405);
// Leave a pocket for the rolled upper edge as the lid passes vertical.
pub(super) const HINGE_RELIEF: f32 = 0.012;
pub(super) const OPENING_RADIUS: f32 = 0.025;

const WATER: f32 = -0.48;
const SIDES: [f32; 2] = [-1., 1.];
const FLOOR: f32 = 0.019;
const HELM: Vec3 = vec3(0.485, 0.827, 0.639);
const RIM: f32 = 0.171;

pub(in crate::live) fn driver_seat() -> DriverSeat {
    DriverSeat {
        hip: vec3(0.485, 0.504, 1.14),
        grips: SIDES.map(|s| HELM + Vec3::X * (s * RIM)),
        foot: SIDES.map(|s| vec3(HELM.x + s * 0.116, FLOOR, 0.547)),
        head_max: 2.1,
    }
}

// The face is inset beneath a flush lid on the raked starboard shoulder.
// Its local +Z is the outward normal shared by the plug and wear model.
pub(in crate::live) fn inlet() -> Transform {
    Transform::from_translation(INLET)
        .with_rotation(Quat::from_rotation_y(FRAC_PI_2) * Quat::from_rotation_x(-CANT))
}

#[derive(Component)]
pub(in crate::live) struct Mooring;

type Finish = (usize, u32);
const HULL: Finish = (0, 0xffffff);
const PEARL: Finish = (1, 0xf4f3e9);
const STEEL: Finish = (2, 0xd5d9db);
const BRONZE: Finish = (2, 0xd39855);
const INK: Finish = (3, 0x111b24);
const TRIM: Finish = (3, 0x263542);
const LINEN: Finish = (3, 0xf6e9cd);
const SADDLE: Finish = (3, 0xbe7040);
const GLASS: Finish = (4, 0xffffff);
const RED: Finish = (5, 0xff321e);
const GREEN: Finish = (6, 0x21eb97);
const DISPLAY: Finish = (7, 0xf2fcff);
const LINE: Finish = (8, 0xd5c9aa);
const FENDER: usize = 9;
const FINISHES: usize = 10;

fn polymer(rough: f32, metal: f32, coat: f32) -> StandardMaterial {
    StandardMaterial {
        perceptual_roughness: rough,
        metallic: metal,
        clearcoat: coat,
        clearcoat_perceptual_roughness: 0.13,
        ..default()
    }
}

fn led(color: u32, gain: f32) -> StandardMaterial {
    let base = Color::srgb_u8((color >> 16) as u8, (color >> 8) as u8, color as u8);
    StandardMaterial {
        emissive: base.to_linear() * gain,
        ..polymer(0.15, 0.16, 0.47)
    }
}

fn runabout() -> Yard {
    let mut y = Yard::default();
    hull::build(&mut y);
    cockpit::build(&mut y);
    fittings::build(&mut y);
    y
}

/// Share each baked finish across all boats. Only the gelcoat changes
/// between owners. Both mooring warps live on the same independent child.
#[derive(Resource)]
pub(in crate::live) struct Library {
    mesh: [Handle<Mesh>; FINISHES],
    warps: mooring::Warps,
    materials: [Handle<StandardMaterial>; FINISHES],
    paint: [Handle<StandardMaterial>; 4],
    wash: Handle<wake::Surface>,
}

impl FromWorld for Library {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let body = runabout().0;
        let warps = mooring::Warps::new(&body[LINE.0].points);
        let mut body = body.into_iter().enumerate();
        let mesh = std::array::from_fn(|_| {
            let (i, surface) = body.next().unwrap();
            let mut mesh = surface.bake();
            if i == LINE.0 {
                mesh.asset_usage = default();
            }
            meshes.add(mesh)
        });
        let wash = world
            .resource_mut::<Assets<wake::Surface>>()
            .add(wake::material());
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let paint = [[20, 73, 89], [22, 48, 89], [155, 53, 36], [81, 150, 137]].map(|[r, g, b]| {
            materials.add(StandardMaterial {
                base_color: Color::srgb_u8(r, g, b),
                ..polymer(0.199, 0.261, 0.96)
            })
        });
        let finishes = [
            paint[0].clone(),
            materials.add(polymer(0.24, 0.093, 0.90)),
            materials.add(polymer(0.209, 0.834, 0.46)),
            materials.add(polymer(0.677, 0.017, 0.)),
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.18, 0.361, 0.439, 0.46),
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                reflectance: 0.76,
                ..polymer(0.061, 0.023, 0.67)
            }),
            materials.add(led(RED.1, 3.25)),
            materials.add(led(GREEN.1, 2.4)),
            materials.add(led(0xbfecff, 0.92)),
            materials.add(polymer(0.846, 0., 0.)),
            materials.add(polymer(0.517, 0., 0.08)),
        ];
        Self {
            mesh,
            warps,
            materials: finishes,
            paint,
            wash,
        }
    }
}

impl Library {
    pub(in crate::live) fn spawn(&self, p: &mut ChildSpawnerCommands, id: Entity) {
        let livery = id.index_u32().count_ones() as usize % self.paint.len();
        for (i, mesh) in self.mesh.iter().enumerate() {
            let material = if i == HULL.0 {
                &self.paint[livery]
            } else {
                &self.materials[i]
            };
            let mut node = p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
            if i == LINE.0 {
                node.insert((Mooring, Visibility::Hidden));
            }
            if i == FENDER {
                node.insert((Fenders, Visibility::Hidden));
            }
            if i == GLASS.0 || i == LINE.0 {
                node.insert(NotShadowCaster);
            }
        }
        motion::spawn(p, id, self.wash.clone());
    }
}

#[cfg(test)]
pub(in crate::live) fn panels(out: &mut Vec<[Vec3; 3]>) {
    for surface in runabout().0 {
        out.extend(
            surface
                .triangles
                .as_chunks::<3>()
                .0
                .iter()
                .map(|ids| ids.map(|v| Vec3::from_array(surface.points[v as usize]))),
        );
    }
}

#[cfg(test)]
mod tests;
