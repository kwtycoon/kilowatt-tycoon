//! Resolve the same installed asset for the highlight, removal and refund.
//! Canopies and chargers are overlays on protected terrain.
use super::*;
use crate::resources::{BuildTool, Equipment, GameState};

#[derive(Clone, Copy, Debug)]
pub(crate) struct SaleTarget {
    pub anchor: (i32, i32),
    pub dimensions: (i32, i32),
    pub equipment: Equipment,
    transformer: Option<Entity>,
    span: usize,
}

impl SaleTarget {
    fn new(anchor: (i32, i32), equipment: Equipment) -> Self {
        let dimensions = equipment
            .anchor()
            .and_then(|t| t.structure_size())
            .unwrap_or(StructureSize::Single)
            .dimensions();
        Self {
            anchor,
            dimensions,
            equipment,
            transformer: None,
            span: 1,
        }
    }

    fn canopy(c: &PhotovoltaicCanopyPlacement) -> Self {
        Self {
            dimensions: c.footprint_dimensions(),
            span: c.span_chargers,
            ..Self::new(c.footprint_anchor(), Equipment::Canopy)
        }
    }

    /// A new unit can occupy the same pad before the old entity is despawned.
    /// Only the entity linked to this exact installation can mark it as scrap.
    pub fn cost_basis(self, destroyed: impl Fn(Entity) -> bool) -> i32 {
        if self.transformer.is_some_and(destroyed) {
            return 0;
        }
        if self.equipment == Equipment::Canopy {
            BuildTool::canopy_cost_for_span(self.span)
        } else {
            self.equipment.catalog_cost()
        }
    }
}

impl SiteGrid {
    fn structure_at(&self, anchor: (i32, i32)) -> Option<SaleTarget> {
        let (x, y) = anchor;
        let content = self.get_content(x, y);
        // A booster sits on the lot surface. The surface can itself be locked.
        if content == TileContent::BoosterPad {
            return Some(SaleTarget::new(anchor, Equipment::Booster));
        }
        // A damaged or stale anchor must never clear adjoining scenery or
        // another installation. Validate the whole footprint before a sale.
        let size = content.structure_size()?;
        let occupied = content.occupied_variant()?;
        if !self.is_valid_footprint(x, y, size)
            || !Self::get_footprint_tiles(x, y, size).all(|(tx, ty)| {
                self.get_tile(tx, ty).is_some_and(|tile| {
                    !tile.is_locked
                        && ((tx, ty) == anchor
                            || (tile.content == occupied && tile.anchor_pos == Some(anchor)))
                })
            })
        {
            return None;
        }
        let equipment = match content {
            TileContent::TransformerPad => {
                let t = self.get_transformer_at(x, y)?;
                return Some(SaleTarget {
                    transformer: t.entity,
                    ..SaleTarget::new(anchor, Equipment::Transformer(t.kva))
                });
            }
            TileContent::SolarPad if self.solar_positions.contains(&anchor) => Equipment::Solar,
            TileContent::BatteryPad if self.battery_positions.contains(&anchor) => {
                Equipment::Battery
            }
            TileContent::SecurityPad if self.security_system_positions.contains(&anchor) => {
                Equipment::Security
            }
            tile if tile.is_amenity() => {
                let (_, _, kind) = self
                    .amenities
                    .iter()
                    .find(|&&(ax, ay, kind)| (ax, ay) == anchor && kind.tile_content() == tile)?;
                Equipment::Amenity(*kind)
            }
            _ => return None,
        };
        Some(SaleTarget::new(anchor, equipment))
    }

