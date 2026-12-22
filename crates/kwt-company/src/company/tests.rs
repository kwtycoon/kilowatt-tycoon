use super::*;
use crate::Snapshot;

fn station(id: u32, layout: kwt_server::Layout) -> Config {
    Config {
        arrivals_until: 0,
        ..Config::accelerated(id, layout)
    }
}

fn quiet() -> Company {
    let mut host = Company::new(vec![
        station(1, kwt_server::Layout::Express),
        station(2, kwt_server::Layout::FirstStreet),
    ])
    .unwrap();
    host.step();
    host
}

fn play(host: &mut Company, site: u32, action: Action) {
    let station = &host.network.sites[&site];
    let command = GameCommand::bind(
        host.network.id().clone(),
        site,
        station.site().installation,
        &station.observations().outlets,
        action,
    )
    .unwrap();
    host.apply_json(&serde_json::to_string(&command).unwrap())
        .unwrap();
}

fn frame(host: &mut Company) -> Snapshot {
    serde_json::from_str(&host.snapshot_for(|_| true).to_string()).unwrap()
}

mod rack {
    use super::*;
    use kwt_server::{Scenario, TechnicianPlan, operations::Status};

    fn game() -> Company {
        let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
        host.configure_scenario(Scenario {
            technician: Some(TechnicianPlan {
                available_from: 1,
                available_until: 600 * HZ,
                travel_ticks: 3 * HZ,
                repair_ticks: 3 * HZ as u32,
            }),
            ..Default::default()
        })
        .unwrap();
        host.step();
        host
    }

    fn alter(host: &mut Company, edit: impl FnOnce(&mut Charger)) {
        let station = host.network.sites.get_mut(&1).unwrap();
        let id = station.observations().outlets[0].charger_id;
        let entity = station.entity(0).unwrap();
        let mut cabinet = station.world_mut().get_mut::<Charger>(entity).unwrap();
        assert!(cabinet.rack_spec().count >= 2);
        edit(&mut cabinet);
        host.network.refresh_charger(id).unwrap();
    }

    fn bind(host: &mut Company, work: RackWork) -> GameCommand {
        let snapshot = frame(host);
        let site = &snapshot.sites[0];
        let offer = site.property.rack_offers[0].unwrap();
        assert_eq!(offer.work, work);
        GameCommand::bind(
            snapshot.network_id,
            1,
            site.installation,
            &site.outlets,
            Action::ServiceRack { outlet: 0, offer },
        )
        .unwrap()
    }

    #[test]
    fn free_reset_is_bound_to_one_trip_and_can_restore_an_entire_cabinet() {
        let mut host = game();
        let trip = |c: &mut Charger| {
            let count = c.rack_spec().count;
            for m in &mut c.rack.modules[..count] {
                m.tripped = true;
                m.heat = 1.;
            }
        };
        alter(&mut host, trip);
        assert_eq!(frame(&mut host).sites[0].property.rack_offers[0], None);
        for _ in 0..50 * HZ {
            host.step();
        }
        let old = bind(&mut host, RackWork::Reset);
        host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        let cash = host.campaign.game.cash;
        assert_eq!(host.execute_game(&old).status, CommandStatus::Applied);
        assert_eq!(host.campaign.game.cash, cash);
        assert!(host.network.calendar.orders.is_empty());
        assert!(frame(&mut host).sites[0].property.cabinets[0].can_book());
        alter(&mut host, |c| c.rack.modules[0].tripped = true);
        let next = bind(&mut host, RackWork::Reset);
        assert!(host.play(&old).is_err());
        host.play(&next).unwrap();
        assert!(host.play(&next).is_err());
        assert!(frame(&mut host).sites[0].property.cabinets[0].rack_degraded());
        for _ in 0..65 * HZ {
            host.step();
        }
        assert!(!frame(&mut host).sites[0].property.cabinets[0].rack_degraded());
    }

    #[test]
    fn rack_quotes_hold_one_bay_and_settle_once_across_restores() {
        for work in [
            RackWork::CleanFilter,
            RackWork::ReplaceFilter,
            RackWork::ServiceModules,
        ] {
            let mut host = game();
            alter(&mut host, |c| match work {
                RackWork::ServiceModules => c.rack.modules[0].wear = 0.91,
                RackWork::ReplaceFilter => {
                    c.rack.filter.zones = [0.91; 3];
                    c.rack.filter.embedded = 0.7;
                }
                _ => c.rack.filter.zones = [0.85; 3],
            });
            let command = bind(&mut host, work);
            let mut altered = command.clone();
            let Action::ServiceRack { ref mut offer, .. } = altered.action else {
                unreachable!()
            };
            let ceiling = i64::from(offer.max_cents);
            offer.max_cents -= 1;
            assert!(host.play(&altered).is_err());
            assert_eq!(host.execute_game(&command).status, CommandStatus::Pending);
            assert!(host.play(&command).is_err());
            let site = &frame(&mut host).sites[0];
            assert!(site.property.cabinets[0].reserved_for_service());
            assert_eq!(site.property.rack_offers[0], None);
            assert_eq!(host.network.calendar.orders.len(), 1);
            for t in 0..90 * HZ {
                if t == 0 || t == HZ || t == 5 * HZ {
                    host = Company::restore(&host.checkpoint().unwrap()).unwrap();
                }
                host.step();
                if host.network.calendar.orders.values().next().unwrap().status == Status::Resolved
                {
                    break;
                }
            }
            let job = host.network.calendar.orders.values().next().unwrap();
            assert_eq!(job.status, Status::Resolved, "{work:?}");
            let invoice = job.invoice_cents.unwrap();
            assert!(
                (1..=ceiling).contains(&invoice),
                "{work:?} {invoice} vs {ceiling}"
            );
            assert_eq!(host.business_report().repair_cost_cents, invoice);
            let unit = &frame(&mut host).sites[0].property.cabinets[0];
            assert!(unit.can_book() && !unit.rack_degraded() && !unit.rack.filter_due());
            assert_eq!(unit.rack.filter.embedded, 0.);
            assert_eq!(unit.rack.modules[0].wear, 0.);
            host = Company::restore(&host.checkpoint().unwrap()).unwrap();
            assert!(host.play(&command).is_err());
            assert_eq!(host.campaign.game.daily_history.current_day.dispatches, 1);
            assert_eq!(host.business_report().repair_cost_cents, invoice);
        }
    }

    #[test]
    fn cancelling_an_elective_booking_reopens_the_bay_without_an_invoice() {
        let mut host = game();
        alter(&mut host, |c| c.rack.filter.zones = [1.; 3]);
        let command = bind(&mut host, RackWork::CleanFilter);
        host.play(&command).unwrap();
        let order = host.network.calendar.orders.values().next().unwrap();
        host.network
            .apply(&Command::Dispatch {
                id: order.id.clone(),
                revision: order.revision,
                window: None,
            })
            .unwrap();
        assert!(frame(&mut host).sites[0].property.cabinets[0].can_book());
        assert_eq!(host.business_report().repair_cost_cents, 0);
    }
}

/// Two drivers wait in the same queue for the same tick. The environment
/// scales their wait, while each driver's own patience level sets the loss.
fn check_waiting_drivers(host: &mut Company, id: u32, factor: f32) {
    use kwt_engine::{
        driver::{Driver, DriverState, PatienceLevel, VehicleMovement},
        site::BelongsToSite,
    };
    let world = host.network.sites.get_mut(&id).unwrap().world_mut();
    let waiting = [PatienceLevel::Low, PatienceLevel::High].map(|level| {
        let driver = Driver {
            state: DriverState::Queued,
            patience_level: level,
            patience: level.initial_patience(),
            ..Default::default()
        };
        let actor = world
            .spawn((
                driver,
                VehicleMovement::default(),
                BelongsToSite::new(SiteId(id)),
            ))
            .id();
        world
            .resource_mut::<StationSite>()
            .queue
            .join_dcfc_queue(actor);
        (actor, level)
    });
    host.step();
    let world = host.network.sites.get_mut(&id).unwrap().world_mut();
    for (actor, level) in waiting {
        let driver = world.get::<Driver>(actor).unwrap();
        assert_eq!(driver.patience_level, level);
        let expected =
            level.initial_patience() - level.depletion_rate() * factor / (60. * HZ as f32);
        assert!(
            (driver.patience - expected).abs() < 1e-5,
            "{level:?} expected {expected}, got {}",
            driver.patience
        );
        world
            .resource_mut::<StationSite>()
            .queue
            .leave_all_queues(actor);
        world.despawn(actor);
    }
}

#[test]
fn weather_scales_each_drivers_wait_without_changing_their_personal_rate() {
    let mut host = quiet();
    let amenities = host.campaign.sites.owned_sites[&SiteId(1)]
        .service_strategy
        .patience_multiplier();
    for (weather, cost) in [
        (WeatherType::Rainy, 0.9),
        (WeatherType::Heatwave, 1.5),
        (WeatherType::Cold, 1.2),
        (WeatherType::Overcast, 1.),
    ] {
        host.network
            .sites
            .get_mut(&1)
            .unwrap()
            .world_mut()
            .resource_mut::<StationSite>()
            .weather
            .current_weather = weather;
        check_waiting_drivers(&mut host, 1, amenities * cost);
    }
}

#[test]
fn a_heatwave_derates_a_live_charge_without_changing_the_operator_setting() {
    let mut host = Company::new(vec![Config::accelerated(
        1,
        kwt_server::Layout::FirstStreet,
    )])
    .unwrap();
    for _ in 0..60 * HZ {
        host.step();
    }
    let clear = frame(&mut host);
    let site = &clear.sites[0];
    assert!(site.grid.vehicle_kw > 0.);
    let station = host.network.sites.get_mut(&1).unwrap();
    {
        let mut state = station.world_mut().resource_mut::<StationSite>();
        state.weather.current_weather = WeatherType::Heatwave;
        state.weather.temperature_f = 100.;
    }
    host.step();
    let hot = frame(&mut host);
    assert_eq!(hot.sites[0].property.strategy.target_power_density, 1.);
    assert!((hot.sites[0].grid.vehicle_kw - 0.85 * site.grid.vehicle_kw).abs() < 1e-4);
    assert!(hot.sites[0].energy.residual_kwh().abs() < 1e-6);
}

#[test]
fn every_connected_layout_can_add_backup_internet_and_restore_the_original_tile() {
    for &layout in kwt_server::Layout::ALL {
        let mut host = Company::new(vec![station(1, layout)]).unwrap();
        host.step();
        let original = host.network.sites[&1].site();
        let grid = &original.grid;
        let boosters = original.radio.booster_count();
        let tile = grid
            .iter_tiles()
            .map(|(pos, _)| pos)
            .filter(|&(x, y)| grid.can_place_booster(x, y))
            .min_by_key(|&(x, y)| (grid.get_content(x, y) == TileContent::Lot, x, y))
            .unwrap_or_else(|| panic!("no room for backup internet on {layout:?}"));
        let (x, y) = tile;
        let surface = grid.get_content(x, y);
        let locked = grid.is_tile_locked(x, y);
        let build = |tool| Action::Build {
            tool,
            tile,
            kit: Kit::default(),
        };
        play(&mut host, 1, build(BuildTool::RfBooster));
        host.step();
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        let installed = host.network.sites[&1].site();
        assert_eq!(installed.radio.booster_count(), boosters + 1, "{layout:?}");
        assert_eq!(installed.grid.get_content(x, y), TileContent::BoosterPad);
        play(&mut host, 1, build(BuildTool::Sell));
        host.step();
        let sold = host.network.sites[&1].site();
        assert_eq!(sold.grid.get_content(x, y), surface, "{layout:?}");
        assert_eq!(sold.grid.is_tile_locked(x, y), locked);
        assert_eq!(sold.radio.booster_count(), boosters);
    }
}

