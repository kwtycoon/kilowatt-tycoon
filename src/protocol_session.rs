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
