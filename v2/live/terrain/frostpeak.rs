//! A district around the authored grid. Permanent scenery is owned by the
//! district, so buying a charger never restarts the lift or the trail riders.
use super::{
    surface::{Surface, linear},
    *,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod cornice;
mod forest;
pub(in crate::live) use cornice::cornice;
mod lodge;
mod mountain;
mod plaza;
pub(super) use plaza::{Roof, plough};
pub(in crate::live) use plaza::{shelters, snowbanks};
mod sport;
pub(in crate::live) use sport::racer;
mod trail;
mod village;

const TIMBER: u32 = 0x93512f;
const BARK: u32 = 0x503326;
const COPPER: u32 = 0xc3703c;
const DARK: u32 = 0x213347;
const BLUE: u32 = 0x135675;
const CORAL: u32 = 0xe95128;
const SNOW: u32 = 0xf7fbff;
const SHADE: u32 = 0xb8cee4;

pub(super) fn install(app: &mut App) {
    sport::install(app);
}

struct Resort<'a, 'b> {
    parent: &'a mut ChildSpawnerCommands<'b>,
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<StandardMaterial>,
    server: &'a AssetServer,
    snow: Handle<StandardMaterial>,
}

impl Resort<'_, '_> {
    fn drift(&mut self, surface: Surface) {
        self.parent.spawn((
            Mesh3d(self.meshes.add(surface.blended(4.6, 0.85))),
            MeshMaterial3d(self.snow.clone()),
        ));
    }
    fn bake(&mut self, b: Block) {
        bake(b, self.parent, self.meshes, self.materials, self.server);
    }
}

// WebGL uses a fixed-range render target. Reserve room for sunlit highlights.
const WEB_SNOW: Color = Color::linear_rgb(0.517, 0.578, 0.677);

// The lot is drawn a frame ahead of the mountain on the web. Keep snow
// under the lodge, trails and pads even if the grain texture is still in
// flight. Two triangles below the lowest point of the detailed snowfield
// stay with the district and don't have to be rebuilt on a purchase.
#[cfg(target_arch = "wasm32")]
pub(super) fn snow_base(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    parent.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(480., 440.))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: WEB_SNOW,
            perceptual_roughness: 0.86,
            reflectance: 0.31,
            ..default()
        })),
        Transform::from_xyz(0., -0.24, -48.),
        bevy::light::NotShadowCaster,
        Pickable::IGNORE,
    ));
}

pub(in crate::live) fn snowpack(server: &AssetServer) -> StandardMaterial {
    StandardMaterial {
        base_color: if cfg!(target_arch = "wasm32") {
            WEB_SNOW
        } else {
            Color::WHITE
        },
        perceptual_roughness: 0.86,
        reflectance: 0.31,
        ..masonry(server, "snow")
    }
}

pub(super) fn build(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    grid: &SiteGrid,
    center: impl Fn(i32, i32) -> Vec3,
) {
    let snow = materials.add(snowpack(server));
    let mut set = Resort {
        parent,
        meshes,
        materials,
        server,
        snow,
    };
    mountain::build(&mut set);
    let mut fixed = Block::default();
    let mut drifts = Surface::default();
    plaza::build(&mut set, &mut fixed, &mut drifts, grid, &center);
    lodge::build(&mut set, &mut fixed, &mut drifts);
    trail::build(&mut fixed, &mut drifts);
    village::build(&mut set, &mut drifts);
    sport::build(&mut set, &mut fixed);
    forest::build(&mut set, grid, center);
    set.drift(drifts);
    set.bake(fixed);
}

/// Oriented beam with a rectangular cross-section. Ends are specified in
/// world space so braces and roof members always meet at the same joint.
fn beam(batch: &mut Batch, a: Vec3, b: Vec3, width: f32, depth: f32, col: u32) {
    let d = b - a;
    batch.add(
        Cuboid::default().into(),
        (a + b) * 0.5,
        vec3(width, depth, d.length()),
        Quat::from_rotation_arc(Vec3::Z, d.normalize()),
        col,
    );
}

fn ramp(start: f32, end: f32, v: f32) -> f32 {
    let t = ((v - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A plough drops a scalloped windrow. A soft shoulder catches the light
/// along the top. Taper both ends into the grade and leave the paths open.
fn bank(dst: &mut Surface, a: Vec3, b: Vec3, radius: f32, h: f32) {
    let dir = (b - a).normalize();
    let side = Vec3::Y.cross(dir);
    let n = (a.distance(b) / 0.55).ceil() as i32;
    let mut last = [Vec3::ZERO; 9];
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let p = a.lerp(b, u);
        let t = p.x * 2.1 + p.z * 2.73;
        let end = ramp(0., 1.7, (i.min(n - i)) as f32);
        let ring = std::array::from_fn(|j| {
            let s = j as f32 * 0.25 - 1.;
            let a = t * 1.04 + s * 1.8;
            let x = radius * (s * (0.93 + 0.094 * a.cos()) + 0.084 * (t * 0.618).sin());
            let y = (1. - s * s).max(0.).powf(0.76)
                * h
                * (1. + 0.106 * a.sin() + 0.061 * (t * 0.3).sin());
            p + side * x + Vec3::Y * (y * end - 0.063)
        });
        if i > 0 {
            for j in 0..8 {
                let v = 0.92 + 0.068 * (t * 0.7 + j as f32).cos();
                dst.quad(
                    [last[j], ring[j], ring[j + 1], last[j + 1]],
                    [linear(SNOW) * v; 4],
                );
            }
        }
        last = ring;
    }
}
