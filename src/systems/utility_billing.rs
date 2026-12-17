//! Utility billing system - tracks energy costs (TOU) and demand charges.
//!
//! This system runs after power dispatch and updates the utility meter with:
//! - Energy consumption by TOU period
//! - Rolling 15-minute demand average
//! - Peak demand tracking
//! - Cost application to game state
//! - Grid event multipliers on import/export rates (level 2+ sites)

use bevy::prelude::*;

use crate::components::charger::Charger;
use crate::components::{BelongsToSite, Driver, DriverState};
use crate::resources::{
    CharacterPerk, EnvironmentState, GameClock, ImageAssets, MultiSiteManager, PlayerProfile,
    accumulate_tick,
};

/// Minimum challenge level required for grid events.
/// Level 1 (starter) keeps fixed TOU rates with no events.
const GRID_EVENT_MIN_CHALLENGE_LEVEL: u8 = 2;

/// Tick grid event state for the viewed site.
///
/// Runs before `utility_billing_system` so event multipliers are fresh
/// when import/export costs are calculated. Sites with `challenge_level < 2`
/// are skipped -- they keep plain TOU rates.
pub fn grid_event_system(
    mut commands: Commands,
    mut multi_site: ResMut<MultiSiteManager>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    environment: Res<EnvironmentState>,
    toast_container: Single<Entity, With<crate::ui::toast::ToastContainer>>,
    existing_grid_event_toasts: Query<Entity, With<crate::ui::toast::GridEventToast>>,
) {
    if game_clock.is_paused() || game_clock.day_ending {
        return;
    }

    let delta_game_seconds = time.delta_secs() * game_clock.speed.multiplier();
    if delta_game_seconds <= 0.0 {
        return;
    }

    let game_time = game_clock.game_time;
    let weather = environment.current_weather;

    let mut rng = rand::rng();

    let Some(viewed_id) = multi_site.viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get_mut(&viewed_id) else {
        return;
    };
    if site_state.challenge_level >= GRID_EVENT_MIN_CHALLENGE_LEVEL {
        let had_event = site_state.grid_events.active_event.is_some();
        let prev_event_type = site_state.grid_events.active_event;
        let prev_event_revenue = site_state.grid_events.current_event_revenue;

        site_state
            .grid_events
            .tick(site_state.challenge_level, game_time, weather, &mut rng);

        if !had_event && let Some(event) = site_state.grid_events.active_event {
            let has_pm = site_state.site_upgrades.has_power_management();
            crate::ui::toast::spawn_grid_event_toast(
                &mut commands,
                *toast_container,
                &existing_grid_event_toasts,
                event,
                weather,
                game_clock.game_time,
                time.elapsed_secs(),
                image_assets.icon_bolt.clone(),
                has_pm,
            );
        }

        if had_event
            && site_state.grid_events.active_event.is_none()
            && let Some(prev) = prev_event_type
        {
            let event_name = prev.name();
            let msg = if prev_event_revenue > 0.01 {
                format!("{event_name} ended - you earned ${prev_event_revenue:.2} from the spike!")
            } else {
                format!("{event_name} ended.")
            };
            crate::ui::toast::dismiss_grid_event_toasts(&mut commands, &existing_grid_event_toasts);
            crate::ui::toast::spawn_grid_event_end_toast(
                &mut commands,
                *toast_container,
                &msg,
                game_clock.game_time,
                time.elapsed_secs(),
                image_assets.icon_bolt.clone(),
            );
        }
    }
}

