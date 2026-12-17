//! The permanent works. Machinery, rock faces and haul roads live with the
//! district, so rebuilding a charger doesn't regenerate or reset the pit.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

mod apron;
mod dispatch;
mod landform;
pub(in crate::live) use landform::aggregate::{self, windrow};
mod operations;
mod plant;
mod power;
mod service;
mod substation;

pub(super) fn install(app: &mut App) {
    operations::install(app);
    dispatch::install(app);
    power::install(app);
    app.add_systems(Update, service::park);
}

const YELLOW: u32 = 0xf8af2d;
const INK: u32 = 0x242d30;
const IRON: u32 = 0x495256;
const TIN: u32 = 0x98a1a4;
const RUST: u32 = 0x9e4529;
const SIDES: [f32; 2] = [-1., 1.];

pub(super) struct Yard<'a, 'b> {
    pub parent: &'a mut ChildSpawnerCommands<'b>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub server: &'a AssetServer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lane {
    bay: Vec3,
    pad: (i32, i32),
    base: Vec3,
}

// The permanent apron belongs to the lease, including while the site
// has zero installed units. Only its signal colours depend on equipment.
fn layout(grid: &SiteGrid, center: impl Fn(i32, i32) -> Vec3) -> Vec<Lane> {
    let mut lanes = grid
        .iter_tiles()
        .filter_map(|((x, y), tile)| {
            if tile.content != QuarryBay {
                return None;
            }
            let (dx, dy) = tile.content.charger_offset()?;
            let pad = (x + dx, y + dy);
            Some(Lane {
                bay: center(x, y).with_y(0.),
                pad,
                base: center(pad.0, pad.1).with_y(0.),
            })
        })
        .collect::<Vec<_>>();
    lanes.sort_by_key(|lane| lane.pad);
    lanes
}

impl Yard<'_, '_> {
    pub(super) fn build(
        &mut self,
        b: &mut Block,
        trees: &mut streets::Trees,
        lamps: &mut Vec<Vec3>,
        grid: &SiteGrid,
        center: impl Fn(i32, i32) -> Vec3,
    ) {
        let lanes = layout(grid, center);
        let points = lanes.iter().map(|lane| lane.bay).collect::<Vec<_>>();
        landform::build(self, trees, &points);
        // A small, sheltered windbreak along the site office. Its roots
        // sit outside the lease, clear of both gates and the service road.
        let mut rng = StdRng::seed_from_u64(13715);
        for (i, (x, z)) in [
            (-74.21, 19.1),
            (-77.72, 15.1),
            (-80.41, 19.53),
            (-84.37, 17.38),
            (-85.16, 12.7),
            (-73.38, 14.344),
        ]
        .into_iter()
        .enumerate()
        {
            let p = vec3(x, 0., z);
            trees.plant(p, &mut rng, SiteArchetype::Dirtworks, i);
            for offset in [Vec3::ZERO, Vec3::X, Vec3::Z] {
                forecourt::turf(b, &mut rng, p + offset, 3.2, SiteArchetype::Dirtworks, true);
            }
        }
        apron::build(b, &points);
        substation::build(self, b);
        crate::live::dirtworks::film::facilities(b);
        let lenses = dispatch::build(self, b, lamps, &lanes);
        for (i, &lane) in lanes.iter().enumerate() {
            power::gantry(self, b, lane, i + 1, lamps, &lenses);
        }
        plant::build(b, lamps);
        service::build(self, b, lamps);
        operations::spawn(self);
    }

    fn surface(&mut self, mesh: Mesh, material: StandardMaterial) {
        self.parent.spawn((
            Mesh3d(self.meshes.add(mesh)),
            MeshMaterial3d(self.materials.add(material)),
        ));
    }
}

// Axial beam with a rectangular cross-section. Use rectangular tubes for
// long spans so the plant reads clearly even from the management camera.
fn beam(batch: &mut Batch, a: Vec3, b: Vec3, w: f32, h: f32, tint: u32) {
    let delta = b - a;
    batch.add(
        Cuboid::default().into(),
        a.midpoint(b),
        vec3(w, h, delta.length()),
        Quat::from_rotation_arc(Vec3::Z, delta.normalize()),
        tint,
    );
}

fn stripe(b: &mut Block, p: Vec3, size: Vec2, yaw: f32, tint: u32) {
    b.paint.add(
        Cuboid::default().into(),
        p,
        vec3(size.x, 0.003, size.y),
        Quat::from_rotation_y(yaw),
        tint,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::ChargerPadType;

    #[test]
    fn fixed_works_exist_before_installation_and_survive_a_partial_fit_out() {
        let mut grid = SiteGrid::new(30, 21);
        let project = |x, y| vec3(x as f32 * 4. - 58., 0., 40. - y as f32 * 4.);
        for x in [5, 9, 13, 17, 21, 25] {
            grid.get_tile_mut(x, 10).unwrap().content = QuarryBay;
            grid.get_tile_mut(x - 1, 10).unwrap().content = ChargerPad;
        }
        let vacant = layout(&grid, project);
        assert_eq!(vacant.len(), 6);
        assert!(grid.get_charger_bays().is_empty());
        for (index, lane) in vacant.iter().enumerate() {
            assert_eq!(lane.bay - lane.base, Vec3::X * 4.);
            assert_eq!(lane.pad, (index as i32 * 4 + 4, 10));
        }
        assert!(grid.place_charger(13, 10, ChargerPadType::L2).is_err());
        grid.place_charger(13, 10, ChargerPadType::DCFC350).unwrap();
        grid.place_charger(25, 10, ChargerPadType::DCFC150).unwrap();
        assert_eq!(grid.get_charger_bays().len(), 2);
        assert_eq!(layout(&grid, project), vacant);
    }
}
