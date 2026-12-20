//! Native eight-day campaign smoke test. Time, arrivals and opening capital
//! are scripted. The full-lot pass buys all 102 chargers and requests a
//! distinct installed ID for every visit.
//! The loaded game owns site rental, construction, day transitions, routing,
//! charging, utility settlement, and the same account across all eight sites.
use super::super::{
    Orbit, Scene, ViewMode,
    deck::Action,
    locations::Destination,
    people::Actors,
    traffic::{self, Ports, Poses},
};
use super::record::Recording;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use bevy_northstar::prelude::{CardinalGrid, PathfindArgs};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, DriverState, MovementPhase, PatienceLevel, VehicleMovement,
        VehicleType,
    },
    helpers::{GamePointer, WorldProjection, WorldView},
    resources::*,
    states::{AppState, DayEndContinueButton},
    systems::{AmbientTrafficTimer, GameSystemSet, validate_placement},
    ui::{self, SecondaryNav as Tab},
};
use std::{collections::HashMap, time::Duration};

#[path = "connector_test.rs"]
mod connectors;
#[path = "sites_test/foliage.rs"]
mod foliage;

#[path = "sites_test/panels.rs"]
mod panels;
#[path = "sites_test/preopen.rs"]
mod preopen;

#[derive(Resource, Default)]
struct Campaign {
    marina: bool,
    only: Option<SiteArchetype>,
    rescue: bool,
    request_help: bool,
    every_bay: bool,
    // In the panel run the player changes properties without opening for
    // traffic. The normal campaign test has no service fixture installed.
    panels: Option<usize>,
    study: bool,
    watched: usize,
    outbound: usize,
    wave_inspection: usize,
    filming: bool,
    neighborhoods: bool,
    pads: Vec<(i32, i32)>,
    charged_at: Vec<(i32, i32)>,
    frame: usize,
    day: usize,
    elapsed: usize,
    opening_balance: rust_decimal::Decimal,
    served: Vec<Entity>,
    inspecting: usize,
    before_follow: Option<Orbit>,
    arrived: Vec<Entity>,
    shots: usize,
    written: usize,
    settled: bool,
}

impl Campaign {
    // Each cut has a short preroll for TAA, shadows and history buffers.
    const START: usize = 4;
    const PREROLL: usize = 12;
    const TAKE: usize = 78;
    const SHOT: usize = Self::PREROLL + Self::TAKE;
    const END: usize = Self::START + 3 * Self::SHOT;

    fn neighborhood_frame(&self) -> Option<usize> {
        let t = self.frame.checked_sub(self.opening_frame())?;
        (self.neighborhoods && (Self::START..Self::END).contains(&t)).then(|| t - Self::START)
    }

    fn neighborhood_lens(&self, kind: SiteArchetype, fit: f32) -> Option<Orbit> {
        let f = self.neighborhood_frame()?;
        let mut lens = super::super::neighborhood::views(kind, fit)[f / Self::SHOT];
        let phase =
            ((f % Self::SHOT) as f32 - Self::PREROLL as f32) / (Self::TAKE - 1) as f32 - 0.5;
        let slide = if f / Self::SHOT == 1 { -phase } else { phase };
        let right = Quat::from_rotation_y(lens.yaw) * Vec3::X;
        lens.focus += right * slide * (lens.distance * 0.048).min(1.7);
        lens.yaw += slide * if lens.distance < 30. { 0.064 } else { 0.115 };
        lens.distance *= 1. - phase * 0.076;
        Some(lens)
    }

    fn opening_frame(&self) -> usize {
        if self.mixed_panels() {
            46 + 4 * self.pads.len()
        } else {
            50 + self.pads.len().saturating_sub(4)
        }
    }
    fn mixed_panels(&self) -> bool {
        self.panels.is_some() && !self.marina
    }
    fn pad_tool(&self, grid: &SiteGrid, index: usize) -> BuildTool {
        let stop = self.stop();
        if self.mixed_panels() {
            panels::fixture(stop.kind, grid, self.pads[index], index)
        } else {
            stop.tool()
        }
    }
    fn stop(&self) -> &'static Stop {
        if self.marina {
            &ROUTE[4]
        } else if let Some(site) = self.only {
            ROUTE.iter().find(|s| s.kind == site).unwrap()
        } else {
            &ROUTE[self.day - 1]
        }
    }
    fn expected_visits(&self, stop: &Stop) -> usize {
        if self.every_bay {
            stop.bays
        } else {
            stop.visitors.len()
        }
    }
}

struct Stop {
    kind: SiteArchetype,
    bays: usize,
    main_amps: u16,
    panel_hour: f32,
    connector_hour: f32,
    tour_hour: f32,
    transformer: Option<(BuildTool, i32, i32)>,
    pads: &'static [(i32, i32)],
    visitors: &'static [VehicleType],
}

