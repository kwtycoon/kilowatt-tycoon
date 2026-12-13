//! Physical installations shared by live construction, saved sites and native worlds.
use crate::{
    charger::Charger,
    grid::{ChargerPadType, Equipment, SiteGrid, TileContent},
    power::Transformer,
    site::{BelongsToSite, SiteId},
};
use bevy::prelude::*;
use std::collections::HashMap;

/// Track the purchased pad independently of the exact nameplate. A
/// 120 kW unit on the 150 kW model must survive unrelated grid edits.
#[derive(Component)]
pub struct InstalledPad(ChargerPadType);

/// Resource tracking last processed grid revision per site for charger sync.
/// Systems use this to detect when the grid has changed and needs re-sync.
#[derive(Resource, Default)]
pub struct ChargerSyncRevision(pub HashMap<SiteId, u64>);

/// Resource tracking last processed grid revision per site for transformer sync.
#[derive(Resource, Default)]
pub struct TransformerSyncRevision(pub HashMap<SiteId, u64>);

/// Result of computing transformer diff between grid and existing entities.
#[derive(Debug, Default)]
pub struct TransformerDiff {
    /// Transformer entities to despawn (no longer in grid)
    pub to_despawn: Vec<((i32, i32), Entity)>,
    /// Transformer placements to spawn (new in grid): (pos, kva)
    pub to_spawn: Vec<((i32, i32), f32)>,
}

/// Result of computing charger diff between grid and existing entities.
/// This is a pure data structure for testability.
#[derive(Debug, Default)]
pub struct ChargerDiff {
    /// Positions where chargers should be despawned (no longer in grid)
    pub to_despawn: Vec<((i32, i32), Entity)>,
    /// Positions where chargers should be spawned (new in grid)
    pub to_spawn: Vec<(i32, i32, ChargerPadType)>,
}

/// Compute the diff between desired charger positions (from grid) and existing charger entities.
/// Pure function - no ECS side effects, can be unit tested.
pub fn compute_charger_diff(
    grid: &SiteGrid,
    existing_positions: &HashMap<(i32, i32), Entity>,
) -> ChargerDiff {
    use std::collections::HashSet;

    // Collect desired charger positions from grid
    let desired_chargers: HashSet<(i32, i32)> = grid
        .iter_tiles()
        .filter_map(|((x, y), tile)| {
            if tile.content == TileContent::ChargerPad && tile.charger_type.is_some() {
                Some((x, y))
            } else {
                None
            }
        })
        .collect();

    let mut diff = ChargerDiff::default();

    // Find chargers to despawn (exist but no longer in grid)
    for (&pos, &entity) in existing_positions {
        if !desired_chargers.contains(&pos) {
            diff.to_despawn.push((pos, entity));
        }
    }

    // Find chargers to spawn (in grid but don't exist)
    for &(x, y) in &desired_chargers {
        if !existing_positions.contains_key(&(x, y))
            && let Some(tile) = grid.get_tile(x, y)
            && let Some(charger_type) = tile.charger_type
        {
            diff.to_spawn.push((x, y, charger_type));
        }
    }

    // Simultaneous placements (e.g. a template) must advertise stable local
    // IDs regardless of the random iteration order of the position set.
    diff.to_spawn.sort_unstable_by_key(|&(x, y, _)| (y, x));
    diff
}

/// Compute the diff between desired transformer positions (from grid) and existing
/// transformer entities. Pure function for testability.
pub fn compute_transformer_diff(
    grid: &SiteGrid,
    existing_positions: &HashMap<(i32, i32), Entity>,
) -> TransformerDiff {
    use std::collections::HashSet;

    let desired: HashSet<(i32, i32)> = grid.transformers.iter().map(|t| t.pos).collect();

    let mut diff = TransformerDiff::default();

    for (&pos, &entity) in existing_positions {
        if !desired.contains(&pos) {
            diff.to_despawn.push((pos, entity));
        }
    }

    for tp in &grid.transformers {
        if !existing_positions.contains_key(&tp.pos) {
            diff.to_spawn.push((tp.pos, tp.kva));
        }
    }

    diff
}

