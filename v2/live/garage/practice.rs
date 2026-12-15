//! A playable rehearsal on First Street. No tutorial inputs, grants or
//! scripted repair outcomes. The rehearsal never opens a company slot.
use super::*;
use kilowatt_tycoon::{
    components::{PatienceLevel, SeveredCable, VehicleType},
    resources::{DriverData, DriverSchedule, GameClock, GameState, MultiSiteManager, PricingMode},
};

#[derive(Resource, Default)]
pub(super) struct Practice {
    built: bool,
    target: Option<Entity>,
    opened: bool,
    customer: bool,
}

pub(super) fn requested() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().any(|a| a == "--garage" || a == "--verify-garage-practice")
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| {
                q.trim_start_matches('?')
                    .split('&')
                    .any(|arg| arg == "garage=1")
            })
    }
}

pub(super) fn install(app: &mut App) {
    if !requested() {
        return;
    }
    kilowatt_tycoon::save::temporary_company(app);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::SupabaseConfig>();
    app.init_resource::<Practice>()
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
    *practice = default();
    player.name = "Garage practice".to_string();
    player.character = Some(CharacterKind::Raccoon);
    tutorial.skip();
}

pub(super) fn visit(id: &str, target: &str, at: f32, vehicle: VehicleType, kwh: f32) -> DriverData {
    DriverData {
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
) {
    let Some(site) = sites
        .active_site_mut()
        .filter(|s| s.root_entity.is_some() && scene.active && scene.site == Some(s.id))
    else {
        return;
    };
    if let Some(id) = practice.target {
        if let Some(s) = garage.active.as_ref().filter(|s| s.unit() == id) {
            practice.opened = true;
            if s.work().status == Status::HandedBack && !practice.customer {
                let Ok((_, c)) = chargers.get(id) else {
                    return;
                };
                site.driver_schedule.drivers.push(visit(
                    "First customer",
                    &c.id,
                    clock.game_time + 2.,
                    VehicleType::Compact,
                    3.,
                ));
                practice.customer = true;
            }
        } else if !practice.opened {
            garage.request = Some((id, 0));
        } else if !site.demand_state.enabled {
            // Keep the scripted first booking ahead of generated visitors.
            // Cancelling the order also returns this sandbox to normal play.
            if !practice.customer || chargers.get(id).is_ok_and(|(_, c)| c.session_count > 0) {
                site.demand_state.enabled = true;
                ambient.timer.unpause();
            }
        }
        return;
    }
    if !practice.built {
        build.selected_tool = BuildTool::Select;
        shift::equip(site, &mut game).expect("First Street starter layout");
        practice.built = true;
        return;
    }
    if !models.ready(CharacterKind::Raccoon) || !models.service_ready() {
        return;
    }
    let Some(peer) = chargers
        .iter()
        .find_map(|(_, c)| (c.grid_position == Some((8, 9))).then(|| c.id.clone()))
    else {
        return;
    };
    let Some((id, mut c)) = chargers
        .iter_mut()
        .find(|(_, c)| c.grid_position == Some((10, 9)))
    else {
        return;
    };
    c.mate_connector(1, 10.);
    c.connectors.heads[1].latch = 0.43;
    kilowatt_tycoon::systems::release_connector(&mut c, 0.);
    c.connector_jam_chance = 0.;
    commands.entity(id).insert(SeveredCable);
    game.first_technician_fault_injected = true;
    clock.game_time = 8. * 3600.;
    clock.total_game_time = clock.game_time;
    clock.set_speed(GameSpeed::Normal);
    shift::fault(&mut c, clock.total_game_time);
    site.service_strategy.pricing.mode = PricingMode::Flat;
    site.service_strategy.pricing.flat.price_kwh = 0.48;
    // Drive-by traffic can turn into a booking independently of scheduled
    // demand. Keep both streams out until the first paid handback.
    ambient.timer.pause();
    site.demand_state.enabled = false;
    site.driver_schedule = DriverSchedule {
        drivers: vec![visit(
            "Early pickup",
            &peer,
            clock.game_time + 0.25,
            VehicleType::Pickup,
            16.,
        )],
        ..default()
    };
    build.start_day();
    selected.0 = Some(id);
    garage.request = Some((id, 0));
    practice.target = Some(id);
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn rehearse(
    mut ticks: Local<usize>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    garage: Res<Garage>,
    practice: Res<Practice>,
    saves: Res<CompanySaves>,
    units: Query<&Charger>,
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
    if let Some(s) = garage.active.as_ref() {
        assert_eq!(s.number, 4);
        if !s.tool_input(&mut keys)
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
        if c.session_count > 0 {
            assert_eq!(c.connectors.revision, [1, 0]);
            assert!(c.total_revenue > 0.);
            assert!(c.rack.modules[1].online() && c.rack.modules[1].worn());
            assert_eq!(c.rack.modules[1].revision, 0);
            assert!(c.conversion().capacity_kw < c.rack_spec().nominal_kw());
            game.ledger.verify_cash(game.cash).unwrap();
            println!(
                "Verified standalone practice, safe handback and first customer with persistent saves disabled."
            );
            exit.write(AppExit::Success);
        }
    }
}
