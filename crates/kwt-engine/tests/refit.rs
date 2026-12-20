#![cfg(feature = "northstar")]
//! Equipment changes on a live station: traffic, repairs and saves carry on.
use bevy::prelude::*;
use kwt_engine::{
    charger::{Charger, FaultType},
    clock::GameClock,
    driver::{Driver, DriverState},
    grid::{Equipment, SiteGrid},
    headless::{Layout, Maps, Station, StationCheckpoint, StationRepairs},
    lifecycle::DriverLeftEvent,
    period::HZ,
    site::SiteId,
    technician::{RepairRequestId, RepairRequestStatus, TechStatus, TechnicianState},
};

fn station() -> Station {
    Station::new(Maps::Bundled, SiteId(1), Layout::Express, 0, 42).unwrap()
}

fn saved(s: &mut Station) -> serde_json::Value {
    serde_json::to_value(s.checkpoint().unwrap()).unwrap()
}

fn restore(data: serde_json::Value) -> Result<Station, String> {
    let saved: StationCheckpoint = serde_json::from_value(data).unwrap();
    Station::restore(Maps::Bundled, saved)
}

fn with_booster(s: &Station) -> SiteGrid {
    let mut grid = s.site().grid.clone();
    let (w, h) = (grid.width, grid.height);
    assert!(
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .any(|(x, y)| grid.install(x, y, Equipment::Booster).is_ok()),
        "no room for a booster"
    );
    grid
}

