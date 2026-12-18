//! The shared update order. Hosts provide run conditions and the systems
//! that need their local resources. Standalone stations run every phase.
use crate::{
    lifecycle::finish_assisted_departures,
    technician::{cleanup_exited_technicians, recover_orphaned_leaving_technician_system},
    traffic::{northstar_cleanup_exited, northstar_clear_cooldown_on_success},
};
use bevy::{ecs::system::ScheduleSystem, prelude::*};
use bevy_northstar::prelude::PathingSet;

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
pub fn configure<V, P, R>(
    app: &mut App,
    visible: impl SystemCondition<V> + Clone,
    playing: impl SystemCondition<P> + Clone,
    running: impl SystemCondition<R> + Clone,
) {
    use GameSystemSet::*;
    app.configure_sets(
        Update,
        (
            SiteUpdate.run_if(visible.clone()),
            Input.run_if(playing.clone()),
            (TimeUpdate, Environment).chain().run_if(running.clone()),
            (BuildInput, GridSync).chain().run_if(playing.clone()),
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
                .run_if(running.clone()),
            // Booking a tech and hands-on repairs are also legal before opening.
            ActionExecution.run_if(playing),
            (WinLoseCheck, EndOfShift).chain().run_if(running),
            (SpriteUpdate, UiUpdate).chain().run_if(visible),
        )
            .chain(),
    );
}

/// Finish arrivals and departures before removing vehicles. Retry paths
/// only after all vehicles that exited this tick have released their cells.
pub fn vehicles<S, M, R, A>(
    app: &mut App,
    spawn: impl IntoScheduleConfigs<ScheduleSystem, S>,
    movement: impl IntoScheduleConfigs<ScheduleSystem, M>,
    retries: impl IntoScheduleConfigs<ScheduleSystem, R>,
    arrivals: impl IntoScheduleConfigs<ScheduleSystem, A>,
) {
    use GameSystemSet::*;
    app.add_systems(Update, spawn.chain().in_set(DriverSpawn));
    app.add_systems(
        Update,
        (
            movement.chain(),
            northstar_cleanup_exited,
            retries.chain(),
            northstar_clear_cooldown_on_success,
        )
            .chain()
            .in_set(MovementUpdate),
    );
    app.add_systems(Update, arrivals.in_set(Arrival));
}

pub fn energy<D, C, Q, B>(
    app: &mut App,
    dispatch: impl IntoScheduleConfigs<ScheduleSystem, D>,
    charging: impl IntoScheduleConfigs<ScheduleSystem, C>,
    promote: impl IntoScheduleConfigs<ScheduleSystem, Q>,
    billing: impl IntoScheduleConfigs<ScheduleSystem, B>,
) {
    use GameSystemSet::*;
    app.add_systems(Update, dispatch.in_set(PowerDispatch));
    app.add_systems(
        Update,
        (charging, promote, finish_assisted_departures)
            .chain()
            .in_set(ChargingUpdate),
    );
    app.add_systems(Update, billing.in_set(UtilityBilling));
}

pub fn crew<S, W, A>(
    app: &mut App,
    sync: impl IntoScheduleConfigs<ScheduleSystem, S>,
    walk: impl IntoScheduleConfigs<ScheduleSystem, W>,
    arrive: impl IntoScheduleConfigs<ScheduleSystem, A>,
) {
    app.add_systems(
        Update,
        (
            sync,
            walk,
            arrive,
            cleanup_exited_technicians,
            recover_orphaned_leaving_technician_system,
        )
            .chain()
            .in_set(GameSystemSet::MovementUpdate),
    );
}
