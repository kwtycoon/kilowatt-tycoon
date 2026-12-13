//! The shared save plugin resets the simulation. Reopen in the 3D view
//! without carrying over an energy overlay from the previous company.
use super::{ViewMode, management::EnergyView};
use bevy::prelude::*;
use kilowatt_tycoon::states::AppState;

pub(super) fn install(app: &mut App) {
    app.add_systems(OnEnter(AppState::Loading), fresh_view);
}

fn fresh_view(mut commands: Commands, mut started: Local<bool>) {
    if std::mem::replace(&mut *started, true) {
        commands.insert_resource(EnergyView::default());
        commands.insert_resource(ViewMode::default());
    }
}