/// Utility billing system - tracks consumption and accumulates costs on the
/// site's utility meter / pending fields. Dollar amounts are flushed to the
/// ledger at day-end (not per-tick) to avoid f32-vs-Decimal rounding drift.
pub fn utility_billing_system(
    mut multi_site: ResMut<MultiSiteManager>,
    game_clock: Res<GameClock>,
    profile: Res<PlayerProfile>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    visits: Query<(&Driver, &BelongsToSite)>,
) {
    if game_clock.is_paused() || game_clock.energy_closed() {
        return;
    }

    let Some(viewed_id) = multi_site.viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get_mut(&viewed_id) else {
        return;
    };

    let meter = &mut site_state.utility_meter;
    let tariff = &site_state.site_energy_config;
    let events = &mut site_state.grid_events;
    // Only a new dispatch may incur costs. An idle, paused or newly loaded
    // site can still show an earlier reading, but there is no energy to post.
    let Some(mut sample) = meter.pending.take() else {
        return;
    };
    meter.energy.record(&sample);
    // A vehicle can be waiting for a different bay after a fault. Keep its
    // earlier delivery open until it either pays or actually departs.
    meter.energy.open = visits
        .iter()
        .filter(|(d, owner)| {
            owner.site_id == viewed_id
                && !matches!(
                    d.state,
                    DriverState::Leaving | DriverState::LeftAngry | DriverState::Complete
                )
        })
        .map(|(d, _)| f64::from(d.charge_received_kwh))
        .sum::<f64>()
        .min(meter.energy.unsettled_kwh());
    let grid = sample.grid;
    let grid_kw = grid.current_kw;
    meter.current_grid_import_kw = grid_kw;
    let refill = (grid_kw - (grid.gross_load_kw - grid.solar_kw).max(0.)).max(0.);
    meter.measure_demand(
        sample.end,
        grid_kw,
        refill,
        tariff.demand_window_seconds,
        sample.seconds,
    );

    for (period, seconds) in tariff.tariff_parts(sample.end, sample.seconds) {
        if seconds <= 0. {
            continue;
        }
        let hours = seconds / 3600.;
        let (buy, sell) = match period {
            crate::resources::TouPeriod::OnPeak => {
                (tariff.on_peak_rate, tariff.on_peak_export_rate)
            }
            crate::resources::TouPeriod::OffPeak => {
                (tariff.off_peak_rate, tariff.off_peak_export_rate)
            }
        };
        let imported = grid_kw * hours;
        let buy_rate = buy * sample.import_multiplier;
        meter.add_energy(imported, period, buy_rate);
        sample.import_rate += buy_rate * (seconds / sample.seconds);
        events.event_import_surcharge_today +=
            imported * buy * (sample.import_multiplier - 1.).max(0.);
        let exported = grid.export_kw * hours;
        let price = sell * sample.export_multiplier;
        sample.export_rate += price * (seconds / sample.seconds);
        meter.add_export(exported, price);
        meter.record_battery_export(grid.battery_export_kw() * hours, price);
        if events.active_event.is_some() {
            events.event_revenue_today += exported * price;
            events.current_event_revenue += exported * price;
        }
    }

    meter.interval = Some(sample);

    // Update demand charge based on current peak
    let demand_perk_multiplier = match profile.active_perk() {
        Some(CharacterPerk::UtilityInsider {
            demand_charge_multiplier,
        }) => demand_charge_multiplier,
        _ => 1.0,
    };
    site_state.utility_meter.update_demand_charge(
        site_state.site_energy_config.demand_rate_per_kw,
        demand_perk_multiplier,
    );

    // Accumulate maintenance and amenity costs separately (flushed to ledger at day-end)
    let tick_hours = sample.seconds / 3600.0;
    let maint_this_tick = site_state.service_strategy.hourly_maintenance_cost() * tick_hours;
    if maint_this_tick > 0.0 {
        accumulate_tick(
            &mut site_state.pending_maintenance,
            &mut site_state.utility_meter.carry.maintenance,
            maint_this_tick,
        );
    }
    let amenity_this_tick = site_state.service_strategy.amenity_cost_per_hour() * tick_hours;
    if amenity_this_tick > 0.0 {
        accumulate_tick(
            &mut site_state.pending_amenity,
            &mut site_state.utility_meter.carry.amenity,
            amenity_this_tick,
        );
    }

    // Accumulate warranty on site (flushed to ledger at day-end)
    let warranty_hourly = site_state
        .service_strategy
        .hourly_warranty_cost_for_chargers(
            chargers
                .iter()
                .filter(|(_, b)| b.site_id == viewed_id)
                .map(|(c, _)| (c.charger_type, c.rated_power_kw)),
        );
    let warranty_this_tick = warranty_hourly * tick_hours;
    if warranty_this_tick > 0.0 {
        accumulate_tick(
            &mut site_state.pending_warranty,
            &mut site_state.utility_meter.carry.warranty,
            warranty_this_tick,
        );
    }
}

#[cfg(all(test, feature = "ocpp", feature = "ocpi", feature = "openadr"))]
mod dirtworks_day;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{GameSpeed, GameState, SiteArchetype, SiteConfig, SiteId, SiteState};
    use crate::systems::{power_dispatch_system, tick_demand_boosts};
    use std::time::Duration;

    #[test]
    fn clearing_the_lot_after_midnight_cannot_change_the_electric_bill() {
        let id = SiteId(1);
        let mut sites = MultiSiteManager::default();
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            1.,
            1,
            (16, 13),
        );
        site.grid_import.current_kw = 70.;
        site.grid_import.export_kw = 2.;
        site.solar_state.installed_kw_peak = 40.;
        // A real off-peak refill should resume once the next shift starts.
        site.grid.total_battery_kwh = 100.;
        site.grid.total_battery_kw = 20.;
        site.bess_state.add_capacity(100., 20.);
        site.bess_state.mode = crate::resources::BessMode::TouArbitrage;
        site.bess_state.soc_kwh = 8.;
        site.site_upgrades.demand_boost_remaining_secs = 1600.;
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_millis(100));
        let mut clock = GameClock::default();
        clock.set_speed(GameSpeed::Fast);
        clock.game_time = 86340.;
        clock.day_ending = true;
        let mut app = App::new();
        app.insert_resource(sites)
            .insert_resource(time)
            .insert_resource(clock)
            .init_resource::<EnvironmentState>()
            .init_resource::<SiteConfig>()
            .init_resource::<GameState>()
            .init_resource::<PlayerProfile>()
            .add_systems(
                Update,
                (
                    power_dispatch_system,
                    utility_billing_system,
                    tick_demand_boosts,
                )
                    .chain(),
            );
        // The last cars can take several real seconds to leave the map.
        for _ in 0..50 {
            app.update();
        }
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap();
        let meter = &site.utility_meter;
        assert_eq!(meter.total_imported_kwh(), 0.);
        assert_eq!(meter.total_exported_kwh, 0.);
        assert_eq!(meter.demand_charge, 0.);
        assert_eq!(meter.total_energy_cost, 0.);
        assert_eq!(site.pending_maintenance, 0.);
        assert_eq!(site.solar_state.installed_kw_peak, 40.);
        assert_eq!(site.bess_state.soc_kwh, 8.);
        assert_eq!(site.site_upgrades.demand_boost_remaining_secs, 1600.);
        app.world_mut().resource_mut::<GameClock>().start_new_day();
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);
        app.update();
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap();
        assert!(site.utility_meter.total_imported_kwh() > 0.);
        assert!(site.utility_meter.total_energy_cost > 0.);
        assert_eq!(site.utility_meter.total_exported_kwh, 0.);
        assert!(site.utility_meter.energy.residual_kwh().abs() < 0.0001);
    }
}