#[test]
fn connected_build_catalog_charges_once_restores_and_resells_on_supported_lots() {
    let layouts = kwt_server::Layout::ALL;
    let mut host = Company::new(
        layouts
            .iter()
            .enumerate()
            .map(|(i, &layout)| station(i as u32 + 1, layout))
            .collect(),
    )
    .unwrap();
    host.step();
    let opening = host.checkpoint().unwrap();
    let mut absent = Vec::new();
    for &tool in BuildTool::all_placeables() {
        if !tool.available_in_connected_play() {
            continue;
        }
        let mut host = Company::restore(&opening).unwrap();
        let place = host.network.sites.iter().find_map(|(&id, station)| {
            let grid = &station.site().grid;
            let tile = grid
                .iter_tiles()
                .map(|(pos, _)| pos)
                .filter(|&(x, y)| {
                    transaction::validate_placement(&tool, grid, &host.campaign.game, x, y)
                })
                .min()?;
            let cost = if tool == BuildTool::PhotovoltaicCanopy {
                let span = grid
                    .preview_photovoltaic_canopy_at(tile.0, tile.1)
                    .unwrap()
                    .span_chargers;
                BuildTool::canopy_cost_for_span(span)
            } else {
                tool.cost()
            };
            Some((id, tile, i64::from(cost) * 100))
        });
        let Some((id, tile, price)) = place else {
            absent.push(tool);
            continue;
        };
        let station = &host.network.sites[&id];
        let original = station.site().clone();
        let strategy = host.campaign.sites.owned_sites[&SiteId(id)]
            .service_strategy
            .clone();
        let build = |tool| Action::Build {
            tool,
            tile,
            kit: Kit::default(),
        };
        let buy = GameCommand::bind(
            host.network.id().clone(),
            id,
            station.site().installation,
            &station.observations().outlets,
            build(tool),
        )
        .unwrap();
        let before = host.network.accounts.cash_cents;
        host.play(&buy)
            .unwrap_or_else(|reason| panic!("{tool:?} at {tile:?}: {reason}"));
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        let installed = &host.network.sites[&id].site().grid;
        assert_eq!(
            installed.sale_target(tile.0, tile.1).map(|s| s.equipment),
            tool.equipment(),
            "{tool:?}"
        );
        assert_eq!(host.execute_game(&buy).status, CommandStatus::Rejected);
        assert_eq!(host.network.accounts.cash_cents, before - price, "{tool:?}");
        let amenity = match tool {
            BuildTool::AmenityWifiRestrooms => Some((5., 0.85)),
            BuildTool::AmenityDriverRestLounge => Some((10., 0.60)),
            BuildTool::AmenityLoungeSnacks => Some((15., 0.70)),
            BuildTool::AmenityRestaurant => Some((35., 0.50)),
            _ => None,
        };
        if let Some((hourly, factor)) = amenity {
            let previous = host.campaign.sites.owned_sites[&SiteId(id)].pending_amenity;
            check_waiting_drivers(&mut host, id, strategy.patience_multiplier() * factor);
            let lot = &host.campaign.sites.owned_sites[&SiteId(id)];
            let total = strategy.amenity_cost_per_hour() + hourly;
            assert_eq!(lot.service_strategy.amenity_cost_per_hour(), total);
            assert!((lot.pending_amenity - previous - total / (HZ as f32 * 3600.)).abs() < 1e-6);
        } else {
            host.step();
        }
        let installed = host.network.sites[&id].site();
        match tool {
            BuildTool::RfBooster => {
                assert_eq!(
                    installed.radio.booster_count(),
                    original.radio.booster_count() + 1
                );
                assert_eq!(
                    installed.radio.coverage(),
                    original.radio.preview_booster(tile)
                );
            }
            BuildTool::BatteryStorage => {
                assert_eq!(
                    installed.battery.capacity_kwh,
                    original.battery.capacity_kwh + 200.
                );
                assert_eq!(
                    installed.battery.max_charge_kw,
                    original.battery.max_charge_kw + 100.
                );
                assert_eq!(
                    installed.battery.max_discharge_kw,
                    original.battery.max_discharge_kw + 100.
                );
            }
            BuildTool::SolarCanopy => {
                assert_eq!(
                    installed.solar.installed_kw_peak,
                    original.solar.installed_kw_peak + 25.
                );
            }
            BuildTool::PhotovoltaicCanopy => {
                let extra = installed.grid.protected_charger_count()
                    - original.grid.protected_charger_count();
                assert!(extra > 0);
                assert_eq!(
                    installed.solar.installed_kw_peak,
                    original.solar.installed_kw_peak + extra as f32 * 6.
                );
                let station = &host.network.sites[&id];
                for (i, &(x, y)) in installed.pads.iter().enumerate() {
                    let charger = station
                        .world()
                        .get::<Charger>(station.entity(i).unwrap())
                        .unwrap();
                    let covered = installed.grid.is_charger_or_bay_protected_by_canopy(x, y);
                    assert_eq!(
                        kwt_engine::faults::charger_canopy_fault_multiplier(
                            charger,
                            &installed.grid
                        ),
                        if covered { 0.85 } else { 1. }
                    );
                }
            }
            _ => {}
        }
        play(&mut host, id, build(BuildTool::Sell));
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        if amenity.is_some() {
            check_waiting_drivers(&mut host, id, strategy.patience_multiplier());
            assert_eq!(
                host.campaign.sites.owned_sites[&SiteId(id)]
                    .service_strategy
                    .amenity_cost_per_hour(),
                strategy.amenity_cost_per_hour()
            );
        } else {
            host.step();
        }
        let sold = host.network.sites[&id].site();
        assert_eq!(
            sold.grid.protected_charger_count(),
            original.grid.protected_charger_count()
        );
        assert_eq!(
            sold.solar.installed_kw_peak,
            original.solar.installed_kw_peak
        );
        assert_eq!(sold.battery.capacity_kwh, original.battery.capacity_kwh);
        assert_eq!(sold.radio.booster_count(), original.radio.booster_count());
        assert_eq!(
            host.network.accounts.cash_cents,
            before - price / 2,
            "{tool:?}"
        );
        assert_ne!(
            host.network.sites[&id]
                .site()
                .grid
                .sale_target(tile.0, tile.1)
                .map(|s| s.equipment),
            tool.equipment()
        );
    }
    assert!(
        absent.is_empty(),
        "no legal placement on any connected lot for {absent:?}"
    );
}

#[test]
fn player_and_utility_import_limits_clear_and_expire_independently_after_restore() {
    let mut host = Company::new(vec![
        Config::accelerated(1, kwt_server::Layout::Edison),
        station(2, kwt_server::Layout::FirstStreet),
    ])
    .unwrap();
    for _ in 0..60 * HZ {
        host.step();
    }
    let start = frame(&mut host).tick;
    let utility = |host: &mut Company, kw, until| {
        host.apply(&Command::Operate {
            network_id: host.network.id().clone(),
            operation: Operation::Import {
                location: SiteId(1),
                kw,
                until,
            },
        })
        .unwrap();
    };
    let player = |host: &mut Company, kw, until| {
        play(
            host,
            1,
            Action::Operate {
                input: Input::Import { kw, until },
            },
        );
    };
    play(
        &mut host,
        1,
        Action::Operate {
            input: Input::Limit {
                outlet: 0,
                kw: Some(20.),
                until: None,
            },
        },
    );
    let check = |host: &mut Company, utility, player, expected| {
        host.step();
        let snapshot = frame(host);
        let site = &snapshot.sites[0];
        assert_eq!(site.import_limits.utility.map(|c| c.kw), utility);
        assert_eq!(site.import_limits.operator.map(|c| c.kw), player);
        assert_eq!(site.import_limit_kw, Some(expected));
        assert!((site.grid.current_kw - expected).abs() < 0.01);
        assert_eq!(site.outlets[0].constraints["operator"].kw, 20.);
        assert_eq!(site.property.strategy.target_power_density, 1.);
        assert_eq!(snapshot.sites[1].import_limit_kw, None);
    };
    utility(&mut host, Some(45.), Some(start + 4));
    player(&mut host, Some(50.), Some(start + 6));
    check(&mut host, Some(45.), Some(50.), 45.);
    player(&mut host, None, None);
    check(&mut host, Some(45.), None, 45.);
    player(&mut host, Some(40.), Some(start + 3));
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    check(&mut host, Some(45.), Some(40.), 40.);
    check(&mut host, Some(45.), None, 45.);
    player(&mut host, Some(50.), Some(start + 7));
    check(&mut host, None, Some(50.), 50.);
    utility(&mut host, Some(0.), None);
    check(&mut host, Some(0.), Some(50.), 0.);
    utility(&mut host, None, None);
    check(&mut host, None, Some(50.), 50.);
    host.step();
    let snapshot = frame(&mut host);
    let site = &snapshot.sites[0];
    assert_eq!(site.import_limit_kw, None);
    assert!(site.grid.current_kw > 100.);
    assert_eq!(site.outlets[0].kw, 20.);
    let late = GameCommand::bind(
        snapshot.network_id,
        1,
        site.installation,
        &site.outlets,
        Action::Operate {
            input: Input::Import {
                kw: Some(0.),
                until: Some(site.tick),
            },
        },
    )
    .unwrap();
    assert_eq!(host.play(&late), Err("invalid import constraint"));
    assert_eq!(frame(&mut host).sites[0].import_limit_kw, None);
}

#[test]
fn ground_solar_and_canopies_use_each_engine_weather_condition_and_have_no_night_output() {
    let mut host = Company::new(vec![
        Config {
            utc_offset_seconds: Some(12 * 3600),
            ..station(1, kwt_server::Layout::FirstStreet)
        },
        station(2, kwt_server::Layout::FirstStreet),
        Config {
            utc_offset_seconds: Some(12 * 3600),
            ..station(3, kwt_server::Layout::Express)
        },
        station(4, kwt_server::Layout::Express),
    ])
    .unwrap();
    host.step();
    for id in 1..=4 {
        let (tool, tile) = if id <= 2 {
            (BuildTool::SolarCanopy, (0, 0))
        } else {
            (
                BuildTool::PhotovoltaicCanopy,
                host.network.sites[&id].site().pads[0],
            )
        };
        play(
            &mut host,
            id,
            Action::Build {
                tool,
                tile,
                kit: Kit::default(),
            },
        );
    }
    for (weather, ground_kw, canopy_kw) in [
        (WeatherType::Sunny, 25., 6.),
        (WeatherType::Overcast, 15., 3.6),
        (WeatherType::Rainy, 7.5, 1.8),
        (WeatherType::Cold, 22.5, 5.4),
        (WeatherType::Heatwave, 30., 7.2),
    ] {
        for station in host.network.sites.values_mut() {
            station
                .world_mut()
                .resource_mut::<StationSite>()
                .weather
                .current_weather = weather;
        }
        host.step();
        let view = frame(&mut host);
        for site in &view.sites {
            assert_eq!(site.weather.current_weather, weather);
            let expected = match site.id {
                1 => ground_kw,
                3 => canopy_kw,
                _ => 0.,
            };
            assert!((site.property.solar.current_generation_kw - expected).abs() < 1e-4);
            assert!(site.energy.residual_kwh().abs() < 1e-6);
        }
    }
}

#[test]
fn a_forecast_change_updates_solar_on_the_same_tick_across_restore() {
    let mut host = Company::new(vec![Config {
        start: 16 * 3600 - 2,
        utc_start: 16 * 3600 - 2,
        ..station(1, kwt_server::Layout::FirstStreet)
    }])
    .unwrap();
    host.step();
    play(
        &mut host,
        1,
        Action::Build {
            tool: BuildTool::SolarCanopy,
            tile: (0, 0),
            kit: Kit::default(),
        },
    );
    for _ in 1..HZ {
        host.step();
    }
    // Move a copy back one hour at the last whole second before the
    // forecast changes. Only the solar clock should move with it.
    let mut shifted = Company::restore(&host.checkpoint().unwrap()).unwrap();
    shifted.set_utc_offset(1, -3600).unwrap();
    for _ in 1..HZ {
        host.step();
        shifted.step();
    }
    let before = frame(&mut host);
    assert_eq!(before.sites[0].weather.current_weather, WeatherType::Sunny);
    assert_eq!(before.sites[0].weather.forecast[0], WeatherType::Overcast);
    assert!(before.sites[0].property.solar.current_generation_kw > 6.24);
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let mut shifted = Company::restore(&shifted.checkpoint().unwrap()).unwrap();
    shifted.step();
    let earlier = &frame(&mut shifted).sites[0];
    assert_eq!(earlier.local_seconds, 15. * 3600.);
    assert!((earlier.property.solar.current_generation_kw - 7.5).abs() < 1e-4);
    for company in [&mut host, &mut resumed] {
        company.step();
        let next = frame(company);
        let site = &next.sites[0];
        assert_eq!(site.local_seconds, 16. * 3600.);
        assert_eq!(site.weather, earlier.weather);
        assert_eq!(
            site.weather.current_weather,
            before.sites[0].weather.forecast[0]
        );
        assert!((site.property.solar.current_generation_kw - 3.75).abs() < 1e-4);
        assert!(site.energy.residual_kwh().abs() < 1e-6);
    }
    assert_eq!(host.snapshot_for(|_| true), resumed.snapshot_for(|_| true));
}

#[test]
fn purchased_solar_and_storage_follow_the_export_setting_through_refit_and_restore() {
    let mut host = Company::new(vec![Config {
        start: 12 * 3600,
        utc_start: 12 * 3600,
        ..station(1, kwt_server::Layout::FirstStreet)
    }])
    .unwrap();
    host.step();
    let install = |host: &mut Company, tool| {
        let grid = &host.network.sites[&1].site().grid;
        let tile = grid
            .iter_tiles()
            .map(|(p, _)| p)
            .filter(|&(x, y)| {
                transaction::validate_placement(&tool, grid, &host.campaign.game, x, y)
            })
            .min()
            .unwrap_or_else(|| panic!("no legal placement for {tool:?}"));
        play(
            host,
            1,
            Action::Build {
                tool,
                tile,
                kit: Kit::default(),
            },
        );
    };
    let advance = |host: &mut Company| {
        for _ in 0..HZ {
            host.step();
        }
    };
    let export = |host: &mut Company| {
        play(
            host,
            1,
            Action::Strategy {
                control: StrategyControl::SolarExportPolicy,
                decrease: false,
            },
        )
    };
    install(&mut host, BuildTool::SolarCanopy);
    advance(&mut host);
    let site = host.network.sites[&1].site();
    assert!(site.solar.current_generation_kw > 0.);
    assert!(site.meter.energy.curtailed > 0.);
    assert_eq!(site.meter.energy.solar_export, 0.);
    install(&mut host, BuildTool::BatteryStorage);
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    export(&mut host);
    advance(&mut host);
    let site = host.network.sites[&1].site();
    assert_eq!(site.solar_policy, SolarExportPolicy::ExcessOnly);
    let charge = site.battery.stored_kwh();
    assert!(charge > 0.);
    assert_eq!(site.meter.energy.solar_export, 0.);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    install(&mut host, BuildTool::RfBooster);
    export(&mut host);
    advance(&mut host);
    let site = host.network.sites[&1].site();
    assert_eq!(site.solar_policy, SolarExportPolicy::MaxExport);
    assert!((site.battery.stored_kwh() - charge).abs() < 1e-6);
    assert!(site.meter.energy.solar_export > 0.);
    assert!(site.meter.total_export_revenue > 0.);
    assert!(site.meter.energy.residual_kwh().abs() < 1e-6);
    let revenue = site.meter.total_export_revenue;
    let exported = site.meter.energy.solar_export;
    let resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let meter = &resumed.network.sites[&1].site().meter;
    assert_eq!(meter.total_export_revenue, revenue);
    assert_eq!(meter.energy.solar_export, exported);
}

