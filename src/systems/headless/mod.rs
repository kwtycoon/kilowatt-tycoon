//! Native host for the same station schedule used in traffic regression tests.
//! The host supplies one elapsed interval. No window, renderer or audio plugins.
use super::*;
use crate::components::{
    Charger, ConnectorOperation, ConnectorStandard, Driver, DriverState, PatienceLevel, PlugPhase,
    VehicleType,
};
use crate::events::TransformerWarningEvent;
use crate::resources::*;
use kwt_engine::handling::{Handoff, Timing};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub use super::utility_billing::dirtworks_day::dirtworks_report;
mod contracts;
mod control;
mod network;
mod observe;
mod period;
pub use network::{Command, Network};
mod service;
use control::Binding;
pub use control::Input;
#[cfg(test)]
mod tests;
pub use observe::*;
pub const HZ: u64 = 30;
const DAY: u64 = 86400 * HZ;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    Express,
    Edison,
    FirstStreet,
    /// Fully equipped First Street for sustained native network traffic.
    EightBay,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub site: u32,
    pub layout: Layout,
    /// Seconds since local midnight at tick zero.
    pub start: u32,
    #[serde(default)]
    pub utc_start: u32,
    pub seed: u64,
    pub supervised: bool,
    /// Stop the script after this many ticks. Open visits still run.
    pub arrivals_until: u64,
}

impl Config {
    pub fn new(site: u32, layout: Layout) -> Self {
        Self {
            site,
            layout,
            start: 0,
            utc_start: 0,
            seed: 42,
            supervised: false,
            arrivals_until: if layout == Layout::EightBay {
                20 * HZ
            } else {
                4 * HZ
            },
        }
    }
}

pub struct Station {
    app: App,
    pub config: Config,
    pub tick: u64,
    pub periods: Vec<UtilityMeter>,
    carry: period::Carry,
}

impl Station {
    pub fn new(config: Config) -> Self {
        use ChargerPadType::*;
        let mut site = station::load_site(
            if matches!(config.layout, Layout::FirstStreet | Layout::EightBay) {
                SiteArchetype::ParkingLot
            } else {
                SiteArchetype::GasStation
            },
        );
        site.id = SiteId(config.site);
        site.demand_state.enabled = false;
        let units = match config.layout {
            Layout::Express => vec![((2, 1), DCFC150), ((4, 1), DCFC150)],
            Layout::Edison => {
                site.grid_capacity_kva = 180.;
                vec![((2, 1), DCFC150Mixed), ((4, 1), DCFC150Nacs)]
            }
            Layout::EightBay => {
                let mut pads: Vec<_> = site
                    .grid
                    .get_parking_bays()
                    .into_iter()
                    .map(|(x, y)| {
                        let (dx, dy) = site
                            .grid
                            .get_content(x, y)
                            .charger_offset()
                            .expect("bay without pad");
                        ((x + dx, y + dy), DCFC50)
                    })
                    .collect();
                pads.sort_by_key(|(pad, _)| *pad);
                assert_eq!(pads.len(), 8);
                site.grid_capacity_kva = 500.;
                pads
            }
            Layout::FirstStreet => {
                site.grid_capacity_kva = 60.;
                let third = site
                    .grid
                    .get_parking_bays()
                    .into_iter()
                    .filter_map(|(x, y)| {
                        let (dx, dy) = site.grid.get_content(x, y).charger_offset()?;
                        Some((x + dx, y + dy))
                    })
                    .filter(|p| ![(4, 5), (8, 9)].contains(p))
                    .min()
                    .unwrap();
                vec![((4, 5), L2), ((8, 9), L2Nacs), (third, L2)]
            }
        };
        let mut app = station::site_app(site, &units, HZ as usize, GameSpeed::Service);
        app.world_mut()
            .resource_mut::<AmbientTrafficTimer>()
            .timer
            .pause();
        app.insert_resource(ScriptRandom(rand::SeedableRng::seed_from_u64(config.seed)))
            .insert_resource(PhysicalConnections)
            .insert_resource(control::Mode(config.supervised))
            .add_systems(PreUpdate, (control::configure, control::refresh).chain())
            .insert_resource(Time::<()>::default())
            .init_resource::<TransformerSyncRevision>()
            .add_message::<TransformerWarningEvent>()
            .add_systems(PreUpdate, sync_transformers_with_grid)
            .add_systems(Update, power_system.in_set(GameSystemSet::PowerUpdate))
            .add_systems(PostUpdate, handle);
        service::install(&mut app);
        observe::install(&mut app, units);
        Self {
            app,
            config,
            tick: 0,
            periods: vec![],
            carry: default(),
        }
    }

    pub fn site(&self) -> &SiteState {
        self.app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
    }
    pub fn observations(&self) -> &Observations {
        self.app.world().resource::<Observations>()
    }
    pub fn set_price(&mut self, price: f32) {
        self.app
            .world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .service_strategy
            .pricing
            .flat
            .price_kwh = price;
    }

