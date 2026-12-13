//! A playable rehearsal on First Street. No tutorial inputs, grants or
//! scripted repair outcomes. The rehearsal never opens a company slot.
use super::*;
use kilowatt_tycoon::{
    components::{PatienceLevel, SeveredCable, VehicleType},
    resources::{
        DriverData, DriverSchedule, GameClock, GameState, MultiSiteManager, PricingMode,
        RepairRequestId, RepairRequestRegistry,
    },
};

#[derive(Resource, Default)]
pub(super) struct Practice {
    built: bool,
    target: Option<Entity>,
    opened: bool,
    contract: Option<RepairRequestId>,
    customer: bool,
    filter: bool,
    // Only the two scripted visits are protected from unrelated failures.
    jam_chances: Option<[(Entity, f32); 2]>,
}

fn option(arg: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().any(|a| a.strip_prefix("--") == Some(arg))
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| q.trim_start_matches('?').split('&').any(|item| item == arg))
    }
}

pub(super) fn requested() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        option("garage") || option("verify-garage-practice")
    }
    #[cfg(target_arch = "wasm32")]
    {
        option("garage=1")
    }
}

pub(super) fn install(app: &mut App) {
    if !requested() {
        return;
    }
    kilowatt_tycoon::save::temporary_company(app);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::LeaderboardService>();
    app.init_resource::<Practice>()
        .configure_sets(
            Update,
            kilowatt_tycoon::systems::RandomIncidents
                .run_if(|practice: Res<Practice>| practice.jam_chances.is_none()),
        )
        .add_systems(
            OnEnter(AppState::Loading),
            prepare.after(states::start_asset_loading),
        )
        .add_systems(
            Update,
            open.before(control).run_if(in_state(AppState::Playing)),
        );
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args().any(|s| s == "--verify-garage-practice") {
        app.add_systems(OnEnter(AppState::DayEnd), || {
            panic!("practice finished the day without a paying customer")
        })
        .add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set_physical_resolution(1280, 720);
        })
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 12.),
        ))
        .add_systems(
            Update,
            rehearse
                .after(open)
                .before(control)
                .run_if(in_state(AppState::Playing)),
        );
    }
}

fn prepare(
    mut practice: ResMut<Practice>,
    mut player: ResMut<PlayerProfile>,
    mut tutorial: ResMut<TutorialState>,
) {
    *practice = Practice {
        filter: option("task=filter"),
        ..default()
    };
    player.name = "Garage practice".to_string();
    player.character = Some(if option("hero=ant") {
        CharacterKind::Ant
    } else if option("hero=mallard") {
        CharacterKind::Mallard
    } else {
        CharacterKind::Raccoon
    });
    tutorial.skip();
}

impl Practice {
    fn release(&mut self, chargers: &mut Query<(Entity, &mut Charger)>) {
        if let Some(chances) = self.jam_chances.take() {
            for (id, chance) in chances {
                if let Ok((_, mut unit)) = chargers.get_mut(id) {
                    unit.connector_jam_chance = chance;
                }
            }
        }
    }

    pub(super) fn filter_handover(&self, id: Entity) -> bool {
        self.filter && !self.opened && Some(id) == self.target
    }
}

/// Start a no-save filter rehearsal on a secured bay. Use real switches and
/// interlocks so the outgoing operator leaves a normal, completable ticket.
pub(super) fn handover(s: &mut Session, desk: &mut Desk, commands: &mut Commands) {
    use Action::*;
    use Location::*;
    for action in [
        Suspend,
        Barriers,
        Go(Panel),
        Directory,
        SelectCircuit(Circuit::Bay),
        Switch,
        Lock,
        Tag,
        Directory,
        Go(Bay),
        Check,
        Door,
        Filter,
    ] {
        if let Err(note) = desk.act(&mut s.order, action, commands, rand::random) {
            s.note(note);
            return;
        }
        let w = &mut s.order.work;
        w.tick(w.remaining);
        if let Some(target) = w.walking {
            w.arrive(target);
        }
    }
    s.order.work.elapsed = 0.;
    s.before = s.work().clone();
    s.detail = Some(cabinet::Part::Fan);
}

