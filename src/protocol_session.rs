//! Measurements shared by OCPP transactions and OCPI charge detail records.
use bevy::prelude::Entity;

use crate::components::charger::Charger;
use crate::components::driver::{Driver, DriverState};
use crate::components::site::BelongsToSite;

/// The game numbers chargers locally at each property. Network consumers
/// need a single identifier across all stations and both protocols. Keep
/// the original IDs at the starting site for existing OCPP connections.
pub(crate) fn network_charger_id(charger: &Charger, site: Option<&BelongsToSite>) -> String {
    match site.map(|s| s.site_id.0) {
        Some(id) if id > 1 => format!("s{id}-{}", charger.id),
        _ => charger.id.clone(),
    }
}

/// A stored station may retain its last load. Only the viewed property
/// advances visits. Standalone protocol replays can omit site information.
pub(crate) fn visit_is_live(
    sites: Option<&crate::resources::MultiSiteManager>,
    owner: Option<&BelongsToSite>,
) -> bool {
    sites
        .and_then(|m| m.viewed_site_id)
        .is_none_or(|id| owner.is_none_or(|s| s.site_id == id))
}

/// Departing vehicles can still reference a bay that's already in use again.
pub(crate) fn charging_at(driver: &Driver, charger: Entity) -> bool {
    driver.state == DriverState::Charging && driver.assigned_charger == Some(charger)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SessionMeter {
    serial: u64,
    sessions: u32,
    energy: f32,
    revenue: f32,
    pub last_kwh: f32,
}

impl SessionMeter {
    pub fn start(charger: &Charger) -> Self {
        Self {
            serial: charger.receipt.as_ref().map_or(0, |r| r.serial),
            sessions: charger.session_count,
            energy: charger.total_energy_delivered_kwh,
            revenue: charger.total_revenue,
            last_kwh: 0.0,
        }
    }

    /// Each protocol consumes its own copy of the settlement edge. A
    /// short visit may already be closed when the reporter runs.
    pub fn pending<'a>(
        &self,
        charger: &'a Charger,
    ) -> Option<&'a crate::components::OutletReceipt> {
        charger.receipt.as_ref().filter(|r| r.serial > self.serial)
    }

    pub fn open(&mut self, charger: &Charger) {
        let serial = self.serial;
        *self = Self::start(charger);
        self.serial = serial;
    }

    pub fn close(&mut self, charger: &Charger) {
        self.serial = charger.receipt.as_ref().map_or(0, |r| r.serial);
    }

    pub fn finish(&self, charger: &Charger, driver: Option<&Driver>) -> (f32, f32) {
        if let Some(receipt) = self.pending(charger) {
            return (receipt.energy_kwh, receipt.revenue);
        }
        // Legacy and unbilled visits may have only aggregate readings.
        if charger.session_count > self.sessions {
            return (
                charger.total_energy_delivered_kwh - self.energy,
                charger.total_revenue - self.revenue,
            );
        }
        let partial = driver.map_or(self.last_kwh, |d| d.charge_received_kwh);
        (partial.max(self.last_kwh), 0.0)
    }
}

#[cfg(all(test, feature = "ocpp", feature = "ocpi"))]
mod tests {
    use super::*;
    use crate::ocpi::{message_gen::*, queue::OcpiMessageQueue};
    use crate::ocpp::{message_gen::*, ports_registry::PortsRegistry, queue::OcppMessageQueue};
    use crate::resources::{FleetContractManager, GameClock, MultiSiteManager, SiteId};
    use bevy::prelude::*;
    use serde_json::{Value, from_str};

