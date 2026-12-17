//! Reuse the site's normal office and welfare facilities. Only on a
//! rehearsal do their individual panels have moving transforms.
use super::blocking::*;
use super::*;
use crate::live::{
    scenery::{Batch, Block, IVORY, STEEL, WOOD, bake},
    terrain::decal,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod aftermath;
mod dispatcher;
mod laydown;
mod office;
pub(super) mod pat;
mod portal;
mod staff;
pub(super) use dispatcher::position as clerk;
mod props;
pub(super) use props::move_hands;
pub(super) use staff::animate;
const INK: u32 = 0x222b30;
const TIN: u32 = 0xa4adb1;
const TEAL: u32 = 0x336969;
const GOLD: u32 = 0xf7ae21;
const WHITE: u32 = 0xe9e5d9;
const SIDES: [f32; 2] = [-1., 1.];

#[derive(Component, Clone, Copy)]
pub(super) enum Piece {
    Plastic(portal::Part),
    Panel(office::Part),
    Key,
    Page(usize),
    Blade,
    Grade,
    Spill(f32),
    Scree(usize),
    OfficeLight,
}

fn parts() -> impl Iterator<Item = (Piece, Block)> {
    portal::parts()
        .into_iter()
        .map(|(kind, b)| (Piece::Plastic(kind), b))
        .chain(
            office::parts()
                .into_iter()
                .map(|(kind, b)| (Piece::Panel(kind), b)),
        )
}

// The same geometry is one material batch per finish for regular play.
pub(in crate::live) fn facilities(site: &mut Block) {
    for (piece, part) in parts() {
        let transform = match piece {
            Piece::Plastic(kind) => Transform::from_xyz(-63.61, 0., 17.76) * kind.local(0.),
            Piece::Panel(kind) => Transform::from_xyz(-68.819, 0., 17.45) * kind.local(0.),
            _ => unreachable!(),
        };
        for (target, piece) in [
            (&mut site.walls, part.walls),
            (&mut site.fixtures, part.fixtures),
            (&mut site.paint, part.paint),
            (&mut site.glass, part.glass),
            (&mut site.windows, part.windows),
            (&mut site.lights, part.lights),
        ] {
            if let Some(mut mesh) = piece.0 {
                mesh.transform_by(transform);
                if let Some(batch) = &mut target.0 {
                    batch.merge(&mesh).expect("fixture batch");
                } else {
                    target.0 = Some(mesh);
                }
            }
        }
    }
}

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut storage = Block::default();
    laydown::build(&mut storage);
    bake(storage, root, meshes, materials, server);
    staff::cast(root, meshes, materials, server);
    aftermath::build(root, meshes, materials, server);
    let contacts = office::Contacts::new(meshes, materials, server);
    for (piece, part) in parts() {
        root.spawn((piece, Transform::IDENTITY, Visibility::Hidden))
            .with_children(|p| {
                if let Piece::Panel(section) = piece {
                    contacts.add(p, section);
                }
                bake(part, p, meshes, materials, server);
            });
    }
    root.spawn((
        Piece::Key,
        Transform::IDENTITY,
        SpotLight {
            intensity: 173_000.,
            color: Color::srgb_u8(255, 239, 218),
            range: 4.8,
            radius: 0.66,
            inner_angle: 0.39,
            outer_angle: 0.88,
            ..default()
        },
    ));
}

fn around(p: Vec3, q: Quat) -> Transform {
    Transform::from_translation(p - q * p).with_rotation(q)
}

fn plank(f: &mut Batch, from: Vec3, to: Vec3, w: f32, h: f32, tint: u32) {
    let d = to - from;
    f.add(
        Cuboid::default().into(),
        from.midpoint(to),
        vec3(w, h, d.length()),
        Quat::from_rotation_arc(Vec3::Z, d.normalize()),
        tint,
    );
}

impl Piece {
    fn stage(self, take: &Take) -> Option<Transform> {
        let t = take.time;
        match self {
            Self::Plastic(kind) if t < WALK => {
                Some(Transform::from_translation(WC) * kind.local(t))
            }
            Self::Panel(kind) => Some(office::origin(t) * kind.local(t)),
            Self::Page(i) => aftermath::page(i, t),
            Self::Blade => aftermath::earth(t, false),
            Self::Grade => aftermath::earth(t, true),
            Self::Spill(side) => aftermath::shoulder_pile(t, side),
            Self::Scree(i) => aftermath::rolling(i, t),
            Self::OfficeLight if t < HIT + 0.052 => {
                Some(office::origin(t) * Transform::from_xyz(0.804, 2.811, 0.646))
            }
            Self::Key => {
                let target = take.mark().0.translation + Vec3::Y * 1.36;
                let eye = target + vec3(if t >= CHARGE { -0.678 } else { 0.892 }, 0.772, 1.766);
                Some(Transform::from_translation(eye).looking_at(target, Vec3::Y))
            }
            _ => None,
        }
    }
}

pub(super) fn move_props(
    take: Res<Take>,
    mut dust: Query<(&ChildOf, &mut crate::live::response::Dust)>,
    mut props: Query<(&Piece, &mut Transform, &mut Visibility)>,
) {
    for (parent, mut dust) in &mut dust {
        if Some(parent.parent()) == take.scene {
            aftermath::dust(take.time, &mut dust);
        }
    }
    for (&piece, mut pose, mut show) in &mut props {
        if let Some(at) = piece.stage(&take) {
            pose.set_if_neq(at);
            show.set_if_neq(Visibility::Inherited);
        } else {
            show.set_if_neq(Visibility::Hidden);
        }
    }
}