impl SiteGrid {
    pub fn can_place_booster(&self, x: i32, y: i32) -> bool {
        // Pavement can be locked in the map. A mast only covers it. On
        // unpaved lots use the same free ground as other new structures.
        self.is_valid(x, y)
            && (x, y) != self.entry_pos
            && (x, y) != self.exit_pos
            && !self.waiting_spaces.contains(&(x, y))
            && self.get_tile(x, y).is_some_and(|tile| {
                tile.charger_type.is_none()
                    && (tile.content == TileContent::Lot
                        || (!tile.is_locked
                            && matches!(tile.content, TileContent::Grass | TileContent::Empty)))
            })
            && self.charger_bay_for_pad(x, y).is_none()
    }

    pub fn has_booster_space(&self) -> bool {
        self.iter_tiles()
            .any(|((x, y), _)| self.can_place_booster(x, y))
    }

    /// Chargers are placed by bay, other equipment by anchor position.
    pub fn install(&mut self, x: i32, y: i32, item: Equipment) -> Result<(), String> {
        match item {
            Equipment::Charger(model) => self.place_charger(x, y, model),
            Equipment::Transformer(kva) => self.place_transformer(x, y, kva),
            Equipment::Solar => self.place_solar(x, y),
            Equipment::Canopy => self.place_photovoltaic_canopy(x, y).map(|_| ()),
            Equipment::Battery => self.place_battery(x, y),
            Equipment::Security => self.place_security_system(x, y),
            Equipment::Booster => {
                if !self.can_place_booster(x, y) {
                    return Err(
                        "RF booster needs free ground or pavement away from charger pads".into(),
                    );
                }
                let tile = self.get_tile_mut(x, y).expect("checked booster position");
                tile.covered_surface = Some(tile.content);
                tile.content = TileContent::BoosterPad;
                self.mark_changed();
                Ok(())
            }
            Equipment::Amenity(kind) => self.place_amenity(x, y, kind),
        }
    }

    pub fn install_at_pad(&mut self, pad: (i32, i32), model: ChargerPadType) -> Result<(), String> {
        let (x, y) = self
            .charger_bay_for_pad(pad.0, pad.1)
            .ok_or("No free bay for charger pad")?;
        self.install(x, y, Equipment::Charger(model))
    }
}

/// Physical options for one new cabinet, bound to the purchased pad and model.
/// A refit never changes the options on retained equipment.
#[derive(Clone, Copy, Debug)]
pub struct ChargerSetup {
    pub pad: (i32, i32),
    pub model: ChargerPadType,
    pub finish: u8,
    pub swivel: bool,
    pub video_ad_enabled: bool,
}

impl<O> Charger<O> {
    /// Fit only the leads that exist on this model.
    pub fn fit_cable_kit(&mut self, finish: u8, swivel: bool) {
        self.connectors.finish = if finish <= 2 { finish } else { 0 };
        let count = self.lead_count();
        self.connectors.reinforced_guide = std::array::from_fn(|i| swivel && i < count);
    }

    /// Factory configuration. The host may fit a purchased kit before spawning.
    pub fn from_pad(pad: (i32, i32), model: ChargerPadType, number: u64) -> Self {
        Self {
            id: format!("chg_{number:02}"),
            name: format!("Charger {number}"),
            charger_type: model.to_charger_type(),
            leads: Some(model.lead_set()),
            max_power_kw: model.power_kw(),
            rated_power_kw: model.power_kw(),
            grid_position: Some(pad),
            tier: model.tier(),
            connector_jam_chance: 0.002,
            ..default()
        }
    }
}

/// The root and local identity of one site in this world.
#[derive(Clone, Copy)]
pub struct SiteInstallation {
    pub site_id: SiteId,
    pub root: Entity,
}

impl SiteInstallation {
    /// Simulation transforms are relative to this root. Visibility belongs to the host.
    pub fn spawn(commands: &mut Commands, site_id: SiteId, offset: Vec2) -> Self {
        let root = commands
            .spawn((
                crate::site::SiteRoot::new(site_id),
                Transform::from_translation(offset.extend(0.)),
            ))
            .id();
        Self { site_id, root }
    }

