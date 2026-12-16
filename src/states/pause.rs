use bevy::prelude::*;

use crate::resources::SelectedChargerEntity;
use crate::states::AppState;

/// Marker component for pause menu UI elements.
#[derive(Component)]
pub struct PauseMenuUI;

/// A renderer may provide its own pause surface while retaining the
/// standard pause inputs and state transitions.
#[derive(Resource)]
pub struct CustomPauseUi;

/// Browser Back hides the canvas but leaves the same Bevy instance alive.
/// Enter the usual pause menu before the next simulation tick, so Forward
/// can resume the exact shift. Leave pages embedding just the canvas alone.
#[cfg(target_arch = "wasm32")]
pub(super) fn pause_behind_landing_page(
    build: Res<crate::resources::BuildState>,
    work: Query<(), With<crate::systems::garage::OnSite>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if work.is_empty()
        && build.is_open
        && matches!(*next, NextState::Unchanged)
        && let Some(window) = web_sys::window()
        && window.location().hash().is_ok_and(|hash| hash != "#play")
        && window
            .document()
            .is_some_and(|doc| doc.get_element_by_id("splash-page").is_some())
    {
        next.set(AppState::Paused);
    }
}

/// Types of buttons in the pause menu.
#[derive(Component, Debug, Clone, Copy)]
pub enum PauseMenuButton {
    Resume,
}

/// A menu click and the final tick of a shift can happen in either order.
/// A pending day report or company change always takes precedence.
pub fn request_pause(next: &mut NextState<AppState>) {
    if matches!(next, NextState::Unchanged) {
        next.set(AppState::Paused);
    }
}

/// Toggle pause state with Escape key.
pub fn toggle_pause(
    keyboard: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    selected: Res<SelectedChargerEntity>,
    tutorial: Res<crate::resources::TutorialState>,
) {
    if keyboard.just_pressed(KeyCode::Escape) {
        if selected.0.is_some() {
            return;
        }
        if tutorial.is_active() {
            return;
        }
        match current_state.get() {
            AppState::Playing => request_pause(&mut next_state),
            AppState::Paused => next_state.set(AppState::Playing),
            _ => {}
        }
    }
}

/// Handle pause menu button interactions.
pub fn pause_menu_system(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut interaction_query: Query<
        (&Interaction, &PauseMenuButton),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, button) in &mut interaction_query {
        if *interaction == Interaction::Pressed {
            match button {
                PauseMenuButton::Resume => next_state.set(AppState::Playing),
            }
        }
    }

    if keyboard.just_pressed(KeyCode::KeyR) {
        next_state.set(AppState::Playing);
    }
}

/// Called when exiting the paused state.
pub fn on_exit_paused(mut commands: Commands, query: Query<Entity, With<PauseMenuUI>>) {
    for entity in &query {
        commands.entity(entity).try_despawn();
    }
}

#[test]
fn pause_does_not_replace_a_pending_transition() {
    let mut next = NextState::Unchanged;
    request_pause(&mut next);
    assert!(matches!(next, NextState::Pending(AppState::Paused)));
    for state in [AppState::DayEnd, AppState::GameOver, AppState::Loading] {
        next.set(state);
        request_pause(&mut next);
        assert!(matches!(next, NextState::Pending(target) if target == state));
    }
}