fn visits(s: &mut Station) -> Vec<(String, DriverState, f32)> {
    let w = s.world_mut();
    let mut out: Vec<_> = w
        .query::<&Driver>()
        .iter(w)
        .map(|d| (d.id.clone(), d.state, d.charge_received_kwh))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Two bays and four cars, so the refit site must plan arrivals, queue
/// promotions and departures. A restored twin builds its routes from scratch.
#[test]
fn new_visits_find_their_way_after_equipment_is_installed() {
    let mut s = station();
    // The first car of the wave is due at tick zero, before the refit.
    s.script();
    s.step();
    let grid = with_booster(&s);
    s.refit(grid).unwrap();
    let mut twin = restore(saved(&mut s)).unwrap();
    for tick in 0..120 * HZ {
        if tick < 4 * HZ {
            s.script();
            twin.script();
        }
        s.step();
        twin.step();
        assert_eq!(visits(&mut s), visits(&mut twin), "tick {tick}");
    }
    assert_eq!(s.site().sessions, 4);
    assert!((s.site().meter.energy.settled - 1.4).abs() < 1e-4);
    assert!(visits(&mut s).is_empty());
}

/// Cars already on site need new routes out, and the queue needs new routes in.
#[test]
fn cars_on_site_finish_and_leave_after_equipment_is_installed() {
    let mut s = station();
    for _ in 0..4 * HZ {
        s.script();
        s.step();
    }
    let mut left = 0;
    for tick in 4 * HZ..120 * HZ {
        let charging = visits(&mut s)
            .iter()
            .any(|(_, state, _)| *state == DriverState::Charging);
        if charging && s.site().installation == 0 {
            let grid = with_booster(&s);
            s.refit(grid).unwrap();
        }
        s.step();
        assert!(
            visits(&mut s)
                .iter()
                .all(|(_, state, _)| *state != DriverState::LeftAngry),
            "a driver was stranded at tick {tick}"
        );
        left += s
            .world()
            .resource::<Messages<DriverLeftEvent>>()
            .iter_current_update_messages()
            .count();
    }
    assert_eq!(s.site().installation, 1);
    assert_eq!((s.site().sessions, left), (4, 4));
}

struct Job {
    id: RepairRequestId,
    unit: Entity,
    pad: (i32, i32),
}

/// Break the last cabinet and send the technician, with a fixed work time
/// so that the attempt cannot fail.
fn repair_last(s: &mut Station) -> Job {
    s.site_mut().fixed_repair_ticks = Some(HZ as u32);
    s.step();
    let pad = *s.site().pads.last().unwrap();
    let now = s.world().resource::<GameClock>().total_game_time;
    let w = s.world_mut();
    let (unit, mut c) = w
        .query::<(Entity, &mut Charger)>()
        .iter_mut(w)
        .find(|(_, c)| c.grid_position == Some(pad))
        .unwrap();
    c.inject_fault(FaultType::GroundFault, now);
    s.step();
    let w = s.world_mut();
    let request = w
        .resource::<StationRepairs>()
        .active_for_charger(unit)
        .unwrap();
    let (id, job) = (request.id, request.dispatch());
    w.resource_mut::<TechnicianState>().current_site_id = Some(SiteId(1));
    w.write_message(job);
    Job { id, unit, pad }
}

fn status(s: &Station, job: &Job) -> RepairRequestStatus {
    let repairs = s.world().resource::<StationRepairs>();
    repairs.get(job.id).unwrap().status
}

fn without(s: &Station, pad: (i32, i32)) -> SiteGrid {
    let mut grid = s.site().grid.clone();
    grid.remove_equipment(pad.0, pad.1).unwrap();
    grid
}

/// A host settles the work order when the technician is idle again, so the
/// repaired cabinet has to stay installed until then.
#[test]
fn a_repaired_charger_cannot_be_sold_until_the_technician_has_left() {
    let mut s = station();
    let job = repair_last(&mut s);
    let mut leaving = 0;
    for _ in 0..300 * HZ {
        s.step();
        s.checkpoint()
            .expect("every tick of the visit can be saved");
        let tech = s.world().resource::<TechnicianState>().status();
        if status(&s, &job) == RepairRequestStatus::Resolved && tech == TechStatus::Idle {
            break;
        }
        let grid = without(&s, job.pad);
        assert_eq!(s.refit(grid), Err("cabinet still in use"), "{tech:?}");
        leaving += usize::from(tech == TechStatus::LeavingSite);
    }
    assert!(leaving > 0, "the technician never walked out");
    assert_eq!(status(&s, &job), RepairRequestStatus::Resolved);
    let grid = without(&s, job.pad);
    s.refit(grid).unwrap();
    assert!(s.world().get_entity(job.unit).is_err());
    assert!(!s.site().pads.contains(&job.pad));
    s.step();
}

#[test]
fn a_save_restores_after_a_repaired_charger_is_sold() {
    let mut s = station();
    let job = repair_last(&mut s);
    s.step();

    // Work still in progress must match an installed cabinet.
    let mut broken = saved(&mut s);
    let name = s.world().get::<Charger>(job.unit).unwrap().id.clone();
    assert!(rename_request(&mut broken, &name));
    let error = restore(broken).err().expect("an open job lost its cabinet");
    assert!(error.contains("unknown checkpoint charger"), "{error}");

    for _ in 0..300 * HZ {
        s.step();
        if s.world().resource::<TechnicianState>().is_available() {
            break;
        }
    }
    assert_eq!(status(&s, &job), RepairRequestStatus::Resolved);
    let grid = without(&s, job.pad);
    s.refit(grid).unwrap();

    let mut resumed = restore(saved(&mut s)).unwrap();
    assert_eq!(status(&resumed, &job), RepairRequestStatus::Resolved);
    assert_eq!(resumed.site().pads, s.site().pads);
    // Span a full 90-second cycle to include one wave, then let it drain.
    for tick in 0..220 * HZ {
        if tick < 94 * HZ {
            s.script();
            resumed.script();
        }
        s.step();
        resumed.step();
        assert_eq!(visits(&mut s), visits(&mut resumed), "tick {tick}");
    }
    assert_eq!(s.site().sessions, 4);
    assert_eq!(resumed.site().sessions, s.site().sessions);
    assert_eq!(resumed.site().revenue, s.site().revenue);
    // The retained history survives another save.
    restore(saved(&mut resumed)).unwrap();
}

/// Point the saved repair request at a cabinet that does not exist.
fn rename_request(value: &mut serde_json::Value, name: &str) -> bool {
    use serde_json::Value::*;
    match value {
        Object(map) => {
            if let Some(Array(requests)) = map.get_mut("requests")
                && let Some(r) = requests.iter_mut().find(|r| r["charger_id"] == name)
            {
                r["charger_id"] = "missing".into();
                return true;
            }
            map.values_mut().any(|v| rename_request(v, name))
        }
        Array(values) => values.iter_mut().any(|v| rename_request(v, name)),
        _ => false,
    }
}