    /// Retain the physical model independently of custom nameplate ratings.
    /// A purchase between syncs replaces even a cabinet of the same model.
    pub fn reconcile_chargers<'a, O: 'a, I, P>(
        self,
        commands: &mut Commands,
        grid: &SiteGrid,
        existing: I,
        purchased: P,
    ) -> impl Iterator<Item = (ChargerPadType, Charger<O>)> + use<O, I, P>
    where
        I: IntoIterator<
            Item = (
                Entity,
                &'a Charger<O>,
                &'a BelongsToSite,
                Option<&'a InstalledPad>,
            ),
        >,
        P: Fn((i32, i32)) -> bool,
    {
        let mut next = 1_u64;
        let mut positions = HashMap::new();
        for (entity, unit, owner, installed) in existing {
            if owner.site_id != self.site_id {
                continue;
            }
            if let Some(number) = unit
                .id
                .strip_prefix("chg_")
                .and_then(|id| id.parse::<u32>().ok())
            {
                next = next.max(u64::from(number) + 1);
            }
            let Some(pos) = unit.grid_position else {
                continue;
            };
            let changed = grid
                .get_tile(pos.0, pos.1)
                .and_then(|t| t.charger_type)
                .is_some_and(|model| {
                    installed.map_or_else(
                        || model.power_kw() != unit.rated_power_kw,
                        |old| old.0 != model,
                    )
                });
            if purchased(pos) || changed {
                commands.entity(entity).try_despawn();
            } else {
                positions.insert(pos, entity);
            }
        }
        let diff = compute_charger_diff(grid, &positions);
        for (_, entity) in diff.to_despawn {
            commands.entity(entity).try_despawn();
        }
        diff.to_spawn
            .into_iter()
            .zip(next..)
            .map(|((x, y, model), number)| (model, Charger::from_pad((x, y), model, number)))
    }

    /// The same binding is used for a new cabinet and a restored one.
    pub fn spawn_charger<O: Send + Sync + 'static>(
        self,
        commands: &mut Commands,
        model: ChargerPadType,
        charger: Charger<O>,
    ) -> Entity {
        let (x, y) = charger
            .grid_position
            .expect("installed charger has a grid position");
        let position = SiteGrid::grid_to_world(x, y);
        commands
            .spawn((
                ChildOf(self.root),
                charger,
                InstalledPad(model),
                Transform::from_translation(position.extend(5.)),
                BelongsToSite::new(self.site_id),
            ))
            .id()
    }

    pub fn spawn_transformer(
        self,
        commands: &mut Commands,
        grid: &mut SiteGrid,
        transformer: Transformer,
    ) {
        let (x, y) = transformer.grid_pos;
        if transformer.site_id == self.site_id
            && let Some(pad) = grid.get_transformer_at_mut(x, y)
            && pad.kva == transformer.rating_kva
        {
            pad.entity = Some(commands.spawn((transformer, ChildOf(self.root))).id());
        }
    }

    /// A sale clears the placement binding. Rebuilding at the same coordinates
    /// must never transfer the old unit's damage to the new installation.
    pub fn reconcile_transformers<'a>(
        self,
        commands: &mut Commands,
        grid: &mut SiteGrid,
        existing: impl IntoIterator<Item = (Entity, &'a Transformer)>,
    ) {
        let mut positions = HashMap::new();
        for (entity, transformer) in existing {
            if transformer.site_id != self.site_id {
                continue;
            }
            let (x, y) = transformer.grid_pos;
            if let Some(pad) = grid.get_transformer_at(x, y)
                && (pad.entity != Some(entity) || pad.kva != transformer.rating_kva)
            {
                commands.entity(entity).try_despawn();
                continue;
            }
            positions.insert(transformer.grid_pos, entity);
        }
        let diff = compute_transformer_diff(grid, &positions);
        for (_, entity) in diff.to_despawn {
            commands.entity(entity).try_despawn();
        }
        for (grid_pos, rating_kva) in diff.to_spawn {
            self.spawn_transformer(
                commands,
                grid,
                Transformer {
                    site_id: self.site_id,
                    grid_pos,
                    rating_kva,
                    ..default()
                },
            );
        }
    }
}
