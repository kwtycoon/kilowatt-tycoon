//! Build the production schedule without loading a window, maps or shaders.
use super::*;
use crate::resources::GameClock;
use bevy_northstar::prelude::{CardinalNeighborhood, NorthstarPlugin};
use std::{any::TypeId, collections::HashMap};

fn game() -> App {
    let mut app = App::new();
    app.add_plugins((
        bevy::state::app::StatesPlugin,
        crate::states::StatesPlugin,
        SystemsPlugin,
        crate::ui::UiPlugin,
        crate::weekly::WeeklyPlugin,
        crate::returns::ReturnsPlugin,
        crate::save::SavePlugin,
        NorthstarPlugin::<CardinalNeighborhood>::default(),
    ));
    app
}

fn id<M>(s: impl IntoSystem<(), (), M>) -> TypeId {
    s.system_type_id()
}

// Function types survive even when Bevy's debug names are disabled. Check
// causal paths, leaving unrelated work free to run in parallel.
macro_rules! path {
    ($($system:path),+ $(,)?) => {
        [$((id($system), stringify!($system))),+]
    };
}

#[test]
fn production_update_orders_shared_writers() {
    let mut app = game();
    app.world_mut().schedule_scope(Update, |world, schedule| {
        schedule.initialize(world).unwrap();
        // Indexing by type below would hide duplicate registrations.
        for (ty, name) in path![
            power_dispatch_system,
            charging_system,
            utility_billing_system
        ] {
            let count = schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.as_ref().type_id() == ty)
                .count();
            assert_eq!(count, 1, "expected a single {name}");
        }
        let systems: HashMap<_, _> = schedule
            .systems()
            .unwrap()
            .enumerate()
            .map(|(i, (key, system))| (system.as_ref().type_id(), (key, i)))
            .collect();
        let check = |path: &[(TypeId, &str)]| {
            let mut previous = None;
            let mut names = HashMap::new();
            for &(ty, name) in path {
                let &(key, index) = systems.get(&ty).unwrap_or_else(|| panic!("missing {name}"));
                if let Some((earlier, prior)) = previous {
                    assert!(index > prior, "{earlier} must precede {name}");
                }
                names.insert(key, name);
                previous = Some((name, index));
            }
            // A lucky topological sort isn't an ordering guarantee.
            for (a, b, _) in schedule.graph().conflicting_systems() {
                if let (Some(first), Some(second)) = (names.get(a), names.get(b)) {
                    panic!("unordered access to shared state by {first} and {second}");
                }
            }
        };
        // Submitting the name removes SetupStep. A later "Next" system
        // cannot borrow the resource even if the set condition passed.
        check(&path![
            crate::states::handle_character_selection,
            crate::states::handle_next_button,
            crate::states::handle_name_input,
            crate::states::handle_start_button,
        ]);
        check(&path![
            build_keyboard_shortcuts,
            crate::states::toggle_pause,
            crate::ui::close_radial_menu_on_deselect,
        ]);
        check(&path![
            handle_site_switch,
            time_system,
            build_keyboard_shortcuts,
            build_placement_system,
            sync_chargers_with_grid,
            rf_environment_system,
            fleet_spawn_system,
            driver_spawn_system,
            northstar_move_vehicles,
            northstar_arrival_detection,
            driver_arrival_system,
            charger_state_system,
            fault_detection_system,
            kick_drivers_from_faulted_chargers,
            power_dispatch_system,
            charging_system,
            queue_assignment_system,
            patience_system,
            power_system,
            utility_billing_system,
            action_system,
            dispatch_technician_system,
            hero_repair_system,
            day_ending_system,
            crate::ui::sidebar::handle_start_day_button,
        ]);
        check(&path![
            handle_site_switch,
            sync_viewed_technician_avatar_system,
            technician_movement_system,
            technician_arrival_detection,
            action_system,
            reconcile_repair_requests_system,
            om_auto_dispatch_system,
            dispatch_closing_assistance,
            recover_dispatchable_requests_system,
            dispatch_technician_system,
            technician_travel_system,
            technician_repair_system,
            hero_repair_system,
            win_lose_system,
            day_ending_system,
        ]);
    });
}

#[derive(Resource, Default)]
struct Trace(Vec<GameSystemSet>);

