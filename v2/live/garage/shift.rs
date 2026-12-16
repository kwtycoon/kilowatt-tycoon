//! Optional opening for a new company. Use the regular grid, budget,
//! morning checkpoint, demand, and day clock. Nothing survives a reload
//! except the purchased site and its real equipment condition.
use super::*;
use kilowatt_tycoon::{
    components::{BelongsToSite, FaultType, SeveredCable, VehicleType},
    resources::{
        ChargerPadType, GameClock, GameState, MultiSiteManager, SiteArchetype, SiteId, SiteState,
        TutorialStep,
    },
    weekly::Weekly,
};

#[derive(Component)]
pub(in crate::live) struct ServiceShift;

#[derive(Resource, Default)]
struct Opening(Option<SiteId>);

const PADS: [(i32, i32); 4] = [(4, 9), (6, 9), (8, 9), (10, 9)];
const TARGET: (i32, i32) = PADS[3];

/// A new Service shift and its practice version start with the operator
/// on site, a few strides from the ticket. Normal dispatch uses the
/// worker's live location, even when returning to this same charger.
pub(super) fn approach(bay: Transform) -> Transform {
    bay.mul_transform(
        Transform::from_xyz(0.30, 0., 4.04)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    )
}

pub(in crate::live) fn price() -> i32 {
    BuildTool::Transformer1000kVA.cost() + PADS.len() as i32 * BuildTool::ChargerDCFC50.cost()
}