#[test]
fn connected_security_purchases_cannot_spend_money_or_change_an_installation() {
    let mut host = quiet();
    let before = host.checkpoint().unwrap();
    let station = &host.network.sites[&2];
    let charger = station.observations().outlets[0].charger_id;
    let installation = station.site().installation;
    let tile = station
        .site()
        .grid
        .iter_tiles()
        .map(|(tile, _)| tile)
        .find(|&(x, y)| {
            station
                .site()
                .grid
                .can_place_footprint(x, y, StructureSize::TwoByTwo)
                .is_ok()
        })
        .unwrap();
    for action in [
        Action::Upgrade {
            id: UpgradeId::CyberFirewall,
        },
        Action::Upgrade {
            id: UpgradeId::AgenticSoc,
        },
        Action::Build {
            tool: BuildTool::SecuritySystem,
            tile,
            kit: Kit::default(),
        },
        Action::CableProtection {
            outlet: 0,
            enabled: true,
        },
        Action::CableProtection {
            outlet: 0,
            enabled: false,
        },
    ] {
        // A client can submit JSON directly, bypassing the drawer and the inspector.
        let command = GameCommand {
            network_id: host.network.id().clone(),
            site: 2,
            installation,
            charger_id: matches!(action, Action::CableProtection { .. }).then_some(charger),
            action,
        };
        let result = host
            .execute_json(&serde_json::to_string(&command).unwrap())
            .unwrap();
        assert_eq!(result.status, CommandStatus::Rejected);
        assert!(result.reason.unwrap().contains("solo"));
        assert_eq!(host.checkpoint().unwrap(), before);
    }
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::DynamicPricing,
        },
    );
    assert!(
        host.campaign
            .sites
            .get_site(SiteId(1))
            .unwrap()
            .site_upgrades
            .has_dynamic_pricing
    );
}

#[test]
fn stuck_visit_has_one_responder_and_a_free_release_survives_restore() {
    let mut host = Company::new(vec![Config {
        arrivals_until: 1,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..24 * HZ {
        host.step();
    }
    host.apply(&Command::Site {
        site: 1,
        input: Input::Jam { outlet: 0 },
    })
    .unwrap();
    for _ in 0..20 * HZ {
        host.step();
    }
    let station = &host.network.sites[&1];
    assert!(
        station
            .observations()
            .active
            .values()
            .any(|v| v.stage == "stuck")
    );
    let unit = station
        .world()
        .get::<Charger>(station.entity(0).unwrap())
        .unwrap();
    assert!(unit.idle.is_none(), "a trapped driver owes no idle fee");
    let metered_revenue = unit.total_revenue;
    assert!(metered_revenue > 0.);
    let incident = station.incident(0).unwrap();
    let bind = |action| {
        GameCommand::bind(
            host.network.id().clone(),
            1,
            station.site().installation,
            &station.observations().outlets,
            action,
        )
        .unwrap()
    };
    let release = bind(Action::Hero {
        order: Order::Repair {
            outlet: 0,
            incident,
            price: 0.,
        },
    });
    let dispatch = bind(Action::Dispatch {
        outlet: 0,
        incident,
    });
    let guard = bind(Action::Hero {
        order: Order::Guard { outlet: 0 },
    });
    let recall = bind(Action::Hero {
        order: Order::Recall,
    });
    let mut paid = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(paid.execute_game(&guard).status, CommandStatus::Rejected);
    assert_eq!(paid.execute_game(&dispatch).status, CommandStatus::Pending);
    assert_eq!(paid.execute_game(&release).status, CommandStatus::Rejected);
    assert_eq!(paid.execute_game(&guard).status, CommandStatus::Rejected);
    assert_eq!(paid.execute_game(&dispatch).status, CommandStatus::Rejected);
    assert_eq!(paid.network.calendar.orders.len(), 1);

    let cart = host.campaign.sites.owned_sites[&SiteId(1)].parts_cart;
    host.play(&release).unwrap();
    assert!(host.campaign.heroes[&1].moving());
    assert_eq!(host.execute_game(&dispatch).status, CommandStatus::Rejected);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..60 * HZ {
        host.step();
        if host.campaign.heroes[&1].assignment.releasing_connector() {
            break;
        }
    }
    assert!(host.campaign.heroes[&1].assignment.releasing_connector());
    assert_eq!(host.campaign.heroes[&1].assignment.cost, 0.);
    let stop = GameCommand {
        charger_id: None,
        action: Action::Hero { order: Order::Stop },
        ..release.clone()
    };
    assert_eq!(host.execute_game(&stop).status, CommandStatus::Rejected);
    assert!(host.campaign.heroes[&1].assignment.releasing_connector());
    assert_eq!(host.execute_game(&dispatch).status, CommandStatus::Rejected);
    // Only an explicit recall may abandon a job in progress.
    let mut recalled = Company::restore(&host.checkpoint().unwrap()).unwrap();
    recalled.play(&recall).unwrap();
    assert!(
        !recalled.campaign.heroes[&1]
            .assignment
            .releasing_connector()
    );
    assert_eq!(
        recalled.execute_game(&dispatch).status,
        CommandStatus::Pending
    );
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..500 * HZ {
        host.step();
        if host.network.sites[&1].observations().exits == 1 {
            break;
        }
    }
    assert_eq!(host.network.sites[&1].observations().exits, 1);
    assert_eq!(host.network.sites[&1].incident(0), None);
    assert!(!host.network.sites[&1].observations().outlets[0].jammed);
    assert_eq!(
        host.network.sites[&1].observations().outlets[0].revenue,
        metered_revenue
    );
    assert!(host.network.calendar.orders.is_empty());
    assert_eq!(host.campaign.sites.owned_sites[&SiteId(1)].parts_cart, cart);
    assert_eq!(host.execute_game(&release).status, CommandStatus::Rejected);
    assert_eq!(host.execute_game(&dispatch).status, CommandStatus::Rejected);
}

#[test]
fn interrupted_steering_expires_on_the_fourth_tick_even_across_restore() {
    use crate::helpers::footpaths::WALK_SPEED;

    for (run, speed) in [(false, WALK_SPEED), (true, 3.2)] {
        let mut host = quiet();
        let start = host.campaign.heroes[&1].position;
        let stride = Action::Hero {
            order: Order::Stride {
                direction: bevy::math::vec2(8., 0.),
                run,
            },
        };
        // Vary the observation cadence while holding a direction, then
        // lose input after two ticks of the final stride.
        for ticks in [1, 3, 2] {
            play(&mut host, 1, stride.clone());
            for _ in 0..ticks {
                host.step();
            }
            assert!(host.campaign.heroes[&1].moving());
            assert_eq!(host.campaign.heroes[&1].running, run);
        }
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        host.step();
        assert!(host.campaign.heroes[&1].moving());
        host.step();
        let hero = &host.campaign.heroes[&1];
        let stopped = hero.position;
        assert!((stopped.distance(start) - 8. * speed / HZ as f32).abs() < 0.001);
        assert!(!hero.moving());
        assert!(!hero.running);
        for _ in 0..HZ {
            host.step();
        }
        assert_eq!(host.campaign.heroes[&1].position, stopped);
    }
}

#[test]
fn heroes_travel_and_complete_an_authorized_repair_across_restore() {
    let mut host = quiet();
    let begin = host.campaign.heroes[&1].position;
    host.apply(&Command::Site {
        site: 1,
        input: Input::Fault { outlet: 0 },
    })
    .unwrap();
    host.step();
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Cart { outlet: 0 },
        },
    );
    play(
        &mut host,
        2,
        Action::Hero {
            order: Order::Guard { outlet: 0 },
        },
    );
    for _ in 0..60 {
        host.step();
    }
    assert_ne!(host.campaign.heroes[&1].position, begin);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..1500 {
        host.step();
        twin.step();
    }
    assert_eq!(
        host.campaign.heroes[&1].position,
        twin.campaign.heroes[&1].position
    );
    assert_eq!(
        host.campaign.heroes[&2].assignment.activity,
        HeroActivity::Guarding
    );
    assert_eq!(
        host.campaign.sites.owned_sites[&SiteId(1)].parts_cart.stop,
        CartStop::Bay((2, 1))
    );
    let incident = host.network.sites[&1].incident(0).unwrap();
    let station = &twin.network.sites[&1];
    let mut repair = GameCommand::bind(
        twin.network.id().clone(),
        1,
        station.site().installation,
        &station.observations().outlets,
        Action::Hero {
            order: Order::Repair {
                outlet: 0,
                incident,
                price: 200.,
            },
        },
    )
    .unwrap();
    twin.campaign.game.ledger.reset(199.99);
    twin.campaign.game.cash = 199.99;
    let before_order = twin.campaign.heroes[&1].position;
    assert_eq!(twin.play(&repair), Err("not enough cash for parts"));
    assert_eq!(twin.campaign.heroes[&1].position, before_order);
    assert!(!twin.campaign.heroes[&1].moving());
    assert_eq!(accounts::balance(&twin.campaign.game), 19999);
    play(
        &mut twin,
        1,
        Action::Strategy {
            control: StrategyControl::WarrantyTier,
            decrease: false,
        },
    );
    repair.action = Action::Hero {
        order: Order::Repair {
            outlet: 0,
            incident,
            price: 0.,
        },
    };
    twin.play(&repair).unwrap();
    let before = host.campaign.game.cash;
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Repair {
                outlet: 0,
                incident,
                price: before,
            },
        },
    );
    for _ in 0..600 {
        host.step();
        if host.campaign.heroes[&1].assignment.activity == HeroActivity::Repairing {
            break;
        }
    }
    assert_eq!(
        host.campaign.heroes[&1].assignment.activity,
        HeroActivity::Repairing
    );
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let cursor = host.network.event_cursor();
    let mut repaired_at = None;
    for _ in 0..900 {
        host.step();
        resumed.step();
        if repaired_at.is_none() && host.network.sites[&1].incident(0).is_none() {
            repaired_at = Some(host.tick());
            // The repair is visible to subscribers and a checkpoint before
            // any further engine step.
            let data = resumed.checkpoint().unwrap();
            resumed = Company::restore(&data).unwrap();
        }
    }
    let repairs = host.network.events_since(cursor).unwrap();
    assert_eq!(repairs, resumed.network.events_since(cursor).unwrap());
    let cleared: Vec<_> = repairs
        .events
        .iter()
        .filter_map(|e| {
            matches!(e.event, kwt_server::Transition::FaultCleared { .. }).then_some(e.tick)
        })
        .collect();
    assert_eq!(cleared, vec![repaired_at.unwrap()]);
    assert_eq!(host.network.sites[&1].incident(0), None);
    assert!(host.campaign.game.cash < before);
    assert_eq!(resumed.campaign.game.cash, host.campaign.game.cash);
    assert_eq!(
        host.network.accounts.postings,
        resumed.network.accounts.postings
    );
    assert_eq!(
        host.campaign.heroes[&2].assignment.activity,
        HeroActivity::Guarding
    );
}

#[test]
fn unserved_exits_count_once_across_sites_midnight_and_restore() {
    use kwt_server::Layout;
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-05-02T23:58:00Z".parse().unwrap(),
        vec![
            station(1, Layout::FirstStreet),
            Config {
                arrivals_until: 1,
                supervised: true,
                admission_timeout_ticks: Some(1),
                ..Config::accelerated(2, Layout::Express)
            },
        ],
    )
    .unwrap();
    for _ in 0..100 * HZ {
        host.step();
        if host.network.abandoned_visits() > 0 {
            break;
        }
    }
    let report = host.business_report();
    assert_eq!(report.locations[0].abandoned, 0);
    assert_eq!(report.locations[1].abandoned, 1);
    let viewed = host.snapshot_for(|id| id == 1);
    assert_eq!(viewed["sites"].as_array().unwrap().len(), 1);
    let game = &viewed["company"]["game"];
    assert_eq!(game["sessions_failed"], 1);
    assert_eq!(
        game["daily_history"]["current_day"]["sessions_failed_today"],
        1
    );
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    while host.tick() < 121 * HZ {
        host.step();
    }
    let game = host.game();
    assert_eq!(game.sessions_failed, 1);
    assert_eq!(game.sessions_completed, 0);
    assert_eq!(game.daily_history.current_day.sessions_failed_today, 0);
    assert_eq!(game.daily_history.records[0].sessions_failed_today, 1);
}

