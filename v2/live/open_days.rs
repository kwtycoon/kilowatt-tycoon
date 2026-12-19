//! cargo v2 --verify-3d --verify-open-days
//! Eight consecutive midnight-to-midnight openings on one ordinary account.
//! Only input timing is fixed. The game supplies all customers, drive-bys,
//! diversion rolls, weather, prices, pathfinding and power allocation.

use super::super::{
    Scene,
    deck::Action,
    locations::Destination,
    people::Actors,
    traffic::{Ports, Poses},
};
use bevy::{prelude::*, time::TimeUpdateStrategy};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, DriverState, MovementPhase, VehicleMovement},
    events::ChargingCompleteEvent,
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::{AppState, DayEndContinueButton, day_end::report::DayEndReport},
    systems::{AmbientVehicle, GameSystemSet, validate_placement},
    ui::{self, SecondaryNav as Tab},
};
use std::{collections::HashSet, time::Duration};

struct Station {
    kind: SiteArchetype,
    transformer: Option<(i32, i32)>,
    pads: &'static [(i32, i32)],
}

// Keep this within one account's budget. One fast dispenser can finish
// freight jobs that would time out on a pair of 50 kW dispensers. The
// two mixed-fleet properties need a charger for each separate route.
impl Station {
    fn tool(&self) -> BuildTool {
        match self.kind {
            SiteArchetype::FleetDepot | SiteArchetype::Dirtworks => BuildTool::ChargerDCFC350,
            SiteArchetype::ScooterHub | SiteArchetype::Curbside => BuildTool::ChargerL2,
            _ => BuildTool::ChargerDCFC50,
        }
    }

    fn supply(&self) -> BuildTool {
        match self.kind {
            SiteArchetype::ParkingLot | SiteArchetype::GasStation => BuildTool::Transformer100kVA,
            _ => BuildTool::Transformer500kVA,
        }
    }

    fn equipment_cost(&self) -> i32 {
        self.pads.len() as i32 * self.tool().cost()
            + self.transformer.map_or(0, |_| self.supply().cost())
    }
}

const STATIONS: [Station; 8] = [
    Station {
        kind: SiteArchetype::ParkingLot,
        transformer: Some((13, 1)),
        pads: &[(4, 5)],
    },
    Station {
        kind: SiteArchetype::GasStation,
        transformer: Some((14, 1)),
        pads: &[(2, 1)],
    },
    Station {
        kind: SiteArchetype::FleetDepot,
        transformer: Some((4, 6)),
        pads: &[(6, 16)],
    },
    Station {
        kind: SiteArchetype::ScooterHub,
        transformer: None,
        pads: &[(3, 7), (5, 7), (9, 7), (11, 7), (16, 7), (20, 7)],
    },
    Station {
        kind: SiteArchetype::Marina,
        transformer: Some((2, 9)),
        pads: &[(10, 13), (11, 8)],
    },
    Station {
        kind: SiteArchetype::Dirtworks,
        transformer: Some((1, 9)),
        pads: &[(12, 10)],
    },
    Station {
        kind: SiteArchetype::Frostpeak,
        transformer: Some((1, 7)),
        pads: &[(7, 7), (9, 12)],
    },
    Station {
        kind: SiteArchetype::Curbside,
        transformer: None,
        pads: &[(6, 5), (9, 3)],
    },
];

#[derive(Default, Debug)]
struct Visits {
    hours: u32,
    ambient: HashSet<Entity>,
    procedural: HashSet<Entity>,
    diverted: HashSet<Entity>,
    moving_people: HashSet<Entity>,
    plugged: HashSet<Entity>,
    completed: HashSet<Entity>,
    peak_sessions: usize,
    remaining: usize,
    full_revenue: f32,
    full_energy: f32,
}

#[derive(Resource, Default)]
struct Trial {
    ticks: usize,
    day: usize,
    frame: usize,
    balance: rust_decimal::Decimal,
    reports: usize,
    exiting: bool,
    visits: Visits,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trial>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 30.,
        )))
        .add_systems(
            PreUpdate,
            continue_trial
                .after(bevy::ui::UiSystems::Focus)
                .run_if(in_state(AppState::DayEnd)),
        )
        .add_systems(
            Update,
            drive
                .before(GameSystemSet::TimeUpdate)
                .before(GameSystemSet::BuildInput)
                .before(GameSystemSet::Input),
        )
        .add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set_physical_resolution(1600, 900);
        })
        .add_systems(Last, observe);
}