// The rehearsal can use any of the four DC shells without changing
// the starter purchase offered to an actual company.
pub(in crate::live) fn practice_unit() -> Option<(BuildTool, ChargerPadType)> {
    fn unit(arg: &str) -> Option<(BuildTool, ChargerPadType)> {
        Some(match arg {
            "dc=50" => (BuildTool::ChargerDCFC50, ChargerPadType::DCFC50),
            "dc=100" => (BuildTool::ChargerDCFC100, ChargerPadType::DCFC100),
            "dc=150" => (BuildTool::ChargerDCFC150, ChargerPadType::DCFC150),
            "dc=350" => (BuildTool::ChargerDCFC350, ChargerPadType::DCFC350),
            _ => return None,
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().find_map(|a| a.strip_prefix("--").and_then(unit))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let q = web_sys::window()?.location().search().ok()?;
        q.trim_start_matches('?').split('&').find_map(unit)
    }
}

pub(in crate::live) fn available(site: &SiteState) -> bool {
    site.archetype == SiteArchetype::ParkingLot
        && !site.grid.has_transformer()
        && site.grid.get_charger_bays().is_empty()
}

// Validate the entire purchase before debiting a single dollar. The normal
// grid sync assigns equipment IDs and creates each charger and transformer.
pub(super) fn equip(
    site: &mut SiteState,
    game: &mut GameState,
    unit: Option<(BuildTool, ChargerPadType)>,
) -> Result<(), &'static str> {
    if !available(site) {
        return Err("Service shift needs an empty First Street lot.");
    }
    let (tool, pad) = unit.unwrap_or((BuildTool::ChargerDCFC50, ChargerPadType::DCFC50));
    let mut grid = site.grid.clone();
    grid.place_transformer(1, 6, 1000.)
        .map_err(|_| "No room for the transformer.")?;
    for (x, y) in PADS {
        let (bx, by) = grid
            .charger_bay_for_pad(x, y)
            .ok_or("Missing service bay.")?;
        grid.place_charger(
            bx,
            by,
            if (x, y) == TARGET {
                pad
            } else {
                ChargerPadType::DCFC50
            },
        )
        .map_err(|_| "Service bay unavailable.")?;
    }
    if !grid.validate_for_open().can_open {
        return Err("This site is not ready to open.");
    }
    if !game.try_spend_build(price() + tool.cost() - BuildTool::ChargerDCFC50.cost()) {
        return Err("Insufficient funds for a service shift.");
    }
    site.grid = grid;
    Ok(())
}

pub(super) fn fault(c: &mut Charger, at: f32) {
    c.current_fault = Some(FaultType::CableDamage);
    c.connectors.damaged_head = Some(0);
    // A reset recovers a worn half-module. A replacement restores its
    // full share. Which state to leave for the next driver is your call.
    c.rack.modules[1].tripped = true;
    c.rack.modules[1].wear = 0.83;
    c.rack.filter.zones = [0.61, 0.45, 0.56];
    c.rack.filter.embedded = 0.08;
    c.fault_discovered = true;
    c.fault_is_detected = true;
    c.fault_occurred_at = Some(at);
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Opening>()
        .add_systems(
            OnEnter(AppState::Loading),
            |mut pending: ResMut<Opening>| pending.0 = None,
        )
        .add_systems(
            Update,
            purchase.before(control).run_if(in_state(AppState::Playing)),
        )
        .add_systems(PostUpdate, start.run_if(in_state(AppState::Playing)));
}

#[allow(clippy::too_many_arguments)]
fn purchase(
    buttons: Query<&Interaction, With<ServiceShift>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<TutorialState>,
    mut sites: ResMut<MultiSiteManager>,
    mut game: ResMut<GameState>,
    mut build: ResMut<BuildState>,
    mut pending: ResMut<Opening>,
    mut patrol: ResMut<host::Patrol>,
    weekly: Res<Weekly>,
    clock: Res<GameClock>,
) {
    if build.is_open
        || weekly.active()
        || clock.day != 1
        || clock.game_time != 0.
        || tutorial.current_step != Some(TutorialStep::Welcome)
        || buttons.is_empty()
        || pending.0.is_some()
        || !(keys.just_pressed(KeyCode::KeyJ) || buttons.iter().any(|i| *i == Interaction::Pressed))
    {
        return;
    }
    keys.clear_just_pressed(KeyCode::KeyJ);
    let Some(site) = sites.active_site_mut() else {
        return;
    };
    if let Err(reason) = equip(site, &mut game, None) {
        patrol.notify(reason);
        return;
    }
    pending.0 = Some(site.id);
    crate::live::deck::cancel_tool(&mut build);
    tutorial.skip();
}

#[allow(clippy::too_many_arguments)]
fn start(
    mut commands: Commands,
    mut pending: ResMut<Opening>,
    mut game: ResMut<GameState>,
    mut clock: ResMut<GameClock>,
    mut sites: ResMut<MultiSiteManager>,
    mut build: ResMut<BuildState>,
    mut units: Query<(Entity, &mut Charger, &BelongsToSite)>,
    mut garage: ResMut<Garage>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut hosts: Query<&mut Transform, With<host::Host>>,
    scene: Res<Scene>,
    models: crate::live::operators::Models,
    profile: Res<PlayerProfile>,
) {
    let Some(site_id) = pending.0 else {
        return;
    };
    let Some(site) = sites.active_site_mut().filter(|s| s.id == site_id) else {
        pending.0 = None;
        return;
    };
    if !scene.active
        || scene.site != Some(site_id)
        || !models.service_ready()
        || !profile.character.is_some_and(|worker| models.ready(worker))
    {
        return;
    }
    let Some((pickup, peer)) = units.iter().find_map(|(id, c, owner)| {
        (owner.site_id == site_id && c.grid_position == Some(PADS[2])).then(|| (id, c.id.clone()))
    }) else {
        return;
    };
    let Some((id, mut c, _)) = units
        .iter_mut()
        .find(|(_, c, owner)| owner.site_id == site_id && c.grid_position == Some(TARGET))
    else {
        return;
    };
    let Ok(mut worker) = hosts.single_mut() else {
        return;
    };
    *worker = approach(equipment::mounting(&scene, site, TARGET));
    pending.0 = None;
    fault(&mut c, clock.total_game_time);
    commands.entity(id).insert(SeveredCable);
    // Bay 03 is earning money. This optional, no-parts job gives the
    // player a reason to reserve its next opening without ending the sale.
    let (_, mut working, _) = units.get_mut(pickup).unwrap();
    working.rack.filter.zones = [0.80, 0.62, 0.74];
    working.rack.filter.embedded = 0.09;
    game.first_technician_fault_injected = true;
    // This opening booking competes for actual site power. Keep the
    // normal site demand and passing traffic running alongside it.
    site.driver_schedule.drivers.insert(
        0,
        practice::visit("Opening pickup", &peer, 0., VehicleType::Pickup, 16.),
    );
    game.daily_history.current_day.site_id = Some(site.id);
    clock.set_speed(GameSpeed::Normal);
    build.start_day();
    // This ticket comes directly from the shift offer. Back to station
    // should return to the lot with a service prompt, without an inspector.
    selected.0 = None;
    // Save the built station in Last with the clock still at zero. The
    // ordinary Garage controller picks up the request on the next frame.
    garage.request = Some(flow::Request::Job(id, 0));
}