#[test]
fn new_day_continues_occupied_visit_and_posts_each_sale_once() {
    let mut host = Company::new(vec![Config {
        start: 86372,
        utc_start: 86372,
        arrivals_until: HZ,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..720 {
        host.step();
    }
    let check_cabinet = |host: &mut Company| {
        let state = frame(host);
        let site = &state.sites[0];
        let today: f64 = site
            .property
            .cabinets
            .iter()
            .map(|c| f64::from(c.energy_delivered_kwh_today))
            .sum();
        assert!(
            (today - site.property.meter.energy.vehicle).abs() < 1e-5,
            "tick {} cabinet {today} station {}",
            state.tick,
            site.property.meter.energy.vehicle
        );
        for (unit, outlet) in site.property.cabinets.iter().zip(&site.outlets) {
            assert!((f64::from(unit.total_energy_delivered_kwh) - outlet.wh / 1000.).abs() < 1e-5);
        }
        today
    };
    assert!(check_cabinet(&mut host) > 0.);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for n in 1..=1800 {
        host.step();
        twin.step();
        if matches!(n, 120 | 121 | 1800) {
            let delivered = check_cabinet(&mut host);
            assert_eq!(delivered, check_cabinet(&mut twin));
            if n == 121 {
                assert!(delivered > 0. && delivered < 0.01);
                twin = Company::restore(&twin.checkpoint().unwrap()).unwrap();
            }
        }
    }
    assert_eq!(host.campaign.day, 2);
    assert_eq!(host.campaign.game.daily_history.records.len(), 1);
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert_eq!(
        host.campaign.game.sessions_completed,
        twin.campaign.game.sessions_completed
    );
    assert_eq!(host.campaign.game.cash, twin.campaign.game.cash);
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
    assert_eq!(
        host.network.sites[&1].observations(),
        twin.network.sites[&1].observations()
    );
}

#[test]
fn direct_price_selection_rechecks_the_station_and_sets_one_absolute_rate() {
    use StrategyControl::{CostPlusCeiling, CostPlusFloor, EnergyPrice, PricingMode};
    let mut host = quiet();
    let set = |host: &mut Company, control, step| {
        host.play(&GameCommand {
            network_id: host.network.id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: Action::SetStrategy { control, step },
        })
    };
    assert!(set(&mut host, PricingMode, 2).is_err());
    set(&mut host, EnergyPrice, 19).unwrap();
    assert!(set(&mut host, EnergyPrice, 39).is_err());
    assert_eq!(host.network.sites[&1].site().pricing.flat.price_kwh, 1.05);
    assert_eq!(host.network.sites[&2].site().pricing.flat.price_kwh, 0.45);
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::DynamicPricing,
        },
    );
    set(&mut host, PricingMode, 2).unwrap();
    assert!(set(&mut host, EnergyPrice, 7).is_err());
    set(&mut host, CostPlusFloor, 8).unwrap();
    assert!(set(&mut host, CostPlusCeiling, 0).is_err());
    let lot = host.campaign.sites.get_site(SiteId(1)).unwrap();
    assert_eq!(CostPlusCeiling.slider_step(lot, 0.), 2);
    set(&mut host, CostPlusCeiling, 2).unwrap();
    let lot = host.campaign.sites.get_site(SiteId(1)).unwrap();
    assert_eq!(CostPlusFloor.slider_step(lot, 1.), 8);
    assert!(set(&mut host, CostPlusFloor, 9).is_err());
    let price = &host.network.sites[&1].site().pricing.cost_plus;
    assert_eq!((price.floor, price.ceiling), (0.5, 0.5));
}

#[test]
fn cost_plus_controls_can_meet_but_never_invert_the_price_bounds() {
    use StrategyControl::{CostPlusCeiling, CostPlusFloor, PricingMode};

    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::DynamicPricing,
        },
    );
    let adjust = |host: &mut Company, control, decrease| {
        host.play(&GameCommand {
            network_id: host.network.id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: Action::Strategy { control, decrease },
        })
    };
    for _ in 0..2 {
        adjust(&mut host, PricingMode, false).unwrap();
    }
    for _ in 0..6 {
        adjust(&mut host, CostPlusFloor, false).unwrap();
    }
    for _ in 0..5 {
        adjust(&mut host, CostPlusCeiling, true).unwrap();
    }
    assert!(adjust(&mut host, CostPlusCeiling, true).is_err());
    assert!(adjust(&mut host, CostPlusFloor, false).is_err());
    host.step();
    let site = host.network.sites[&1].site();
    assert_eq!(site.pricing.flat.price_kwh, 0.45);
    assert_eq!(site.pricing.effective_price(0., &site.tariff, 0.), 0.50);
}

#[test]
fn player_commands_cannot_issue_server_or_scenario_operations() {
    let mut host = quiet();
    let arrive = Command::Arrive {
        arrival: kwt_server::Arrival {
            tick: 2 * HZ,
            location: SiteId(1),
            visit: "guest".into(),
            energy_kwh: Some(0.5),
            patience: Some(kwt_server::PatienceLevel::High),
            vehicle: Some(kwt_server::VehicleType::Sedan),
            model: None,
            inlet: None,
            connector: None,
        },
    };
    let charger = host.network.sites[&1].observations().outlets[0].charger_id;
    let fault = Command::Fault {
        fault: kwt_server::ScheduledFault {
            tick: HZ,
            charger,
            fault: kwt_server::FaultType::PaymentError,
        },
    };
    for command in [
        Command::Drain,
        Command::Site {
            site: 1,
            input: Input::Fault { outlet: 0 },
        },
        arrive.clone(),
        fault.clone(),
    ] {
        assert!(
            host.apply_json(&serde_json::to_string(&command).unwrap())
                .is_err()
        );
    }
    for input in [
        Input::Fault { outlet: 0 },
        Input::Jam { outlet: 0 },
        Input::Price { price: 2. },
        Input::ZoneChange { seconds: 1 },
    ] {
        let value = GameCommand {
            network_id: host.network.id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: Action::Operate { input },
        };
        assert!(
            host.apply_json(&serde_json::to_string(&value).unwrap())
                .is_err()
        );
    }
    assert!(!host.network.draining);
    // The trusted host path admits the same driver and fault.
    assert_eq!(host.execute(&arrive).status, CommandStatus::Applied);
    assert_eq!(host.execute(&fault).status, CommandStatus::Applied);
    for _ in 0..3 * HZ {
        host.step();
    }
    assert_eq!(
        host.network.outlet(charger).unwrap().active_fault,
        Some(kwt_server::FaultType::PaymentError)
    );
    assert!(
        host.network.sites[&1]
            .observations()
            .active
            .contains_key("guest")
    );
}

#[test]
fn a_rebuilt_cabinet_has_its_own_heads_and_never_inherits_a_hero_order() {
    use kwt_server::{ConnectorStandard, Transition};
    let mut host = quiet();
    let station = &host.network.sites[&1];
    let outlets = &station.observations().outlets;
    let old = outlets[1].equipment();
    let order = GameCommand::bind(
        host.network.id().clone(),
        1,
        0,
        outlets,
        Action::Hero {
            order: Order::Guard { outlet: 1 },
        },
    )
    .unwrap();
    host.play(&order).unwrap();
    let cursor = host.network.event_cursor();
    let before = host.tick();
    play(
        &mut host,
        1,
        Action::Build {
            tool: BuildTool::Sell,
            tile: old.pad,
            kit: Kit::default(),
        },
    );
    play(
        &mut host,
        1,
        Action::Build {
            tool: BuildTool::ChargerDCFC150,
            tile: old.pad,
            kit: Kit {
                wiring: Wiring::Mixed,
                finish: 2,
                swivel: true,
            },
        },
    );
    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.tick(), before);
    let session = frame(&mut restored);
    let site = &session.sites[0];
    let outlet = &site.outlets[1];
    assert_eq!(outlet.finish, 2);
    assert_eq!(
        outlet.leads,
        [ConnectorStandard::Ccs1, ConnectorStandard::Nacs]
    );
    assert_ne!(outlet.charger_id, old.id);
    assert_ne!(outlet.connector_id(1), Some(old.connectors[1].0));
    let events = restored.network.events_since(cursor).unwrap().events;
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[1].event,
        Transition::ChargerInstalled(outlet.equipment())
    );
    let mut stale = order;
    stale.installation = site.installation;
    assert_eq!(
        restored.execute_game(&stale).status,
        CommandStatus::Rejected
    );
    for _ in 0..600 {
        restored.step();
    }
    assert_eq!(
        restored.campaign.heroes[&1].assignment.activity,
        HeroActivity::Idle
    );
}

#[test]
fn reboot_cannot_clear_a_later_fault_without_a_technician_ticket() {
    use kwt_server::{FaultType, Scenario, ScheduledFault};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    let fault = |tick, fault| ScheduledFault {
        tick,
        charger,
        fault,
    };
    host.configure_scenario(Scenario {
        faults: [
            fault(1, FaultType::CommunicationError),
            fault(120 * HZ, FaultType::FirmwareFault),
        ]
        .into(),
        ..Default::default()
    })
    .unwrap();
    let reboot = |host: &Company| {
        let s = &host.network.sites[&1];
        let outlets = &s.observations().outlets;
        assert_eq!(s.incident(0), None);
        GameCommand::bind(
            host.network.id().clone(),
            1,
            s.site().installation,
            outlets,
            Action::Reboot {
                outlet: 0,
                fault_revision: outlets[0].fault_revision,
            },
        )
        .unwrap()
    };
    let unit = |host: &Company| {
        let s = &host.network.sites[&1];
        s.world()
            .get::<Charger>(s.entity(0).unwrap())
            .unwrap()
            .clone()
    };

    host.step();
    let first = reboot(&host);
    assert_eq!(host.execute_game(&first).status, CommandStatus::Applied);
    // A soft restart keeps the charger down for a game minute.
    assert!(unit(&host).is_restarting());
    let credit = |host: &Company| host.campaign.game.reputation;
    let before = credit(&host);
    // The outcome was drawn with the command. This twin's restart fails.
    let mut failed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    {
        let s = failed.network.sites.get_mut(&1).unwrap();
        let id = s.entity(0).unwrap();
        let mut c = s.world_mut().get_mut::<Charger>(id).unwrap();
        let restart = c.restart.as_mut().unwrap();
        assert!(restart.clears);
        restart.clears = false;
    }
    for _ in 0..60 * HZ {
        failed.step();
    }
    assert!(!unit(&failed).is_restarting() && unit(&failed).current_fault.is_some());
    assert_eq!(credit(&failed), before);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(
        host.execute_game(&first).reason.as_deref(),
        Some("charger unpowered or restarting")
    );
    for _ in 0..60 * HZ {
        host.step();
    }
    assert!(!unit(&host).is_restarting());
    assert_eq!(unit(&host).current_fault, None);
    // Credit comes with the cleared fault, once.
    assert_eq!(credit(&host), before + 1);
    assert_eq!(
        host.execute_game(&first).reason.as_deref(),
        Some("not a remote fault")
    );
    while unit(&host).current_fault.is_none() {
        host.step();
    }
    assert_eq!(
        host.execute_game(&first).reason.as_deref(),
        Some("fault changed")
    );
    // A firmware fault takes the three-minute hard restart.
    let hard = reboot(&host);
    assert_eq!(host.execute_game(&hard).status, CommandStatus::Applied);
    use kwt_engine::charger::RemoteAction;
    assert_eq!(
        unit(&host).restart.map(|r| r.action),
        Some(RemoteAction::HardReboot)
    );
    for _ in 0..180 * HZ {
        host.step();
    }
    assert_eq!(unit(&host).current_fault, None);
    assert!(!unit(&host).is_restarting());
}

#[test]
fn game_and_host_dispatch_use_the_same_calendar_and_charge_one_repair() {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut game = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = game.network.equipment().next().unwrap().id;
    game.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 1,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 300 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: 3 * HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    game.step();
    let incident = game.network.sites[&1].incident(0).unwrap();
    let mut host = Company::restore(&game.checkpoint().unwrap()).unwrap();
    let command = GameCommand::bind(
        game.network.id().clone(),
        1,
        0,
        &game.network.sites[&1].observations().outlets,
        Action::Dispatch {
            outlet: 0,
            incident,
        },
    )
    .unwrap();
    assert_eq!(game.execute_game(&command).status, CommandStatus::Pending);
    assert_eq!(
        host.dispatch_repair(charger, incident, 1).status,
        CommandStatus::Pending
    );
    assert!(game.play(&command).is_err());
    assert_eq!(
        game.network.calendar.orders.values().next().unwrap().status,
        Status::Approved
    );
    for tick in 1..120 * HZ {
        game.step();
        host.step();
        if tick == 10 * HZ {
            host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        }
    }
    assert_eq!(
        game.network.calendar.orders.values().next().unwrap().status,
        Status::Resolved
    );
    let metrics = game.business_report();
    assert_eq!(metrics, host.business_report());
    assert_eq!(game.campaign.game.daily_history.current_day.dispatches, 1);
    assert_eq!(metrics.technician.travel_ticks, 3 * HZ);
    assert_eq!(metrics.repair_cost_cents, 20025);
    for company in [&mut game, &mut host] {
        let restored = Company::restore(&company.checkpoint().unwrap()).unwrap();
        let job = restored.network.calendar.orders.values().next().unwrap();
        assert_eq!(job.charger_id, charger);
        assert_eq!(job.invoice_cents, Some(metrics.repair_cost_cents));
    }
    let ledger = &game.campaign.game.ledger;
    let totals = ledger.daily_totals(ledger.current_date);
    assert_eq!(
        (
            totals.repair_parts,
            totals.repair_labor,
            totals.warranty_recovery
        ),
        (200., 0.25, 0.)
    );
    assert_eq!(
        game.network.accounts.postings,
        host.network.accounts.postings
    );
    let cash = game.network.accounts.cash_cents;
    assert_eq!(metrics, game.business_report());
    assert_eq!(cash, game.network.accounts.cash_cents);
}

#[test]
fn connected_dispatch_approves_one_failed_visit_after_restore() {
    use kwt_engine::{
        lifecycle::ScriptRandom,
        technician::{Expense, TechStatus, TechnicianState},
    };
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    use rand::Rng;

    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    let work = 3 * HZ as u32;
    host.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 1,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 300 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: work,
        }),
        ..Default::default()
    })
    .unwrap();
    host.step();
    for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
        play(&mut host, 1, Action::Upgrade { id });
    }
    let incident = host.network.sites[&1].incident(0).unwrap();
    let job = |host: &Company| {
        let order = host.network.calendar.orders.values().next().unwrap();
        (order.status, order.attempt)
    };
    // Fixed-length visits normally always succeed. Once the first visit
    // starts, let it use the ordinary failure roll with a known low draw.
    for _ in 0..90 * HZ {
        host.step();
        let w = host.network.sites.get_mut(&1).unwrap().world_mut();
        if w.resource::<TechnicianState>().status() == TechStatus::Repairing {
            w.resource_mut::<StationSite>().fixed_repair_ticks = None;
            let rng = &mut w.resource_mut::<ScriptRandom>().0;
            for _ in 0..256 {
                if rng.clone().random::<f32>() < 0.05 {
                    break;
                }
                rng.random::<f32>();
            }
            break;
        }
    }
    for _ in 0..90 * HZ {
        host.step();
        if job(&host).0 == Status::NeedsRetry {
            break;
        }
    }
    assert_eq!(job(&host), (Status::NeedsRetry, 1));
    host.network
        .sites
        .get_mut(&1)
        .unwrap()
        .world_mut()
        .resource_mut::<StationSite>()
        .fixed_repair_ticks = Some(work);
    let first = host.business_report().repair_cost_cents;
    assert!(first >= 20_000);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..10 * HZ {
        host.step();
    }
    assert_eq!(job(&host), (Status::NeedsRetry, 1));
    assert_eq!(host.business_report().repair_cost_cents, first);
    let mut command = GameCommand::bind(
        host.network.id().clone(),
        1,
        0,
        &host.network.sites[&1].observations().outlets,
        Action::Dispatch {
            outlet: 0,
            incident,
        },
    )
    .unwrap();
    assert_eq!(host.execute_game(&command).status, CommandStatus::Rejected);
    let visit = frame(&mut host).sites[0].property.return_visits[0];
    assert_eq!(visit.incident, incident);
    let charger = host.network().equipment().next().unwrap().id;
    assert!(host.return_visits().eq([(charger, visit)]));
    command.action = Action::Retry {
        outlet: 0,
        visit: ReturnVisit {
            revision: visit.revision - 1,
            ..visit
        },
    };
    assert_eq!(host.execute_game(&command).status, CommandStatus::Rejected);
    command.action = Action::Retry { outlet: 0, visit };
    assert_eq!(host.execute_game(&command).status, CommandStatus::Pending);
    assert_eq!(host.execute_game(&command).status, CommandStatus::Rejected);
    for _ in 0..90 * HZ {
        host.step();
        if job(&host).0 == Status::Resolved {
            break;
        }
    }
    assert_eq!(job(&host), (Status::Resolved, 2));
    assert_eq!(host.network.calendar.orders.len(), 1);
    assert_eq!(host.campaign.game.daily_history.current_day.dispatches, 2);
    assert_eq!(host.network.sites[&1].incident(0), None);
    let second = host
        .network
        .calendar
        .orders
        .values()
        .next()
        .unwrap()
        .invoice_cents
        .unwrap();
    assert!(second > 0);
    assert_eq!(second, visit.estimated_cents);
    let bill = &host.network.sites[&1].site().repair_bill;
    assert!(matches!(bill.expenses(), [(Expense::Labour, ..)]));
    assert_eq!(host.business_report().repair_cost_cents, first + second);
}