    pub(crate) fn sale_target(&self, x: i32, y: i32) -> Option<SaleTarget> {
        if !self.is_valid(x, y) {
            return None;
        }
        if let Some(canopy) = self.canopy_covering_tile(x, y) {
            return Some(SaleTarget::canopy(canopy));
        }
        if let Some((pad, kind)) = self.charger_for_sale(x, y) {
            return Some(SaleTarget::new(pad, Equipment::Charger(kind)));
        }
        if self.get_content(x, y) == TileContent::BoosterPad {
            return self.structure_at((x, y));
        }
        let (ax, ay) = self.find_anchor(x, y)?;
        let target = self.structure_at((ax, ay))?;
        let (w, h) = target.dimensions;
        ((ax..ax + w).contains(&x) && (ay..ay + h).contains(&y)).then_some(target)
    }

    /// Count each layer once. A panel covering a charger does not replace it.
    pub(crate) fn equipment_resale(&self, destroyed: impl Fn(Entity) -> bool) -> f32 {
        let structures = self
            .iter_tiles()
            .filter(|(_, tile)| tile.content.is_anchor() || tile.content == TileContent::BoosterPad)
            .filter_map(|(pos, _)| self.structure_at(pos));
        let chargers = self
            .get_charger_bays()
            .into_iter()
            .map(|(x, y, kind)| SaleTarget::new((x, y), Equipment::Charger(kind)));
        structures
            .chain(chargers)
            .chain(self.photovoltaic_canopies.iter().map(SaleTarget::canopy))
            .map(|item| GameState::build_refund(item.cost_basis(&destroyed)) as f32)
            .sum()
    }

    /// Sell only installed equipment. Empty ground and map scenery never
    /// fall through to a destructive single-tile removal.
    pub fn sell(&mut self, x: i32, y: i32) -> Result<SellResult, String> {
        self.remove_equipment(x, y)
            .map(|item| match item.equipment {
                Equipment::Canopy => SellResult::SoldPhotovoltaicCanopy(item.span),
                Equipment::Charger(kind) => SellResult::SoldCharger(kind),
                other => SellResult::SoldEquipment(other.anchor().expect("ground equipment")),
            })
    }

    pub(crate) fn remove_equipment(&mut self, x: i32, y: i32) -> Result<SaleTarget, String> {
        let item = self
            .sale_target(x, y)
            .ok_or("No removable equipment here")?;
        let pos = item.anchor;
        if let Some(size) = item
            .equipment
            .anchor()
            .and_then(|tile| tile.structure_size())
        {
            self.remove_multi_tile(pos.0, pos.1, size);
        }
        match item.equipment {
            Equipment::Canopy => {
                self.remove_photovoltaic_canopy_at(x, y)
                    .expect("validated canopy");
            }
            Equipment::Charger(_) => {
                let pad = self.tiles.get_mut(&pos).expect("validated charger");
                if let Some(surface) = pad.charger_surface.take() {
                    pad.content = surface;
                }
                pad.charger_type = None;
                pad.charger_entity = None;
                pad.has_adjacent_charger = false;
                if let Some(bay_pos) = pad.linked_parking_bay.take()
                    && let Some(bay) = self.tiles.get_mut(&bay_pos)
                    && bay.linked_charger_pad == Some(pos)
                {
                    bay.linked_charger_pad = None;
                    bay.has_adjacent_charger = false;
                }
                self.mark_changed();
            }
            Equipment::Booster => self.set_tile_content(x, y, TileContent::Lot),
            Equipment::Transformer(_) => self.transformers.retain(|t| t.pos != pos),
            Equipment::Solar => {
                self.solar_positions.retain(|p| *p != pos);
                self.total_solar_kw = (self.total_solar_kw - GROUND_SOLAR_ARRAY_KW_PEAK).max(0.);
            }
            Equipment::Battery => {
                self.battery_positions.retain(|p| *p != pos);
                self.total_battery_kwh = (self.total_battery_kwh - BATTERY_UNIT_KWH).max(0.);
                self.total_battery_kw = (self.total_battery_kw - BATTERY_UNIT_KW).max(0.);
            }
            Equipment::Security => self.security_system_positions.retain(|p| *p != pos),
            Equipment::Amenity(_) => self.amenities.retain(|&(ax, ay, _)| (ax, ay) != pos),
        }
        Ok(item)
    }
}