const ROUTE: [Stop; 8] = {
    use BuildTool::*;
    use SiteArchetype::*;
    use VehicleType::*;
    [
        Stop {
            kind: ParkingLot,
            main_amps: 2500,
            panel_hour: 16.15,
            connector_hour: 9.6,
            tour_hour: 7.2,
            bays: 8,
            transformer: Some((Transformer500kVA, 13, 1)),
            pads: &[(4, 5), (8, 9), (10, 5)],
            visitors: &[Compact, Sedan, Suv],
        },
        Stop {
            kind: GasStation,
            main_amps: 800,
            panel_hour: 10.7,
            connector_hour: 10.5,
            tour_hour: 10.9,
            bays: 2,
            transformer: Some((Transformer500kVA, 14, 1)),
            pads: &[(2, 1), (4, 1)],
            visitors: &[Crossover, Pickup],
        },
        Stop {
            kind: FleetDepot,
            main_amps: 5000,
            panel_hour: 13.5,
            connector_hour: 7.1,
            tour_hour: 13.0,
            bays: 24,
            transformer: Some((Transformer1000kVA, 4, 6)),
            pads: &[(6, 16), (17, 17), (21, 16), (10, 17)],
            visitors: &[Semi, Bus, Tractor, Firetruck],
        },
        Stop {
            kind: ScooterHub,
            main_amps: 1600,
            panel_hour: 9.3,
            connector_hour: 11.2,
            tour_hour: 13.72,
            bays: 36,
            transformer: None,
            pads: &[(5, 7), (11, 11), (20, 16)],
            visitors: &[Scooter, Motorcycle],
        },
        Stop {
            kind: Marina,
            main_amps: 2000,
            panel_hour: 16.25,
            connector_hour: 13.5,
            tour_hour: 15.9,
            bays: 12,
            transformer: Some((Transformer1000kVA, 2, 9)),
            pads: &[(10, 13), (11, 8)],
            visitors: &[Speedboat, CamperVan],
        },
        Stop {
            kind: Dirtworks,
            main_amps: 4000,
            panel_hour: 11.25,
            connector_hour: 8.85,
            tour_hour: 8.45,
            bays: 6,
            transformer: Some((Transformer2500kVA, 1, 9)),
            pads: &[(16, 10), (12, 10), (20, 10), (8, 10)],
            visitors: &VehicleType::QUARRY_FLEET,
        },
        Stop {
            kind: Frostpeak,
            main_amps: 1600,
            panel_hour: 8.75,
            connector_hour: 9.0,
            tour_hour: 8.56,
            bays: 10,
            transformer: Some((Transformer1000kVA, 1, 7)),
            pads: &[(7, 7), (9, 12)],
            visitors: &[Suv, Snowmobile],
        },
        Stop {
            kind: Curbside,
            main_amps: 175,
            panel_hour: 11.5,
            connector_hour: 14.8,
            tour_hour: 16.1,
            bays: 4,
            transformer: None,
            pads: &[(6, 5), (9, 3)],
            visitors: &[Compact, Sedan],
        },
    ]
};

impl Stop {
    fn request_kwh(&self) -> f32 {
        match self.kind {
            SiteArchetype::ScooterHub => 3.,
            SiteArchetype::Curbside => 8.,
            SiteArchetype::Frostpeak => 14.,
            _ => 44.,
        }
    }

    fn tool(&self) -> BuildTool {
        if matches!(
            self.kind,
            SiteArchetype::ScooterHub | SiteArchetype::Curbside
        ) {
            BuildTool::ChargerL2
        } else {
            BuildTool::ChargerDCFC150
        }
    }
}

pub(super) fn install(app: &mut App, every_bay: bool) {
    let rescue = std::env::args().any(|s| s == "--verify-marina-rescue");
    let marina = rescue || std::env::args().any(|s| s == "--verify-marina");
    let filming = app.world().resource::<Recording>().active();
    if !filming && !every_bay && !rescue {
        foliage::install(app);
    }
    if rescue {
        app.add_systems(
            Update,
            (|mut sites: ResMut<MultiSiteManager>| {
                if let Some(site) = sites.active_site_mut() {
                    site.rf_environment.jam_multiplier = 1.;
                }
            })
            .after(GameSystemSet::GridSync)
            .before(GameSystemSet::ChargingUpdate)
            .run_if(in_state(AppState::Playing)),
        );
    }
    let panels = std::env::args().any(|arg| arg == "--verify-panels");
    if panels && std::env::args().any(|arg| arg == "--verify-preopen") {
        preopen::install(app);
    } else if panels {
        panels::install(app);
    }
    app.insert_resource(Campaign {
        panels: panels.then_some(0),
        marina,
        rescue,
        only: std::env::args().find_map(|s| match s.as_str() {
            "--yard-only" if every_bay && !panels => Some(SiteArchetype::Dirtworks),
            "--resort-only" if every_bay && !panels => Some(SiteArchetype::Frostpeak),
            "--canal-only" if every_bay && !panels => Some(SiteArchetype::Curbside),
            _ => None,
        }),
        every_bay,
        study: marina || std::env::args().any(|s| s == "--verify-connectors"),
        filming,
        neighborhoods: filming
            && !every_bay
            && std::env::args().any(|s| s == "--record-neighborhoods"),
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        if filming {
            1. / 30.
        } else if panels {
            1. / 6.
        } else {
            1. / 24.
        },
    )))
    .add_systems(
        PreUpdate,
        continue_report
            .after(bevy::ui::UiSystems::Focus)
            .run_if(in_state(AppState::DayEnd)),
    )
    .add_systems(
        Update,
        drive
            .before(crate::live::workshop::control)
            .before(super::super::photo::toggle)
            .before(GameSystemSet::TimeUpdate)
            .before(GameSystemSet::BuildInput)
            .before(GameSystemSet::Input),
    )
    .add_systems(
        Last,
        (observe, audit_motion, connectors::check.before(observe)),
    );
}

// The report reads Changed<Interaction> in Update, independently of the
// game input sets. Inject the press between UI focus and that reader so
// focus cannot clear it before the report gets a chance to observe it.
fn continue_report(
    test: Res<Campaign>,
    mut buttons: Query<(&ComputedNode, &mut Interaction), With<DayEndContinueButton>>,
) {
    let mut visible = false;
    for (layout, mut interaction) in &mut buttons {
        if layout.size().min_element() > 0. {
            assert!(!visible, "duplicate Continue on day {}", test.day);
            visible = true;
            *interaction = Interaction::Pressed;
        }
    }
}

fn audit_motion(
    test: Res<Campaign>,
    poses: Res<Poses>,
    drivers: Query<(Entity, &Driver, &VehicleMovement)>,
    mut last: Local<HashMap<Entity, (Transform, bool)>>,
) {
    last.retain(|e, _| poses.body.contains_key(e));
    for (e, d, m) in &drivers {
        let Some(&current) = poses.body.get(&e) else {
            continue;
        };
        let Some((before, started)) = last.get_mut(&e) else {
            last.insert(e, (current, false));
            continue;
        };
        let delta = current.translation - before.translation;
        let yaw = current.rotation.angle_between(before.rotation).to_degrees();
        // These runs use fixed time at 24 or 30 fps. The maximum straight
        // step at 1x is 1.41 m. Allow small rounding at cell boundaries,
        // but catch a trailer swinging a full lane, a reversal spinning
        // through 180 degrees, or a car snapping sideways as it docks.
        if *started {
            let max_yaw = if d.vehicle_type.footprint_length_tiles() > 1 {
                16.
            } else {
                25.
            };
            assert!(
                yaw <= max_yaw && delta.length() <= 1.58,
                "Motion discontinuity on frame {} for {} {:?} {:?} at {:?}, yaw {:.1}°, moved {:.2} m",
                test.frame,
                d.id,
                d.vehicle_type,
                m.phase,
                d.assigned_bay,
                yaw,
                delta.length()
            );
        }
        *started |= delta.length() > 0.001;
        *before = current;
    }
}

