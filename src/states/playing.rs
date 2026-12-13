//! Playing state systems and utilities.
//!
//! This module provides run conditions and utilities for systems
//! that should only run during active gameplay.

mod company;
#[cfg(test)]
mod tests;

use bevy::prelude::*;
pub(crate) use company::rent_starter_site;

use crate::resources::BuildState;
use crate::states::AppState;

/// Only a local company may update its own clock, saves and campaign rules.
pub fn solo_play(#[cfg(feature = "v2")] session: Option<Res<crate::network::Session>>) -> bool {
    #[cfg(feature = "v2")]
    {
        session.is_none()
    }
    #[cfg(not(feature = "v2"))]
    {
        true
    }
}

/// Run condition: returns true if the game is in the Playing state
pub fn is_playing(state: Res<State<AppState>>) -> bool {
    *state.get() == AppState::Playing
}

/// Run condition: returns true if the game is in Playing or Paused state
pub fn is_game_active(state: Res<State<AppState>>) -> bool {
    matches!(state.get(), AppState::Playing | AppState::Paused)
}

/// Run condition: returns true if the game world should be visible
pub fn is_game_visible(state: Res<State<AppState>>) -> bool {
    state.get().is_game_visible()
}

/// Run condition that combines playing state with simulation not paused
pub fn simulation_running(
    app_state: Res<State<AppState>>,
    game_clock: Res<crate::resources::GameClock>,
) -> bool {
    *app_state.get() == AppState::Playing && !game_clock.is_paused()
}

/// Run condition: returns true if the station is open for business
/// This gates simulation systems to prevent time from advancing during build phase
pub fn is_station_open(build_state: Res<BuildState>) -> bool {
    build_state.is_open
}

/// Open a company shift only after the final layout is valid. Apply the
/// accounting attribution in the same operation. A player may have rented
/// or selected a different lot since the morning checkpoint.
pub fn begin_shift(
    site: &crate::resources::SiteState,
    build: &mut BuildState,
    game: &mut crate::resources::GameState,
) -> bool {
    if build.is_open || game.result.is_ended() || !site.grid.validate_for_open().can_open {
        return false;
    }
    build.cancel_placement();
    game.daily_history.current_day.site_id = Some(site.id);
    build.start_day();
    true
}

/// Transition to game over state when the game result is no longer in progress
pub fn check_game_over_transition(
    game_state: Res<crate::resources::GameState>,
    current_state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if *current_state.get() == AppState::Playing && game_state.result.is_ended() {
        next_state.set(AppState::GameOver);
    }
}

/// Every route to a different company goes through Loading. Continuing
/// from the day report starts a shift in the same world. Resuming from
/// the menu must not repeat either operation or recreate HUD resources.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PlayingEntry {
    Company,
    Shift,
    View,
}

fn entering_company(mut events: MessageReader<StateTransitionEvent<AppState>>) -> bool {
    !matches!(
        events.read().last().and_then(|e| e.exited),
        Some(AppState::DayEnd | AppState::Paused)
    )
}

fn starting_shift(mut events: MessageReader<StateTransitionEvent<AppState>>) -> bool {
    events.read().last().and_then(|e| e.exited) != Some(AppState::Paused)
}

pub(super) fn install_entry(app: &mut App) {
    use PlayingEntry::*;
    app.configure_sets(
        OnEnter(AppState::Playing),
        (
            Company.run_if(entering_company),
            Shift.run_if(starting_shift),
            View.run_if(entering_company),
        )
            .chain(),
    )
    .add_systems(
        OnEnter(AppState::Playing),
        (
            (
                rent_starter_site,
                crate::systems::spawn_missing_site_roots,
                crate::save::restore_equipment,
            )
                .chain()
                .in_set(Company),
            on_enter_playing.in_set(Shift),
        ),
    );
}

/// Take the accounting baseline after any new company or save has loaded.
pub fn on_enter_playing(
    mut commands: Commands,
    mut game_state: ResMut<crate::resources::GameState>,
    game_clock: Res<crate::resources::GameClock>,
    achievement_state: Res<crate::resources::achievements::AchievementState>,
    mut fleet_mgr: ResMut<crate::resources::FleetContractManager>,
) {
    game_state.ledger.current_date = game_clock.ledger_date();

    commands.insert_resource(crate::resources::achievements::AchievementSnapshot {
        unlocked_at_day_start: achievement_state.snapshot(),
    });

    // Rentals and station switches happen within Playing. Keep the catalog
    // ready for either site, and filter it at display time. Resuming from
    // Paused must not reset the schedule or re-offer declined contracts.
    if fleet_mgr.active.is_empty() && fleet_mgr.available.is_empty() {
        fleet_mgr.available = crate::resources::fleet::builtin_fleet_contracts();
    }
}
