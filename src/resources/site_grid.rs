//! Campaign pricing for equipment on the shared physical grid.
use super::{BuildTool, GameState};
use bevy::prelude::Entity;
pub use kwt_engine::grid::*;

pub(crate) fn cost_basis(item: SaleTarget, destroyed: impl Fn(Entity) -> bool) -> i32 {
    if item.transformer.is_some_and(destroyed) {
        return 0;
    }
    let base = match item.equipment {
        Equipment::Canopy => return BuildTool::canopy_cost_for_span(item.span),
        Equipment::Charger(model) => Equipment::Charger(model.cabinet()),
        other => other,
    };
    BuildTool::all_placeables()
        .iter()
        .find(|tool| tool.equipment() == Some(base))
        .map_or(0, BuildTool::cost)
}

pub(crate) trait EquipmentResale {
    fn equipment_resale(&self, destroyed: impl Fn(Entity) -> bool) -> f32;
}

impl EquipmentResale for SiteGrid {
    fn equipment_resale(&self, destroyed: impl Fn(Entity) -> bool) -> f32 {
        self.installed_equipment()
            .map(|item| GameState::build_refund(cost_basis(item, &destroyed)) as f32)
            .sum()
    }
}
