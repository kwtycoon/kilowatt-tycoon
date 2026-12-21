use bevy::prelude::*;

use crate::events::AchievementUnlockedEvent;
use crate::resources::achievements::{AchievementContext, AchievementKind};

use crate::states::day_end::helpers::{day_title, generate_pro_tip};

/// All computed values for the day-end summary screen.
///
/// Built once by [`prepare_day_end_report`] and consumed by the UI
/// spawning systems, so data extraction is fully separated from presentation.
#[derive(Resource)]
pub struct DayEndReport {
    pub day: u32,
    pub title_text: String,
    pub subtitle_text: String,
    pub pro_tip_text: String,

    // Financial line items (from DailyRecord)
    pub charging_revenue: f32,
    pub total_revenue: f32,
    pub total_income: f32,
    pub carbon_credits: f32,
    pub solar_export_revenue: f32,
    pub battery_export_revenue: f32,
    pub revenue_per_imported_kwh: f32,
    pub energy: crate::resources::EnergyBalance,
    pub energy_cost: f32,
    pub demand_charge: f32,
    pub repair_parts: f32,
    pub repair_labor: f32,
    pub maintenance: f32,
    pub amenity: f32,
    pub opex: f32,
    pub cable_theft_cost: f32,
    pub warranty_cost: f32,
    pub warranty_recovery: f32,
    pub refunds: f32,
    pub penalties: f32,
    pub rent: f32,
    pub upgrades: f32,
    pub net_profit: f32,

    // Session / reputation stats
    pub sessions_delta: i32,
    pub sessions_failed_today: i32,
    pub dispatches_delta: i32,
    pub reputation_delta: i32,
    pub reputation: i32,
    pub reputation_breakdown: crate::resources::ReputationBreakdown,

    // Charger / transformer stats
    pub chargers_total: i32,
    pub chargers_online: i32,
    pub pending_cable_thefts: u32,
    pub pending_cable_cost: f32,
    pub destroyed_transformers: i32,

    // Character / avatar
    pub avatar_handle: Handle<Image>,
    pub char_name: String,
    pub char_role: String,

    // Achievements
    pub top_badge_data: Option<(AchievementKind, Handle<Image>)>,

    // Aggregated KPI values
    pub total_energy: f32,
    pub total_opex: f32,
    pub total_fixed: f32,
    pub total_expenses: f32,
    pub operating_profit: f32,
    pub profit_color: Color,
    pub rep_color: Color,
    pub rep_delta_color: Color,

    // Per-kWh pricing
    pub avg_sell_price_kwh: f32,
    pub avg_buy_price_kwh: f32,