enum Press {
    Deck(Action),
    Rent,
    Tab(Tab),
    Tool(BuildTool),
}

fn continue_trial(
    test: Res<Trial>,
    mut buttons: Query<(&ComputedNode, &mut Interaction), With<DayEndContinueButton>>,
) {
    if test.reports != test.day {
        return;
    }
    for (layout, mut button) in &mut buttons {
        if layout.size().min_element() > 0. {
            *button = Interaction::Pressed;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut test: ResMut<Trial>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    mut game: ResMut<GameState>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    projection: WorldProjection,
    mut pointer: ResMut<GamePointer>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    mut buttons: Query<(
        &mut Interaction,
        &ComputedNode,
        Option<&Action>,
        Option<&Destination>,
        Option<&ui::SecondaryTabButton>,
        Option<&ui::BuildToolButton>,
        Has<FleetOfferDeclineButton>,
    )>,
) {
    if !matches!(state.get(), AppState::Playing) {
        return;
    }
    *pointer = GamePointer::default();
    // Decline optional contracts. No scheduled fleet vehicle can satisfy
    // the procedural traffic assertions, and no offers cover placement.
    for (mut press, layout, .., decline) in &mut buttons {
        press.set_if_neq(if decline && layout.size().min_element() > 0. {
            Interaction::Pressed
        } else {
            Interaction::None
        });
    }
    if clock.day as usize != test.day {
        assert!(!build.is_open && !clock.day_ending);
        assert_eq!(clock.game_time, 0.);
        test.day = clock.day as usize;
        test.frame = 0;
        test.balance = game.ledger.cash_balance();
        test.visits = Visits::default();
        if test.day == 1 {
            assert_eq!(game.cash, LotTemplate::Large.starting_budget() as f32);
            // Fail before a long run if a new station or a price change
            // has made the shopping list unaffordable.
            let lots = sites.available_sites_list();
            let outlay: f32 = STATIONS
                .iter()
                .map(|plan| {
                    let lot = lots.iter().find(|lot| lot.archetype == plan.kind).unwrap();
                    plan.equipment_cost() as f32 + lot.rent_cost
                })
                .sum();
            assert!(game.cash > outlay, "Opening all stations costs ${outlay}");
            // RandomIncidents is disabled by verify::install. The first-day
            // lesson and connector jams are rolled separately from that set.
            game.first_technician_fault_injected = true;
        }
    }
    test.frame += 1;
    let Some(plan) = STATIONS.get(test.day - 1) else {
        return;
    };
    let tool = plan.tool();
    let place = |pointer: &mut GamePointer, tool, (x, y)| {
        let site = sites.active_site().unwrap();
        assert_eq!(site.archetype, plan.kind);
        assert_eq!(build.selected_tool, tool);
        assert!(validate_placement(&tool, &site.grid, &game, x, y));
        let view = projection.active().expect("3D station camera");
        assert!(view.site.is_some());
        let p = SiteGrid::grid_to_world(x, y) + site.world_offset();
        let screen = view.screen(p.extend(0.), 0.).unwrap();
        assert!(view.world_at(screen).is_some_and(|q| q.distance(p) < 0.2));
        pointer.screen_position = Some(screen);
        pointer.just_pressed = true;
        pointer.just_released = true;
    };
    let press = match test.frame {
        8 if test.day > 1 => Press::Deck(Action::Sites),
        11 | 15 if test.day > 1 => Press::Rent,
        24 => Press::Deck(Action::Open(Tab::BuildChargers)),
        27 if plan.transformer.is_some() => Press::Tab(Tab::BuildInfra),
        30 if plan.transformer.is_some() => Press::Tool(plan.supply()),
        33 => {
            if let Some(pos) = plan.transformer {
                place(&mut pointer, plan.supply(), pos);
            }
            return;
        }
        36 if plan.transformer.is_some() => Press::Tab(Tab::BuildChargers),
        39 => Press::Tool(tool),
        n if (42..42 + plan.pads.len()).contains(&n) => {
            return place(&mut pointer, tool, plan.pads[n - 42]);
        }
        50 => Press::Deck(Action::Speed(GameSpeed::Fast)),
        53 => {
            let site = sites.active_site().unwrap();
            assert_eq!(sites.owned_sites.len(), test.day);
            assert_eq!(site.archetype, plan.kind);
            assert!(site.grid.validate_for_open().can_open);
            assert_eq!(site.grid.get_charger_bays().len(), plan.pads.len());
            assert!(site.driver_schedule.drivers.is_empty() && site.demand_state.enabled);
            assert_eq!(site.demand_state.procedural_counter, 0);
            assert_eq!(
                site.demand_state.base_customers_per_hour,
                base_demand_for_archetype(plan.kind)
            );
            assert_eq!(
                site.demand_state.time_until_next_spawn,
                initial_spawn_delay_for_archetype(plan.kind)
            );
            assert_eq!(clock.game_time, 0.);
            assert_eq!(clock.speed, GameSpeed::Fast);
            let rental = sites
                .available_sites_list()
                .iter()
                .find(|s| s.archetype == plan.kind)
                .unwrap()
                .rent_cost;
            let cost = plan.equipment_cost();
            assert!(game.cash > 0.);
            super::verify_purchase(test.balance, &game, rental, cost);
            for (mut c, owner) in &mut chargers {
                if owner.site_id == site.id {
                    c.connector_jam_chance = 0.;
                }
            }
            println!(
                "Opening day {} at {} with {} chargers and ${:.2} remaining",
                test.day,
                site.name,
                plan.pads.len(),
                game.cash
            );
            Press::Deck(Action::Start)
        }
        _ => return,
    };
    let mut hits = 0;
    for (mut input, layout, action, destination, tab, button, _) in &mut buttons {
        let target = match press {
            Press::Deck(a) => action == Some(&a) && destination.is_none(),
            Press::Rent => destination.is_some_and(|d| d.0 == plan.kind),
            Press::Tab(t) => tab.is_some_and(|entry| entry.tab == t),
            Press::Tool(t) => button.is_some_and(|entry| entry.tool == t),
        };
        if target && layout.size().min_element() > 0. {
            *input = Interaction::Pressed;
            hits += 1;
        }
    }
    assert_eq!(
        hits, 1,
        "missing visible control on day {} frame {}",
        test.day, test.frame
    );
}

#[allow(clippy::too_many_arguments)]
fn observe(
    mut test: ResMut<Trial>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    game: Res<GameState>,
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    scene: Res<Scene>,
    poses: Res<Poses>,
    ports: Res<Ports>,
    people: Res<Actors>,
    ambient: Query<(Entity, &BelongsToSite), With<AmbientVehicle>>,
    drivers: Query<(Entity, &Driver, &VehicleMovement, &BelongsToSite)>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    mut receipts: MessageReader<ChargingCompleteEvent>,
    report: Option<Res<DayEndReport>>,
    mut exit: MessageWriter<AppExit>,
) {
    test.ticks += 1;
    assert!(
        test.ticks < 1400 * (STATIONS.len() + 1) && test.frame < 1400,
        "Open-days test stalled on day {} at {} in {:?}, {} paid visits",
        test.day,
        clock.time_of_day(),
        state.get(),
        test.visits.completed.len()
    );
    if test.day == 0 || !matches!(state.get(), AppState::Playing | AppState::DayEnd) {
        return;
    }
    if test.day > STATIONS.len() {
        if test.exiting {
            return;
        }
        test.exiting = true;
        assert_eq!(test.reports, STATIONS.len());
        assert_eq!(sites.owned_sites.len(), STATIONS.len());
        assert_eq!(game.sessions_completed, sites.total_sessions_all_sites());
        assert!(drivers.is_empty() && ambient.is_empty());
        assert!(
            sites
                .owned_sites
                .values()
                .all(|s| s.sessions_today == 0 && s.total_sessions > 0)
        );
        println!(
            "Verified eight full open days with default demand, {} settled sessions and ${:.2} in charging revenue",
            game.sessions_completed,
            sites.total_revenue_all_sites()
        );
        exit.write(AppExit::Success);
        return;
    }
    let day = test.day;
    if test.frame <= 53 || test.reports == day {
        return;
    }
    let site = sites.active_site().unwrap();
    let visits = &mut test.visits;
    if *state.get() == AppState::DayEnd {
        let report = report.expect("day-end report");
        let record = game.daily_history.records.last().unwrap();
        assert_eq!(report.day as usize, day);
        assert_eq!(record.site_id, site.id);
        assert_eq!(visits.hours, (1 << 24) - 1, "{} skipped hours", site.name);
        let paid = visits.completed.intersection(&visits.procedural).count();
        println!(
            "Day {day} {}: {} demand rolls, {} procedural visits, {} drive-bys, {} conversions, {} moving drivers, {} visible charging, {} peak occupied, {paid} full procedural completions, {} settled including partial, {:.1} kWh, ${:.2} revenue, {} lost",
            site.name,
            site.demand_state.procedural_counter,
            visits.procedural.len(),
            visits.ambient.len(),
            visits.diverted.len(),
            visits.moving_people.len(),
            visits.plugged.len(),
            visits.peak_sessions,
            site.sessions_today,
            site.energy_delivered_kwh_today,
            report.charging_revenue,
            report.sessions_failed_today
        );
        assert!(
            paid > 0,
            "{} has no completed procedural customers",
            site.name
        );
        assert_eq!(
            visits.remaining, 0,
            "{} still had drivers on site at closing",
            site.name
        );
        assert!(!visits.ambient.is_empty() && !visits.moving_people.is_empty());
        assert!(
            visits
                .completed
                .intersection(&visits.plugged)
                .next()
                .is_some()
        );
        assert!(site.sessions_today >= visits.completed.len() as i32);
        assert!(site.energy_delivered_kwh_today + 0.01 >= visits.full_energy);
        assert!(site.total_revenue + 0.01 >= visits.full_revenue);
        assert!(report.charging_revenue > 0. && report.energy_cost > 0.);
        // Midnight also settles partial sessions, with ledger rounding per payment.
        assert!(
            (site.total_revenue - report.charging_revenue).abs()
                < 0.1 + site.sessions_today as f32 * 0.01
        );
        assert!(game.ledger.is_balanced());
        game.ledger.verify_cash(game.cash).unwrap();
        test.reports += 1;
        return;
    }
    assert!(build.is_open && scene.active && scene.site == Some(site.id));
    visits.hours |= 1 << clock.hour();
    for (e, owner) in &ambient {
        assert_eq!(owner.site_id, site.id);
        if poses.body.contains_key(&e) {
            visits.ambient.insert(e);
        }
    }
    let mut occupied = HashSet::new();
    visits.remaining = 0;
    for (e, d, movement, owner) in &drivers {
        if movement.phase != MovementPhase::Exited {
            visits.remaining += 1;
        }
        assert_eq!(owner.site_id, site.id);
        if d.id.starts_with("proc_") {
            visits.procedural.insert(e);
        } else {
            assert!(
                d.id.starts_with("ambient_"),
                "unexpected scheduled visit {}",
                d.id
            );
            visits.diverted.insert(e);
        }
        let visible = poses.body.contains_key(&e);
        if visible
            && movement.phase == MovementPhase::Arriving
            && (people.cabin.contains_key(&e) || people.exterior.contains_key(&e))
        {
            visits.moving_people.insert(e);
        }
        if d.state != DriverState::Charging {
            continue;
        }
        let unit = d.assigned_charger.expect("attached cabinet");
        assert!(occupied.insert(unit), "two vehicles charging at {unit:?}");
        let (c, owner) = chargers.get(unit).unwrap();
        assert_eq!(owner.site_id, site.id);
        assert!(d.vehicle_type.is_compatible_with(c.charger_type));
        let (x, y) = d.assigned_bay.unwrap();
        assert_eq!(
            c.grid_position,
            site.grid.get_tile(x, y).unwrap().linked_charger_pad
        );
        if visible
            && ports.0.contains_key(&e)
            && people.exterior.contains_key(&e)
            && c.is_charging
            && c.current_power_kw > 0.
            && d.charge_received_kwh > 0.
        {
            visits.plugged.insert(e);
        }
    }
    visits.peak_sessions = visits.peak_sessions.max(occupied.len());
    for receipt in receipts.read() {
        let (_, owner) = chargers.get(receipt.charger_entity).unwrap();
        assert_eq!(owner.site_id, site.id);
        assert!(receipt.energy_delivered > 0. && receipt.revenue > 0.);
        assert!(
            visits.completed.insert(receipt.driver_entity),
            "duplicate payment"
        );
        visits.full_energy += receipt.energy_delivered;
        visits.full_revenue += receipt.revenue;
    }
}
