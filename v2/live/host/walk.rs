//! Supply the live scene's obstacles to the game's shared walking grid.
use super::*;
use crate::live::{terrain, traffic};
pub(in crate::live) use kilowatt_tycoon::helpers::footpaths::{length, service_speed, step};
use kilowatt_tycoon::{
    components::{Driver, VehicleType},
    helpers::{
        SiteProjection,
        footpaths::{Footpaths, RESPONSE_RUN},
    },
    resources::SiteArchetype,
};
mod travel;
pub(in crate::live) use travel::{Travel, TravelView};

#[derive(Clone, Deref, DerefMut)]
pub(in crate::live) struct Floor(Footpaths);

impl Floor {
    pub fn new(scene: &Scene, site: &SiteState) -> Self {
        let projection = SiteProjection {
            center: scene.center - site.world_offset(),
        };
        let locker = crate::live::cart::Stop::locker(scene, site).counter();
        let mut floor = Footpaths::new(site, projection, locker.translation.xz());
        if site.archetype == SiteArchetype::Frostpeak {
            terrain::snowbanks(
                &site.grid,
                |x, y| projection.scene(SiteGrid::grid_to_world(x, y), 0.),
                |bank| {
                    let (p, size) = bank.footprint();
                    floor.obstacle(p, size);
                },
            );
        }
        Self(floor)
    }

    pub(super) fn vehicle(&mut self, kind: VehicleType, pose: &Transform) {
        if kind != VehicleType::Speedboat {
            self.0.vehicle(pose, traffic::bounds(kind));
        }
    }

    pub fn traffic(
        &mut self,
        poses: &traffic::Poses,
        drivers: &Query<&Driver>,
        handling: &crate::live::handling::Handling,
    ) {
        for (id, pose) in &poses.body {
            let Ok(driver) = drivers.get(*id) else {
                continue;
            };
            self.vehicle(driver.vehicle_type, pose);
        }
        for person in handling.waiting_drivers() {
            self.customer(person);
        }
    }

    #[cfg(test)]
    pub(super) fn check_buildable(&self, scene: &Scene, site: &SiteState, entrance: Vec2) {
        use kilowatt_tycoon::resources::TileContent;
        for ((x, y), tile) in site.grid.iter_tiles() {
            if tile.is_locked || !matches!(tile.content, TileContent::Grass | TileContent::Empty) {
                continue;
            }
            let p = scene
                .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                .xz();
            assert!(
                self.reachable(entrance, p),
                "unreachable open ground at {} {x},{y} {p:?}",
                site.name
            );
        }
    }
}
