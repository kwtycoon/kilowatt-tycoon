//! Exercise the public construction path without game resources or plugins.
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kwt_engine::{
    charger::Charger,
    equipment::{InstalledPad, SiteInstallation},
    grid::{ChargerPadType, Equipment, SiteGrid, map::site_from_map},
    power::Transformer,
    site::{BelongsToSite, CampaignLocation, SiteId, SiteRoot},
};

#[test]
fn campaign_location_catalogue_matches_the_authored_properties() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut files = std::fs::read_dir(assets.join("maps"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|ext| ext == "tmx"))
        .collect::<std::collections::HashSet<_>>();
    for &location in CampaignLocation::ALL {
        let path = assets.join(location.map_path());
        assert!(
            files.remove(&path),
            "missing or duplicate property {path:?}"
        );
        let map = tiled::Loader::new().load_tmx_map(path).unwrap();
        let (template, _) = site_from_map(&map).unwrap();
        assert_eq!(location.name(), template.name);
    }
    assert!(files.is_empty(), "uncatalogued campaign maps {files:?}");
}

fn sync(world: &mut World, site: SiteInstallation) {
    world
        .run_system_once(
            move |mut commands: Commands,
                  mut grid: ResMut<SiteGrid>,
                  units: Query<(Entity, &Charger, &BelongsToSite, Option<&InstalledPad>)>,
                  transformers: Query<(Entity, &Transformer)>| {
                for (pad, unit) in site.reconcile_chargers(&mut commands, &grid, &units, |_| false)
                {
                    site.spawn_charger(&mut commands, pad, unit);
                }
                site.reconcile_transformers(&mut commands, &mut grid, transformers);
            },
        )
        .unwrap();
}

#[test]
fn express_builds_from_tmx_and_preserves_only_surviving_installations() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/maps/02_quick_charge_express.tmx");
    let map = tiled::Loader::new().load_tmx_map(path).unwrap();
    let (template, mut grid) = site_from_map(&map).unwrap();
    assert_eq!(template.grid_capacity_kva, 500.);
    assert_eq!((grid.width, grid.height), (16, 13));
    assert_eq!((grid.entry_pos, grid.exit_pos), ((0, 11), (15, 11)));
    assert_eq!(grid.waiting_spaces, [(0, 5), (0, 7), (0, 9)]);
    let model = ChargerPadType::DCFC150;
    grid.install_at_pad((4, 1), model).unwrap();
    grid.install_at_pad((2, 1), model).unwrap();
    assert!(!grid.validate_for_open().can_open);
    grid.install(14, 1, Equipment::Transformer(500.)).unwrap();
    assert!(grid.validate_for_open().can_open);

    let mut world = World::new();
    world.insert_resource(grid);
    let site = SiteInstallation::spawn(&mut world.commands(), SiteId(3), Vec2::new(100., 0.));
    world.flush();
    sync(&mut world, site);
    assert_eq!(
        world.get::<SiteRoot>(site.root).unwrap().site_id,
        site.site_id
    );
    let mut cabinets = world.query::<(Entity, &Charger, &ChildOf, &BelongsToSite, &Transform)>();
    let mut units = cabinets
        .iter(&world)
        .map(|(e, unit, parent, owner, transform)| {
            assert_eq!(parent.parent(), site.root);
            assert_eq!(owner.site_id, site.site_id);
            assert_eq!(unit.lead_set(), model.lead_set());
            assert_eq!(unit.rated_power_kw, 150.);
            let (x, y) = unit.grid_position.unwrap();
            assert_eq!(
                transform.translation.truncate(),
                SiteGrid::grid_to_world(x, y)
            );
            (x, unit.id.clone(), e)
        })
        .collect::<Vec<_>>();
    units.sort();
    assert_eq!(units.len(), 2);
    assert_eq!((units[0].0, units[0].1.as_str()), (2, "chg_01"));
    assert_eq!((units[1].0, units[1].1.as_str()), (4, "chg_02"));

    let first = units[0].2;
    let survivor = units[1].2;
    world.get_mut::<Charger>(survivor).unwrap().rated_power_kw = 120.;
    let old = world.resource::<SiteGrid>().transformers[0].entity.unwrap();
    world.get_mut::<Transformer>(old).unwrap().destroyed = true;
    {
        let mut grid = world.resource_mut::<SiteGrid>();
        grid.sell(14, 1).unwrap();
        grid.install(14, 1, Equipment::Transformer(500.)).unwrap();
        grid.sell(2, 1).unwrap();
        grid.install_at_pad((2, 1), ChargerPadType::DCFC150Mixed)
            .unwrap();
    }
    sync(&mut world, site);
    sync(&mut world, site);
    assert!(world.get_entity(first).is_err() && world.get_entity(old).is_err());
    let fresh = world.resource::<SiteGrid>().transformers[0].entity.unwrap();
    assert!(!world.get::<Transformer>(fresh).unwrap().destroyed);
    assert_eq!(world.get::<Charger>(survivor).unwrap().rated_power_kw, 120.);
    assert_eq!(cabinets.iter(&world).count(), 2);
    assert!(
        cabinets.iter(&world).any(|(_, c, ..)| c.id == "chg_03"
            && c.lead_set() == ChargerPadType::DCFC150Mixed.lead_set())
    );
}
