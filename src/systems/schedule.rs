//! The live game's Update schedule. Both renderers send input to this world.
//! Ordering and run conditions are separate concerns. Even a skipped phase
//! orders its neighbours, including the closed-station repair path.
use super::*;
use crate::states::simulation_running;
use bevy_northstar::prelude::PathingSet;

#[cfg(test)]
mod tests;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSystemSet {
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
}

/// Random incident generation, separate from responding to incidents. A
/// scripted playtest can supply its own faults and actors at known times.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RandomIncidents;

/// Keep one dependency spine. In particular, the UI never decides whether
/// navigation happens before billing. Start Day is accepted in UiUpdate, so
/// Last can checkpoint the opening layout before the first clock tick.
pub(super) fn configure(app: &mut App) {
    use GameSystemSet::*;
    app.configure_sets(
        Update,
        (
            SiteUpdate.run_if(is_game_visible),
            Input.run_if(is_playing),
            (TimeUpdate, Environment)
                .chain()
                .run_if(simulation_running.and(is_station_open)),
            (BuildInput, GridSync).chain().run_if(is_playing),
            (
                DriverSpawn,
                PathingSet,
                MovementUpdate,
                Arrival,
                ChargerUpdate,
                PowerDispatch,
                ChargingUpdate,
                PatienceUpdate,
                TicketUpdate,
                PowerUpdate,
                UtilityBilling,
            )
                .chain()
                .run_if(simulation_running.and(is_station_open)),
            // Booking a tech and hands-on repairs are also legal before opening.
            ActionExecution.run_if(is_playing),
            (WinLoseCheck, EndOfShift)
                .chain()
                .run_if(simulation_running.and(is_station_open)),
            (SpriteUpdate, UiUpdate).chain().run_if(is_game_visible),
        )
            .chain(),
    );
}

pub(super) fn install(app: &mut App) {
    configure(app);
    sites(app);
    controls(app);
    vehicles(app);
    field_actors(app);
    charging(app);
    service(app);
}

fn sites(app: &mut App) {
    use GameSystemSet::*;
    app.add_systems(
        Update,
        (
            handle_site_switch,
            cleanup_sold_site_technician_state,
            cleanup_sold_site,
            spawn_missing_site_roots,
            update_site_entity_visibility,
        )
            .chain()
            .in_set(SiteUpdate),
    );
    app.add_systems(
        Update,
        (
            tiled_maps::spawn_site_tiled_maps,
            tiled_maps::sync_tiled_map_visibility,
            tiled_maps::despawn_sold_site_tiled_maps,
        )
            .chain()
            .after(SiteUpdate)
            .run_if(is_game_visible),
    );
    app.add_systems(
        Update,
        (
            (
                sync_chargers_with_grid,
                sync_transformers_with_grid,
                crate::resources::strategy::sync_amenity_from_grid,
                sync_site_pathfinding,
            ),
            cleanup_sold_charger_references,
            rf_environment_system,
        )
            .chain()
            .in_set(GridSync),
    );
}

fn controls(app: &mut App) {
    use GameSystemSet::*;
    app.add_systems(
        Update,
        (
            click_to_select_charger.run_if(world_input_enabled),
            keyboard_shortcuts.run_if(crate::states::gameplay_shortcuts_enabled),
            (
                fleet::fleet_offer_interaction_system,
                fleet::spawn_fleet_offer_banner,
            )
                .chain(),
        )
            .in_set(Input),
    );
    app.add_systems(
        Update,
        (
            (
                build_keyboard_shortcuts,
                build_placement_system,
                (update_placement_cursor, update_sell_cursor),
            )
                .chain()
                .run_if(world_input_enabled),
            cancel_placement_preview.run_if(not(world_input_enabled)),
        )
            .in_set(BuildInput),
    );
}

pub(super) fn vehicles(app: &mut App) {
    use GameSystemSet::*;
    // Apply each arrival before the next source selects a bay. Booked
    // regulars insert between fleet and retail via ReturnsPlugin.
    app.add_systems(
        Update,
        (
            fleet::fleet_spawn_system,
            driver_spawn_system,
            ambient_to_customer_system.run_if(crate::weekly::company_mode),
            spawn_ambient_traffic.run_if(crate::weekly::company_mode),
            vehicle_lane_preferences,
        )
            .chain()
            .in_set(DriverSpawn),
    );
    app.add_systems(
        Update,
        (
            northstar_move_vehicles,
            northstar_arrival_detection,
            northstar_trigger_departure,
            northstar_cleanup_exited,
            northstar_cleanup_ambient,
            northstar_handle_pathfinding_failed,
            northstar_handle_reroute_failed,
            northstar_clear_cooldown_on_success,
        )
            .chain()
            .in_set(MovementUpdate),
    );
    app.add_systems(Update, driver_arrival_system.in_set(Arrival));
}