#[test]
fn phases_follow_station_and_pause_state() {
    use GameSystemSet::*;
    let mut app = App::new();
    app.init_resource::<Trace>()
        .init_resource::<GameClock>()
        .init_resource::<crate::resources::BuildState>();
    configure(&mut app);

    let all = [
        SiteUpdate,
        Input,
        TimeUpdate,
        Environment,
        BuildInput,
        GridSync,
        DriverSpawn,
        MovementUpdate,
        Arrival,
        ChargerUpdate,
        PowerDispatch,
        ChargingUpdate,
        PatienceUpdate,
        TicketUpdate,
        PowerUpdate,
        UtilityBilling,
        ActionExecution,
        WinLoseCheck,
        EndOfShift,
        SpriteUpdate,
        UiUpdate,
    ];
    for phase in all.into_iter().rev() {
        app.add_systems(
            Update,
            (move |mut trace: ResMut<Trace>| trace.0.push(phase)).in_set(phase),
        );
    }
    let mut frame = |state, open, paused, expected: &[GameSystemSet]| {
        app.insert_resource(State::new(state));
        app.world_mut()
            .resource_mut::<crate::resources::BuildState>()
            .is_open = open;
        let mut clock = app.world_mut().resource_mut::<GameClock>();
        if paused {
            clock.pause();
        } else {
            clock.resume();
        }
        app.update();
        let trace = std::mem::take(&mut app.world_mut().resource_mut::<Trace>().0);
        assert_eq!(trace, expected, "{state:?}, open={open}, paused={paused}");
    };
    let setup = [
        SiteUpdate,
        Input,
        BuildInput,
        GridSync,
        ActionExecution,
        SpriteUpdate,
        UiUpdate,
    ];
    let visible = [SiteUpdate, SpriteUpdate, UiUpdate];
    frame(AppState::Loading, false, false, &[]);
    frame(AppState::Playing, false, false, &setup);
    frame(AppState::Playing, true, false, &all);
    frame(AppState::Playing, true, true, &setup);
    frame(AppState::Paused, true, false, &visible);
    frame(AppState::DayEnd, true, false, &visible);
    frame(AppState::Playing, true, false, &all);
}

#[test]
fn an_existing_result_can_leave_a_closed_or_clock_paused_station() {
    use crate::resources::{BuildState, GameResult, GameState};
    let mut app = App::new();
    app.insert_resource(State::new(AppState::Playing))
        .init_resource::<GameClock>()
        .init_resource::<BuildState>()
        .init_resource::<GameState>()
        .init_resource::<NextState<AppState>>();
    configure(&mut app);
    install_result_transition(&mut app);
    app.world_mut().resource_mut::<GameState>().result = GameResult::LostReputation;

    for open in [false, true] {
        app.world_mut().resource_mut::<BuildState>().is_open = open;
        if open {
            app.world_mut().resource_mut::<GameClock>().pause();
        }
        app.insert_resource(NextState::<AppState>::Unchanged);
        app.update();
        assert!(matches!(
            app.world().resource::<NextState<AppState>>(),
            NextState::Pending(AppState::GameOver)
        ));
    }
}

#[test]
fn escape_cancels_one_tool_and_only_the_next_press_pauses() {
    use crate::{
        resources::{BuildState, BuildTool, SelectedChargerEntity, TutorialState},
        states::{AppState, toggle_pause},
    };
    let mut tutorial = TutorialState::default();
    tutorial.skip();
    for tool in [
        BuildTool::Sell,
        BuildTool::ChargerL2,
        BuildTool::Transformer2500kVA,
    ] {
        let mut app = App::new();
        app.insert_resource(State::new(AppState::Playing))
            .init_resource::<NextState<AppState>>()
            .init_resource::<SelectedChargerEntity>()
            .insert_resource(tutorial.clone())
            .insert_resource(BuildState {
                selected_tool: tool,
                is_dragging: true,
                last_placed_tile: Some((4, 5)),
                ..default()
            })
            .add_systems(Update, (build_keyboard_shortcuts, toggle_pause).chain());
        let escape = |app: &mut App| {
            let mut keys = ButtonInput::default();
            keys.press(KeyCode::Escape);
            app.insert_resource(keys);
            app.update();
        };
        escape(&mut app);
        let world = app.world();
        assert!(
            matches!(
                *world.resource::<NextState<AppState>>(),
                NextState::Unchanged
            ),
            "{tool:?} also paused"
        );
        let build = world.resource::<BuildState>();
        assert_eq!(build.selected_tool, BuildTool::Select);
        assert!(!build.is_dragging);
        assert_eq!(build.last_placed_tile, None);
        escape(&mut app);
        assert!(matches!(
            *app.world().resource::<NextState<AppState>>(),
            NextState::Pending(AppState::Paused)
        ));
    }
}
