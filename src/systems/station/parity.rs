//! Run the campaign schedule against an independently clocked engine station.
use super::*;
use crate::{
    events::TransformerWarningEvent,
    resources::{CharacterKind, GameClock},
    systems::{TransformerSyncRevision, power_system, sync_transformers_with_grid},
};
use kwt_engine::{
    charger::Charger as UnitState,
    driver::{Driver, VehicleMovement},
    grid::ChargerPadType,
    handling::{ConnectorOperation, Handoff},
    headless::{Binding, Layout, Passengers, Station},
    lifecycle::{PhysicalConnections, ScriptRandom},
    period::HZ,
};
use std::collections::BTreeMap;

fn handle(
    passengers: Passengers<CharacterKind>,
    clock: Res<GameClock>,
    time: Res<Time>,
    sites: Res<MultiSiteManager>,
) {
    let maintenance = sites
        .active_site()
        .unwrap()
        .service_strategy
        .maintenance_investment;
    passengers.advance(clock.total_game_time, time.delta_secs(), maintenance);
}

#[test]
fn campaign_clock_and_elapsed_host_agree_at_service_speed() {
    let layout = Layout::Express;
    let seed = 42;
    let mut host = Station::new(maps(), SiteId(1), layout, 0, seed).unwrap();
    let mut site = load_site(SiteArchetype::GasStation);
    site.demand_state.enabled = false;
    let units = [
        ((2, 1), ChargerPadType::DCFC150),
        ((4, 1), ChargerPadType::DCFC150),
    ];
    let mut game = station_app(site, &units, HZ as usize, GameSpeed::Service);
    game.world_mut()
        .resource_mut::<AmbientTrafficTimer>()
        .timer
        .pause();
    game.insert_resource(ScriptRandom(rand::SeedableRng::seed_from_u64(seed)))
        .insert_resource(PhysicalConnections)
        .add_systems(
            PreUpdate,
            |mut commands: Commands, chargers: Query<Entity, Added<Charger>>| {
                for id in &chargers {
                    commands.entity(id).insert(Binding::default());
                }
            },
        )
        .init_resource::<TransformerSyncRevision>()
        .add_message::<TransformerWarningEvent>()
        .add_systems(PreUpdate, sync_transformers_with_grid)
        .add_systems(Update, power_system.in_set(GameSystemSet::PowerUpdate))
        .add_systems(PostUpdate, handle);

    for t in 0..120 * HZ {
        if t < 4 * HZ {
            let mut sites = game.world_mut().resource_mut::<MultiSiteManager>();
            let site = sites.active_site_mut().unwrap();
            layout.script(site.id, &mut site.driver_schedule, t);
            host.script();
        }
        game.update();
        host.step();
        assert_eq!(
            visits(game.world_mut()),
            visits(host.world_mut()),
            "movement tick {t}"
        );
        assert_eq!(
            outlets(game.world_mut().query::<&Charger>().iter(game.world())),
            outlets(host.world_mut().query::<&UnitState>().iter(host.world())),
            "energy tick {t}"
        );
    }
    let other = game
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    assert_eq!(host.site().meter.energy, other.utility_meter.energy);
    assert_eq!(host.site().sessions, 4);
    assert!((host.site().revenue - f64::from(other.total_revenue)).abs() < 1e-6);
}

fn visits(world: &mut World) -> impl PartialEq + std::fmt::Debug + use<> {
    world
        .query::<(
            &Driver,
            &VehicleMovement,
            &Transform,
            Option<&ConnectorOperation>,
            Option<&Handoff>,
        )>()
        .iter(world)
        .map(|(d, m, pos, op, hand)| {
            (
                d.id.clone(),
                (
                    d.state,
                    m.phase,
                    pos.translation.truncate(),
                    m.rolling_speed,
                    m.target_rotation,
                    d.assigned_bay,
                    d.charge_received_kwh,
                    op.map(|o| o.phase),
                    hand.map(|h| h.cursor),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>()
}

type Outlet = (bool, Option<usize>, f32, f32, Option<u64>);
fn outlets<'a, O: 'a>(
    chargers: impl Iterator<Item = &'a UnitState<O>>,
) -> BTreeMap<(i32, i32), Outlet> {
    chargers
        .map(|c| {
            (
                c.grid_position.unwrap(),
                (
                    c.is_charging,
                    c.connectors.engaged,
                    c.flow.output_kw,
                    c.total_revenue,
                    c.receipt.as_ref().map(|r| r.serial),
                ),
            )
        })
        .collect()
}