    // Solar / grid events
    pub has_solar: bool,
    pub grid_event_revenue: f32,
    pub grid_event_import_surcharge: f32,
    pub best_spike: Option<(&'static str, f32)>,

    // Collapsed-view hints
    pub revenue_hint: Option<String>,
    pub expense_hint: Option<String>,

    // Unit economy
    pub revenue_per_session: f32,
    pub cost_per_session: f32,

    pub fleet_contracts: Vec<crate::resources::ActiveFleetContract>,
}

/// Retainers belong to the company, including agreements at other owned
/// depots. Post them before taking the daily ledger and cash snapshots.
fn settle_fleet_contracts(
    fleet_mgr: &crate::resources::FleetContractManager,
    sites: &crate::resources::MultiSiteManager,
    game: &mut crate::resources::GameState,
) -> Vec<crate::resources::ActiveFleetContract> {
    let mut summary = Vec::new();
    for contract in &fleet_mgr.active {
        if !sites.owns_archetype(contract.def.site_archetype)
            || (contract.terminated && contract.vehicles_missed_today == 0)
        {
            continue;
        }
        let amount = contract.retainer_earned();
        if amount > 0.0 {
            game.add_fleet_contract_revenue(amount, &contract.def.company_name);
        }
        summary.push(contract.clone());
    }
    summary
}

/// Flush the ledger, build the DailyRecord, and compute every value the
/// day-end UI needs. Runs as the first system in the `OnEnter(DayEnd)` chain.
pub fn prepare_day_end_report(
    mut commands: Commands,
    game_clock: Res<crate::resources::GameClock>,
    mut game_state: ResMut<crate::resources::GameState>,
    mut multi_site: ResMut<crate::resources::MultiSiteManager>,
    carbon_market: Res<crate::resources::site_energy::CarbonCreditMarket>,
    player_profile: Res<crate::resources::PlayerProfile>,
    image_assets: Option<Res<crate::resources::ImageAssets>>,
    mut achievement_state: ResMut<crate::resources::achievements::AchievementState>,
    achievement_events: Option<MessageWriter<AchievementUnlockedEvent>>,
    achievement_snapshot: Option<Res<crate::resources::achievements::AchievementSnapshot>>,
    chargers: Query<&crate::components::charger::Charger>,
    transformers: Query<&crate::components::power::Transformer>,
    fleet_mgr: Res<crate::resources::FleetContractManager>,
    weekly: Option<Res<crate::weekly::Weekly>>,
) {
    info!("Day {} complete!", game_clock.day);

    // Calculate carbon credits from energy delivered across all owned sites.
    let rate_per_kwh = carbon_market.rate_per_kwh();
    let day_end_summary = multi_site.collect_day_end_summary(rate_per_kwh);
    if day_end_summary.zero_grid_day_achieved {
        game_state.zero_grid_day_achieved = true;
    }

    // Snapshot per-site daily meter inputs before flush drains them.
    let total_imported_kwh: f32 = multi_site
        .owned_sites
        .values()
        .map(|site| site.utility_meter.total_imported_kwh())
        .sum();

    // Only the viewed property runs a shift. Preserve its physical
    // delivery, including unpaid energy, before closing the utility meter.
    let mut energy = multi_site
        .active_site()
        .map(|s| s.utility_meter.energy)
        .unwrap_or_default();
    // Closing sessions settle during wind-down, after the last dispatch.
    energy.open = 0.;
    // Flush all accumulated per-site costs to the ledger before verification
    game_state.flush_site_costs(&mut multi_site.owned_sites);
    let fleet_contracts = settle_fleet_contracts(&fleet_mgr, &multi_site, &mut game_state);

    // Add carbon credit revenue to game state
    game_state.add_carbon_credit_revenue(day_end_summary.carbon_credit_revenue);

    // Final credits and retainers can cross the revenue milestone. A day
    // without grid imports can only be confirmed when the meters close.
    if crate::weekly::company_mode(weekly) {
        crate::systems::achievements::unlock_earned(
            AchievementContext {
                game_state: &game_state,
                multi_site: &multi_site,
            },
            &[
                AchievementKind::LemonadeStand,
                AchievementKind::HamsterWheelTech,
            ],
            &mut achievement_state,
            achievement_events,
        );
    }

    info!(
        "Carbon credits: {:.1} kWh delivered at ${:.2}/kWh = ${:.2}",
        day_end_summary.carbon_credit_revenue / rate_per_kwh,
        rate_per_kwh,
        day_end_summary.carbon_credit_revenue
    );

    // Verify ledger cash balance matches game state
    if let Err(e) = game_state.ledger.verify_cash(game_state.cash) {
        error!("Ledger balance verification failed: {e}");
    }

    // Build DailyRecord from the ledger (financial fields) + tracker (non-financial stats)
    // A station can change in the build phase, after the prior day reset.
    let site_id = multi_site
        .viewed_site_id
        .or(game_state.daily_history.current_day.site_id)
        .unwrap_or(crate::resources::multi_site::SiteId(1));
    let reputation_change =
        game_state.reputation - game_state.daily_history.current_day.starting_reputation;
    let financials = game_state
        .ledger
        .daily_totals(game_state.ledger.current_date);

    let mut daily_record = crate::resources::game_state::DailyRecord::from_ledger(
        &financials,
        game_clock.day,
        game_clock.month,
        game_clock.year,
        site_id,
        game_state.daily_history.current_day.sessions,
        game_state.daily_history.current_day.sessions_failed_today,
        game_state.daily_history.current_day.dispatches,
        reputation_change,
    );

    daily_record.energy = energy;
    // Extract values for display (before pushing to history)
    let charging_revenue = daily_record.financials.charging_revenue;
    let total_revenue = daily_record.total_revenue();
    let carbon_credits = daily_record.financials.carbon_credits;
    let solar_export_revenue = daily_record.financials.solar_export_revenue;
    let energy_cost = daily_record.financials.energy_cost;
    let demand_charge = daily_record.financials.demand_charge;
    let repair_parts = daily_record.financials.repair_parts;
    let repair_labor = daily_record.financials.repair_labor;
    let maintenance = daily_record.financials.maintenance;
    let amenity = daily_record.financials.amenity;
    let opex = repair_parts + repair_labor + maintenance + amenity;
    let cable_theft_cost = daily_record.financials.cable_theft_cost;
    let warranty_cost = daily_record.financials.warranty_cost;
    let warranty_recovery = daily_record.financials.warranty_recovery;
    let refunds = daily_record.financials.refunds;
    let penalties = daily_record.financials.penalties;
    let rent = daily_record.financials.rent;
    let upgrades = daily_record.financials.upgrades;
    let net_profit = daily_record.net_profit();
    let sessions_delta = daily_record.sessions;
    let sessions_failed_today = daily_record.sessions_failed_today;
    let dispatches_delta = daily_record.dispatches;
    let reputation_delta = daily_record.reputation_change;

    // Snapshot charger online/total counts
    let chargers_total = chargers.iter().count() as i32;
    // A warning still prevents a new session, even with a live connection.
    let chargers_online = chargers.iter().filter(|c| c.can_deliver_power()).count() as i32;

    // Quote the same hardware as Garage. Post labour and warranty recovery
    // when the repair is completed.
    let (pending_cable_thefts, pending_cable_cost) = chargers
        .iter()
        .filter_map(|c| Some((c, c.current_fault.filter(|f| f.is_theft())?)))
        .fold((0, 0.), |(count, cost), (c, fault)| {
            (count + 1, cost + fault.parts_price(c))
        });

    let destroyed_transformers = transformers.iter().filter(|t| t.destroyed).count() as i32;

    // Store the record in history
    game_state.daily_history.records.push(daily_record);

    // Get the character avatar handle
    let avatar_handle = image_assets
        .as_ref()
        .map(|image_assets| match player_profile.character {
            Some(crate::resources::player_profile::CharacterKind::Ant) => {
                image_assets.character_main_ant.clone()
            }
            Some(crate::resources::player_profile::CharacterKind::Mallard) => {
                image_assets.character_main_mallard.clone()
            }
            Some(crate::resources::player_profile::CharacterKind::Raccoon) => {
                image_assets.character_main_raccoon.clone()
            }
            None => image_assets.character_main_ant.clone(),
        })
        .unwrap_or_default();

    let char_name = player_profile
        .character
        .map(|c| c.display_name())
        .unwrap_or("Player");
    let char_role = player_profile
        .character
        .map(|c| c.role())
        .unwrap_or("Operator");

    // Find achievements newly unlocked today (highest tier first)
    let empty_snapshot = std::collections::HashSet::new();
    let snapshot = achievement_snapshot
        .as_ref()
        .map(|s| &s.unlocked_at_day_start)
        .unwrap_or(&empty_snapshot);
    let new_badges = achievement_state.newly_unlocked_since(snapshot);

    // Precompute KPI aggregates
    let total_income = total_revenue + carbon_credits;
    let total_energy = financials.category_total(crate::resources::ledger::ExpenseCategory::Energy);
    let total_opex =
        financials.category_total(crate::resources::ledger::ExpenseCategory::Operations);
    let total_fixed = financials.category_total(crate::resources::ledger::ExpenseCategory::Fixed);
    let total_expenses = total_energy + total_opex;
    let operating_profit = total_income - total_expenses;

    let profit_color = if operating_profit >= 0.0 {
        Color::srgb(0.4, 0.9, 0.4)
    } else {
        Color::srgb(0.9, 0.4, 0.4)
    };
    let rep_color = crate::resources::reputation_color(game_state.reputation);
    let rep_delta_color = if reputation_delta >= 0 {
        Color::srgb(0.4, 0.9, 0.4)
    } else {
        Color::srgb(0.9, 0.4, 0.4)
    };

    // Compute day title and pro-tip
    let (title_text, subtitle_text) = day_title(
        game_clock.day,
        net_profit,
        reputation_delta,
        sessions_delta,
        charging_revenue,
        energy_cost,
        opex,
        warranty_cost,
        warranty_recovery,
    );
    let pro_tip_text = generate_pro_tip(
        char_name,
        net_profit,
        sessions_delta,
        charging_revenue,
        energy_cost,
        opex,
        reputation_delta,
        warranty_cost,
        warranty_recovery,
        destroyed_transformers,
    );

    // Per-kWh pricing for expanded view
    let sold_kwh: f32 = multi_site
        .owned_sites
        .values()
        .map(|s| s.energy_delivered_kwh_today)
        .sum();
    let avg_sell_price_kwh = if sold_kwh > 0. {
        charging_revenue / sold_kwh
    } else {
        0.
    };
    let revenue_per_imported_kwh: f32 = if total_imported_kwh > 0.01 {
        charging_revenue / total_imported_kwh
    } else {
        0.0
    };
    let avg_buy_price_kwh: f32 = if total_imported_kwh > 0.01 {
        energy_cost / total_imported_kwh
    } else {
        0.0
    };

    let has_solar = multi_site
        .owned_sites
        .values()
        .any(|s| s.grid.total_solar_kw > 0.0);

    // Grid event stats (only meaningful for challenge_level >= 2)
    let grid_event_revenue: f32 = multi_site
        .active_site()
        .filter(|s| s.challenge_level >= 2)
        .map(|s| s.grid_events.event_revenue_today)
        .unwrap_or(0.0);
    let grid_event_import_surcharge: f32 = multi_site
        .active_site()
        .filter(|s| s.challenge_level >= 2)
        .map(|s| s.grid_events.event_import_surcharge_today)
        .unwrap_or(0.0);
    let best_spike: Option<(&'static str, f32)> = multi_site
        .active_site()
        .filter(|s| s.challenge_level >= 2)
        .and_then(|s| {
            s.grid_events
                .best_event_type
                .map(|e| (e.name(), s.grid_events.best_event_export_multiplier))
        });

    // Revenue/cost hints for collapsed view
    let revenue_hint: Option<String> = if charging_revenue < energy_cost && energy_cost > 0.01 {
        Some("(Pricing: Too Low?)".to_string())
    } else {
        None
    };
    let expense_hint: Option<String> = if total_expenses < 0.01 {
        None
    } else {
        let repairs = repair_parts + repair_labor;
        let categories: [(&str, f32); 4] = [
            ("energy", total_energy),
            ("repairs", repairs),
            ("maintenance", maintenance),
            ("amenities", amenity),
        ];
        categories
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .filter(|(_, v)| *v > 0.01)
            .map(|(name, _)| {
                match *name {
                    "energy" => "(Feeding the Grid)",
                    "repairs" => "(Duct Tape Budget)",
                    "maintenance" => "(Keeping the Lights On)",
                    "amenities" => "(The Snack Tax)",
                    _ => "(Misc.)",
                }
                .to_string()
            })
    };

    // Unit economy (per-session)
    let revenue_per_session = if sessions_delta > 0 {
        charging_revenue / sessions_delta as f32
    } else {
        0.0
    };
    let cost_per_session = if sessions_delta > 0 {
        energy_cost / sessions_delta as f32
    } else {
        0.0
    };

    // Get the highest-tier badge earned today
    let top_badge_data: Option<(AchievementKind, Handle<Image>)> =
        new_badges.first().map(|badge| {
            let icon = image_assets
                .as_ref()
                .map(|image_assets| match badge.tier() {
                    crate::resources::achievements::AchievementTier::Bronze => {
                        image_assets.icon_medal_bronze.clone()
                    }
                    crate::resources::achievements::AchievementTier::Silver => {
                        image_assets.icon_medal_silver.clone()
                    }
                    crate::resources::achievements::AchievementTier::Gold => {
                        image_assets.icon_medal_gold.clone()
                    }
                })
                .unwrap_or_default();
            (*badge, icon)
        });

    commands.insert_resource(DayEndReport {
        day: game_clock.day,
        title_text: title_text.to_string(),
        subtitle_text: subtitle_text.to_string(),
        pro_tip_text,
        charging_revenue,
        total_revenue,
        total_income,
        carbon_credits,
        solar_export_revenue,
        battery_export_revenue: financials.battery_export_revenue,
        revenue_per_imported_kwh,
        energy,
        energy_cost,
        demand_charge,
        repair_parts,
        repair_labor,
        maintenance,
        amenity,
        opex,
        cable_theft_cost,
        warranty_cost,
        warranty_recovery,
        refunds,
        penalties,
        rent,
        upgrades,
        net_profit,
        sessions_delta,
        sessions_failed_today,
        dispatches_delta,
        reputation_delta,
        reputation: game_state.reputation,
        reputation_breakdown: game_state
            .daily_history
            .current_day
            .reputation_breakdown
            .clone(),
        chargers_total,
        chargers_online,
        pending_cable_thefts,
        pending_cable_cost,
        destroyed_transformers,
        avatar_handle,
        char_name: char_name.to_string(),
        char_role: char_role.to_string(),
        top_badge_data,
        total_energy,
        total_opex,
        total_fixed,
        total_expenses,
        operating_profit,
        profit_color,
        rep_color,
        rep_delta_color,
        avg_sell_price_kwh,
        avg_buy_price_kwh,
        has_solar,
        grid_event_revenue,
        grid_event_import_surcharge,
        best_spike,
        revenue_hint,
        expense_hint,
        revenue_per_session,
        cost_per_session,
        fleet_contracts,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::charger::FaultType;
    use crate::resources::{
        ActiveFleetContract, FleetContractManager, GameState, MultiSiteManager, SiteId, SiteState,
        builtin_fleet_contracts,
    };
    use bevy::ecs::system::RunSystemOnce;

    fn report_app() -> App {
        use crate::resources::{
            AchievementState, CarbonCreditMarket, GameClock, ImageAssets, PlayerProfile,
        };

        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<GameState>()
            .init_resource::<MultiSiteManager>()
            .init_resource::<CarbonCreditMarket>()
            .init_resource::<FleetContractManager>()
            .init_resource::<PlayerProfile>()
            .init_resource::<ImageAssets>()
            .init_resource::<AchievementState>()
            .add_message::<AchievementUnlockedEvent>();
        app
    }

    #[test]
    fn pending_cables_use_each_model_parts_price_without_posting_a_repair() {
        use crate::components::charger::Charger;
        use kwt_engine::grid::ChargerPadType::*;

        let mut app = report_app();
        let world = app.world_mut();
        for (index, model) in [L2, DCFC50, DCFC100, DCFC150, DCFC350, MCS1000, L2, DCFC150]
            .into_iter()
            .enumerate()
        {
            let mut unit = Charger::from_pad((index as i32, 1), model, index as u64 + 1);
            unit.current_fault = match index {
                6 => Some(FaultType::CableDamage),
                7 => None,
                _ => Some(FaultType::CableTheft),
            };
            world.spawn(unit);
        }
        let cash = world.resource::<GameState>().cash;
        world.run_system_once(prepare_day_end_report).unwrap();
        let report = world.resource::<DayEndReport>();
        assert_eq!(report.pending_cable_thefts, 6);
        assert_eq!(
            report.pending_cable_cost,
            300. + 1000. + 1500. + 1750. + 3000. + 8000.
        );
        assert_eq!(report.cable_theft_cost, 0.);
        assert_eq!(world.resource::<GameState>().cash, cash);
    }

    #[test]
    fn summary_counts_only_cabinets_that_can_supply_a_driver() {
        use crate::components::charger::Charger;

        let mut app = report_app();
        let world = app.world_mut();
        for fault in [
            FaultType::CommunicationError,
            FaultType::PaymentError,
            FaultType::FirmwareFault,
            FaultType::GroundFault,
        ] {
            world.spawn(Charger {
                current_fault: Some(fault),
                ..default()
            });
        }
        world.spawn(Charger {
            is_disabled: true,
            ..default()
        });
        world.spawn(Charger {
            isolated: true,
            ..default()
        });
        world.spawn(Charger {
            is_charging: true,
            ..default()
        });
        world.spawn(Charger::default());
        world.run_system_once(prepare_day_end_report).unwrap();
        let report = world.resource::<DayEndReport>();
        assert_eq!((report.chargers_online, report.chargers_total), (2, 8));
    }

    #[test]
    fn settlement_earns_badges_on_the_correct_day_without_duplicate_events() {
        use crate::resources::{AchievementState, SiteArchetype};

        let mut app = report_app();
        let world = app.world_mut();
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Solar".into(),
            500.,
            50.,
            1,
            (16, 12),
        );
        site.energy_delivered_kwh_today = 10.;
        let mut sites = world.resource_mut::<MultiSiteManager>();
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);
        world.resource_mut::<GameState>().add_charging_revenue(99.);
        world
            .run_system_once(crate::systems::check_achievements)
            .unwrap();
        assert_eq!(world.resource::<AchievementState>().unlocked_count(), 0);

        world.run_system_once(prepare_day_end_report).unwrap();
        let report = world.resource::<DayEndReport>();
        assert_eq!(report.total_income, 100.50);
        assert_eq!(
            report.top_badge_data.as_ref().unwrap().0,
            AchievementKind::HamsterWheelTech
        );
        assert!(
            world
                .resource::<AchievementState>()
                .is_unlocked(AchievementKind::LemonadeStand)
        );

        world
            .run_system_once(crate::systems::check_achievements)
            .unwrap();
        let unlocked = world
            .resource_mut::<Messages<AchievementUnlockedEvent>>()
            .drain()
            .map(|event| event.kind)
            .collect::<Vec<_>>();
        assert_eq!(
            unlocked,
            [
                AchievementKind::LemonadeStand,
                AchievementKind::HamsterWheelTech
            ]
        );
    }

    #[test]
    fn fleet_retainers_post_for_each_owned_operator_before_daily_totals() {
        let mut sites = MultiSiteManager::default();
        let mut mgr = FleetContractManager::default();
        for (i, def) in builtin_fleet_contracts().into_iter().enumerate() {
            let id = SiteId(i as u32 + 1);
            sites.owned_sites.insert(
                id,
                SiteState::new(
                    id,
                    def.site_archetype,
                    def.company_name.clone(),
                    1000.,
                    60.,
                    1,
                    (30, 21),
                ),
            );
            mgr.active.push(ActiveFleetContract::new(def, 1));
        }
        sites.switch_to_site(SiteId(2)).unwrap();
        let mut game = GameState::default();
        let start = game.cash;
        let summary = settle_fleet_contracts(&mgr, &sites, &mut game);
        assert_eq!(summary.len(), 2);
        assert_eq!(game.cash - start, 10_000.);
        assert_eq!(
            game.ledger
                .daily_totals(game.ledger.current_date)
                .fleet_contract_revenue,
            10_000.
        );
        mgr.active[0].terminated = true;
        mgr.active[0].vehicles_missed_today = 1;
        let mut next = GameState::default();
        let summary = settle_fleet_contracts(&mgr, &sites, &mut next);
        assert_eq!(summary.len(), 2, "termination day is still reported");
        assert_eq!(next.cash - start, 2000.);
        mgr.reset_daily();
        assert_eq!(
            settle_fleet_contracts(&mgr, &sites, &mut GameState::default()).len(),
            1
        );
    }
}
