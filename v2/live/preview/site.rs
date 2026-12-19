//! A one-shot import into a normal company. The authored map supplies bay
//! geometry, the usual grid sync creates the equipment and indexes its IDs.
use super::{Opening, Plan};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{Charger, ChargerType, FaultType, VehicleType},
    resources::*,
    states::AppState,
    systems::{GameSystemSet, garage::electrical::Electrical},
};
use serde::Deserialize;

mod layout;
mod sessions;
pub(in crate::live) use layout::catalog;

#[cfg(target_arch = "wasm32")]
pub(super) fn from_browser() -> Option<Seed> {
    let window = web_sys::window()?;
    let json = js_sys::Reflect::get(&window, &"kwSiteOpening".into())
        .ok()?
        .as_string()?;
    // The launcher projects and validates the fields before starting Wasm.
    serde_json::from_str(&json).ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn quick_charge() -> Seed {
    let layout = catalog()
        .iter()
        .find(|layout| layout.id == "quick-charge")
        .expect("Quick Charge Express sample in the built-in catalog");
    layout.example(layout.sample)
}

pub(in crate::live) fn install(app: &mut App, seed: Seed) {
    super::start(app, seed.opening());
    app.init_resource::<crate::live::ViewMode>()
        .world_mut()
        .resource_mut::<crate::live::ViewMode>()
        .opening_row = true;
    // Initialize the clock before the first frame of a direct opening.
    app.world_mut()
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::RealTime);
    #[cfg(target_arch = "wasm32")]
    crate::live::people::install_walkers(app);
}

pub(super) fn register(app: &mut App) {
    app.add_systems(OnExit(AppState::Loading), site_controls.after(super::equip));
    app.add_systems(
        Update,
        (layout::overhead, sessions::resume)
            .chain()
            .after(GameSystemSet::GridSync)
            .before(GameSystemSet::DriverSpawn)
            .run_if(in_state(AppState::Playing))
            .run_if(resource_exists::<Pending>),
    );
}

fn site_controls(
    pending: Option<Res<Pending>>,
    mut controls: Query<&mut Node, With<crate::live::deck::SiteControl>>,
) {
    for mut node in &mut controls {
        node.display = if pending.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
}

#[derive(Resource)]
struct Pending {
    site: SiteId,
    cabinets: Vec<(Position, Row)>,
    generated_from: i32,
}

type Cell = (i32, i32);

#[derive(Deserialize)]
pub(in crate::live) struct Seed {
    name: String,
    layout: String,
    hero: CharacterKind,
    rows: Vec<Row>,
    transformer_kva: Option<f32>,
    traffic: Option<TrafficLevel>,
    #[serde(default)]
    pads: Vec<Cell>,
}

#[derive(Clone, Default, Deserialize)]
struct Row {
    uid: String,
    slot: usize,
    status: String,
    fault: Option<FaultType>,
    capacity: f32,
    #[serde(default)]
    dc: bool,
    leads: Vec<String>,
    head: Option<usize>,
    lead_kw: Option<f32>,
    kw: Option<f32>,
    limit_kw: Option<f32>,
    kwh: Option<f32>,
    soc: Option<f32>,
    capacity_kwh: Option<f32>,
    target_soc: Option<f32>,
    // A fleet provider may know the type for the current session. Ignore
    // newer or vendor-specific types the installed game cannot render.
    #[serde(default, deserialize_with = "vehicle_hint")]
    vehicle_type: Option<VehicleType>,
}

fn vehicle_hint<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<VehicleType>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Clone, Copy, Debug)]
struct Position {
    pad: Cell,
    bay: Cell,
}