fn field_actors(app: &mut App) {
    use GameSystemSet::*;
    app.add_systems(
        Update,
        (
            sync_viewed_technician_avatar_system,
            technician_movement_system,
            technician_arrival_detection,
            cleanup_exited_technicians,
            recover_orphaned_leaving_technician_system,
        )
            .chain()
            .in_set(MovementUpdate),
    );
    app.add_systems(
        Update,
        (
            robber::robber_movement_system,
            robber::robber_arrival_system,
            robber::robber_stealing_system,
            robber::robber_flee_arrival_system,
            robber::robber_cleanup_system,
            hacker::hacker_movement_system,
            hacker::hacker_arrival_system,
            hacker::hacker_attack_system,
            hacker::hacker_flee_arrival_system,
            hacker::hacker_cleanup_system,
        )
            .chain()
            .after(driver_arrival_system)
            .in_set(Arrival),
    );
}

fn charging(app: &mut App) {
    use GameSystemSet::*;
    app.add_systems(
        Update,
        (time_system, tick_demand_boosts).chain().in_set(TimeUpdate),
    );
    app.add_systems(
        Update,
        (environment_system, log_environment_changes)
            .chain()
            .in_set(Environment),
    );
    app.add_systems(
        Update,
        (
            scenario_events::scenario_event_system,
            charger_state_system,
            charger_cooldown_system,
            scripted_fault_system,
            stochastic_fault_system.in_set(RandomIncidents),
            guaranteed_day1_technician_fault_system,
            robber::cable_theft_system.in_set(RandomIncidents),
            hacker::hacker_spawn_system.in_set(RandomIncidents),
            hacker::debug_spawn_hacker.run_if(crate::states::gameplay_shortcuts_enabled),
            hacker::hacker_effect_tick_system,
            fault_detection_system,
            kick_drivers_from_faulted_chargers,
            reliability_degradation_system,
        )
            .chain()
            .in_set(ChargerUpdate),
    );
    app.add_systems(
        Update,
        grid_event_system
            .before(power_dispatch_system)
            .in_set(PowerDispatch),
    );
    station_energy(app);
    app.add_systems(
        Update,
        (
            patience_system,
            frustrated_driver_system,
            init_driver_emotions,
            evaluate_driver_emotions,
            sync_mood_with_emotion,
            fleet::fleet_sla_system,
        )
            .chain()
            .in_set(PatienceUpdate),
    );
    app.add_systems(Update, ticket_sla_system.in_set(TicketUpdate));
    app.add_systems(
        Update,
        (
            power_system,
            update_transformer_overload_fire_state,
            dispatch_firetrucks_to_transformer_fires,
            update_emergency_firetruck_response,
            sync_transformer_fire_vfx,
            animate_transformer_fire_vfx,
            update_water_spray_vfx,
        )
            .chain()
            .in_set(PowerUpdate),
    );
    app.add_systems(
        Update,
        demand_warnings::monitor_demand_warnings
            .after(utility_billing_system)
            .in_set(UtilityBilling),
    );
}

/// Shared by the campaign, station regression tests and native host.
/// Callers supply grid events beforehand and may observe the billed sample.
pub(super) fn station_energy(app: &mut App) {
    use GameSystemSet::*;
    app.add_systems(Update, power_dispatch_system.in_set(PowerDispatch));
    app.add_systems(
        Update,
        (
            charging_system,
            queue_assignment_system,
            finish_assisted_departures,
        )
            .chain()
            .in_set(ChargingUpdate),
    );
    app.add_systems(Update, utility_billing_system.in_set(UtilityBilling));
}

fn service(app: &mut App) {
    use GameSystemSet::*;
    // Reconcile before emitting dispatch messages. Booking must win a
    // same-frame race with DIY work, including on a closed station.
    app.add_systems(
        Update,
        (
            action_system,
            (
                reconcile_repair_requests_system,
                handle_oem_upgrade_existing_faults,
                om_auto_dispatch_system,
                dispatch_closing_assistance,
                recover_dispatchable_requests_system,
            )
                .chain()
                .run_if(is_station_open),
            dispatch_technician_system,
            (technician_travel_system, technician_repair_system)
                .chain()
                .run_if(is_station_open),
            hero_repair_system,
        )
            .chain()
            .in_set(ActionExecution),
    );
    app.add_systems(
        Update,
        (
            win_lose_system,
            check_achievements.run_if(crate::weekly::company_mode),
        )
            .chain()
            .in_set(WinLoseCheck),
    );
    app.add_systems(Update, day_ending_system.in_set(EndOfShift));
    install_result_transition(app);
}

/// Evaluating a shift needs a running clock. Honouring an already
/// decided result also applies before opening and at zero speed.
fn install_result_transition(app: &mut App) {
    app.add_systems(
        Update,
        check_game_over_transition
            .after(GameSystemSet::EndOfShift)
            .before(GameSystemSet::SpriteUpdate)
            .run_if(is_playing),
    );
}