fn snap(commands: &mut Commands, test: &mut Campaign, name: &str) {
    if test.rescue && !name.starts_with("rescue-") {
        return;
    }
    let group = if test.panels.is_some() {
        panels::capture_view().0
    } else if test.marina {
        "marina"
    } else if test.study {
        "charging"
    } else if test.every_bay {
        "full-lots"
    } else {
        "campaign"
    };
    test.shots += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still(group, format!("{name}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut campaign: ResMut<Campaign>| campaign.written += 1);
}

fn point(view: &WorldView, site: &SiteState, x: i32, y: i32) -> Vec2 {
    let p = SiteGrid::grid_to_world(x, y) + site.world_offset();
    let screen = view.screen(p.extend(0.), 0.).unwrap();
    assert!(
        view.world_at(screen).is_some_and(|w| w.distance(p) < 0.2),
        "{} ({x}, {y}) unreachable from the build view at {screen:?}",
        site.name
    );
    screen
}

fn check_pads(
    stop: &Stop,
    site: &SiteState,
    game: &GameState,
    view: &WorldView,
    nav: &CardinalGrid,
) {
    let grid = &site.grid;
    let bays = grid.get_parking_bays();
    assert_eq!(bays.len(), stop.bays);
    let mut copy = grid.clone();
    let mut slips = 0;
    for (x, y) in bays {
        let bay = grid.get_content(x, y);
        let (dx, dy) = bay.charger_offset().unwrap();
        let vehicle = match bay {
            TileContent::BoatSlip => {
                assert_eq!((dx, dy), (0, -1));
                slips += 1;
                VehicleType::Speedboat
            }
            TileContent::SledBay => {
                assert_eq!((dx, dy), (-1, 0));
                VehicleType::Snowmobile
            }
            TileContent::QuarryBay => {
                assert_eq!((dx, dy), (-1, 0));
                for kind in VehicleType::QUARRY_FLEET {
                    assert!(bay.accepts_vehicle(kind));
                }
                VehicleType::HaulTruck
            }
            TileContent::CamperBay => {
                assert_eq!((dx, dy), (-1, 0));
                VehicleType::CamperVan
            }
            _ => stop.visitors[0],
        };
        assert!(bay.accepts_vehicle(vehicle));
        let (a, b) = (x + dx, y + dy);
        point(view, site, a, b);
        assert!(validate_placement(&stop.tool(), grid, game, a, b));
        let pad = if stop.tool() == BuildTool::ChargerL2 {
            ChargerPadType::L2
        } else {
            ChargerPadType::DCFC150
        };
        copy.place_charger(x, y, pad).unwrap();
        assert_eq!(
            copy.get_tile(a, b).unwrap().linked_parking_bay,
            Some((x, y))
        );
        let tile = |(x, y): (i32, i32)| UVec3::new(x as u32, y as u32, 0);
        let arrival = grid.vehicle_entry(vehicle);
        let departure = grid.vehicle_exit(vehicle);
        for (from, to) in [(arrival, (x, y)), ((x, y), departure)] {
            let route = nav
                .pathfind(&mut PathfindArgs::new(tile(from), tile(to)))
                .unwrap_or_else(|| panic!("{} no path {from:?} -> {to:?}", site.name));
            assert!(!route.is_partial());
            for p in route.path() {
                let surface = grid.get_content(p.x as i32, p.y as i32);
                assert_eq!(
                    matches!(surface, TileContent::SledBay | TileContent::SnowTrail),
                    vehicle == VehicleType::Snowmobile,
                    "{vehicle:?} at {p:?}"
                );
                let afloat = matches!(surface, TileContent::Fairway | TileContent::BoatSlip);
                assert_eq!(
                    afloat,
                    vehicle == VehicleType::Speedboat,
                    "{vehicle:?} at {p:?}"
                );
            }
        }
    }
    assert_eq!(copy.get_charger_bays().len(), stop.bays);
    if stop.kind == SiteArchetype::Marina {
        assert_eq!(slips, 6);
    }
    println!(
        "{} checked {} projected pads and their inbound/outbound paths",
        site.name, stop.bays
    );
}

#[derive(Copy, Clone, Debug)]
enum Click {
    Switch(SiteArchetype),
    Sites,
    Build,
    Tab(Tab),
    Tool(BuildTool),
    Start,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut test: ResMut<Campaign>,
    state: Res<State<AppState>>,
    mut commands: Commands,
    mut mode: ResMut<ViewMode>,
    projection: WorldProjection,
    poses: Res<Poses>,
    people: Res<Actors>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut orbit: Single<&mut super::super::Orbit>,
    mut pointer: ResMut<GamePointer>,
    mut sites: ResMut<MultiSiteManager>,
    nav: Query<&CardinalGrid>,
    (mut game, mut clock, build, mut ambient, mut environment): (
        ResMut<GameState>,
        ResMut<GameClock>,
        Res<BuildState>,
        ResMut<AmbientTrafficTimer>,
        ResMut<EnvironmentState>,
    ),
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
    if !matches!(state.get(), AppState::Playing | AppState::DayEnd) {
        return;
    }
    *pointer = GamePointer::default();
    if *state.get() == AppState::DayEnd {
        assert!(
            test.settled,
            "station closed before settlement on day {}, {} of {} charged at frame {}",
            test.day,
            test.served.len(),
            test.arrived.len(),
            test.frame
        );
        return;
    }
    // Decline optional offers using the actual button so neither a modal
    // nor unscheduled contract traffic can cover the route under test.
    for (mut interaction, layout, .., decline) in &mut buttons {
        let pressed = decline && layout.size().min_element() > 0.;
        interaction.set_if_neq(if pressed {
            Interaction::Pressed
        } else {
            Interaction::None
        });
    }
    let locations_open = mode.locations;
    let mut click = |c: Click| {
        let mut count = 0;
        for (mut interaction, layout, action, destination, tab, tool, _) in &mut buttons {
            let target = match c {
                Click::Sites => {
                    action == Some(&Action::Sites) && destination.is_none() && !locations_open
                }
                Click::Build => action == Some(&Action::Open(Tab::BuildChargers)),
                Click::Switch(kind) => destination.is_some_and(|d| d.0 == kind),
                Click::Tab(t) => tab.is_some_and(|b| b.tab == t),
                Click::Tool(t) => tool.is_some_and(|b| b.tool == t),
                Click::Start => action == Some(&Action::Start),
            };
            if target && layout.size().min_element() > 0. {
                *interaction = Interaction::Pressed;
                count += 1;
            }
        }
        assert_eq!(count, 1, "visible control {c:?} on day {}", clock.day);
    };
    let stop_number = test
        .panels
        .map_or(clock.day as usize, |visited| visited + 1);
    if test.day != stop_number {
        test.day = stop_number;
        test.frame = 0;
        if test.day == 1 {
            // The scripted openings exceed one large lot's budget.
            // Use a single funded ledger for the entire campaign.
            let hardware: i32 = ROUTE
                .iter()
                .map(|stop| {
                    let transformer = stop.transformer.map_or(0, |(tool, _, _)| tool.cost());
                    let n = if test.every_bay {
                        stop.bays
                    } else {
                        stop.pads.len()
                    };
                    transformer + n as i32 * stop.tool().cost()
                })
                .sum();
            let rent: f32 = sites
                .available_sites_list()
                .iter()
                .map(|lot| lot.rent_cost)
                .sum();
            let allowance = if test.mixed_panels() {
                2_000_000
            } else {
                200_000
            };
            game.reset_with_cash((hardware + allowance) as f32 + rent);
        }
        test.pads.clear();
        test.charged_at.clear();
        test.opening_balance = game.ledger.cash_balance();
        test.arrived.clear();
        test.served.clear();
        test.inspecting = 0;
        test.watched = 0;
        test.settled = false;
    }
    if test.panels.is_some() && (test.frame + 2 == test.opening_frame() || test.day > ROUTE.len()) {
        return;
    }
    test.frame += 1;
    let frame = test.frame;
    if frame < 8 {
        return;
    }
    if test.day > ROUTE.len() {
        match frame {
            8 => click(Click::Sites),
            12 => click(Click::Switch(SiteArchetype::ParkingLot)),
            _ => {}
        }
        return;
    }
    let stop = test.stop();
    assert!(mode.compact && !mode.flat);
    let view = projection.active().unwrap();
    if test.day > 1 || test.marina || test.only.is_some() {
        let show_menu = test.panels.is_none()
            && (test.day == 3 || test.marina || test.only == Some(SiteArchetype::Curbside));
        match frame {
            8 => click(Click::Sites),
            11 | 15 => click(Click::Switch(stop.kind)),
            10 if show_menu => snap(&mut commands, &mut test, "locations"),
            14 if show_menu => snap(&mut commands, &mut test, "stations"),
            _ => {}
        }
    }
    if frame < 21 {
        return;
    }
    assert_eq!(
        sites.owned_sites.len(),
        test.day + usize::from(test.marina || test.only.is_some())
    );
    let site = sites.active_site_mut().unwrap();
    assert_eq!(site.archetype, stop.kind, "viewed site on day {}", test.day);
    if frame == 21 {
        if test.every_bay {
            test.pads = site
                .grid
                .get_parking_bays()
                .into_iter()
                .map(|(x, y)| {
                    let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                    (x + dx, y + dy)
                })
                .collect();
            test.pads.sort_unstable();
            assert_eq!(test.pads.len(), stop.bays);
        } else {
            test.pads.extend_from_slice(stop.pads);
        }
    }
    if test.neighborhoods {
        let t = frame.saturating_sub(test.opening_frame());
        if t == 2 || t == Campaign::END {
            keys.press(KeyCode::F8);
        } else if t == 3 || t == Campaign::END + 1 {
            keys.release(KeyCode::F8);
        }
        if t == 2 {
            environment.weather.current_weather = WeatherType::Sunny;
            environment.weather.temperature_f = 70.;
        }
        if let Some(lens) = test.neighborhood_lens(stop.kind, orbit.fit) {
            assert!(mode.photo.is_some());
            mode.focus = None;
            **orbit = lens;
        }
    } else if test.study {
        // Inspect the actual charging lead in mid-session. Pausing for
        // this view must freeze the wakes and wear as well as the boat.
        if test.marina && test.wave_inspection != 0 {
            match test.wave_inspection {
                1 | 18 => keys.press(KeyCode::F8),
                2 | 19 => keys.release(KeyCode::F8),
                5 => snap(&mut commands, &mut test, "live-connection"),
                6 => keys.press(KeyCode::KeyI),
                7 => keys.release(KeyCode::KeyI),
                13 => {
                    assert!(clock.is_paused());
                    snap(&mut commands, &mut test, "wave-wear");
                }
                15 => keys.press(KeyCode::Escape),
                16 => keys.release(KeyCode::Escape),
                20 => assert!(mode.photo.is_some() && !clock.is_paused()),
                _ => {}
            }
            test.wave_inspection = if test.wave_inspection >= 20 {
                0
            } else {
                test.wave_inspection + 1
            };
        }
        // Each shoot follows a single driver. Long depot approaches must
        // finish before the next requested visitor is called to the lot.
        if frame > test.opening_frame()
            && test.watched == test.arrived.len()
            && (!test.marina
                || test
                    .arrived
                    .last()
                    .is_none_or(|id| !poses.body.contains_key(id)))
            && let Some(next) = site.driver_schedule.drivers.get_mut(test.watched)
        {
            next.arrival_time = next.arrival_time.min(clock.game_time);
        }
        if test.rescue {
            keys.release(KeyCode::KeyH);
            if std::mem::take(&mut test.request_help) {
                keys.press(KeyCode::KeyH);
            }
        } else if frame == test.opening_frame() + 2 {
            keys.press(KeyCode::F8);
            environment.weather.current_weather = WeatherType::Sunny;
            environment.weather.temperature_f = 70.;
        } else if frame == test.opening_frame() + 3 {
            keys.release(KeyCode::F8);
        }
        if let Some(&id) = test.arrived.last()
            && poses.body.contains_key(&id)
            && mode.follow.target != Some(id)
        {
            mode.follow.enabled = true;
            mode.follow.target = Some(id);
            mode.follow.person = false;
            mode.follow.manual = false;
        }
    } else if test.filming {
        // The other export follows the first uninterrupted visit.
        // The normal run checks both world picks and the return lens.
        if frame == test.opening_frame() + 5 {
            keys.press(KeyCode::KeyF);
        } else if frame == test.opening_frame() + 6 {
            keys.release(KeyCode::KeyF);
        }
    } else if let Some(&id) = test.served.first()
        && test.inspecting
            < if test.every_bay {
                100
            } else {
                180 + foliage::FRAMES
            }
    {
        // Freeze only the clock. The tap, lens, caption and Escape path
        // still run inside the same schedules as the player controls.
        test.inspecting += 1;
        // Keep C cycling, F8 restoration and Home exactly as before. The
        // extra photographs run inside the final paused photo-mode hold.
        let frame = if let Some((index, capture)) = foliage::take(test.inspecting) {
            assert!(mode.photo.is_some());
            if capture {
                snap(
                    &mut commands,
                    &mut test,
                    &format!("foliage-{}-{}", clock.day, index + 1),
                );
            }
            return;
        } else if test.inspecting > 171 {
            test.inspecting - foliage::FRAMES
        } else {
            test.inspecting
        };
        if matches!(frame, 1 | 37) {
            assert!(!mode.follow.enabled);
            test.before_follow = Some(**orbit);
            clock.pause();
            let person = frame == 37;
            let (pose, height) = if person {
                (people.exterior[&id], 1.23)
            } else {
                (poses.body[&id], 0.82)
            };
            let p = view.site.unwrap().world(pose.translation);
            pointer.screen_position = Some(view.screen(p.extend(0.), height).unwrap());
            pointer.just_pressed = true;
            pointer.just_released = true;
        } else if matches!(frame, 19 | 55) {
            assert_eq!(
                mode.follow.target,
                Some(id),
                "failed tap on day {}, frame {}",
                test.day,
                frame
            );
            assert_eq!(mode.follow.person, frame == 55);
            let subject = if frame == 55 {
                people.exterior[&id]
            } else {
                poses.body[&id]
            };
            assert!(
                orbit.distance < 19. && orbit.focus.distance(subject.translation) < 3.6,
                "lens missed subject on day {} ({} m)",
                test.day,
                orbit.distance
            );
            let subject = if frame == 19 { "vehicle" } else { "customer" };
            snap(
                &mut commands,
                &mut test,
                &format!("{subject}-{}", clock.day),
            );
        } else if matches!(frame, 20 | 56) {
            keys.press(KeyCode::Escape);
        } else if matches!(frame, 21 | 57) {
            keys.release(KeyCode::Escape);
            assert!(!mode.follow.enabled);
        } else if matches!(frame, 35 | 72) {
            // Escape restores the view used for the tap. Frostpeak opens
            // closer to the village, and the second tap follows a rotation.
            let previous = test.before_follow.take().expect("view before follow");
            assert!(
                (previous.distance - orbit.distance).abs() < 0.35
                    && previous.focus.distance(orbit.focus) < 0.1
                    && previous.eye().distance(orbit.eye()) < 1.,
                "day {}, frame {frame}: expected camera at {:?}, got {:?}",
                test.day,
                previous.eye(),
                orbit.eye()
            );
            if frame == 35 {
                // Rotate to the driver's side to avoid tapping through a trailer.
                let out = people.exterior[&id].translation - poses.body[&id].translation;
                mode.focus = None;
                orbit.yaw = 0.94 * out.x.signum();
            } else {
                keys.press(KeyCode::KeyV);
            }
        } else if frame == 73 {
            keys.release(KeyCode::KeyV);
        } else if frame == 94 {
            assert!(!mode.follow.enabled && orbit.distance < orbit.fit * 0.55 && orbit.pitch < 0.4);
            snap(&mut commands, &mut test, &format!("row-{}", clock.day));
        } else if frame == 95 {
            keys.press(KeyCode::Home);
        } else if frame == 96 {
            keys.release(KeyCode::Home);
            assert!((orbit.fit - orbit.distance).abs() < 0.01);
        } else if !test.every_bay && frame < 180 {
            // Enter photo mode after composing the first view. Cycle the
            // same landmarks with the HUD hidden, then restore and fit.
            match frame {
                97 | 122 | 147 => keys.press(KeyCode::KeyC),
                98 | 123 | 148 => keys.release(KeyCode::KeyC),
                117 | 172 => keys.press(KeyCode::F8),
                118 | 173 => keys.release(KeyCode::F8),
                121 | 146 | 171 => {
                    assert!(mode.photo.is_some());
                    let i = (frame - 121) / 25;
                    let target = super::super::neighborhood::views(site.archetype, orbit.fit)[i];
                    assert!(orbit.focus.distance(target.focus) < 0.02);
                    assert!((orbit.distance - target.distance).abs() < 0.04);
                    snap(
                        &mut commands,
                        &mut test,
                        &format!("district-{}-{}", clock.day, i + 1),
                    );
                }
                174 => {
                    assert!(mode.photo.is_none());
                    let first = super::super::neighborhood::views(site.archetype, orbit.fit)[0];
                    assert!(orbit.focus.distance(first.focus) < 0.02);
                    keys.press(KeyCode::Home);
                }
                175 => keys.release(KeyCode::Home),
                _ => {}
            }
        } else if frame == 100 || frame == 180 {
            assert!((orbit.fit - orbit.distance).abs() < 0.01);
            clock.resume();
            println!(
                "{} selected a charging vehicle, its driver, a charging row and restored the overview",
                site.name
            );
        }
        return;
    }
    let mut place = |tool, x, y| {
        assert_eq!(build.selected_tool, tool);
        assert!(
            validate_placement(&tool, &site.grid, &game, x, y),
            "{} {tool:?} ({x}, {y})",
            site.name
        );
        pointer.screen_position = Some(point(&view, site, x, y));
        pointer.just_pressed = true;
        pointer.just_released = true;
    };
    match frame {
        21 => {
            assert_eq!(build.selected_tool, BuildTool::Select);
            assert!(!mode.drawer && !mode.locations && !build.is_open);
            click(Click::Build);
        }
        24 => {
            assert!(mode.drawer);
            check_pads(stop, site, &game, &view, nav.single().unwrap());
            if stop.transformer.is_some() {
                click(Click::Tab(Tab::BuildInfra));
            }
        }
        27 => {
            if let Some((tool, ..)) = stop.transformer {
                click(Click::Tool(tool));
            }
        }
        30 => {
            if let Some((tool, x, y)) = stop.transformer {
                place(tool, x, y);
            }
        }
        33 => {
            if stop.transformer.is_some() {
                click(Click::Tab(Tab::BuildChargers));
            }
        }
        // A different model may be needed for the next pad. Let the build
        // drawer process the tool change before pressing on the lot.
        f if test.mixed_panels() && (36..36 + test.pads.len() * 4).contains(&f) => {
            let i = (f - 36) / 4;
            let tool = test.pad_tool(&site.grid, i);
            if f % 4 == 0 && build.selected_tool != tool {
                click(Click::Tool(tool));
            } else if f % 4 == 3 {
                let (x, y) = test.pads[i];
                place(tool, x, y);
            }
        }
        36 => click(Click::Tool(stop.tool())),
        f if f >= 39 && f < 39 + test.pads.len() => {
            let (x, y) = test.pads[f - 39];
            place(stop.tool(), x, y);
        }
        f if f + 3 == test.opening_frame() => {
            assert!(site.grid.validate_for_open().can_open);
            let n = test.pads.len();
            assert_eq!(site.grid.get_charger_bays().len(), n);
            assert_eq!(
                chargers
                    .iter()
                    .filter(|(_, b)| b.site_id == site.id)
                    .count(),
                n
            );
            let spent = stop.transformer.map_or(0, |(t, _, _)| t.cost())
                + (0..n)
                    .map(|i| test.pad_tool(&site.grid, i).cost())
                    .sum::<i32>();
            let rent = sites
                .available_sites_list()
                .iter()
                .find(|l| l.archetype == stop.kind)
                .unwrap()
                .rent_cost;
            super::verify_purchase(test.opening_balance, &game, rent, spent);
        }
        f if f == test.opening_frame() => {
            click(Click::Start);
            game.first_technician_fault_injected = true;
            // Use the ordinary midnight opening for the dense schedules.
            // The short daytime tour starts at lunch for even daylight.
            clock.game_time = if test.rescue {
                // The two emergencies run in sequence so the same
                // operator can attend both during a single shift.
                0.
            } else if test.marina {
                8.45 * 3600.
            } else if test.study {
                stop.connector_hour * 3600.
            } else if test.neighborhoods {
                stop.tour_hour * 3600.
            } else if test.every_bay && stop.bays > 8 {
                0.
            } else {
                12.5 * 3600.
            };
            clock.total_game_time = DAY_LENGTH_SECONDS * (test.day - 1) as f32 + clock.game_time;
            clock.set_speed(GameSpeed::Normal);
            ambient.timer.pause();
            site.demand_state.enabled = false;
            site.service_strategy.pricing.mode = PricingMode::Flat;
            site.service_strategy.pricing.flat.price_kwh = super::PRICE;
            let n = test.expected_visits(stop);
            let gap = if test.every_bay && stop.kind == SiteArchetype::ScooterHub {
                1410.
            } else {
                2150.
            };
            site.driver_schedule = DriverSchedule {
                drivers: (0..n)
                    .map(|i| {
                        let (px, py) = test.pads[i];
                        let (bx, by) = site
                            .grid
                            .get_tile(px, py)
                            .unwrap()
                            .linked_parking_bay
                            .unwrap();
                        // Match the installed hardware even if another map's
                        // berth ordering differs from the tour's arrival order.
                        let vehicle = match site.grid.get_content(bx, by) {
                            TileContent::SledBay => VehicleType::Snowmobile,
                            _ if stop.kind == SiteArchetype::Frostpeak => VehicleType::Suv,
                            TileContent::BoatSlip => VehicleType::Speedboat,
                            TileContent::CamperBay => VehicleType::CamperVan,
                            _ => stop.visitors[i % stop.visitors.len()],
                        };
                        let target = Some({
                            chargers
                                .iter()
                                .find(|(c, owner)| {
                                    owner.site_id == site.id
                                        && c.grid_position == Some(test.pads[i])
                                })
                                .expect("purchased pad missing from ECS")
                                .0
                                .id
                                .clone()
                        });
                        DriverData {
                            max_charge_kw: None,
                            inlet: None,
                            id: format!("Visit-{}-{i}", test.day),
                            evcc_id: Some(format!("AC{:010}", test.day * 100 + i)),
                            vehicle,
                            vehicle_name: format!("{vehicle:?}"),
                            target_charger: target,
                            patience: PatienceLevel::High,
                            arrival_time: if test.study && i > 0 {
                                DAY_LENGTH_SECONDS
                            } else {
                                clock.game_time + i as f32 * gap
                            },
                            charge_needed_kwh: stop.request_kwh(),
                            notes: String::new(),
                        }
                    })
                    .collect(),
                ..default()
            };
            for (mut c, _) in &mut chargers {
                c.connector_jam_chance = if test.rescue { 1. } else { 0. };
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn observe(
    mut test: ResMut<Campaign>,
    state: Res<State<AppState>>,
    mut commands: Commands,
    mut clock: ResMut<GameClock>,
    build: Res<BuildState>,
    game: Res<GameState>,
    sites: Res<MultiSiteManager>,
    scene: Res<Scene>,
    mode: Res<ViewMode>,
    poses: Res<Poses>,
    ports: Res<Ports>,
    people: Res<Actors>,
    drivers: Query<(Entity, &Driver, &VehicleMovement, &BelongsToSite)>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    mut exit: MessageWriter<AppExit>,
    (obstacles, camera, mut recording): (
        Query<(&super::super::terrain::Obstacle, &Visibility)>,
        Single<(&Transform, &super::super::Orbit), With<Camera3d>>,
        ResMut<Recording>,
    ),
) {
    if test.panels.is_some() {
        return;
    }
    test.elapsed += 1;
    let daily_limit = if test.study {
        7200
    } else if test.filming {
        2100
    } else if test.every_bay {
        1800
    } else {
        950
    };
    // Allow a complete shift at each stop and one more for loading,
    // reports and the return trip. A slow site still trips its own limit.
    let stops = if test.marina || test.only.is_some() {
        1
    } else {
        ROUTE.len()
    };
    assert!(
        test.elapsed < (stops + 1) * daily_limit && test.frame < daily_limit,
        "campaign stalled at tick {} on day {} frame {}, {} arrived, {} charged, state {:?}",
        test.elapsed,
        test.day,
        test.frame,
        test.arrived.len(),
        test.served.len(),
        state.get()
    );
    if *state.get() != AppState::Playing || test.day == 0 || test.frame < 15 || test.settled {
        return;
    }
    let site = sites.active_site().unwrap();
    if test.day > ROUTE.len() {
        if test.neighborhoods {
            assert_eq!(recording.frames(), ROUTE.len() * 3 * Campaign::TAKE);
            println!("Neighborhood frames {}", recording.frames());
        }
        assert_eq!(site.archetype, SiteArchetype::ParkingLot);
        assert_eq!(
            site.grid.get_charger_bays().len(),
            if test.every_bay {
                ROUTE[0].bays
            } else {
                ROUTE[0].pads.len()
            }
        );
        assert_eq!(sites.owned_sites.len(), ROUTE.len());
        assert_eq!(
            game.sessions_completed,
            ROUTE
                .iter()
                .map(|stop| test.expected_visits(stop) as i32)
                .sum::<i32>()
        );
        assert_eq!(test.written, test.shots);
        assert!(game.ledger.is_balanced());
        game.ledger.verify_cash(game.cash).unwrap();
        test.settled = true;
        println!(
            "Verified {} days, {} station layouts, {} connected bays, {} paid visits, shared ledger, overnight cleanup and return to the first site.",
            ROUTE.len(),
            ROUTE.len(),
            ROUTE.iter().map(|s| s.bays).sum::<usize>(),
            game.sessions_completed
        );
        exit.write(AppExit::Success);
        return;
    }
    if test.frame <= test.opening_frame() {
        return;
    }
    assert!(build.is_open && scene.active && scene.site == Some(site.id));
    assert!(!mode.drawer && !mode.locations && build.selected_tool == BuildTool::Select);
    let stop = test.stop();
    if matches!(test.inspecting, 19 | 55 | 94 | 121 | 146 | 171)
        || foliage::take(test.inspecting).is_some_and(|(_, capture)| capture)
    {
        let (eye, lens) = *camera;
        if foliage::take(test.inspecting).is_some() {
            assert!(mode.photo.is_some());
            assert!(eye.translation.distance(lens.eye()) < 0.001);
            assert!(
                eye.forward()
                    .dot((lens.focus - eye.translation).normalize())
                    > 0.9999
            );
        }
        for (block, visible) in &obstacles {
            assert!(
                *visible == Visibility::Hidden || !block.obscures(eye.translation, lens.focus),
                "blocked view at {} on shot {}",
                site.name,
                test.inspecting
            );
        }
    }
    if test.study {
        // Connector shots are sampled by the visit audit.
        if test.marina
            && !test.filming
            && [12, 24, 38, 53, 65, 76, 91, 116, 142, 163]
                .contains(&(test.frame - test.opening_frame()))
        {
            let f = test.frame - test.opening_frame();
            snap(&mut commands, &mut test, &format!("arrival-{f:03}"));
        }
        if test.marina {
            for (e, d, m, _) in &drivers {
                if mode.follow.target != Some(e) || d.vehicle_type != VehicleType::Speedboat {
                    continue;
                }
                if m.phase == MovementPhase::DepartingHappy {
                    test.outbound += 1;
                    let f = test.outbound;
                    if !test.filming && [5, 16, 30, 46, 65, 84, 102].contains(&f) {
                        snap(&mut commands, &mut test, &format!("departure-{f:03}"));
                    }
                }
            }
        }
    } else if test.neighborhoods {
        if test
            .neighborhood_frame()
            .is_some_and(|f| f % Campaign::SHOT >= Campaign::PREROLL)
        {
            assert!(mode.photo.is_some());
            recording.frame(&mut commands);
        }
    } else if recording.active() {
        if test.frame >= test.opening_frame() + 6 && mode.follow.target.is_some() {
            recording.frame(&mut commands);
        }
    } else if test.frame
        == test.opening_frame()
            + if test.every_bay && stop.bays > 8 {
                660
            } else {
                18
            }
    {
        snap(&mut commands, &mut test, &format!("site-{}", clock.day));
    }
    for (e, d, m, owner) in &drivers {
        assert_eq!(owner.site_id, site.id);
        if !test.arrived.contains(&e) {
            println!(
                "{}  {:?} assigned {:?}",
                site.name, d.vehicle_type, d.assigned_bay
            );
            test.arrived.push(e);
        }
        assert_ne!(
            m.phase,
            MovementPhase::DepartingAngry,
            "{} failed to charge",
            d.id
        );
        if m.phase == MovementPhase::Parked
            && d.state == DriverState::Charging
            && d.charge_received_kwh > 0.
            && !test.served.contains(&e)
        {
            let (c, b) = chargers.get(d.assigned_charger.unwrap()).unwrap();
            assert_eq!(b.site_id, site.id);
            assert!(c.is_charging && c.current_power_kw > 0.);
            let (x, y) = d.assigned_bay.unwrap();
            let pad = site
                .grid
                .get_tile(x, y)
                .unwrap()
                .linked_charger_pad
                .unwrap();
            assert_eq!(c.grid_position, Some(pad));
            if test.every_bay {
                assert_eq!(
                    d.target_charger_id.as_ref(),
                    Some(&c.id),
                    "wrong charger for {}",
                    d.id
                );
                assert!(!test.charged_at.contains(&pad), "two sessions at {pad:?}");
                test.charged_at.push(pad);
            }
            let position = |x, y| scene.map(SiteGrid::grid_to_world(x, y) + site.world_offset());
            let center = position(x, y);
            let pose = poses.body[&e];
            let supply = position(pad.0, pad.1);
            assert!(site.grid.get_content(x, y).accepts_vehicle(d.vehicle_type));
            match d.vehicle_type {
                kind if kind == VehicleType::Speedboat || kind.pulls_through() => {
                    let (heading, offset) = if d.vehicle_type == VehicleType::Speedboat {
                        (Vec3::Z, (0, -1))
                    } else {
                        (Vec3::NEG_Z, (-1, 0))
                    };
                    assert_eq!(pad, (x + offset.0, y + offset.1));
                    if d.vehicle_type == VehicleType::Speedboat {
                        let slip = marina::berth(x, y, site.grid.width, site.grid.height);
                        assert!(slip.translation.distance(center) < 0.001);
                        let expected = clock.lake.now.hull(slip, 0., Vec3::ZERO);
                        assert!(pose.translation.distance(expected.translation) < 0.001);
                        assert!(pose.rotation.dot(expected.rotation).abs() > 0.999999);
                        let water = clock.lake.now.level(center);
                        let freeboard = pose.translation.y - water;
                        assert!(
                            (0.38..0.58).contains(&freeboard),
                            "boat off the water at {freeboard} m"
                        );
                    } else {
                        assert!(pose.translation.distance(center) < 0.001);
                        assert!(pose.forward().dot(heading) > 0.99999);
                    }
                }
                _ => super::parking_test::check_stop(e, d, pose, center, supply),
            }
            let local = pose.rotation.inverse() * (supply - pose.translation);
            let (front, back, width) = traffic::bounds(d.vehicle_type);
            let beside = d.vehicle_type.pulls_through();
            assert!(
                if beside {
                    local.x < -width * 0.5 - 0.5
                } else {
                    local.z < front - 0.5 || local.z > back + 0.5
                },
                "{:?} intersects charger {local:?}",
                d.vehicle_type
            );
            assert!(ports.0.contains_key(&e) && people.exterior.contains_key(&e));
            test.served.push(e);
            if test.marina && !test.filming {
                snap(
                    &mut commands,
                    &mut test,
                    &format!("{:?}-charging", d.vehicle_type).to_lowercase(),
                );
            }
            println!(
                "{}  {:?} charging at {:.1} kW",
                site.name, d.vehicle_type, c.current_power_kw
            );
        }
    }
    if test.served.len() == test.expected_visits(stop)
        && (!test.neighborhoods || test.frame >= test.opening_frame() + Campaign::END + 2)
        && drivers.is_empty()
        && test.written == test.shots
        && recording.complete()
    {
        assert_eq!(site.sessions_today as usize, test.expected_visits(stop));
        if test.every_bay {
            test.charged_at.sort_unstable();
            assert_eq!(test.pads, test.charged_at);
            println!(
                "{} served a paid visit on each of its {} installed pads",
                site.name, stop.bays
            );
        }
        assert_eq!(test.arrived.len(), test.served.len());
        for e in &test.arrived {
            assert!(
                !poses.body.contains_key(e)
                    && !ports.0.contains_key(e)
                    && !people.exterior.contains_key(e)
                    && !people.cabin.contains_key(e)
            );
        }
        assert!(
            site.utility_meter.total_imported_kwh() > 0.
                && site.utility_meter.total_energy_cost > 0.
        );
        let kwh = site.energy_delivered_kwh_today;
        let cost_per_kwh = super::PRICE;
        let sessions = test.served.len();
        let requested = stop.request_kwh();
        assert_eq!(kwh, requested * sessions as f32);
        // This tour sends one driver to each installed pad. The meter closes
        // before the cable comes out, so account for the two charges separately.
        let idle_fees: f32 = chargers
            .iter()
            .filter(|(_, owner)| owner.site_id == site.id)
            .filter_map(|(unit, _)| unit.idle)
            .map(|idle| idle.amount(idle.end.expect("driver left with an open idle fee")))
            .sum();
        let energy_bill = kwh * cost_per_kwh;
        assert!(
            (site.total_revenue - energy_bill - idle_fees).abs() < 0.03,
            "{} collected {} for {energy_bill} of energy and {idle_fees} in idle fees",
            site.name,
            site.total_revenue
        );
        assert!(game.ledger.is_balanced());
        game.ledger.verify_cash(game.cash).unwrap();
        // A window can deliver another frame after AppExit. Publish settlement
        // before either the marina exit or the next day's transition.
        test.settled = true;
        println!(
            "Day {} settled {sessions} visits, {kwh:.2} kWh, ${:.2} collected",
            clock.day, site.total_revenue
        );
        if test.only.is_some() {
            assert_eq!(game.sessions_completed, stop.bays as i32);
            println!(
                "Verified all {} {} paid visits, routes, clearances and ledger.",
                stop.bays, site.name
            );
            exit.write(AppExit::Success);
            return;
        }
        if test.marina {
            assert_eq!(test.watched, 2);
            assert_eq!(game.sessions_completed, 2);
            println!(
                "Verified Breakwater Marina, one waterborne speedboat and one pull-through RV, both complete paid visits, {:.2} kWh and ledger.",
                kwh
            );
            exit.write(AppExit::Success);
            return;
        }
        clock.game_time = DAY_LENGTH_SECONDS - 1.;
    }
}
