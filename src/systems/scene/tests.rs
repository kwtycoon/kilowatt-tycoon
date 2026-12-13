//! Exercise equipment and the overhead view on real Bevy entities. The
//! same position and revision can occur on two sites in one company.
use super::*;
use crate::components::BelongsToSite;
use crate::resources::{MultiSiteManager, SiteArchetype, SiteId, SiteState};
use crate::systems::spawn_missing_site_roots;

const FIRST: SiteId = SiteId(1);
const SECOND: SiteId = SiteId(2);

fn lots() -> App {
    let mut sites = MultiSiteManager::default();
    for id in [FIRST, SECOND] {
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            50.,
            1,
            (10, 10),
        );
        site.grid = SiteGrid::new(10, 10);
        site.grid.place_transformer(1, 1, 500.).unwrap();
        site.grid
            .set_tile_content(6, 2, TileContent::ParkingBaySouth);
        site.grid.set_tile_content(6, 3, TileContent::ChargerPad);
        site.grid
            .place_charger(6, 2, ChargerPadType::DCFC50)
            .unwrap();
        sites.owned_sites.insert(id, site);
    }
    sites.switch_to_site(FIRST).unwrap();
    let mut app = App::new();
    app.insert_resource(sites)
        .init_resource::<ImageAssets>()
        .init_resource::<Assets<Image>>()
        .init_resource::<ChargerSyncRevision>()
        .init_resource::<TransformerSyncRevision>()
        .add_systems(
            Update,
            (
                spawn_missing_site_roots,
                sync_chargers_with_grid,
                sync_transformers_with_grid,
                update_grid_visuals,
                update_transformer_gauges,
            )
                .chain(),
        );
    app
}

fn show(app: &mut App, id: SiteId) -> Entity {
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .switch_to_site(id)
        .unwrap();
    app.update();
    let w = app.world_mut();
    let (e, owner) = w
        .query_filtered::<(Entity, &BelongsToSite), With<TransformerVisual>>()
        .single(w)
        .expect("exactly one lot has an infrastructure overlay");
    assert_eq!(owner.site_id, id);
    e
}

#[test]
fn revisiting_an_unchanged_site_restores_its_overlay_without_rebuying_equipment() {
    let mut app = lots();
    let first = show(&mut app, FIRST);
    assert_eq!(show(&mut app, FIRST), first);
    let second = show(&mut app, SECOND);
    assert_ne!(first, second);
    let back = show(&mut app, FIRST);
    assert_eq!(show(&mut app, FIRST), back);
    let w = app.world_mut();
    assert_eq!(w.query::<&Charger>().iter(w).count(), 2);
    assert_eq!(w.query::<&Transformer>().iter(w).count(), 2);
}

#[test]
fn lost_root_recovers_equipment_even_if_the_layout_did_not_change() {
    let mut app = lots();
    show(&mut app, FIRST);
    let w = app.world_mut();
    let first = w
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
        .root_entity
        .unwrap();
    w.despawn(first);
    app.update();
    let w = app.world_mut();
    let next = w
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
        .root_entity
        .unwrap();
    assert_ne!(first, next);
    assert_eq!(w.query::<&Charger>().iter(w).count(), 1);
    assert_eq!(w.query::<&Transformer>().iter(w).count(), 1);
    assert_eq!(w.query::<&TransformerVisual>().iter(w).count(), 1);
}

#[test]
fn a_transformer_warning_is_local_to_its_own_property() {
    let mut app = lots();
    show(&mut app, FIRST);
    let w = app.world_mut();
    w.query::<&mut Transformer>()
        .single_mut(w)
        .unwrap()
        .overload_seconds = 27.;
    let bar_color = |w: &mut World| {
        w.query_filtered::<&Sprite, With<TransformerLoadBar>>()
            .single(w)
            .unwrap()
            .color
    };
    app.update();
    let alarm = bar_color(app.world_mut());
    show(&mut app, SECOND);
    let normal = bar_color(app.world_mut());
    assert_ne!(normal, alarm, "the other lot has no overload");
    show(&mut app, FIRST);
    assert_eq!(bar_color(app.world_mut()), alarm);
}

#[test]
fn two_transformers_on_one_site_get_independent_readings() {
    let mut app = lots();
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .place_transformer(3, 4, 1000.)
        .unwrap();
    app.update();
    let w = app.world_mut();
    for mut unit in w.query::<&mut Transformer>().iter_mut(w) {
        if unit.grid_pos == (3, 4) {
            unit.current_load_kva = 1100.;
            unit.overload_seconds = 27.;
        }
    }
    app.update();
    let w = app.world_mut();
    let mut gauges = w.query_filtered::<&Sprite, With<TransformerLoadBar>>();
    let mut count = 0;
    for (visual, children) in w.query::<(&TransformerVisual, &Children)>().iter(w) {
        let bar = gauges
            .iter_many(w, children.iter())
            .flatten()
            .next()
            .unwrap();
        let width = bar.custom_size.unwrap().x;
        match visual.pad {
            (1, 1) => {
                assert_eq!(width, 0.);
                assert_eq!(bar.color, Color::srgba(0.15, 0.7, 1., 1.));
            }
            (3, 4) => {
                assert!(width > 0.);
                assert_eq!(bar.color, Color::srgba(1., 0.2, 0.1, 1.));
            }
            _ => panic!("unexpected transformer location"),
        }
        count += 1;
    }
    assert_eq!(count, 2);
}