#[test]
fn each_visit_rounds_its_own_invoice_across_restarts() {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    let interval = 80 * HZ;
    host.configure_scenario(Scenario {
        faults: (0..3)
            .map(|index| ScheduledFault {
                tick: 1 + index * interval,
                charger,
                fault: FaultType::GroundFault,
            })
            .collect(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 4 * interval,
            travel_ticks: 0,
            repair_ticks: HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    let opening = accounts::balance(&host.campaign.game);
    for visit in 1..=3 {
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        play(
            &mut host,
            1,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
        );
        for _ in 1..interval {
            host.step();
        }
        let job = host
            .network
            .calendar
            .orders
            .values()
            .find(|order| order.incident == incident)
            .unwrap();
        assert_eq!(job.status, Status::Resolved);
        // Each second costs $150/3600. Three independent invoices are 12 cents,
        // even though rounding their cumulative labour would give 13 cents.
        assert_eq!(job.invoice_cents, Some(20_004), "visit {visit}");
        let expected = visit * 20_004;
        assert_eq!(host.business_report().repair_cost_cents, expected);
        assert_eq!(accounts::balance(&host.campaign.game), opening - expected);
        assert_eq!(host.network.accounts.cash_cents, opening - expected);
        host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    }
}

#[test]
fn idle_charge_uses_the_completed_visits_rate_once_across_restore() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..3600 {
        host.step();
        if host.network.sites[&1].observations().outlets[0]
            .sale
            .is_some()
        {
            break;
        }
    }
    let read = |c: &Company| {
        let station = &c.network.sites[&1];
        let unit = station
            .world()
            .get::<Charger>(station.entity(0).unwrap())
            .unwrap();
        (
            unit.idle.unwrap(),
            unit.total_revenue,
            unit.total_energy_delivered_kwh,
        )
    };
    let (open, revenue, kwh) = read(&host);
    assert_eq!(open.end, None);
    assert_eq!(open.per_minute, 0.50);
    let cash = accounts::balance(&host.campaign.game);
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::IdleFee,
            decrease: false,
        },
    );
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..600 {
        host.step();
        twin.step();
    }
    let (closed, total, last_kwh) = read(&host);
    let seconds = closed.end.unwrap() - open.start;
    let cents = (seconds * 50. / 60.).round() as i64;
    assert!(cents > 0);
    assert_eq!(accounts::balance(&host.campaign.game), cash + cents);
    assert_eq!(total, revenue + cents as f32 / 100.);
    assert_eq!(
        host.network.sites[&1].observations().outlets[0].revenue,
        total
    );
    let history = frame(&mut host);
    let fees: Vec<_> = history
        .company
        .activity
        .iter()
        .filter_map(|a| {
            if let Fact::IdleFee { fee, .. } = a.event {
                Some(fee)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(fees, vec![cents as f32 / 100.]);
    assert_eq!(kwh, last_kwh);
    assert_eq!(read(&host), read(&twin));
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert_eq!(host.network.sites[&1].observations().outlets[0].receipts, 1);
    let mut rejoin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    rejoin.step();
    assert_eq!(accounts::balance(&rejoin.campaign.game), cash + cents);
}

#[test]
fn utc_midnight_attributes_one_open_charge_across_site_clocks_and_restore() {
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-12-31T23:59:32Z".parse().unwrap(),
        vec![
            Config {
                utc_offset_seconds: Some(-18000),
                arrivals_until: HZ,
                ..Config::accelerated(1, kwt_server::Layout::Express)
            },
            Config {
                utc_offset_seconds: Some(19800),
                ..station(2, kwt_server::Layout::FirstStreet)
            },
        ],
    )
    .unwrap();
    for _ in 0..28 * HZ - 1 {
        host.step();
    }
    assert_eq!(host.campaign.day, 1);
    let ledger = &host.campaign.game.ledger;
    assert_eq!(ledger.current_date.to_string(), "2027-12-31");
    assert_eq!(ledger.date_label(ledger.journal[0].date), "12/31");
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let opening_cash = host.network.accounts.cash_cents;
    host.step();
    resumed.step();
    assert_eq!(host.network.clock().utc_day, 2);
    assert_eq!(host.campaign.day, 2);
    assert_eq!(
        host.campaign.game.ledger.current_date.to_string(),
        "2028-01-01"
    );
    let record = &host.campaign.game.daily_history.records[0];
    assert_eq!((record.year, record.month, record.day), (2027, 12, 31));
    let energy = record.energy;
    assert!(
        energy.open > 0. && (energy.vehicle - energy.open).abs() < 1e-4,
        "{energy:?}"
    );
    assert!((energy.seconds - 56.).abs() < 1e-4);
    let credit = (energy.vehicle * 15.).round() as i64;
    assert!(credit > 0);
    assert_eq!(record.financials.carbon_credits, credit as f32 / 100.);
    for run in [&host, &resumed] {
        assert_eq!(run.network.accounts.cash_cents, opening_cash + credit);
        assert_eq!(accounts::balance(&run.campaign.game), opening_cash + credit);
    }
    assert_eq!(
        energy,
        resumed.campaign.game.daily_history.records[0].energy
    );
    assert!(
        host.network
            .sites
            .values()
            .all(|s| s.closed_periods().is_empty())
    );
    resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..60 * HZ {
        host.step();
        resumed.step();
    }
    let settled = host.campaign.game.daily_history.records[0].energy;
    assert_eq!(
        settled,
        resumed.campaign.game.daily_history.records[0].energy
    );
    assert_eq!(settled.vehicle, energy.vehicle);
    assert!(
        settled.open < 1e-4 && (settled.vehicle - settled.settled).abs() < 1e-4,
        "{settled:?}"
    );
    assert_eq!(resumed.campaign.game.sessions_completed, 1);
    let game = &resumed.campaign.game;
    assert_eq!(
        game.daily_history.records[0].financials.carbon_credits,
        credit as f32 / 100.
    );
    assert_eq!(
        game.ledger
            .daily_totals(game.ledger.current_date)
            .carbon_credits,
        0.
    );
}

#[test]
fn connected_upgrades_recheck_prerequisites_and_post_once_across_restore() {
    let mut host = quiet();
    let mut balance = host.network.accounts.cash_cents;
    let network_id = host.network.id().clone();
    let buy = |id| GameCommand {
        network_id: network_id.clone(),
        site: 1,
        installation: 0,
        charger_id: None,
        action: Action::Upgrade { id },
    };
    let locked = buy(UpgradeId::OemOptimize);
    assert_eq!(host.execute_game(&locked).status, CommandStatus::Rejected);
    assert_eq!(host.network.accounts.cash_cents, balance);
    for offer in SiteUpgrades::upgrade_info() {
        let id = offer.id;
        if !id.available_in_connected_play() {
            continue;
        }
        play(&mut host, 1, Action::Upgrade { id });
        balance -= (offer.cost * 100.) as i64;
        host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        let view = frame(&mut host);
        let owned = |up: &SiteUpgrades| {
            if id == UpgradeId::DemandBoost {
                up.is_demand_boost_active()
            } else {
                up.is_purchased(id)
            }
        };
        assert!(owned(&view.sites[0].property.upgrades), "{id:?}");
        assert!(!owned(&view.sites[1].property.upgrades), "{id:?}");
        assert_eq!(host.network.accounts.cash_cents, balance, "{id:?}");
        let duplicate = buy(id);
        assert_eq!(
            host.execute_game(&duplicate).status,
            CommandStatus::Rejected,
            "{id:?}"
        );
        assert_eq!(host.network.accounts.cash_cents, balance);
    }
}

#[test]
fn rain_marketing_and_blitz_change_arrivals_and_blitz_expires_on_the_correct_tick() {
    use kwt_server::{Layout, TrafficProfile, TrafficSettings};
    let config = Config {
        traffic_profile: TrafficProfile::Custom(TrafficSettings {
            arrivals_per_day: Some(21600.),
            hourly_weights: [1.; 24],
            ..Default::default()
        }),
        random_faults: false,
        ..Config::new(1, Layout::Express)
    };
    let mut base = Company::new(vec![config]).unwrap();
    base.step();
    // The same station and seed produce the same potential customers. Only
    // the weather or the campaign changes which of them decide to visit.
    let opening = base.checkpoint().unwrap();
    let mut rain = Company::restore(&opening).unwrap();
    rain.network
        .sites
        .get_mut(&1)
        .unwrap()
        .world_mut()
        .resource_mut::<StationSite>()
        .weather
        .current_weather = WeatherType::Rainy;
    let mut ads = Company::restore(&opening).unwrap();
    play(
        &mut ads,
        1,
        Action::Upgrade {
            id: UpgradeId::Marketing,
        },
    );
    let mut blitz = Company::restore(&ads.checkpoint().unwrap()).unwrap();
    let boost = || Action::Upgrade {
        id: UpgradeId::DemandBoost,
    };
    play(&mut blitz, 1, boost());
    let mut blitz = Company::restore(&blitz.checkpoint().unwrap()).unwrap();
    let elapsed = 120 * HZ;
    for _ in 0..elapsed {
        for host in [&mut base, &mut rain, &mut ads, &mut blitz] {
            host.step();
        }
    }
    let visits = |host: &Company| host.network.sites[&1].observations().arrivals;
    assert!(visits(&rain) < visits(&base));
    assert!(visits(&ads) > visits(&base));
    assert!(visits(&blitz) > visits(&ads));
    // Exercise the actual countdown without simulating four hours of vehicles.
    let upgrades = &mut blitz
        .campaign
        .sites
        .get_site_mut(SiteId(1))
        .unwrap()
        .site_upgrades;
    for _ in elapsed..4 * 3600 * HZ - 1 {
        tick_demand_boost(upgrades);
    }
    assert_eq!(upgrades.demand_boost_remaining_secs, 1. / HZ as f32);
    let mut blitz = Company::restore(&blitz.checkpoint().unwrap()).unwrap();
    blitz.step();
    let upgrades = &blitz.campaign.sites.owned_sites[&SiteId(1)].site_upgrades;
    assert_eq!(upgrades.demand_multiplier(), 1.1);
    play(&mut blitz, 1, boost());
    blitz.step();
    assert_eq!(
        blitz.network.sites[&1].site().policy.traffic_multiplier,
        2.2
    );
}

#[test]
fn game_traffic_setting_survives_restore_and_changes_only_future_arrivals() {
    use kwt_server::{Layout, TrafficProfile, TrafficSettings};
    let config = Config {
        traffic_profile: TrafficProfile::Custom(TrafficSettings {
            arrivals_per_day: Some(86400.),
            hourly_weights: [1.; 24],
            ..Default::default()
        }),
        ..Config::new(1, Layout::Express)
    };
    let mut host = Company::new(vec![config]).unwrap();
    host.step();
    assert_eq!(host.network.sites[&1].observations().arrivals, 1);
    play(&mut host, 1, Action::Traffic);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(
        host.network.sites[&1].config.traffic_level,
        TrafficLevel::Off
    );
    for _ in 0..2 * HZ {
        host.step();
    }
    assert_eq!(host.network.sites[&1].observations().arrivals, 1);
    for _ in 0..3 {
        play(&mut host, 1, Action::Traffic);
    }
    for _ in 0..HZ {
        host.step();
    }
    assert_eq!(host.network.sites[&1].observations().arrivals, 2);
}

#[test]
fn an_hour_of_ac_delivery_agrees_with_the_company_meter_through_restore() {
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-02-28T23:30:00Z".parse().unwrap(),
        vec![Config {
            arrivals_until: 1,
            utc_offset_seconds: Some(19800),
            traffic_profile: kwt_server::TrafficProfile::Custom(kwt_server::TrafficSettings {
                arrivals_per_day: Some(86400.),
                hourly_weights: [1.; 24],
                ac_kwh: [10.; 2],
                ac_minutes: [60.; 2],
                ..Default::default()
            }),
            ..Config::new(1, kwt_server::Layout::FirstStreet)
        }],
    )
    .unwrap();
    for second in 1..=3720 {
        for _ in 0..HZ {
            host.step();
        }
        if second == 1800 {
            host = Company::restore(&host.checkpoint().unwrap()).unwrap();
            assert_eq!(
                host.campaign.game.ledger.current_date.to_string(),
                "2027-03-01"
            );
        }
        if second % 120 == 0 {
            let wh: f64 = host.network.sites[&1]
                .observations()
                .outlets
                .iter()
                .map(|o| o.wh)
                .sum();
            assert_eq!(wh, host.network.delivered_wh());
            assert_eq!(
                host.campaign.game.total_energy_delivered_kwh,
                (wh / 1000.) as f32
            );
        }
    }
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert!((host.campaign.game.total_energy_delivered_kwh - 10.).abs() < 0.00002);
}

#[test]
fn repair_coverage_is_quoted_at_booking_and_survives_travel_and_restore() {
    // Book Standard and upgrade after parts, add Premium after booking,
    // or cancel Premium before the technician even leaves the shop.
    for (book, change, parts_credit, net_cents) in [
        (Some(false), None, 200., 25),
        (None, Some(true), 0., 20025),
        (Some(true), Some(false), 200., 5),
    ] {
        check_repair_coverage(book, change, parts_credit, net_cents);
    }
}

fn check_repair_coverage(
    book: Option<bool>,
    change: Option<bool>,
    parts_credit: f32,
    net_cents: i64,
) {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    host.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 1,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 300 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: 3 * HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    host.step();
    let incident = host.network.sites[&1].incident(0).unwrap();
    let adjust = |host: &mut Company, decrease| {
        play(
            host,
            1,
            Action::Strategy {
                control: StrategyControl::WarrantyTier,
                decrease,
            },
        );
    };
    if let Some(decrease) = book {
        adjust(&mut host, decrease);
    }
    let opening = accounts::balance(&host.campaign.game);
    play(
        &mut host,
        1,
        Action::Dispatch {
            outlet: 0,
            incident,
        },
    );
    if let Some(decrease) = change {
        adjust(&mut host, decrease);
        host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    }
    for _ in 0..60 * HZ {
        host.step();
        if !host.network.sites[&1]
            .site()
            .repair_bill
            .expenses()
            .is_empty()
        {
            break;
        }
    }
    let bill = &host.network.sites[&1].site().repair_bill;
    assert_eq!(
        bill.expenses(),
        &[(kwt_engine::technician::Expense::Parts, 200., parts_credit)]
    );
    assert_eq!(frame(&mut host).sites[0].property.prepaid_parts, [incident]);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for game in [&mut host, &mut twin] {
        if change.is_none() {
            adjust(game, false);
            adjust(game, false);
        }
        for _ in 0..120 * HZ {
            game.step();
            if game.network.calendar.orders.values().next().unwrap().status == Status::Resolved {
                break;
            }
        }
        let ledger = &game.campaign.game.ledger;
        let totals = ledger.daily_totals(ledger.current_date);
        assert_eq!(
            game.network.calendar.orders.values().next().unwrap().status,
            Status::Resolved
        );
        assert_eq!(
            (
                totals.repair_parts,
                totals.repair_labor,
                totals.warranty_recovery
            ),
            (200., 0.25, (20025 - net_cents) as f32 / 100.)
        );
        assert_eq!(accounts::balance(&game.campaign.game), opening - net_cents);
        assert_eq!(game.business_report().repair_cost_cents, net_cents);
        assert_eq!(
            game.campaign
                .sites
                .get_site(SiteId(1))
                .unwrap()
                .pending_warranty
                > 0.,
            change != Some(false)
        );
        assert!(ledger.is_balanced());
    }
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
}

#[test]
fn company_rejects_foreign_versions_and_skewed_reporting() {
    let mut host = quiet();
    let (mut network, extra) = Network::restore_with(&host.checkpoint().unwrap()).unwrap();
    let mut data = extra.unwrap();
    for version in [
        Company::CHECKPOINT_VERSION - 1,
        Company::CHECKPOINT_VERSION + 1,
    ] {
        let mut foreign = data.clone();
        foreign["version"] = json!(version);
        let saved = network.checkpoint_with(Some(foreign)).unwrap();
        let error = Company::restore(&saved).err().expect("foreign format");
        assert!(error.contains(&format!("expected {}", Company::CHECKPOINT_VERSION)));
    }
    let mut missing = data.clone();
    assert!(
        missing
            .as_object_mut()
            .unwrap()
            .remove("fire_responses")
            .is_some()
    );
    assert!(Company::restore(&network.checkpoint_with(Some(missing)).unwrap()).is_err());
    let mut skewed = data.clone();
    skewed["day"] = json!(9);
    assert!(Company::restore(&network.checkpoint_with(Some(skewed)).unwrap()).is_err());
    let mut skewed = data.clone();
    skewed["reporting"]["1"]["carry"] = json!({"visit": [[99, 1.0]]});
    assert!(Company::restore(&network.checkpoint_with(Some(skewed)).unwrap()).is_err());

    data.as_object_mut().unwrap().remove("reporting");
    assert!(Company::restore(&network.checkpoint_with(Some(data.clone())).unwrap()).is_err());
    data["version"] = json!(1);
    let error = Company::restore(&network.checkpoint_with(Some(data)).unwrap())
        .err()
        .unwrap();
    assert!(error.contains("incompatible company checkpoint version 1"));
    assert_eq!(
        Company::restore(&host.checkpoint().unwrap())
            .unwrap()
            .clock(),
        host.clock()
    );
}

fn alert_sequence(host: &mut Company, site: u32, fact: Fact) -> u64 {
    host.record(Some(site), fact);
    frame(host).company.activity.last().unwrap().sequence
}

#[test]
fn a_power_shortcut_is_bound_to_the_original_site_occurrence_and_unlock() {
    let mut host = quiet();
    let event = GridEventType::RecordDemand;
    let original = alert_sequence(
        &mut host,
        1,
        Fact::Grid {
            event,
            active: true,
        },
    );
    let answer = |game: &mut Company, site, sequence| {
        game.play(&GameCommand {
            network_id: game.network.id().clone(),
            charger_id: None,
            site,
            installation: 0,
            action: Action::PowerOffer { sequence },
        })
    };
    assert!(answer(&mut host, 1, original).is_err());
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    assert!(answer(&mut host, 1, original).is_err(), "no longer active");
    host.campaign
        .sites
        .get_site_mut(SiteId(1))
        .unwrap()
        .grid_events
        .active_event = Some(event);
    let next = alert_sequence(
        &mut host,
        1,
        Fact::Grid {
            event,
            active: true,
        },
    );
    assert!(
        answer(&mut host, 1, original).is_err(),
        "same event, different occurrence"
    );
    assert!(answer(&mut host, 2, next).is_err());
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    answer(&mut resumed, 1, next).unwrap();
    let source = resumed.network.sites[&1].site();
    assert_eq!(source.solar_policy, SolarExportPolicy::MaxExport);
    assert_eq!(source.battery.mode, BessMode::GridExport);
    play(
        &mut resumed,
        1,
        Action::Strategy {
            control: StrategyControl::BessMode,
            decrease: false,
        },
    );
    assert!(
        answer(&mut resumed, 1, next).is_err(),
        "an accepted shortcut cannot be replayed"
    );
    assert_ne!(
        resumed.network.sites[&1].site().battery.mode,
        BessMode::GridExport
    );
}

#[test]
fn the_power_drawer_and_late_join_report_measured_output_demand_and_radio() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..3000 {
        host.step();
        if host.network.sites[&1].observations().outlets[0].kw > 10. {
            break;
        }
    }
    let rated = host.network.sites[&1].observations().outlets[0].kw;
    assert!(rated > 10.);
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    let sequence = alert_sequence(
        &mut host,
        1,
        Fact::Demand {
            cost: 700.,
            peak: 140.,
        },
    );
    play(&mut host, 1, Action::PowerOffer { sequence });
    for _ in 0..4 {
        host.step();
    }
    let low = host.network.sites[&1].observations().outlets[0].kw;
    assert!(low > 0. && low < rated, "{low} vs {rated}");
    let saved = host.checkpoint().unwrap();
    let mut control = Company::restore(&saved).unwrap();
    let lot = host.campaign.sites.get_site_mut(SiteId(1)).unwrap();
    lot.challenge_level = 3;
    lot.grid_events.active_event = Some(GridEventType::Brownout);
    lot.grid_events.event_end_time = 86_400.;
    for _ in 0..HZ {
        host.step();
        control.step();
    }
    let source = host.network.sites[&1].site().clone();
    let standard = control.network.sites[&1].site();
    assert_eq!(source.policy.capacity_reduction, 0.4);
    assert!(source.meter.total_energy_cost > standard.meter.total_energy_cost);
    assert!(source.event_surcharge > 0.);
    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let frame = frame(&mut restored).clone();
    let p = &frame.sites[0].property;
    assert_eq!(p.grid_events.active_event, Some(GridEventType::Brownout));
    assert!(p.grid_events.event_import_surcharge_today > 0.);
    assert_eq!(p.radio.coverage(), source.radio.coverage());
    assert!(p.radio.coverage().total > 0);
    assert_eq!(p.connector_demand.arrivals.iter().sum::<u32>(), 1);
    assert!(p.power_history.readings().len() > 1);
    assert_eq!(
        p.power_history.readings().back().unwrap().1,
        source.meter.current_avg_kw
    );
}