pub(super) fn visit(id: &str, target: &str, at: f32, vehicle: VehicleType, kwh: f32) -> DriverData {
    DriverData {
        max_charge_kw: None,
        arrival_soc: None,
        inlet: None,
        id: id.into(),
        vehicle,
        vehicle_name: id.into(),
        arrival_time: at,
        evcc_id: None,
        target_charger: Some(target.into()),
        charge_needed_kwh: kwh,
        patience: PatienceLevel::High,
        notes: String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    mut practice: ResMut<Practice>,
    mut sites: ResMut<MultiSiteManager>,
    mut game: ResMut<GameState>,
    mut build: ResMut<BuildState>,
    mut clock: ResMut<GameClock>,
    scene: Res<Scene>,
    mut garage: ResMut<Garage>,
    mut ambient: ResMut<kilowatt_tycoon::systems::AmbientTrafficTimer>,
    mut chargers: Query<(Entity, &mut Charger)>,
    mut selected: ResMut<SelectedChargerEntity>,
    models: crate::live::operators::Models,
    player: Res<PlayerProfile>,
    requests: Res<RepairRequestRegistry>,
    mut hero: ResMut<kilowatt_tycoon::resources::HeroAssignment>,
    mut hosts: Query<&mut Transform, With<host::Host>>,
) {
    let Some(site) = sites
        .active_site_mut()
        .filter(|s| s.root_entity.is_some() && scene.active && scene.site == Some(s.id))
    else {
        return;
    };
    if let Some(id) = practice.target {
        if practice.jam_chances.is_none() {
            return;
        }
        let current = garage.active.as_ref().filter(|s| s.unit() == id);
        practice.opened |= current.is_some();
        if !practice.opened {
            garage.request = Some(flow::Request::Job(id, 0));
            return;
        }
        let Ok((_, c)) = chargers.get(id) else {
            practice.release(&mut chargers);
            ambient.timer.unpause();
            site.demand_state.enabled = true;
            return;
        };
        // A technician takes the player back to the lot before the job is
        // finished. Give both routes the same first customer on completion.
        if let Some(request) = c.connectors.callout {
            practice.contract = Some(request);
            return;
        }
        let completed = current.is_some_and(|s| s.work().status == Status::HandedBack)
            || practice.contract.take().is_some_and(|request| {
                requests
                    .get(request)
                    .and_then(|r| r.service)
                    .is_some_and(|call| call.paid.is_some())
            });
        if completed && !practice.customer {
            site.driver_schedule.drivers.push(visit(
                "First customer",
                &c.id,
                clock.game_time + 2.,
                VehicleType::Compact,
                3.,
            ));
            practice.customer = true;
        } else if current.is_none()
            && !site.demand_state.enabled
            && (!practice.customer || c.session_count > 0)
        {
            // Keep the scripted first booking ahead of generated visitors.
            // Cancelling the order also returns this sandbox to normal play.
            site.demand_state.enabled = true;
            ambient.timer.unpause();
            practice.release(&mut chargers);
        }
        return;
    }
    if !practice.built {
        build.selected_tool = BuildTool::Select;
        shift::equip(site, &mut game, shift::practice_unit()).expect("First Street starter layout");
        practice.built = true;
        return;
    }
    if !player.character.is_some_and(|kind| models.ready(kind)) || !models.service_ready() {
        return;
    }
    let unit = |pad| {
        chargers
            .iter()
            .find_map(|(id, c)| (c.grid_position == Some(pad)).then_some(id))
    };
    let (Some(pickup), Some(id)) = (unit((8, 9)), unit((10, 9))) else {
        return;
    };
    let Ok([(_, mut peer), (_, mut c)]) = chargers.get_many_mut([pickup, id]) else {
        return;
    };
    let Ok(mut worker) = hosts.single_mut() else {
        return;
    };
    let pad = c.grid_position.unwrap();
    *worker = shift::approach(equipment::mounting(&scene, site, pad));
    site.parts_cart.stop = if practice.filter {
        kilowatt_tycoon::resources::CartStop::Bay(pad)
    } else {
        crate::live::cart::Stop::held_by(*worker)
    };
    if c.lead_count() > 1 {
        c.mate_connector(1, 10.);
        c.connectors.heads[1].latch = 0.43;
        kilowatt_tycoon::systems::release_connector(&mut c, 0.);
    }
    practice.jam_chances = Some([
        (pickup, std::mem::take(&mut peer.connector_jam_chance)),
        (id, std::mem::take(&mut c.connector_jam_chance)),
    ]);
    game.first_technician_fault_injected = true;
    clock.game_time = 8. * 3600.;
    clock.total_game_time = clock.game_time;
    clock.set_speed(GameSpeed::Normal);
    if practice.filter {
        c.rack.filter.zones = [0.91, 0.72, 0.85];
        c.rack.filter.embedded = 0.11;
    } else {
        commands.entity(id).insert(SeveredCable);
        shift::fault(&mut c, clock.total_game_time);
    }
    site.service_strategy.pricing.mode = PricingMode::Flat;
    site.service_strategy.pricing.flat.price_kwh = 0.48;
    // Drive-by traffic can turn into a booking independently of scheduled
    // demand. Keep both streams out until the first paid handback.
    ambient.timer.pause();
    site.demand_state.enabled = false;
    site.driver_schedule = DriverSchedule {
        drivers: vec![visit(
            "Early pickup",
            &peer.id,
            clock.game_time + 0.25,
            VehicleType::Pickup,
            16.,
        )],
        ..default()
    };
    build.start_day();
    if !practice.filter {
        // Seed only the sandbox. Billing still goes through the normal desk.
        if option("watch=1") {
            hero.assign(site.id, id);
        }
        if option("revisit=1") {
            c.last_hero_service = player.character;
        }
    }
    selected.0 = Some(id);
    garage.request = Some(flow::Request::Job(id, 0));
    practice.target = Some(id);
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Rates {
    frames: u32,
    revisit: bool,
    expected_opex: Option<f32>,
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn rehearse(
    mut ticks: Local<usize>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut garage: ResMut<Garage>,
    mut hero: ResMut<kilowatt_tycoon::resources::HeroAssignment>,
    mut commands: Commands,
    mut rates: Local<Rates>,
    practice: Res<Practice>,
    saves: Res<CompanySaves>,
    player: Res<PlayerProfile>,
    mut units: Query<&mut Charger>,
    game: Res<GameState>,
    clock: Res<GameClock>,
    drivers: Query<&Driver>,
    mut timing: ResMut<bevy::time::TimeUpdateStrategy>,
    mut exit: MessageWriter<AppExit>,
) {
    *ticks += 1;
    if ticks.is_multiple_of(120) {
        eprintln!(
            "Rehearsal frame {} · built {} · opened {} · customer {} · next {:?}",
            *ticks,
            practice.built,
            practice.opened,
            practice.customer,
            garage.active.as_ref().map(|s| (
                s.work().elapsed,
                s.primary(),
                s.note,
                s.work().ticket_step,
                s.work().facts,
                s.work().door,
                s.work().verified
            ))
        );
    }
    assert!(
        *ticks < 2600,
        "practice stalled after {} pieces",
        practice.built
    );
    assert_eq!(saves.status, kilowatt_tycoon::save::SaveStatus::Disabled);
    keys.release(KeyCode::Enter);
    keys.release(KeyCode::KeyT);
    let Some(kind) = player.character else { return };
    // Ant's efficiency perk shortens the 20-minute repair to 14 minutes.
    let labour = if kind == CharacterKind::Ant {
        110.
    } else {
        125.
    };
    if let Some(s) = garage.active.as_ref() {
        assert_eq!(s.number, 4);
        if option("rates") && s.briefing {
            use bevy::render::view::screenshot::Screenshot;
            use kilowatt_tycoon::resources::TechnicianRate;
            if !s.can_hire() {
                return;
            }
            rates.frames += 1;
            if !rates.revisit && rates.frames == 1 {
                // Preview the regular price, then post the selected hero here.
                assert_eq!(s.estimate.unwrap().total(), 350. + labour);
                hero.assign(s.order.site, s.unit());
                return;
            }
            let quote = s.estimate.unwrap();
            let label = if rates.revisit {
                assert_eq!(quote.rate, TechnicianRate::PriorWork(kind));
                assert_eq!(quote.labour(), 2. * labour);
                assert_eq!(quote.total(), 350. + 2. * labour);
                "worked"
            } else {
                assert_eq!(quote.rate, TechnicianRate::Watching(kind));
                assert_eq!(quote.total(), 350. + 1.5 * labour);
                "watching"
            };
            if rates.frames == 6 {
                let hero_name = kind.call_sign().to_lowercase();
                commands.spawn(Screenshot::primary_window()).observe(
                    crate::live::verify::save_still("", format!("{hero_name}-{label}.png")),
                );
            }
            if rates.frames < 14 {
                return;
            }
            if rates.revisit {
                rates.expected_opex =
                    Some(units.get(s.unit()).unwrap().total_repair_opex + quote.total());
                keys.press(KeyCode::KeyT);
                return;
            }
        }
        if option("delegate") {
            assert!(s.briefing && s.can_hire());
            rates.expected_opex = Some(s.estimate.unwrap().total());
            keys.press(KeyCode::KeyT);
        } else if !s.tool_input(&mut keys)
            && s.work().remaining <= 0.
            && !s.travelling()
            && ticks.is_multiple_of(3)
        {
            keys.press(KeyCode::Enter);
        }
    } else if practice.customer {
        let c = units.get(practice.target.unwrap()).unwrap();
        *timing = bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        );
        if ticks.is_multiple_of(120) {
            eprintln!(
                "Returned at {:?} {} · bay {:?} · visitors {:?}",
                clock.speed,
                clock.game_time,
                c.state(),
                drivers
                    .iter()
                    .map(|d| (&d.id, d.state, d.assigned_charger == practice.target))
                    .collect::<Vec<_>>()
            );
        }
        if rates.revisit {
            if let Some(expected) = rates.expected_opex
                && c.connectors.callout.is_none()
            {
                rates.expected_opex = None;
                assert_eq!(c.total_repair_opex, expected);
                assert_eq!(c.connectors.revision, [2, 0]);
                assert!(c.current_fault.is_none());
                assert_eq!(game.daily_history.current_day.dispatches, 1);
                game.ledger.verify_cash(game.cash).unwrap();
                println!(
                    "Verified {}'s 1.5× quote, hands-on work, paid customer and 2× follow-up technician invoice.",
                    kind.call_sign()
                );
                exit.write(AppExit::Success);
            }
            return;
        }
        if c.session_count > 0 {
            assert!(
                practice.jam_chances.is_none(),
                "practice must release normal incidents after payment"
            );
            if practice.filter {
                assert_eq!(c.connectors.revision, [0, 0]);
                assert!(!c.rack.filter_due());
                assert_eq!(c.rack.filter.revision, 0);
                assert_eq!(c.conversion().capacity_kw, c.rack_spec().nominal_kw());
            } else {
                assert_eq!(c.connectors.revision, [1, 0]);
                assert!(c.rack.modules[1].worn());
                assert!(c.conversion().capacity_kw < c.rack_spec().nominal_kw());
            }
            if option("delegate") {
                assert_eq!(Some(c.total_repair_opex), rates.expected_opex);
                if !practice.filter {
                    let factor = if option("revisit=1") {
                        2.
                    } else if option("watch=1") {
                        1.5
                    } else {
                        1.
                    };
                    assert_eq!(c.total_repair_opex, 350. + factor * labour);
                }
                assert_eq!(game.daily_history.current_day.dispatches, 1);
                assert!(c.connectors.callout.is_none());
            }
            assert!(c.total_revenue > 0.);
            assert!(c.rack.modules[1].online());
            assert_eq!(c.rack.modules[1].revision, 0);
            game.ledger.verify_cash(game.cash).unwrap();
            if option("rates") {
                assert_eq!(c.last_hero_service, Some(kind));
                rates.frames = 0;
                rates.revisit = true;
                // Repeat the same fault so both quotes include the same part.
                let id = practice.target.unwrap();
                shift::fault(&mut units.get_mut(id).unwrap(), clock.total_game_time);
                commands.entity(id).insert(SeveredCable);
                garage.request = Some(flow::Request::Job(id, 0));
                return;
            }
            println!(
                "Verified standalone practice, safe handback and first customer with persistent saves disabled."
            );
            exit.write(AppExit::Success);
        }
    }
}
