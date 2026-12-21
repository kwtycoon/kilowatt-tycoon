#![cfg(feature = "northstar")]
//! The site radio in a running station.
use kwt_engine::{
    charger::{Charger, FaultType},
    driver::{Driver, DriverState},
    grid::AmenityType,
    headless::{Layout, Maps, Station},
    period::HZ,
    rf::LinkState,
    site::SiteId,
};

#[test]
fn offline_chargers_keep_selling_and_report_their_faults_once_the_link_returns() {
    let mut s = Station::new(Maps::Bundled, SiteId(1), Layout::Express, 0, 42).unwrap();
    let pads = s.site().pads.clone();
    s.site_mut().monitoring.delay_secs = Some(10.);
    s.site_mut().monitoring.remote_recovery = Some(1.);
    s.step();
    let links = |s: &Station| {
        pads.iter()
            .map(|&p| s.site().radio.link(Some(p)))
            .collect::<Vec<_>>()
    };
    assert_eq!(links(&s), [LinkState::Online; 2]);

    // Four busy lounges between the entrance and the chargers block the
    // signal and drown out the rest.
    let lounge = (0, 5, AmenityType::LoungeSnacks);
    s.site_mut().grid.amenities.extend([lounge; 4]);
    s.step();
    assert_eq!(links(&s), [LinkState::Offline; 2]);
    assert!(!s.site().radio.internet_down);

    let w = s.world_mut();
    let mut charging = w.query::<&Driver>();
    let mut sessions = 0;
    for tick in 0..240 * HZ {
        if tick < 4 * HZ {
            s.script();
        }
        s.step();
        sessions += charging
            .iter(s.world())
            .filter(|d| d.state == DriverState::Charging)
            .count();
    }
    assert!(sessions > 0);
    assert!(s.site().sessions >= 2, "{} sessions", s.site().sessions);
    assert!(s.site().revenue > 0.);
    assert_eq!(links(&s), [LinkState::Offline; 2]);

    let now = s.tick as f32 / HZ as f32;
    let w = s.world_mut();
    let mut units = w.query::<&mut Charger>();
    for mut unit in units.iter_mut(w) {
        unit.inject_fault(FaultType::PaymentError, now);
    }
    for _ in 0..60 * HZ {
        s.step();
    }
    // A restored station has to know its links before the next scan.
    let mut s = Station::restore(Maps::Bundled, s.checkpoint().unwrap()).unwrap();
    let w = s.world_mut();
    let mut units = w.query::<&Charger>();
    assert!(units.iter(w).all(|c| {
        c.link == LinkState::Offline && c.current_fault.is_some() && !c.fault_is_detected
    }));
    s.site_mut().grid.amenities.clear();
    s.step();
    assert_eq!(links(&s), [LinkState::Online; 2]);
    assert!(
        units
            .iter(s.world())
            .all(|c| c.is_restarting() && c.fault_is_detected)
    );
    for _ in 0..61 * HZ {
        s.step();
    }
    assert!(
        units
            .iter(s.world())
            .all(|c| c.current_fault.is_none() && c.automatic_fix)
    );
}