#[test]
fn ads_require_delivered_power_and_post_once_per_sale_across_restore() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    host.step();
    let entity = host.network.sites[&1].entity(0).unwrap();
    host.network
        .sites
        .get_mut(&1)
        .unwrap()
        .world_mut()
        .get_mut::<Charger>(entity)
        .unwrap()
        .video_ad_enabled = true;
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::VideoAdPrice,
            decrease: false,
        },
    );
    let unit = |game: &Company| {
        let s = &game.network.sites[&1];
        let c = s.world().get::<Charger>(s.entity(0).unwrap()).unwrap();
        (c.total_ad_revenue, c.pending_ad_revenue)
    };
    for _ in 0..3600 {
        host.step();
        if unit(&host).0 > 0.005 {
            break;
        }
    }
    let pending = unit(&host);
    assert!(pending.0 > 0.005 && pending.0 == pending.1);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..3000 {
        host.step();
        twin.step();
        if host.campaign.game.sessions_completed > 0 {
            break;
        }
    }
    let ledger = &twin.campaign.game.ledger;
    let ad = ledger.daily_totals(ledger.current_date).ad_revenue;
    let (earned, open) = unit(&twin);
    assert_eq!(open, 0.);
    assert!((earned - ad).abs() <= 0.005 && ad > 0.);
    assert_eq!(unit(&host), unit(&twin));
    for _ in 0..100 {
        twin.step();
    }
    assert_eq!(unit(&twin), (earned, 0.));
    assert_eq!(twin.campaign.game.daily_history.current_day.sessions, 1);
}

