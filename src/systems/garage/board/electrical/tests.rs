use super::*;
use crate::{
    resources::{ChargerPadType::*, SiteArchetype::*},
    systems::northstar_movement::queue_test::load_site,
};

#[test]
fn real_contracts_and_every_permitted_cabinet_in_every_position() {
    let mut ways = 0;
    for (kind, slots, row_count, main) in [
        (ParkingLot, 8, 2, 2500),
        (GasStation, 2, 0, 800),
        (FleetDepot, 24, 4, 5000),
        (ScooterHub, 36, 4, 1600),
        (Marina, 12, 3, 2000),
        (Dirtworks, 6, 2, 4000),
        (Frostpeak, 10, 3, 1600),
        (Curbside, 4, 2, 175),
    ] {
        let mut site = load_site(kind);
        let board = Board::new(slots, slots, 0);
        assert_eq!(site.grid.get_parking_bays().len(), slots);
        assert_eq!(board.row_switches(), row_count);
        ways += board.switch_count();
        for (pad, input, rating) in [
            (L2, 48, 60),
            (L2Nacs, 48, 60),
            (DCFC50, 72, 90),
            (DCFC100, 138, 175),
            (DCFC100Nacs, 138, 175),
            (DCFC150, 207, 300),
            (DCFC150Mixed, 207, 300),
            (DCFC150Nacs, 207, 300),
            (DCFC350, 462, 600),
            (DCFC350Mixed, 462, 600),
            (DCFC350Nacs, 462, 600),
            (MCS1000, 1320, 2000),
        ] {
            let bays = site.grid.get_parking_bays();
            let mut occupants = Vec::new();
            for &(x, y) in &bays {
                if !site.grid.accepts_charger((x, y), pad) {
                    continue;
                }
                let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                let pos = (x + dx, y + dy);
                site.grid
                    .get_tile_mut(pos.0, pos.1)
                    .unwrap()
                    .linked_parking_bay = Some((x, y));
                occupants.push(CabinetSupply {
                    model: pad.to_charger_type(),
                    kw: pad.power_kw(),
                    pad: Some(pos),
                });
            }
            if occupants.is_empty() {
                continue;
            }
            // CCS1 sleds share the service but cannot use a NACS-only or
            // MCS pedestal. In those layouts only the road row is built.
            let road_only = kind == Frostpeak
                && !pad.accepts_vehicle(crate::components::VehicleType::Snowmobile);
            assert_eq!(occupants.len(), if road_only { 6 } else { slots });
            let board = Board::new(slots, occupants.len(), 0);
            let gear = Electrical::new(&site, board, occupants);
            assert_eq!(gear.main.breaker.amps, main);
            assert_eq!(
                gear.main.breaker.volts,
                if kind == ScooterHub { 380 } else { 480 }
            );
            assert_eq!(gear.main.breaker.poles, Poles::Three);
            assert_eq!(gear.main.bus_amps, main.max(rating));
            assert_eq!(gear.rows.len(), if road_only { 2 } else { row_count });
            let mut pier = 0;
            for (i, b) in gear.branches.iter().enumerate() {
                let local_ac = kind == ScooterHub && !pad.is_dcfc();
                assert_eq!(b.input_amps, input);
                let breaker = gear.breaker(board, board.branch(i));
                assert_eq!(breaker.amps, if local_ac { 63 } else { rating });
                assert_eq!(
                    breaker.volts,
                    if local_ac {
                        220
                    } else if pad.is_dcfc() {
                        480
                    } else {
                        240
                    }
                );
                assert_eq!(
                    breaker.poles,
                    if local_ac {
                        Poles::PhaseNeutral
                    } else if pad.is_dcfc() {
                        Poles::Three
                    } else {
                        Poles::Two
                    }
                );
                assert!(breaker.amps * 4 >= input * 5);
                if pad.is_dcfc() {
                    assert_eq!(b.phase, None);
                    let design = pad.power_kw()
                        / pad.tier().efficiency()
                        / pad.to_charger_type().power_factor();
                    assert!(b.input_kva() >= design, "{pad:?} {design}");
                } else {
                    assert_eq!(b.phase, Some([Phase::A, Phase::B, Phase::C][i % 3]));
                }
                if kind == Marina {
                    assert!(matches!(breaker.zone, Zone::Pier | Zone::Shore));
                    pier += usize::from(breaker.zone == Zone::Pier);
                } else {
                    assert_eq!(breaker.zone, Zone::Land);
                }
            }
            if kind == Marina {
                assert_eq!(pier, 6);
                assert_eq!(gear.main.breaker.zone, Zone::ShoreAndPier);
            }
            for r in gear.rows {
                assert!(r.phase_kva <= gear.main.phase_kva);
                assert!(r.bus_amps >= rating && r.bus_amps >= r.breaker.amps);
                assert!(r.breaker.amps > 0 && r.breaker.amps <= main);
                if kind == ParkingLot && pad == DCFC50 {
                    assert_eq!(r.breaker.amps, 400);
                }
            }
        }
    }
    assert_eq!(ways, 130);
}

#[test]
fn partial_rows_use_input_and_occupied_positions_only() {
    let site = load_site(ParkingLot);
    let dc = CabinetSupply {
        model: ChargerType::DcFast,
        kw: 50.,
        pad: None,
    };
    let ac = CabinetSupply {
        model: ChargerType::AcLevel2,
        kw: 11.5,
        pad: None,
    };
    let gear = Electrical::new(&site, Board::new(8, 5, 0), [ac, dc, ac, ac, dc]);
    assert_eq!(gear.branches[3].phase, Some(Phase::C));
    assert_eq!(gear.rows[0].breaker.amps, 150);
    assert_eq!(gear.rows[1].breaker.amps, 90);
    let empty = Electrical::new(&site, Board::new(8, 0, 0), []);
    assert!(empty.rows.is_empty() && empty.branches.is_empty());
    assert_eq!(gear.main.breaker, empty.main.breaker);
}