#[test]
fn overhead_camera_holds_pan_and_zoom_across_payments_and_pause() {
    use crate::{
        helpers::CameraController,
        states::AppState,
        systems::{WorldCamera, update_world_camera_layout},
    };
    let mut app = lots();
    app.insert_resource(State::new(AppState::Playing))
        .init_resource::<UiScale>()
        .add_systems(
            Update,
            update_world_camera_layout.after(spawn_missing_site_roots),
        );
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    let lens = app
        .world_mut()
        .spawn((
            WorldCamera,
            Camera::default(),
            Transform::default(),
            CameraController::default(),
        ))
        .id();
    show(&mut app, FIRST);
    let zoom = app
        .world()
        .get::<CameraController>(lens)
        .unwrap()
        .current_scale
        * 0.7;
    let mut pan = *app.world().get::<Transform>(lens).unwrap();
    pan.translation.x -= 47.;
    pan.scale = Vec3::splat(zoom);
    app.world_mut()
        .entity_mut(lens)
        .insert(pan)
        .get_mut::<CameraController>()
        .unwrap()
        .current_scale = zoom;
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .total_revenue += 80.;
    app.update();
    assert_eq!(
        app.world().get::<Transform>(lens),
        Some(&pan),
        "a payment must not recenter the camera"
    );
    for state in [AppState::Paused, AppState::Playing] {
        app.insert_resource(State::new(state));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(lens),
            Some(&pan),
            "preserve the player's view across {state:?}"
        );
    }
    show(&mut app, SECOND);
    let lot = app
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    let center =
        lot.world_offset() + Vec2::new(GRID_OFFSET_X, GRID_OFFSET_Y) + Vec2::splat(5. * TILE_SIZE);
    assert_eq!(
        app.world()
            .get::<Transform>(lens)
            .unwrap()
            .translation
            .truncate(),
        center
    );
    assert_eq!(
        app.world()
            .get::<CameraController>(lens)
            .unwrap()
            .current_scale,
        app.world().get::<CameraController>(lens).unwrap().max_zoom
    );
}

#[test]
fn replacing_a_transformer_on_the_same_pad_updates_its_rating() {
    let mut app = lots();
    show(&mut app, FIRST);
    {
        let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
        let lot = sites.active_site_mut().unwrap();
        lot.grid.sell(1, 1).unwrap();
        lot.grid.place_transformer(1, 1, 1000.).unwrap();
    }
    app.update();
    let w = app.world_mut();
    let tx = w.query::<&Transformer>().single(w).unwrap();
    assert_eq!(tx.rating_kva, 1000.);
    w.query::<&mut Transformer>()
        .single_mut(w)
        .unwrap()
        .destroyed = true;
    let mut sites = w.resource_mut::<MultiSiteManager>();
    let grid = &mut sites.active_site_mut().unwrap().grid;
    grid.sell(1, 1).unwrap();
    grid.place_transformer(1, 1, 1000.).unwrap();
    app.update();
    let w = app.world_mut();
    assert!(
        !w.query::<&Transformer>().single(w).unwrap().destroyed,
        "a replacement with the same rating is still a fresh unit"
    );
}

#[test]
fn selling_a_site_retires_its_transformer_before_the_next_power_tick() {
    use crate::{
        events::{SiteSoldEvent, TransformerFireEvent, TransformerOverloadWarningEvent},
        resources::{GameClock, GameState},
        systems::{cleanup_sold_site, update_transformer_overload_fire_state},
    };
    let mut app = lots();
    app.add_message::<SiteSoldEvent>()
        .add_message::<TransformerFireEvent>()
        .add_message::<TransformerOverloadWarningEvent>()
        .init_resource::<GameClock>()
        .init_resource::<GameState>()
        .init_resource::<Time>()
        .add_systems(Update, cleanup_sold_site.before(spawn_missing_site_roots))
        .add_systems(
            Update,
            update_transformer_overload_fire_state.after(sync_transformers_with_grid),
        );
    show(&mut app, FIRST);
    let w = app.world_mut();
    let (id, mut unit) = w
        .query::<(Entity, &mut Transformer)>()
        .single_mut(w)
        .unwrap();
    unit.current_temp_c = 100.;
    unit.overload_seconds = Transformer::FIRE_IGNITION_OVERLOAD_SECONDS - 0.1;
    let cash = w.resource::<GameState>().cash;
    w.resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs(1));
    show(&mut app, SECOND);
    let w = app.world_mut();
    assert_eq!(
        w.resource::<GameState>().cash,
        cash,
        "no penalty from a dormant site's last temperature"
    );
    assert!(!w.get::<Transformer>(id).unwrap().on_fire);
    let refund_amount = w
        .resource_mut::<MultiSiteManager>()
        .sell_site(FIRST)
        .unwrap();
    w.write_message(SiteSoldEvent {
        site_id: FIRST,
        refund_amount,
    });
    app.update();
    let w = app.world_mut();
    assert_eq!(
        w.resource::<GameState>().cash,
        cash,
        "no incident cost from a sold site"
    );
    assert!(w.get::<Transformer>(id).is_none());
    assert!(!w.resource::<ChargerSyncRevision>().0.contains_key(&FIRST));
    assert!(
        !w.resource::<TransformerSyncRevision>()
            .0
            .contains_key(&FIRST)
    );
    assert_eq!(w.query::<&Transformer>().single(w).unwrap().site_id, SECOND);
}