#[test]
fn a_transformer_fire_trips_only_its_site_and_requires_replacement_across_restore() {
    let mut host = quiet();
    let station = host.network.sites.get_mut(&1).unwrap();
    let entity = station.site().grid.transformers[0].entity.unwrap();
    let mut bank = station.world_mut().get_mut::<Transformer>(entity).unwrap();
    let tile = bank.grid_pos;
    // Enter the final second above the ignition threshold. The normal
    // thermal system continues to update the temperature every interval.
    bank.current_temp_c = 100.;
    bank.overload_seconds = Transformer::FIRE_IGNITION_OVERLOAD_SECONDS - 0.99;
    let before = host.network.accounts.cash_cents;
    let reputation = host.campaign.game.reputation;
    for _ in 0..HZ - 1 {
        host.step();
    }
    assert_eq!(host.network.accounts.cash_cents, before);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    host.step();
    let bill = before - 500_000;
    let view = frame(&mut host);
    assert!(view.sites[0].property.transformers[0].on_fire);
    let notices = |view: &Snapshot| {
        view.company.activity.iter()
        .filter(|a| a.site == Some(1)
            && matches!(&a.event, Fact::Overload { active: false, failed } if failed == &[tile]))
        .count()
    };
    assert_eq!(notices(&view), 1);
    let mut incomplete = host.snapshot_for(|_| true);
    let fire = incomplete["company"]["activity"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter_map(|notice| notice.pointer_mut("/event/Overload"))
        .find(|event| event["failed"] == json!([tile]))
        .unwrap();
    fire.as_object_mut().unwrap().remove("failed");
    assert!(serde_json::from_value::<Snapshot>(incomplete).is_err());
    let other: Snapshot = serde_json::from_value(host.snapshot_for(|id| id == 2)).unwrap();
    assert_eq!(notices(&other), 0);
    assert!(host.network.sites[&1].site().grid.transformer_outage());
    assert!(!host.network.sites[&2].site().grid.transformer_outage());
    assert_eq!(host.network.accounts.cash_cents, bill);
    assert_eq!(host.campaign.game.reputation, reputation - 10);
    let build = |tool| Action::Build {
        tool,
        tile,
        kit: Kit::default(),
    };
    let sell = GameCommand {
        network_id: host.network.id().clone(),
        site: 1,
        installation: 0,
        charger_id: None,
        action: build(BuildTool::Sell),
    };
    assert_eq!(host.execute_game(&sell).status, CommandStatus::Rejected);
    for _ in 0..5 * HZ {
        host.step();
    }
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..5 * HZ - 1 {
        host.step();
    }
    assert!(frame(&mut host).sites[0].property.transformers[0].on_fire);
    host.step();
    let view = frame(&mut host);
    let damage = &view.sites[0].property.transformers[0];
    assert!(damage.destroyed && !damage.on_fire);
    assert_eq!(notices(&view), 1);
    assert_eq!(host.campaign.game.reputation, reputation - 10);
    assert_eq!(host.network.accounts.cash_cents, bill);
    host.play(&sell).unwrap();
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(host.network.accounts.cash_cents, bill, "no scrap refund");
    assert!(host.network.sites[&1].site().grid.transformer_outage());
    play(&mut host, 1, build(BuildTool::Transformer500kVA));
    assert!(!host.network.sites[&1].site().grid.transformer_outage());
    assert_eq!(host.network.accounts.cash_cents, bill - 5_000_000);
    assert_eq!(host.execute_game(&sell).status, CommandStatus::Rejected);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    host.step();
    let view = frame(&mut host);
    assert!(!view.sites[0].property.transformers[0].destroyed);
    assert_eq!(host.network.accounts.cash_cents, bill - 5_000_000);
}

#[test]
fn thermal_alerts_follow_real_banks_and_expire_on_cooling_across_restore() {
    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    fn set_temperature(game: &mut Company, temp: f32) {
        let station = game.network.sites.get_mut(&1).unwrap();
        let bank = station.site().grid.transformers[0].entity.unwrap();
        station
            .world_mut()
            .get_mut::<Transformer>(bank)
            .unwrap()
            .current_temp_c = temp;
        game.record_demand();
    }
    fn warnings(game: &mut Company) -> Vec<u64> {
        let client = frame(game);
        client
            .company
            .activity
            .iter()
            .filter_map(|a| {
                matches!(a.event, Fact::Overload { active: true, .. }).then_some(a.sequence)
            })
            .collect()
    }
    set_temperature(&mut host, 91.);
    set_temperature(&mut host, 92.);
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    set_temperature(&mut resumed, 93.);
    let events = warnings(&mut resumed);
    assert_eq!(events.len(), 1);
    let first = events[0];
    set_temperature(&mut resumed, 79.);
    set_temperature(&mut resumed, 90.);
    let events = warnings(&mut resumed);
    assert_eq!(events.len(), 2);
    let command = GameCommand {
        network_id: resumed.network.id().clone(),
        charger_id: None,
        site: 1,
        installation: 0,
        action: Action::PowerOffer { sequence: first },
    };
    assert!(resumed.play(&command).is_err());
    play(
        &mut resumed,
        1,
        Action::PowerOffer {
            sequence: events[1],
        },
    );
    assert_eq!(
        resumed.network.sites[&1].site().policy.power_density,
        PowerOffer::OVERLOAD
    );
    assert_eq!(resumed.network.sites[&2].site().policy.power_density, 1.);
}

#[test]
fn technician_rate_locks_at_booking_before_coverage_including_automatic_dispatch() {
    use kwt_engine::technician::Expense;
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    for (prior, watched, automatic, expected) in [
        (false, false, true, 0.25),
        (false, true, false, 0.375),
        (true, true, true, 0.50),
    ] {
        let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
        let charger = host.network.equipment().next().unwrap().id;
        host.configure_scenario(Scenario {
            faults: [ScheduledFault {
                tick: 1,
                charger,
                fault: FaultType::GroundFault,
            }]
            .into(),
            technician: Some(TechnicianPlan {
                available_from: 1,
                available_until: 300 * HZ,
                travel_ticks: 3 * HZ,
                repair_ticks: 3 * HZ as u32,
            }),
            ..Default::default()
        })
        .unwrap();
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        let entity = host.network.sites[&1].entity(0).unwrap();
        let hero = host.campaign.heroes.get_mut(&1).unwrap();
        if prior {
            hero.serviced.insert(charger.serial);
        }
        if watched {
            hero.assignment.assign(SiteId(1), entity);
        }
        if automatic {
            for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
                play(&mut host, 1, Action::Upgrade { id });
            }
            assert!(host.network.sites[&1].observations().outlets[0].fault_reported);
            host.automatic_service();
            host.automatic_service();
        } else {
            play(
                &mut host,
                1,
                Action::Dispatch {
                    outlet: 0,
                    incident,
                },
            );
        }
        assert_eq!(host.network.calendar.orders.len(), 1);
        host.campaign.heroes.get_mut(&1).unwrap().assignment.clear();
        let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
        for _ in 0..120 * HZ {
            resumed.step();
            if resumed
                .network
                .calendar
                .orders
                .values()
                .next()
                .unwrap()
                .status
                == Status::Resolved
            {
                break;
            }
        }
        let job = resumed.network.calendar.orders.values().next().unwrap();
        assert_eq!((job.status, job.attempt), (Status::Resolved, 1));
        let bill = resumed.network.sites[&1].site().repair_bill.expenses();
        assert_eq!(
            bill.iter()
                .find(|(kind, ..)| *kind == Expense::Parts)
                .unwrap()
                .1,
            200.
        );
        let paid = bill
            .iter()
            .find(|(kind, ..)| *kind == Expense::Labour)
            .unwrap()
            .1;
        assert!((paid - expected).abs() < 0.0001, "{paid} vs {expected}");
        assert_eq!(
            resumed.campaign.game.daily_history.current_day.dispatches,
            1
        );
        assert!(resumed.campaign.game.ledger.is_balanced());
    }
}

/// A host commits a whole purchase in one command. Pending scene work belongs
/// only to a solo save. An invalid kit must never cost a cabinet or a payment.
#[test]
fn an_uncommitted_kit_cannot_partially_sell_a_cabinet_or_survive_restore() {
    use crate::systems::garage::Purchase;

    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Guard { outlet: 1 },
        },
    );
    let station = &host.network.sites[&1];
    let sale = GameCommand::bind(
        host.network.id().clone(),
        1,
        station.site().installation,
        &station.observations().outlets,
        Action::Build {
            tool: BuildTool::Sell,
            tile: station.site().pads[1],
            kit: Kit::default(),
        },
    )
    .unwrap();
    host.campaign
        .sites
        .get_site_mut(SiteId(1))
        .unwrap()
        .pending_charger_kits
        .push(Purchase {
            pad: (-1, -1),
            model: ChargerPadType::L2,
            kit: Kit::default(),
        });
    let invalid = host.checkpoint().unwrap();
    let before = host.snapshot_for(|_| true);
    let cursor = host.network.event_cursor();
    let equipment = host.network.equipment().collect::<Vec<_>>();
    assert_eq!(host.execute_game(&sale).status, CommandStatus::Rejected);
    assert_eq!(host.network.event_cursor(), cursor);
    assert_eq!(host.network.equipment().collect::<Vec<_>>(), equipment);
    assert!(
        host.snapshot_for(|_| true) == before,
        "failed sale changed the company"
    );
    assert!(Company::restore(&invalid).is_err());
}

#[test]
fn a_rejected_refit_keeps_the_meter_ledger_and_active_visit() {
    let mut host = Company::new(vec![Config::accelerated(1, kwt_server::Layout::Express)]).unwrap();
    for _ in 0..720 {
        host.step();
    }
    let station = &host.network.sites[&1];
    let outlet = station
        .observations()
        .outlets
        .iter()
        .find(|o| o.charging && o.wh > 0.)
        .unwrap();
    let pad = outlet.pad;
    let session = outlet.contact.as_ref().unwrap().session;
    let before = host.snapshot_for(|_| true);
    for (tile, finish) in [((-1, -1), 0), (pad, 3), (pad, 0)] {
        let station = &host.network.sites[&1];
        let command = GameCommand::bind(
            host.network.id().clone(),
            1,
            station.site().installation,
            &station.observations().outlets,
            Action::Build {
                tool: BuildTool::Sell,
                tile,
                kit: Kit {
                    finish,
                    ..Kit::default()
                },
            },
        )
        .unwrap();
        assert_eq!(host.execute_game(&command).status, CommandStatus::Rejected);
        assert!(
            host.snapshot_for(|_| true) == before,
            "a rejected refit changed the live station"
        );
    }
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..HZ {
        host.step();
        twin.step();
    }
    let outlet = twin.network.sites[&1]
        .observations()
        .outlets
        .iter()
        .find(|o| o.pad == pad)
        .unwrap();
    assert_eq!(outlet.contact.as_ref().unwrap().session, session);
    assert_eq!(host.business_report(), twin.business_report());
}

#[test]
fn contract_retainer_and_missed_visit_are_separate_from_charging_across_day_close() {
    use kwt_engine::{driver::VehicleType, fleet::FleetTimeWindow};

    let mut terms = serde_json::from_str::<kwt_server::FleetContractDef>(include_str!(
        "../../../../assets/data/fleets/grabfood_saigon.fleet.json"
    ))
    .unwrap();
    terms.id = "acme".into();
    terms.site_archetype = "GasStation".into();
    terms.vehicle_types = vec![VehicleType::Sedan];
    terms.vehicles_per_day = 1;
    terms.time_windows = vec![FleetTimeWindow {
        start_hour: 23,
        end_hour: 24,
        vehicle_count: 1,
    }];
    terms.daily_payment = 10.;
    terms.contracted_price_per_kwh = 0.25;
    terms.penalty_per_miss = 40.;
    terms.termination_fine = 500.;
    terms.company_name = "Acme".into();

    for (missed, terminates, retainer, penalty, expected_cash) in [
        (false, false, 10., 0., 100_001_042),
        (true, false, 10., 40., 99_997_000),
        (true, true, 0., 540., 99_946_000),
    ] {
        terms.max_breaches_before_termination = if terminates { 1 } else { 2 };
        let contract = Command::Contract {
            definition: Box::new(terms.clone()),
            kwh: 1.,
        };
        let mut host = Company::new(vec![Config {
            utc_start: 86_300,
            supervised: missed,
            admission_timeout_ticks: missed.then_some(1),
            ..station(1, kwt_server::Layout::Express)
        }])
        .unwrap();
        host.apply(&contract).unwrap();
        for tick in 1..=101 * HZ {
            host.step();
            if tick == 25 * HZ || tick == 100 * HZ {
                host = Company::restore(&host.checkpoint().unwrap()).unwrap();
                assert!(host.apply(&contract).is_err());
            }
        }
        let snapshot = frame(&mut host);
        let game = &snapshot.company.game;
        let [day] = game.daily_history.records.as_slice() else {
            panic!("expected one closed reporting day")
        };
        let ended: Vec<_> = snapshot
            .company
            .activity
            .iter()
            .filter_map(|a| {
                if let Fact::ContractEnded {
                    ref company,
                    breaches,
                    fine,
                } = a.event
                {
                    Some((company.as_str(), breaches, fine))
                } else {
                    None
                }
            })
            .collect();
        if terminates {
            assert_eq!(ended, [("Acme", 1, 500.)]);
        } else {
            assert!(ended.is_empty());
        }
        assert_eq!(day.financials.fleet_contract_revenue, retainer);
        let idle: f32 = snapshot
            .company
            .activity
            .iter()
            .filter_map(|a| {
                if let Fact::IdleFee { fee, .. } = a.event {
                    Some(fee)
                } else {
                    None
                }
            })
            .sum();
        assert_eq!(idle, if missed { 0. } else { 0.02 });
        let sale = if missed { 0. } else { 0.25 };
        assert_eq!(day.financials.charging_revenue, sale + idle);
        assert_eq!(
            day.financials.carbon_credits,
            if missed { 0. } else { 0.15 }
        );
        assert_eq!(day.financials.fleet_penalty, penalty);
        let today = game.ledger.daily_totals(game.ledger.current_date);
        assert_eq!(today.fleet_contract_revenue, 0.);
        assert_eq!(today.fleet_penalty, 0.);
        assert!(game.ledger.is_balanced());
        assert_eq!(snapshot.cash_cents, expected_cash);
    }
}

/// A software fault needs no parts and no incident. The hero walks over,
/// power-cycles the cabinet and the fault clears for free.
#[test]
fn a_hero_restarts_a_software_fault_for_free() {
    let mut host = quiet();
    let station = host.network.sites.get_mut(&1).unwrap();
    let unit = station.entity(0).unwrap();
    station
        .world_mut()
        .get_mut::<Charger>(unit)
        .unwrap()
        .inject_fault(kwt_engine::charger::FaultType::FirmwareFault, 1.);
    host.step();
    assert_eq!(host.network.sites[&1].incident(0), None);
    let cash = host.campaign.game.cash;
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Restart { outlet: 0 },
        },
    );
    let mut restarted = false;
    for _ in 0..60 * HZ {
        host.step();
        restarted |= host.campaign.heroes[&1].assignment.restarting();
        let c = host.network.sites[&1].world().get::<Charger>(unit).unwrap();
        if c.current_fault.is_none() {
            break;
        }
    }
    assert!(restarted);
    let c = host.network.sites[&1].world().get::<Charger>(unit).unwrap();
    assert_eq!(c.current_fault, None);
    assert_eq!(host.campaign.game.cash, cash);
    assert_eq!(
        host.campaign.heroes[&1].assignment.activity,
        HeroActivity::Guarding
    );
    // Nothing is left to restart.
    let station = &host.network.sites[&1];
    let order = GameCommand::bind(
        host.network.id().clone(),
        1,
        station.site().installation,
        &station.observations().outlets,
        Action::Hero {
            order: Order::Restart { outlet: 0 },
        },
    )
    .unwrap();
    assert_eq!(host.play(&order), Err("no software fault"));
}

mod host_repairs {
    use super::*;
    use kwt_engine::{
        headless::StationRepairs,
        lifecycle::ScriptRandom,
        technician::{TechStatus, TechnicianState},
    };
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    use rand::Rng;

    const WORK: u32 = 3 * HZ as u32;

    fn faulted() -> (Company, ChargerId, u64) {
        let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
        let charger = host.network.equipment().next().unwrap().id;
        host.configure_scenario(Scenario {
            faults: [ScheduledFault {
                tick: 1,
                charger,
                fault: FaultType::GroundFault,
            }]
            .into(),
            technician: Some(TechnicianPlan {
                available_from: 1,
                available_until: 600 * HZ,
                travel_ticks: 3 * HZ,
                repair_ticks: WORK,
            }),
            ..Default::default()
        })
        .unwrap();
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        (host, charger, incident)
    }

    fn job(host: &Company) -> (Status, u32, u64) {
        let order = host.network.calendar.orders.values().next().unwrap();
        (order.status, order.attempt, order.earliest)
    }

    fn refused(outcome: CommandOutcome, reason: RepairRefusal) {
        assert_eq!(outcome.status, CommandStatus::Rejected);
        assert_eq!(outcome.reason.as_deref(), Some(reason.as_str()));
    }

