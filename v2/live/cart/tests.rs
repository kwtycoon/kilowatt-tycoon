use super::*;
use kilowatt_tycoon::resources::{SiteGrid, SiteId};

fn lot() -> (Scene, SiteState, walk::Floor) {
    let mut site = SiteState::new(
        SiteId(1),
        SiteArchetype::ParkingLot,
        "Long lot".into(),
        500.,
        80.,
        1,
        (32, 16),
    );
    site.grid = SiteGrid::new(32, 16);
    let scene = Scene {
        active: true,
        site: Some(site.id),
        center: site.world_offset() + SiteGrid::footprint_center(0, 0, 32, 16),
    };
    let floor = walk::Floor::new(&scene, &site);
    (scene, site, floor)
}

#[test]
fn pickup_and_parking_share_one_time_limit_in_both_directions() {
    let (scene, site, floor) = lot();
    let locker = Stop::locker(&scene, &site);
    assert!(!floor.clear(locker.feet, locker.counter().translation.xz()));
    assert!(floor.clear(locker.feet, locker.feet));
    let far = Stop::bay((27, 8), Transform::from_xyz(46., 0., 0.));
    let near = Stop::bay((4, 8), Transform::from_xyz(-46., 0., 0.));
    for (from, to) in [(near, far), (far, near), (locker, far)] {
        for fps in [10., 12., 30., 60., 120.] {
            let dt = 1. / fps;
            for view in [walk::TravelView::Garage, walk::TravelView::Lot(3.)] {
                let mut stock = PartsCart::default();
                stock.stop = from.address;
                let mut run = Haul::new(from, to, stock);
                let mut worker = Transform::from_xyz(0., 0., 19.);
                let mut cuts = 0;
                let mut frames = 0;
                let mut previous = 0.;
                loop {
                    frames += 1;
                    let done = run.advance(dt, view, &mut worker, &mut stock, &floor, |_| {});
                    cuts += u32::from(run.cut());
                    assert!(frames as f32 * dt <= Haul::LIMIT + dt + 0.001);
                    assert!(stock.full());
                    if done {
                        break;
                    }
                    assert_ne!(stock.stop, to.address);
                    let progress = run.progress();
                    assert!(
                        progress + 0.001 >= previous && progress < 1.,
                        "{previous} -> {progress}"
                    );
                    previous = progress;
                }
                assert_eq!(stock.stop, to.address);
                assert_eq!(worker.translation.xz(), to.feet);
                assert_eq!(
                    cuts,
                    if view == walk::TravelView::Garage {
                        2
                    } else {
                        0
                    }
                );
            }
        }
    }
}

#[test]
fn a_pause_or_blocked_pickup_never_spends_the_travel_budget() {
    let (_, _, floor) = lot();
    let start = Transform::from_xyz(0., 0., 11.);
    let mut worker = start;
    let mut stock = PartsCart::default();
    let from = Stop::bay((8, 8), Transform::from_xyz(-14., 0., 0.));
    let to = Stop::bay((16, 8), Transform::from_xyz(14., 0., 0.));
    stock.stop = from.address;
    let mut run = Haul::new(from, to, stock);
    let blocked = Transform::from_xyz(from.feet.x, 0., from.feet.y);
    for dt in [0., 0.1] {
        for _ in 0..50 {
            assert!(!run.advance(
                dt,
                walk::TravelView::Garage,
                &mut worker,
                &mut stock,
                &floor,
                |open| open.barricade(blocked, Vec2::ONE)
            ));
            assert_eq!(worker, start);
            assert_eq!(stock.stop, from.address);
            assert_eq!(run.progress(), 0.);
        }
    }
}