impl Seed {
    pub(super) fn populate(&self, site: &mut SiteState, commands: &mut Commands) {
        site.name.clone_from(&self.name);
        site.demand_state.traffic = self.traffic.unwrap_or(TrafficLevel::Low);
        let generated_from = if self.layout == "curbside" {
            0
        } else {
            site.grid.width
        };
        layout::fit(&mut site.grid, &self.layout, self.rows.len());
        let slots = self.positions(&site.grid);
        let mut cabinets = Vec::new();
        for row in &self.rows {
            let Some(&Some(pos)) = row.slot.checked_sub(1).and_then(|i| slots.get(i)) else {
                warn!("No bay for {}", row.uid);
                continue;
            };
            if site
                .grid
                .place_charger(pos.bay.0, pos.bay.1, row.model())
                .is_ok()
            {
                cabinets.push((pos, row.clone()));
            } else {
                warn!("Could not fit {} at {:?}", row.uid, pos.pad);
            }
        }
        self.infrastructure(&mut site.grid, &cabinets);
        if site.grid.width > generated_from {
            // The campaign service entrance was sized for the original lot.
            // The transformer bank is rounded up to available sizes. Do
            // not request a main larger than the game's largest breaker.
            let ac: f32 = cabinets
                .iter()
                .filter(|(_, c)| !c.dc)
                .map(|(_, c)| c.rating())
                .sum();
            site.grid_capacity_kva = site
                .grid_capacity_kva
                .max(site.grid.total_transformer_capacity() + ac)
                .min(Electrical::max_service_kva(site.archetype));
        }
        site.max_vehicles = site.max_vehicles.max(cabinets.len());
        commands.insert_resource(Pending {
            site: site.id,
            cabinets,
            generated_from,
        });
        commands.remove_resource::<Opening>();
    }

    fn opening(self) -> Opening {
        Opening {
            kind: self.kind(),
            hero: self.hero,
            plan: Plan::Import(self),
        }
    }

    fn kind(&self) -> SiteArchetype {
        catalog()
            .iter()
            .find(|entry| entry.id == self.layout)
            .map_or(SiteArchetype::ParkingLot, |entry| entry.map)
    }

    fn infrastructure(&self, grid: &mut SiteGrid, cabinets: &[(Position, Row)]) {
        use SiteArchetype::*;
        if grid.has_transformer() {
            return;
        }
        // Direct AC uses a separate secondary in the game. Count one DC
        // power stage per installed cabinet, even on a dual-cable unit.
        let demand: f32 = cabinets
            .iter()
            .filter_map(|(_, row)| {
                let model = row.model();
                let unit = Charger {
                    charger_type: model.to_charger_type(),
                    tier: model.tier(),
                    rated_power_kw: row.rating(),
                    max_power_kw: row.rating(),
                    ..default()
                };
                (unit.charger_type == ChargerType::DcFast)
                    .then(|| unit.input_kva(unit.rated_power_kw.max(model.power_kw())))
            })
            .sum();
        let mut remaining = self.transformer_kva.unwrap_or(demand);
        if remaining <= 0. {
            return;
        }
        // Start at each authored foundation. A large site may need a bank
        // of units. Additional foundations must pass normal placement rules.
        let (x, y) = match self.kind() {
            ParkingLot | Curbside => (13, 1),
            GasStation => (14, 1),
            FleetDepot => (4, 6),
            Marina => (2, 9),
            Dirtworks => (1, 9),
            Frostpeak => (1, 7),
            ScooterHub => (0, 0),
        };
        let mut tiles: Vec<_> = (0..grid.height)
            .flat_map(|j| (0..grid.width).map(move |i| (i, j)))
            .collect();
        tiles.sort_unstable_by_key(|&(i, j)| ((i - x).abs() + (j - y).abs(), j, i));
        let sizes: Vec<_> = BuildTool::all_placeables()
            .iter()
            .filter_map(BuildTool::transformer_kva)
            .collect();
        for (i, j) in tiles {
            let kva = self.transformer_kva.unwrap_or_else(|| {
                sizes
                    .iter()
                    .copied()
                    .find(|&size| size >= remaining)
                    .unwrap_or_else(|| *sizes.last().unwrap())
            });
            if grid.place_transformer(i, j, kva).is_ok() {
                remaining -= kva;
                if remaining <= 0. {
                    return;
                }
            }
        }
        warn!("No free transformer foundation for {remaining:.0} kVA");
    }