    #[test]
    fn a_host_books_the_technician_in_a_window() {
        let (mut host, charger, incident) = faulted();
        let now = host.network.tick;
        let window = Some((now + 60 * HZ, now + 120 * HZ));
        refused(
            host.schedule_repair(charger, incident + 1, 1, window),
            RepairRefusal::UnknownIncident,
        );
        let mut other = charger;
        other.serial += 1000;
        refused(
            host.schedule_repair(other, incident, 1, window),
            RepairRefusal::UnknownCharger,
        );
        for bad in [(now + 2, now + 1), (0, now - 1)] {
            refused(
                host.schedule_repair(charger, incident, 1, Some(bad)),
                RepairRefusal::InvalidWindow,
            );
        }
        // The trip takes three seconds, and the shift ends after 600.
        for late in [(now, now + HZ), (now + 598 * HZ, now + 700 * HZ)] {
            refused(
                host.schedule_repair(charger, incident, 1, Some(late)),
                RepairRefusal::TechnicianUnavailable,
            );
        }
        // A refused window files no order.
        assert!(host.network.calendar.orders.is_empty());
        refused(
            host.approve_return_visit(
                charger,
                ReturnVisit {
                    incident,
                    revision: 0,
                    estimated_cents: 0,
                },
                None,
            ),
            RepairRefusal::NotAwaitingApproval,
        );
        let booked = host.schedule_repair(charger, incident, 1, window);
        assert_eq!(booked.status, CommandStatus::Pending);
        refused(
            host.schedule_repair(charger, incident, 1, window),
            RepairRefusal::AlreadyScheduled,
        );
        refused(
            host.dispatch_repair(charger, incident, 1),
            RepairRefusal::AlreadyScheduled,
        );
        assert_eq!(job(&host), (Status::Approved, 0, now + 60 * HZ));
        // The technician sets out to arrive as the window opens.
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        for _ in 0..56 * HZ {
            host.step();
        }
        assert_eq!(job(&host).0, Status::Approved);
        for _ in 0..120 * HZ {
            host.step();
            if job(&host).0 == Status::Resolved {
                break;
            }
        }
        assert_eq!(job(&host).0, Status::Resolved);
        assert_eq!(host.network.sites[&1].incident(0), None);
        refused(
            host.schedule_repair(charger, incident, 1, None),
            RepairRefusal::UnknownIncident,
        );
    }

    #[test]
    fn a_player_can_rebook_a_missed_host_window_without_losing_priority() {
        let (mut host, charger, incident) = faulted();
        let now = host.network.tick;
        let booked = host.schedule_repair(charger, incident, 200, Some((now + 1, now + 9 * HZ)));
        assert_eq!(booked.status, CommandStatus::Pending);
        // An earlier job overran and used up the window.
        for order in host.network.calendar.orders.values_mut() {
            order.latest = now + HZ;
        }
        host.step();
        assert_eq!(job(&host).0, Status::Reschedule);
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        play(
            &mut host,
            1,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
        );
        assert_eq!(host.network.calendar.orders.len(), 1);
        let order = host.network.calendar.orders.values().next().unwrap();
        assert_eq!(
            (order.status, order.priority, order.attempt),
            (Status::Approved, 200, 0)
        );
        for _ in 0..120 * HZ {
            host.step();
            if job(&host).0 == Status::Resolved {
                break;
            }
        }
        assert_eq!(job(&host).0, Status::Resolved);
        assert_eq!(job(&host).1, 1);
        assert_eq!(host.network.sites[&1].incident(0), None);
    }

    #[test]
    fn a_host_approves_one_return_visit_after_a_failed_repair() {
        let (mut host, charger, incident) = faulted();
        for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
            play(&mut host, 1, Action::Upgrade { id });
        }
        assert_eq!(
            host.dispatch_repair(charger, incident, 200).status,
            CommandStatus::Pending
        );
        // Let the first visit use the ordinary failure roll with a known low draw.
        for _ in 0..90 * HZ {
            host.step();
            let w = host.network.sites.get_mut(&1).unwrap().world_mut();
            if w.resource::<TechnicianState>().status() == TechStatus::Repairing {
                w.resource_mut::<StationSite>().fixed_repair_ticks = None;
                let rng = &mut w.resource_mut::<ScriptRandom>().0;
                for _ in 0..256 {
                    if rng.clone().random::<f32>() < 0.05 {
                        break;
                    }
                    rng.random::<f32>();
                }
                break;
            }
        }
        for _ in 0..90 * HZ {
            host.step();
            if job(&host).0 == Status::NeedsRetry {
                break;
            }
        }
        assert_eq!(job(&host).0, Status::NeedsRetry);
        host.network
            .sites
            .get_mut(&1)
            .unwrap()
            .world_mut()
            .resource_mut::<StationSite>()
            .fixed_repair_ticks = Some(WORK);
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        let visit = frame(&mut host).sites[0].property.return_visits[0];
        // Booking again needs the approval, as for the player.
        refused(
            host.schedule_repair(charger, incident, 1, None),
            RepairRefusal::NeedsApproval,
        );
        refused(
            host.approve_return_visit(
                charger,
                ReturnVisit {
                    revision: visit.revision - 1,
                    ..visit
                },
                None,
            ),
            RepairRefusal::VisitChanged,
        );
        refused(
            host.approve_return_visit(
                charger,
                ReturnVisit {
                    estimated_cents: visit.estimated_cents + 1,
                    ..visit
                },
                None,
            ),
            RepairRefusal::VisitChanged,
        );
        refused(
            host.approve_return_visit(
                charger,
                ReturnVisit {
                    incident: incident + 1,
                    ..visit
                },
                None,
            ),
            RepairRefusal::UnknownIncident,
        );
        let now = host.network.tick;
        refused(
            host.approve_return_visit(charger, visit, Some((now + 2, now + 1))),
            RepairRefusal::InvalidWindow,
        );
        let window = Some((now + 10 * HZ, now + 60 * HZ));
        let approved = host.approve_return_visit(charger, visit, window);
        assert_eq!(approved.status, CommandStatus::Pending, "{approved:?}");
        refused(
            host.approve_return_visit(charger, visit, None),
            RepairRefusal::NotAwaitingApproval,
        );
        assert_eq!(job(&host), (Status::Approved, 1, now + 10 * HZ));
        for _ in 0..90 * HZ {
            host.step();
            if job(&host).0 == Status::Resolved {
                break;
            }
        }
        assert_eq!(job(&host).0, Status::Resolved);
        assert_eq!(job(&host).1, 2);
        let order = host.network.calendar.orders.values().next().unwrap();
        assert_eq!(order.priority, 200);
        assert_eq!(order.invoice_cents, Some(visit.estimated_cents));
    }

    fn cancel(host: &mut Company) {
        let order = host.network.calendar.orders.values().next().unwrap();
        let command = Command::Dispatch {
            id: order.id.clone(),
            revision: order.revision,
            window: None,
        };
        host.apply(&command).unwrap();
        assert_eq!(job(host).0, Status::Cancelled);
    }

    fn finish(host: &mut Company, ticks: u64, status: Status) {
        for _ in 0..ticks {
            host.step();
            if job(host).0 == status {
                return;
            }
        }
        panic!("expected {status:?}, found {:?}", job(host));
    }

    #[test]
    fn a_cancelled_booking_waits_for_a_player_or_the_host_to_book_again() {
        let (mut host, charger, incident) = faulted();
        for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
            play(&mut host, 1, Action::Upgrade { id });
        }
        assert_eq!(
            host.dispatch_repair(charger, incident, 200).status,
            CommandStatus::Pending
        );
        cancel(&mut host);
        // O&M automation leaves a cancelled job alone.
        for _ in 0..20 * HZ {
            host.step();
        }
        assert_eq!(job(&host).0, Status::Cancelled);
        let mut player = Company::restore(&host.checkpoint().unwrap()).unwrap();
        play(
            &mut player,
            1,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
        );
        let booked = host.schedule_repair(charger, incident, 1, None);
        assert_eq!(booked.status, CommandStatus::Pending);
        for host in [&mut host, &mut player] {
            finish(host, 120 * HZ, Status::Resolved);
            let orders = &host.network.calendar.orders;
            assert_eq!(orders.len(), 1);
            assert_eq!(orders.values().next().unwrap().priority, 200);
        }
    }

    #[test]
    fn the_technician_stays_away_while_the_hero_has_the_repair() {
        let (mut host, charger, incident) = faulted();
        let hero = |host: &mut Company, order| play(host, 1, Action::Hero { order });
        hero(&mut host, Order::Cart { outlet: 0 });
        for _ in 0..60 * HZ {
            host.step();
        }
        // Standing guard is not a repair.
        hero(&mut host, Order::Guard { outlet: 0 });
        let mut guarded = Company::restore(&host.checkpoint().unwrap()).unwrap();
        assert_eq!(
            guarded.dispatch_repair(charger, incident, 1).status,
            CommandStatus::Pending
        );
        hero(
            &mut host,
            Order::Repair {
                outlet: 0,
                incident,
                price: 200.,
            },
        );
        assert!(host.campaign.heroes[&1].moving());
        let mut working = Company::restore(&host.checkpoint().unwrap()).unwrap();
        for _ in 0..60 * HZ {
            working.step();
            if working.campaign.heroes[&1].assignment.activity == HeroActivity::Repairing {
                break;
            }
        }
        assert_eq!(
            working.campaign.heroes[&1].assignment.activity,
            HeroActivity::Repairing
        );
        for host in [&mut host, &mut working] {
            refused(
                host.dispatch_repair(charger, incident, 1),
                RepairRefusal::OperatorHelping,
            );
            assert!(host.network.calendar.orders.is_empty());
        }
        // Optimize would otherwise send the technician on the next step.
        for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
            play(&mut host, 1, Action::Upgrade { id });
        }
        for _ in 0..60 * HZ {
            host.step();
        }
        assert_eq!(host.network.sites[&1].incident(0), None);
        assert!(host.network.calendar.orders.is_empty());
        // A recalled hero leaves the job to the technician.
        hero(&mut working, Order::Recall);
        assert_eq!(
            working.dispatch_repair(charger, incident, 1).status,
            CommandStatus::Pending
        );
    }

    #[test]
    fn a_fault_cleared_during_the_trip_frees_the_technician_without_an_invoice() {
        let (mut host, charger, incident) = faulted();
        host.dispatch_repair(charger, incident, 1);
        host.step();
        assert_eq!(job(&host).0, Status::Travelling);
        let station = host.network.sites.get_mut(&1).unwrap();
        let id = station.entity(0).unwrap();
        station.world_mut().resource_scope(
            |w, mut requests: bevy::prelude::Mut<StationRepairs>| {
                let mut c = w.get_mut::<Charger>(id).unwrap();
                requests.complete_fault(id, &mut c, 1., 1.);
            },
        );
        host.network.refresh_charger(charger).unwrap();
        host.step();
        assert_eq!(job(&host).0, Status::Cancelled);
        assert_eq!(host.network.calendar.active, None);
        let order = host.network.calendar.orders.values().next().unwrap();
        assert_eq!(order.invoice_cents, None);
        assert_eq!(host.business_report().repair_cost_cents, 0);
    }

    /// A ground fault late in the UTC evening. No scenario limits the shift.
    fn evening(start: &str) -> (Company, ChargerId, u64) {
        let mut host = Company::with_epoch(
            NetworkId::default(),
            start.parse().unwrap(),
            vec![station(1, kwt_server::Layout::Express)],
        )
        .unwrap();
        let charger = host.network.equipment().next().unwrap().id;
        host.apply(&Command::Site {
            site: 1,
            input: Input::Fault { outlet: 0 },
        })
        .unwrap();
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        (host, charger, incident)
    }

    fn set_failure(host: &mut Company, chance: f32) {
        let station = host.network.sites.get_mut(&1).unwrap();
        let mut site = station.world_mut().resource_mut::<StationSite>();
        site.policy.repair.failure_chance = chance;
    }

    const MINUTE: u64 = 60 * HZ;

    #[test]
    fn a_late_dispatch_and_its_return_visit_run_past_midnight() {
        // Half an hour of travel and fifteen minutes of work.
        let (mut host, charger, incident) = evening("2027-06-01T23:20:00Z");
        assert_eq!(
            host.dispatch_repair(charger, incident, 1).status,
            CommandStatus::Pending
        );
        set_failure(&mut host, 1.);
        finish(&mut host, 1, Status::Travelling);
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        finish(&mut host, 32 * MINUTE, Status::OnSite);
        finish(&mut host, 20 * MINUTE, Status::NeedsRetry);
        assert_eq!(host.clock().utc.date_naive().to_string(), "2027-06-02");
        let visit = frame(&mut host).sites[0].property.return_visits[0];

        // Cancelling an approved return visit asks for a new approval.
        let approved = host.approve_return_visit(charger, visit, None);
        assert_eq!(approved.status, CommandStatus::Pending);
        cancel(&mut host);
        refused(
            host.dispatch_repair(charger, incident, 1),
            RepairRefusal::NeedsApproval,
        );
        let visit = frame(&mut host).sites[0].property.return_visits[0];
        let approved = host.approve_return_visit(charger, visit, None);
        assert_eq!(approved.status, CommandStatus::Pending);
        set_failure(&mut host, 0.);
        finish(&mut host, 20 * MINUTE, Status::Resolved);
    }

    #[test]
    fn a_booking_for_tomorrow_stays_approved_overnight() {
        let (mut host, charger, incident) = evening("2027-06-01T23:50:00Z");
        // From 00:25 to 01:00. The technician sets out at 23:55.
        let now = host.network.tick;
        let window = (now + 35 * MINUTE, now + 70 * MINUTE);
        let booked = host.schedule_repair(charger, incident, 1, Some(window));
        assert_eq!(booked.status, CommandStatus::Pending);
        for _ in 0..4 * MINUTE {
            host.step();
        }
        assert_eq!(job(&host).0, Status::Approved);
        let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        finish(&mut host, 2 * MINUTE, Status::Travelling);
        finish(&mut host, 30 * MINUTE, Status::OnSite);
        assert!((window.0..=window.1).contains(&host.network.tick.saturating_sub(1)));
        assert_eq!(host.clock().utc.date_naive().to_string(), "2027-06-02");
    }
}