    #[test]
    fn heartbeat_deadlines_survive_fast_ticks_and_restart_after_an_outage() {
        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<PortsRegistry>()
            .init_resource::<OcppMessageQueue>()
            .add_systems(Update, (ocpp_boot_system, ocpp_heartbeat_system).chain());
        let charger = |id: &str| Charger {
            id: id.into(),
            ..default()
        };
        let first = app.world_mut().spawn(charger("early")).id();
        let tick = |app: &mut App, t| {
            app.world_mut().resource_mut::<GameClock>().total_game_time = t;
            app.update();
        };
        tick(&mut app, 0.);
        tick(&mut app, 317.);
        app.world_mut().spawn(charger("later"));
        tick(&mut app, 410.);
        tick(&mut app, 984.);
        tick(&mut app, 984.);
        app.world_mut()
            .get_mut::<Charger>(first)
            .unwrap()
            .is_disabled = true;
        tick(&mut app, 1300.);
        app.world_mut()
            .get_mut::<Charger>(first)
            .unwrap()
            .is_disabled = false;
        tick(&mut app, 1440.);
        tick(&mut app, 1748.);
        let log = app.world().resource::<OcppMessageQueue>();
        let beats = |id: &str| {
            log.event_log
                .iter()
                .filter(|r| r.action == "Heartbeat" && r.charge_point_id == id)
                .map(|r| {
                    (r.timestamp
                        .parse::<chrono::DateTime<chrono::Utc>>()
                        .unwrap()
                        - log.sim_start)
                        .num_seconds()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(beats("early"), [300, 600, 900, 1740]);
        assert_eq!(beats("later"), [710, 1010, 1310, 1610]);
    }

    /// The OCPP side of one site, and the log rows since an index as action,
    /// time of arrival and payload.
    fn ocpp_site() -> App {
        let mut app = App::new();
        let mut sites = MultiSiteManager::default();
        sites.viewed_site_id = Some(SiteId(1));
        app.insert_resource(sites)
            .init_resource::<GameClock>()
            .init_resource::<PortsRegistry>()
            .init_resource::<OcppMessageQueue>()
            .add_systems(
                Update,
                (
                    ocpp_boot_system,
                    ocpp_heartbeat_system,
                    ocpp_start_transaction_system,
                    ocpp_stop_transaction_system,
                    ocpp_status_system,
                    ocpp_meter_values_system,
                    ocpp_charging_profile_system,
                )
                    .chain(),
            );
        app
    }
    fn seconds(app: &App, at: &str) -> i64 {
        let at: chrono::DateTime<chrono::Utc> = at.parse().unwrap();
        (at - app.world().resource::<OcppMessageQueue>().sim_start).num_seconds()
    }
    fn ocpp_rows(app: &App, from: usize) -> Vec<(String, i64, Value)> {
        let log = &app.world().resource::<OcppMessageQueue>().event_log;
        log[from..]
            .iter()
            .map(|row| {
                let frame: Value = from_str(&row.msg).unwrap();
                let payload = &frame[if row.action.is_empty() { 2 } else { 3 }];
                (
                    row.action.clone(),
                    seconds(app, &row.timestamp),
                    payload.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn an_offline_charger_is_silent_and_reports_its_visits_when_the_link_returns() {
        use kwt_engine::rf::LinkState::{Offline, Online};

        for built_offline in [false, true] {
            let mut app = ocpp_site();
            let charger = Charger {
                id: "test".into(),
                link: if built_offline { Offline } else { Online },
                profile_kw: Some(50.),
                ..default()
            };
            let owner = BelongsToSite::new(SiteId(1));
            let charger = app.world_mut().spawn((charger, owner)).id();
            app.world_mut().spawn(Driver {
                state: DriverState::Charging,
                assigned_charger: Some(charger),
                evcc_id: "car".into(),
                ..default()
            });
            let mut sent = 0;
            for t in (0..1000).step_by(20) {
                let world = app.world_mut();
                world.resource_mut::<GameClock>().total_game_time = t as f32;
                let mut unit = world.get_mut::<Charger>(charger).unwrap();
                unit.is_charging = matches!(t, 100..400 | 500..700);
                if t == 200 {
                    unit.link = Offline;
                    unit.profile_kw = Some(20.);
                }
                app.update();
                if t == 180 {
                    sent = ocpp_rows(&app, 0).len();
                }
            }
            assert_eq!(sent == 0, built_offline);
            assert_eq!(ocpp_rows(&app, 0).len(), sent, "silent while offline");
            let ports = &app.world().resource::<PortsRegistry>().entries;
            let leads = app.world().get::<Charger>(charger).unwrap().lead_count();
            assert_eq!(ports.len(), leads);
            let built = ports[0].commissioned_ts.as_deref().unwrap();
            assert_eq!(seconds(&app, built), 0);

            let world = app.world_mut();
            world.resource_mut::<GameClock>().total_game_time = 1000.;
            world.get_mut::<Charger>(charger).unwrap().link = Online;
            app.update();
            let late = ocpp_rows(&app, sent);
            assert!(late.iter().all(|(_, at, _)| *at == 1000));

            // It never rebooted, and the transactions follow in order. The
            // first visit's start and one reading went out before the loss.
            let names: Vec<_> = late.iter().map(|(name, ..)| name.as_str()).collect();
            let mut expected = vec![];
            if built_offline {
                expected.extend(["BootNotification", "", "StatusNotification"]);
                expected.extend(["StartTransaction", "", "MeterValues"]);
            }
            expected.extend(["MeterValues"; 3]);
            expected.extend(["StopTransaction", "StartTransaction", ""]);
            expected.extend(["MeterValues"; 3]);
            expected.extend(["StopTransaction", "StatusNotification"]);
            expected.extend(["SetChargingProfile", ""]);
            assert_eq!(names, expected);
            let mut transaction = Value::Null;
            let mut last = if built_offline { 100 } else { 200 };
            for (name, _, p) in &late {
                let at = match name.as_str() {
                    "" if !p["transactionId"].is_null() => {
                        transaction = p["transactionId"].clone();
                        continue;
                    }
                    "StartTransaction" => &p["timestamp"],
                    "MeterValues" | "StopTransaction" => {
                        if !transaction.is_null() {
                            assert_eq!(p["transactionId"], transaction);
                        }
                        p.get("timestamp")
                            .unwrap_or(&p["meterValue"][0]["timestamp"])
                    }
                    _ => continue,
                };
                let at = seconds(&app, at.as_str().unwrap());
                assert!(last <= at && at <= 700, "{name} at {at}");
                last = at;
            }
            let status = &late[names.len() - 3].2;
            assert_eq!(status["status"], "Available");
            assert_eq!(seconds(&app, status["timestamp"].as_str().unwrap()), 1000);
            let limit = &late[names.len() - 2].2["csChargingProfiles"]["chargingSchedule"];
            assert_eq!(limit["chargingSchedulePeriod"][0]["limit"], 20_000.);

            let at = ocpp_rows(&app, 0).len();
            app.world_mut().resource_mut::<GameClock>().total_game_time = 1300.;
            app.update();
            let next = ocpp_rows(&app, at);
            assert_eq!((next[0].0.as_str(), next[0].1), ("Heartbeat", 1300));
        }
    }

    #[test]
    fn a_whole_site_reports_a_long_outage_without_losing_a_visit() {
        use kwt_engine::rf::LinkState::{Offline, Online};

        // Ten visits at each of 20 chargers, over 15 hours.
        let mut app = ocpp_site();
        let site: Vec<_> = (0..20)
            .map(|n| Charger {
                id: format!("test-{n}"),
                link: Offline,
                ..default()
            })
            .map(|charger| app.world_mut().spawn(charger).id())
            .collect();
        for minute in 0..900 {
            let world = app.world_mut();
            world.resource_mut::<GameClock>().total_game_time = minute as f32 * 60.;
            for &charger in &site {
                world.get_mut::<Charger>(charger).unwrap().is_charging = minute % 90 < 80;
            }
            app.update();
        }
        assert!(ocpp_rows(&app, 0).is_empty());
        for &charger in &site {
            app.world_mut().get_mut::<Charger>(charger).unwrap().link = Online;
        }
        app.update();

        // Each charger kept fewer than 120 readings, spread over all visits.
        let late = ocpp_rows(&app, 0);
        assert!(
            late.len() > 2_000,
            "more than the log keeps: {}",
            late.len()
        );
        let mut visits = std::collections::BTreeMap::new();
        for (name, _, p) in &late {
            if let Some(id) = p["transactionId"].as_i64() {
                let visit = visits.entry(id).or_insert([0; 3]);
                visit[match name.as_str() {
                    "MeterValues" => 1,
                    "StopTransaction" => 2,
                    _ => 0,
                }] += 1;
            }
        }
        assert_eq!(visits.len(), 200);
        for (id, [starts, readings, stops]) in visits {
            assert_eq!((starts, stops), (1, 1), "visit {id}");
            assert!((8..12).contains(&readings), "visit {id} has {readings}");
        }

        // The log only forgets them after the viewer had a chance to read.
        app.update();
        let queue = app.world().resource::<OcppMessageQueue>();
        assert_eq!(queue.event_log.len(), 2_000);
        assert_eq!(queue.total_drained, late.len() - 2_000);
    }

    #[test]
    fn a_charger_sold_while_offline_reports_its_last_visit_as_it_goes() {
        let mut app = ocpp_site();
        let id = "test".into();
        let charger = app.world_mut().spawn(Charger { id, ..default() }).id();
        app.update();
        let booted = ocpp_rows(&app, 0).len();
        for t in (0..300).step_by(20) {
            let world = app.world_mut();
            world.resource_mut::<GameClock>().total_game_time = t as f32;
            let mut unit = world.get_mut::<Charger>(charger).unwrap();
            unit.link = kwt_engine::rf::LinkState::Offline;
            unit.is_charging = matches!(t, 100..200);
            app.update();
        }
        assert_eq!(ocpp_rows(&app, 0).len(), booted);
        app.world_mut().despawn(charger);
        app.update();
        let late = ocpp_rows(&app, booted);
        let names: Vec<_> = late.iter().map(|(name, ..)| name.as_str()).collect();
        let expected = ["StartTransaction", "", "MeterValues", "StopTransaction"];
        assert_eq!(names, expected);
        let ports = &app.world().resource::<PortsRegistry>().entries;
        assert!(ports.iter().all(|p| p.decommissioned_ts.is_some()));
    }

    #[test]
    fn closing_reports_faults_until_the_charger_is_repaired() {
        use crate::components::charger::FaultType;
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<PortsRegistry>()
            .init_resource::<OcppMessageQueue>()
            .add_systems(Update, (ocpp_boot_system, ocpp_status_system).chain());
        let faulted = app
            .world_mut()
            .spawn(Charger {
                id: "fault".into(),
                current_fault: Some(FaultType::PaymentError),
                ..default()
            })
            .id();
        app.world_mut().spawn(Charger {
            id: "disabled".into(),
            is_disabled: true,
            ..default()
        });
        app.world_mut().spawn(Charger {
            id: "cut".into(),
            current_fault: Some(FaultType::CableTheft),
            ..default()
        });
        app.update();
        let world = app.world_mut();
        world.resource_mut::<GameClock>().total_game_time = 86_400.;
        world.run_system_once(ocpp_day_end_system).unwrap();
        let last_status = |world: &World, id: &str| {
            let queue = world.resource::<OcppMessageQueue>();
            let entry = queue
                .event_log
                .iter()
                .rev()
                .find(|e| e.charge_point_id == id && e.action == "StatusNotification")
                .unwrap();
            from_str::<Value>(&entry.msg).unwrap()[3].clone()
        };
        let status = last_status(world, "fault");
        assert_eq!(status["status"], "Faulted");
        assert_eq!(status["errorCode"], "ReaderFailure");
        assert_eq!(status["info"], "Payment Error");
        assert!(status["vendorErrorCode"].is_null());
        let cut = last_status(world, "cut");
        assert_eq!(cut["errorCode"], "OtherError");
        assert_eq!(cut["vendorId"], "https://chargex.inl.gov");
        assert_eq!(cut["vendorErrorCode"], "CX026");
        assert_eq!(last_status(world, "disabled")["status"], "Unavailable");
        let count = world.resource::<OcppMessageQueue>().event_log.len();
        world.resource_mut::<GameClock>().total_game_time += 60.;
        app.update();
        assert_eq!(
            app.world().resource::<OcppMessageQueue>().event_log.len(),
            count
        );
        app.world_mut()
            .get_mut::<Charger>(faulted)
            .unwrap()
            .current_fault = None;
        app.update();
        assert_eq!(last_status(app.world(), "fault")["status"], "Available");
    }

    #[test]
    fn ports_are_unique_across_sites_and_reboots_and_close_on_sale() {
        let mut app = App::new();
        app.init_resource::<MultiSiteManager>()
            .init_resource::<OcpiMessageQueue>()
            .init_resource::<OcppMessageQueue>()
            .init_resource::<PortsRegistry>()
            .init_resource::<GameClock>()
            .add_systems(
                Update,
                (ocpp_boot_system, ocpi_location_system, ocpi_status_system).chain(),
            );
        let [first, second] = [1, 2].map(|id| {
            app.world_mut()
                .spawn((
                    Charger {
                        id: "chg_01".into(),
                        charger_type: crate::components::ChargerType::AcLevel2,
                        rated_power_kw: 11.5 * id as f32,
                        ..default()
                    },
                    BelongsToSite::new(SiteId(id)),
                ))
                .id()
        });
        app.update();
        for (entity, expected) in [(first, "chg_01"), (second, "s2-chg_01")] {
            let ocpp = app.world().resource::<OcppMessageQueue>();
            let ocpi = app.world().resource::<OcpiMessageQueue>();
            assert_eq!(ocpp.charger_state[&entity].charger_id, expected);
            assert_eq!(ocpi.charger_state[&entity].charger_id, expected);
            assert!(
                ocpp.event_log
                    .iter()
                    .any(|entry| entry.charge_point_id == expected)
            );
            assert!(ocpi.event_log.iter().any(
                |entry| from_str::<Value>(&entry.msg).unwrap()["evses"][0]["uid"] == expected
            ));
        }
        app.world_mut()
            .resource_mut::<OcppMessageQueue>()
            .get_or_create(second)
            .boot_sent = false;
        app.update();
        assert_eq!(app.world().resource::<PortsRegistry>().entries.len(), 2);
        app.world_mut().despawn(second);
        app.update();
        let ports = app.world().resource::<PortsRegistry>();
        for p in &ports.entries {
            assert_eq!(p.decommissioned_ts.is_some(), p.location_id == "site-2");
            assert_eq!(
                p.max_power_kw,
                if p.location_id == "site-2" {
                    23.0
                } else {
                    11.5
                }
            );
        }
        let ocpi = app.world().resource::<OcpiMessageQueue>();
        let removal: Value = from_str(&ocpi.event_log.last().unwrap().msg).unwrap();
        assert_eq!(removal["evse_uid"], "s2-chg_01");
        assert_eq!(removal["status"], "REMOVED");
    }

    #[test]
    fn day_two_roaming_visit_uses_current_driver_and_keeps_unbilled_meter_readings() {
        let mut app = App::new();
        app.init_resource::<MultiSiteManager>()
            .init_resource::<FleetContractManager>()
            .init_resource::<OcpiMessageQueue>()
            .init_resource::<OcppMessageQueue>()
            .init_resource::<PortsRegistry>()
            .init_resource::<GameClock>()
            .add_systems(
                Update,
                (
                    ocpp_boot_system,
                    ocpp_start_transaction_system,
                    ocpp_meter_values_system,
                    ocpp_stop_transaction_system,
                    ocpi_location_system,
                    ocpi_session_start_system,
                    ocpi_session_update_system,
                    ocpi_cdr_system,
                )
                    .chain(),
            );
        let world = app.world_mut();
        let mut clock = world.resource_mut::<GameClock>();
        clock.day = 2;
        clock.game_time = 300.;
        clock.total_game_time = 86_700.;
        let charger = world
            .spawn((
                Charger {
                    id: "test".into(),
                    rated_power_kw: 150.,
                    leads: Some(crate::resources::ChargerPadType::DCFC150Mixed.lead_set()),
                    is_charging: true,
                    total_energy_delivered_kwh: 20.,
                    session_start_game_time: Some(300.),
                    ..default()
                },
                BelongsToSite::new(SiteId(2)),
            ))
            .id();
        world.spawn(Driver {
            state: DriverState::Leaving,
            assigned_charger: Some(charger),
            evcc_id: "previous".into(),
            ..default()
        });
        world
            .get_mut::<Charger>(charger)
            .unwrap()
            .mate_connector(1, 10.);
        let current = world
            .spawn(Driver {
                inlet: Some(crate::components::ConnectorStandard::Nacs),
                state: DriverState::Charging,
                assigned_charger: Some(charger),
                evcc_id: "current".into(),
                is_roaming: true,
                ..default()
            })
            .id();
        app.update();
        app.world_mut().resource_mut::<GameClock>().total_game_time += 60.;
        app.world_mut()
            .get_mut::<Driver>(current)
            .unwrap()
            .charge_received_kwh = 1.5;
        app.update();
        app.world_mut()
            .get_mut::<Charger>(charger)
            .unwrap()
            .is_charging = false;
        app.world_mut()
            .get_mut::<Driver>(current)
            .unwrap()
            .charge_received_kwh = 1.75;
        app.update();
        let ocpi = app.world().resource::<OcpiMessageQueue>();
        let read = |s: &str| from_str::<Value>(s).unwrap();
        let session = ocpi
            .event_log
            .iter()
            .find(|r| r.action == "Session PUT")
            .unwrap();
        assert_eq!(
            session.timestamp,
            ocpi.game_time_to_utc(86_700.).to_rfc3339()
        );
        assert_eq!(read(&session.msg)["cdr_token"]["uid"], "current");
        assert_eq!(read(&session.msg)["evse_uid"], "s2-test");
        assert_eq!(read(&session.msg)["connector_id"], "2");
        let ports = &app.world().resource::<PortsRegistry>().entries;
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].port_id, ports[1].port_id);
        assert_eq!(ports[0].connector_type, "CCS1");
        assert_eq!(ports[1].connector_type, "NACS");
        let location = read(
            &ocpi
                .event_log
                .iter()
                .find(|r| r.action == "Location PUT")
                .unwrap()
                .msg,
        );
        assert_eq!(
            location["evses"][0]["connectors"][1]["standard"],
            "SAE_J3400"
        );
        let linked = ocpi
            .event_log
            .iter()
            .filter(|r| r.session_id.is_some())
            .collect::<Vec<_>>();
        assert_eq!(linked.len(), 4); // three command messages and one PATCH
        assert!(
            linked
                .iter()
                .all(|entry| entry.session_id.as_deref() == Some("SES-00001"))
        );
        let cdr = read(&ocpi.event_log.last().unwrap().msg);
        assert_eq!(cdr["cdr_location"]["evse_uid"], "s2-test");
        assert_eq!(cdr["cdr_location"]["connector_id"], "2");
        assert_eq!(cdr["cdr_location"]["connector_standard"], "SAE_J3400");
        assert_eq!(cdr["total_time"], (60.0f32 / 3600.) as f64);
        assert_eq!(cdr["total_energy"], 1.75);
        assert_eq!(cdr["total_cost"]["before_taxes"], 0.0);

        app.world_mut()
            .get_mut::<Charger>(charger)
            .unwrap()
            .is_charging = true;
        app.update();
        let ocpp = app.world().resource::<OcppMessageQueue>();
        assert!(
            ocpp.event_log
                .iter()
                .all(|entry| entry.charge_point_id == "s2-test")
        );
        let starts = ocpp
            .event_log
            .iter()
            .filter(|r| r.action == "StartTransaction")
            .map(|r| read(&r.msg))
            .collect::<Vec<_>>();
        assert_eq!(starts[0][3]["idTag"], "VID:current");
        assert_eq!(starts[0][3]["connectorId"], 2);
        assert!(
            ocpp.event_log
                .iter()
                .filter(|r| r.action == "MeterValues")
                .all(|r| read(&r.msg)[3]["connectorId"] == 2)
        );
        assert_eq!(starts[0][3]["meterStart"], 20_000);
        let stop = ocpp
            .event_log
            .iter()
            .find(|r| r.action == "StopTransaction")
            .unwrap();
        assert_eq!(read(&stop.msg)[3]["meterStop"], 21_750);
        assert_eq!(starts[1][3]["meterStart"], 21_750);
    }
}