    fn positions(&self, grid: &SiteGrid) -> Vec<Option<Position>> {
        let mut slots: Vec<_> = grid
            .get_parking_bays()
            .into_iter()
            .filter_map(|(x, y)| {
                let (dx, dy) = grid.get_content(x, y).charger_offset()?;
                Some(Position {
                    bay: (x, y),
                    pad: (x + dx, y + dy),
                })
            })
            .collect();
        if self.layout == "curbside" {
            // Walk the two sides in pairs, then move to the next street.
            // Extending a block keeps earlier EVSEs in their original pockets.
            slots.sort_unstable_by_key(layout::street_order);
        } else {
            slots.sort_unstable_by_key(|p| (p.pad, p.bay));
        }
        // An invalid binding stays in the list. Never shift the rest of
        // the cabinets into the wrong CSMS positions to fill that hole.
        self.pads
            .iter()
            .map(|&pad| slots.iter().find(|p| p.pad == pad).copied())
            .chain(
                slots
                    .iter()
                    .filter(|p| !self.pads.contains(&p.pad))
                    .copied()
                    .map(Some),
            )
            .take(slots.len())
            .collect()
    }
}

impl Row {
    fn rating(&self) -> f32 {
        if self.capacity > 0. {
            self.capacity / 1000.
        } else {
            self.model().power_kw()
        }
    }

    fn model(&self) -> ChargerPadType {
        use ChargerPadType::*;
        let nacs = self.leads.iter().any(|l| l == "SAE_J3400");
        let mixed = nacs && self.leads.iter().any(|l| l != "SAE_J3400");
        if self.leads.iter().any(|l| l == "MCS") {
            return MCS1000;
        }
        if !self.dc {
            return if nacs { L2Nacs } else { L2 };
        }
        match self.capacity {
            w if w >= 1_000_000. => MCS1000,
            w if w > 150_000. && mixed => DCFC350Mixed,
            w if w > 150_000. && nacs => DCFC350Nacs,
            w if w > 150_000. => DCFC350,
            _ if mixed => DCFC150Mixed,
            w if w == 100_000. && nacs => DCFC100Nacs,
            _ if nacs => DCFC150Nacs,
            w if w <= 50_000. => DCFC50,
            100_000. => DCFC100,
            _ => DCFC150,
        }
    }

    fn head(&self, unit: &Charger) -> usize {
        let active = self.head.and_then(|i| self.leads.get(i));
        if unit.lead_set().mixed() {
            usize::from(active.is_some_and(|s| s == "SAE_J3400"))
        } else {
            self.head.unwrap_or_default().min(unit.lead_count() - 1)
        }
    }

    fn vehicle(&self, site: &SiteState, bay: Cell) -> VehicleType {
        use VehicleType::*;
        if let Some(kind) = self.vehicle_type {
            return kind;
        }
        match site.grid.get_content(bay.0, bay.1) {
            TileContent::BoatSlip => Speedboat,
            TileContent::CamperBay => CamperVan,
            TileContent::QuarryBay => VehicleType::QUARRY_FLEET[(self.slot - 1) % 4],
            TileContent::SledBay => Snowmobile,
            _ if self.model() == ChargerPadType::MCS1000 => Semi,
            _ if site.archetype == SiteArchetype::FleetDepot => {
                [Semi, Bus, Tractor][(self.slot - 1) % 3]
            }
            _ if site.archetype == SiteArchetype::ScooterHub => {
                [Motorcycle, Scooter][self.slot % 2]
            }
            _ => [Sedan, Crossover, Suv, Pickup, Compact][(self.slot - 1) % 5],
        }
    }
}

#[cfg(test)]
mod tests;
