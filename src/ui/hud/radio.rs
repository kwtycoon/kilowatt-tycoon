//! The station indicator always follows Operations, independent of which
//! operator is on duty. Doc's handheld is a separate, local measurement.
use crate::{
    resources::{BuildState, MultiSiteManager},
    ui::{NavigationState, SecondaryNav},
};
use bevy::prelude::*;

#[derive(Component)]
pub(crate) struct FlatRadio;

#[derive(Component)]
pub(crate) struct RadioPower;

#[derive(Component)]
pub(crate) struct RadioBar(u8);

/// Shared contents for the map and 3D station's Operations shortcuts.
pub fn spawn_rf_indicator(parent: &mut ChildSpawnerCommands, font: Handle<Font>) {
    parent
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|content| {
            content
                .spawn((
                    Node {
                        align_items: AlignItems::End,
                        column_gap: px(2),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|bars| {
                    for step in 1..=4 {
                        bars.spawn((
                            RadioBar(step),
                            Node {
                                width: px(4),
                                height: px(4 * step as i32 + 1),
                                ..default()
                            },
                            BorderRadius::all(px(1)),
                            BackgroundColor(Color::NONE),
                            Pickable::IGNORE,
                        ));
                    }
                });
            content.spawn((
                RadioPower,
                Text::default(),
                TextFont {
                    font,
                    font_size: 15.,
                    ..default()
                },
                TextLayout::new_with_no_wrap(),
                Pickable::IGNORE,
            ));
        });
}

pub(crate) fn update_rf_indicator(
    sites: Res<MultiSiteManager>,
    mut texts: Query<(&mut Text, &mut TextColor), With<RadioPower>>,
    mut bars: Query<(&RadioBar, &mut BackgroundColor)>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let reading = site.rf_environment.coverage().weakest;
    let count = reading.bars();
    let tint = match count {
        0 | 1 => Color::srgb_u8(255, 153, 123),
        2 => Color::srgb_u8(255, 202, 79),
        _ => Color::srgb_u8(116, 233, 176),
    };
    let label = format!("RF  {:.1} dBm", reading.signal_dbm);
    for (mut text, mut color) in &mut texts {
        if text.0 != label {
            text.0.clone_from(&label);
        }
        color.set_if_neq(TextColor(tint));
    }
    for (step, mut fill) in &mut bars {
        fill.set_if_neq(BackgroundColor(if step.0 <= count {
            tint
        } else {
            tint.with_alpha(0.24)
        }));
    }
}

pub(crate) fn open_flat_radio(
    buttons: Query<&Interaction, (Changed<Interaction>, With<FlatRadio>)>,
    mut nav: ResMut<NavigationState>,
    mut build: ResMut<BuildState>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        build.cancel_placement();
        nav.set_secondary(SecondaryNav::StatsOperations);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{BuildTool, SiteArchetype, SiteGrid, SiteId, SiteState};

    #[test]
    fn radio_tracks_the_selected_site_and_stops_placement_on_the_way_to_operations() {
        let mut sites = MultiSiteManager::default();
        for (id, kw) in [(SiteId(2), 150.), (SiteId(7), 0.)] {
            let mut site = SiteState::new(
                id,
                SiteArchetype::ParkingLot,
                String::new(),
                500.,
                1.,
                1,
                (16, 12),
            );
            site.grid = SiteGrid::new(16, 12);
            site.grid.entry_pos = (0, 6);
            let rf = &mut site.rf_environment;
            rf.begin(&site.grid, 75., 0);
            rf.charging(Some((12, 6)), kw);
            rf.measure((12, 6));
            rf.finish();
            sites.owned_sites.insert(id, site);
        }
        sites.switch_to_site(SiteId(2)).unwrap();
        let mut app = App::new();
        app.insert_resource(sites)
            .init_resource::<NavigationState>()
            .insert_resource(BuildState {
                selected_tool: BuildTool::RfBooster,
                is_dragging: true,
                ..default()
            })
            .add_systems(Update, (open_flat_radio, update_rf_indicator));
        app.world_mut().spawn((FlatRadio, Interaction::Pressed));
        let text = app.world_mut().spawn((RadioPower, Text::default())).id();
        let bar = app
            .world_mut()
            .spawn((RadioBar(3), BackgroundColor::default()))
            .id();
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world.resource::<NavigationState>().secondary,
            SecondaryNav::StatsOperations
        );
        assert_eq!(
            world.resource::<BuildState>().selected_tool,
            BuildTool::Select
        );
        assert!(!world.resource::<BuildState>().is_dragging);
        assert_eq!(world.get::<Text>(text).unwrap().0, "RF  -61.7 dBm");
        let red = world.get::<TextColor>(text).unwrap().0;
        assert!(world.get::<BackgroundColor>(bar).unwrap().0.alpha() < 1.);
        world
            .resource_mut::<MultiSiteManager>()
            .switch_to_site(SiteId(7))
            .unwrap();
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Text>(text).unwrap().0, "RF  -61.7 dBm");
        let green = world.get::<TextColor>(text).unwrap().0;
        assert_ne!(red, green);
        assert_eq!(world.get::<BackgroundColor>(bar).unwrap().0, green);
    }
}
