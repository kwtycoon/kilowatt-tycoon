use super::*;
use crate::resources::{GameDataAssets, SiteArchetype, SiteListingInfo, SiteTemplateCache};
use crate::ui::input::{Button, Interaction};

fn listings() -> App {
    let mut sites = MultiSiteManager::default();
    for (archetype, rent_cost) in [
        (SiteArchetype::GasStation, 5000.),
        (SiteArchetype::FleetDepot, 8000.),
    ] {
        sites.available_sites.push(SiteListingInfo {
            archetype,
            name: archetype.display_name().into(),
            description: String::new(),
            rent_cost,
            grid_capacity_kva: 1000.,
            popularity: 60.,
            challenge_level: 1,
            grid_size: (30, 21),
        });
    }
    let mut app = App::new();
    app.insert_resource(sites)
        .init_resource::<RentCarouselState>()
        .init_resource::<GameState>()
        .init_resource::<NavigationState>()
        .init_resource::<GameDataAssets>()
        .init_resource::<SiteTemplateCache>()
        .init_resource::<ImageAssets>()
        .init_resource::<Assets<bevy_ecs_tiled::prelude::TiledMapAsset>>()
        .add_message::<SiteSwitchEvent>()
        // Refresh first on purpose. An unrelated tick must preserve a
        // live offer even in the order that originally lost the click.
        .add_systems(
            Update,
            (
                handle_carousel_navigation,
                update_rent_panel,
                handle_rent_button,
            )
                .chain(),
        );
    app.world_mut()
        .spawn((RentPanel::default(), Node::default()));
    app.update();
    app
}

fn button(app: &mut App) -> Entity {
    let w = app.world_mut();
    w.query_filtered::<Entity, With<RentSiteButton>>()
        .single(w)
        .unwrap()
}

#[test]
fn a_meter_update_cannot_destroy_a_pressed_rent_button() {
    let mut app = listings();
    let target = button(&mut app);
    let w = app.world_mut();
    w.resource_mut::<GameState>().add_charging_revenue(12.);
    let cash = w.resource::<GameState>().cash;
    w.entity_mut(target).insert(Interaction::Pressed);
    app.update();
    assert_eq!(app.world().resource::<GameState>().cash, cash - 5000.);
    app.update();
    assert_eq!(app.world().resource::<GameState>().cash, cash - 5000.);
    assert!(
        app.world()
            .resource::<MultiSiteManager>()
            .owns_archetype(SiteArchetype::GasStation)
    );
}

#[test]
fn a_reordered_catalog_cannot_substitute_a_different_property() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = listings();
    let target = button(&mut app);
    let w = app.world_mut();
    w.resource_mut::<MultiSiteManager>()
        .available_sites
        .swap(0, 1);
    w.entity_mut(target).insert(Interaction::Pressed);
    w.run_system_once(handle_rent_button).unwrap();
    let sites = w.resource::<MultiSiteManager>();
    assert!(sites.owns_archetype(SiteArchetype::GasStation));
    assert!(!sites.owns_archetype(SiteArchetype::FleetDepot));
}

#[test]
fn invalid_quotes_never_buy_and_only_one_live_confirmation_can_win() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = listings();
    let target = button(&mut app);
    let w = app.world_mut();
    let cash = w.resource::<GameState>().cash;
    w.resource_mut::<MultiSiteManager>().available_sites[0].rent_cost = 6000.;
    w.entity_mut(target).insert(Interaction::Pressed);
    w.run_system_once(handle_rent_button).unwrap();
    assert_eq!(w.resource::<GameState>().cash, cash);
    assert!(w.resource::<MultiSiteManager>().owned_sites.is_empty());

    for _ in 0..2 {
        w.spawn((
            Button,
            Interaction::Pressed,
            RentSiteButton {
                archetype: SiteArchetype::GasStation,
                rent_cost: 6000.,
            },
        ));
    }
    w.run_system_once(handle_rent_button).unwrap();
    assert_eq!(w.resource::<GameState>().cash, cash - 6000.);
    assert_eq!(w.resource::<MultiSiteManager>().owned_sites.len(), 1);
}

#[test]
fn a_hidden_or_shorter_catalog_recovers_without_a_stale_button() {
    let mut app = listings();
    let w = app.world_mut();
    let panel = w
        .query_filtered::<Entity, With<RentPanel>>()
        .single(w)
        .unwrap();
    w.get_mut::<Node>(panel).unwrap().display = Display::None;
    w.resource_mut::<RentCarouselState>().current_index = 1;
    w.resource_mut::<MultiSiteManager>()
        .available_sites
        .truncate(1);
    app.update();
    app.world_mut().get_mut::<Node>(panel).unwrap().display = Display::Flex;
    app.update();
    assert_eq!(app.world().resource::<RentCarouselState>().current_index, 0);
    let id = button(&mut app);
    assert_eq!(
        app.world().get::<RentSiteButton>(id).unwrap().archetype,
        SiteArchetype::GasStation
    );
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .available_sites
        .clear();
    app.update();
    let w = app.world_mut();
    assert_eq!(w.query::<&RentSiteButton>().iter(w).count(), 0);
}

#[test]
fn a_station_update_cannot_cancel_a_trip_back_to_the_first_property() {
    use crate::{
        resources::{BuildState, SiteId},
        systems::handle_site_switch,
        ui::{SiteTab, SiteTabsContainer, handle_site_tab_clicks, update_site_tabs},
    };
    let mut app = listings();
    app.init_resource::<BuildState>().add_systems(
        PostUpdate,
        (
            update_site_tabs,
            crate::ui::site_tabs::refresh_site_tabs,
            handle_site_tab_clicks,
            handle_site_switch,
        )
            .chain(),
    );
    app.world_mut().spawn(SiteTabsContainer::default());
    for index in [0, 1] {
        app.world_mut()
            .resource_mut::<RentCarouselState>()
            .current_index = index;
        app.update();
        let id = button(&mut app);
        app.world_mut().entity_mut(id).insert(Interaction::Pressed);
        app.update();
    }
    let w = app.world_mut();
    assert_eq!(
        w.resource::<MultiSiteManager>().viewed_site_id,
        Some(SiteId(2))
    );
    let first = w
        .query::<(Entity, &SiteTab)>()
        .iter(w)
        .find(|(_, tab)| tab.site_id == SiteId(1))
        .unwrap()
        .0;
    w.entity_mut(first).insert(Interaction::Pressed);
    w.resource_mut::<GameState>().add_charging_revenue(1.);
    app.update();
    assert_eq!(
        app.world().resource::<MultiSiteManager>().viewed_site_id,
        Some(SiteId(1))
    );
    assert!(app.world().get::<SiteTab>(first).is_some());
}