    pub fn step(&mut self) {
        let local = (self.tick + self.config.start as u64 * HZ) % DAY;
        // UTC anchors and offsets use whole seconds, so midnight falls on
        // a tick boundary even when a host iteration spans multiple ticks.
        if local == 0 && self.tick > 0 {
            self.midnight();
        }
        let world = self.app.world_mut();
        if let Some(mut limit) = world.get_resource_mut::<kwt_engine::control::ImportLimit>()
            && limit.until.is_some_and(|end| self.tick >= end)
        {
            *limit = default();
        }
        if self.tick < self.config.arrivals_until {
            let mut sites = world.resource_mut::<MultiSiteManager>();
            let site = sites.active_site_mut().unwrap();
            script(site, self.config.layout, self.tick);
        }
        self.tick += 1;
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / HZ as f64));
        let mut clock = world.resource_mut::<GameClock>();
        clock.game_time = (local + 1) as f32 / HZ as f32;
        clock.real_time = clock.game_time;
        clock.total_game_time = (self.tick as f64 / HZ as f64) as f32;
        clock.total_real_time = clock.total_game_time;
        clock.day = self.periods.len() as u32 + 1;
        self.app.update();
        self.reconcile();
        // A native network can run across many shifts. Release consumed
        // manifests while retaining any arrivals waiting for the entry lane.
        if self.tick.is_multiple_of(HZ) {
            let mut sites = self.app.world_mut().resource_mut::<MultiSiteManager>();
            let schedule = &mut sites.active_site_mut().unwrap().driver_schedule;
            if schedule.next_driver_index >= 64 {
                schedule.drivers.drain(..schedule.next_driver_index);
                schedule.next_driver_index = 0;
            }
        }
    }
}

fn script(site: &mut SiteState, layout: Layout, tick: u64) {
    // Stagger heavy waves at tick precision across sites, never by skipping
    // physics. Each physical bay has a distinct customer in each wave.
    let (cycle, count, spacing, offset) = match layout {
        Layout::Express => (90 * HZ, 4, HZ, 0),
        Layout::EightBay => (
            300 * HZ,
            8,
            2 * HZ,
            u64::from(site.id.0).saturating_sub(1) % (2 * HZ),
        ),
        Layout::Edison | Layout::FirstStreet => (300 * HZ, 2, HZ, 0),
    };
    let Some(tick) = tick.checked_sub(offset) else {
        return;
    };
    let local = tick % cycle;
    let i = local / spacing;
    if !local.is_multiple_of(spacing) || i >= count {
        return;
    }
    let n = tick / cycle * count + i;
    let inlet = if matches!(layout, Layout::Edison | Layout::FirstStreet) && i == 1 {
        ConnectorStandard::Nacs
    } else {
        ConnectorStandard::Ccs1
    };
    let vehicle = if i.is_multiple_of(2) {
        VehicleType::Suv
    } else {
        VehicleType::Sedan
    };
    site.driver_schedule.drivers.push(DriverData {
        id: format!("visit-{n:05}"),
        // A physical test vehicle can change cabinets. Its token stays
        // stable and cannot collide with another site's concurrent arrival.
        evcc_id: Some(format!("{:04X}{:08X}", site.id.0, n + 1)),
        vehicle,
        inlet: Some(inlet),
        vehicle_name: format!("{vehicle:?}"),
        arrival_time: 0.,
        target_charger: Some(format!(
            "chg_{:02}",
            if layout == Layout::EightBay {
                i + 1
            } else {
                i % 2 + 1
            }
        )),
        patience: PatienceLevel::High,
        charge_needed_kwh: match layout {
            Layout::Express => 0.35,
            Layout::Edison => 5.,
            Layout::FirstStreet => 0.5,
            Layout::EightBay => 1.5,
        },
        notes: String::new(),
    });
}

fn handle(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    mut drivers: Query<(
        Entity,
        &Driver,
        &mut ConnectorOperation,
        Option<&mut Handoff>,
    )>,
    mut chargers: Query<(&mut Charger, &mut Binding)>,
    decoration: Query<Entity, Or<(With<FloatingMoney>, With<FloatingMoneyText>)>>,
) {
    // No presentation system to expire the campaign's transient celebration.
    for id in &decoration {
        commands.entity(id).try_despawn();
    }
    let maintenance = sites
        .active_site()
        .unwrap()
        .service_strategy
        .maintenance_investment;
    for (id, d, mut op, handoff) in &mut drivers {
        let Ok((mut unit, mut binding)) = chargers.get_mut(op.charger) else {
            commands
                .entity(id)
                .remove::<(ConnectorOperation, Handoff)>();
            continue;
        };
        let Some(mut action) = handoff else {
            binding.attempt += 1;
            // Passenger fixture. At human pace the driver walks to the
            // cabinet and carries the lead to the vehicle inlet.
            commands
                .entity(id)
                .insert(Handoff::new(Timing::new(2.25, 2., 1.5)));
            continue;
        };
        let release = op.should_release(d, &mut action.powered, unit.can_accept_driver());
        if release && unit.connectors.jammed && unit.current_fault.is_none() {
            charger::inject_fault(
                &mut unit,
                crate::components::FaultType::StuckConnector,
                clock.total_game_time,
            );
        }
        let was = op.phase;
        let finished = action.advance(
            &mut op.phase,
            time.delta_secs(),
            release,
            unit.connectors.jammed,
        );
        if was != op.phase && op.phase == PlugPhase::Seated {
            if let Some(head) = unit.head_for(d.port()) {
                unit.mate_connector(head, maintenance);
            } else {
                op.phase = PlugPhase::Returning;
            }
        }
        if op.phase == PlugPhase::Returning && action.cursor <= action.timing.align {
            release_connector(&mut unit, clock.total_game_time);
        }
        if finished {
            commands
                .entity(id)
                .remove::<(ConnectorOperation, Handoff)>();
        }
    }
}
