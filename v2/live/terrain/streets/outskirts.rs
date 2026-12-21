//! Ground beyond the storefronts. The district paving is continuous, so leave
//! gaps for the two avenues and both cross streets all the way out of town.
use super::*;
use water::LIMIT;

fn parcel(batch: &mut Batch, x: (f32, f32), z: (f32, f32), tint: u32) {
    if x.1 > x.0 && z.1 > z.0 {
        batch.block(
            [(x.0 + x.1) * 0.5, -0.034, (z.0 + z.1) * 0.5],
            [x.1 - x.0, 0.136, z.1 - z.0],
            tint,
        );
    }
}

pub(in super::super) fn ground(
    b: &mut Block,
    kind: SiteArchetype,
    w: f32,
    d: f32,
    road: f32,
) -> Batch {
    use SiteArchetype::*;
    let mut ground = Batch::default();
    let mut rng = StdRng::seed_from_u64(25139);
    let green = 0xbecaba;
    // The marina has its own shoreline and an east-west promenade at z=60.75.
    if kind == Marina {
        parcel(&mut ground, (-LIMIT, LIMIT), (64.85, LIMIT), green);
        for (x, z, width, height) in [
            (-110., 115., 73., 12.),
            (7., 136., 58., 9.),
            (117., 120., 67., 15.),
        ] {
            waterfront::wooded_bank(b, &mut rng, vec3(x, -0.45, z), vec3(width, height, 31.), 38);
        }
        return ground;
    }

    // Fill the two vacant plots between the bridge approaches. The canal
    // gardens already own the waterfront and the land outside the avenues.
    if kind == Curbside {
        let middle = (-w - 4., w + 4.);
        parcel(&mut ground, middle, (d + 20.7, LIMIT), green);
        parcel(&mut ground, middle, (-LIMIT, -d - FAR_QUAY - 17.), green);
        waterfront::wooded_bank(b, &mut rng, vec3(0., -0.4, d + 73.), vec3(w, 8., 32.), 43);
        return ground;
    }

    // The industrial yards have gravel shoulders, the city has narrow
    // planted blocks, and the river town opens into woodland.
    let (x, z, tint) = match kind {
        FleetDepot => (w + 78., d + 81., 0xdfad79),
        ScooterHub => (w + 77., d + 68., 0xa4be9b),
        ParkingLot | GasStation => (w + 19.5, d + 12.7, green),
        _ => return ground,
    };
    // Keep the whole channel clear on the river map.
    let north = if matches!(kind, GasStation | ParkingLot) {
        -d - 8.
    } else {
        -z
    };
    for side in [-1., 1.] {
        let outside = if side < 0. { (-LIMIT, -x) } else { (x, LIMIT) };
        for span in [(north, road - 4.35), (road + 4.35, d + 4.), (d + 12.7, z)] {
            parcel(&mut ground, outside, span, tint);
        }
    }
    let across = [(-LIMIT, -w - 12.7), (-w - 4., w + 4.), (w + 12.7, LIMIT)];
    for band in across {
        parcel(&mut ground, band, (z, LIMIT), tint);
        if kind != GasStation {
            parcel(&mut ground, band, (-LIMIT, north), tint);
        }
    }
    if kind == ScooterHub {
        // A row of tropical crowns breaks up the long gap between the
        // market and outer apartments. Keep both street cuts open.
        for side in [-1., 1.] {
            for i in -11..=11 {
                let at = i as f32 * 12. + rng.random_range(-2.0..2.);
                if (at - road).abs() > 8. && (at - d - 8.35).abs() > 8. {
                    let p = vec3(side * (x + rng.random_range(4.0..15.)), 0., at);
                    let h = rng.random_range(6.2..11.5);
                    distant_tree(b, &mut rng, p, h, kind);
                }
            }
        }
    }
    if kind == GasStation {
        for side in [-1., 1.] {
            waterfront::wooded_bank(
                b,
                &mut rng,
                vec3(side * (w + 85.), -0.4, d + 72.),
                vec3(51., 10., 35.),
                32,
            );
        }
        waterfront::wooded_bank(b, &mut rng, vec3(0., -0.4, d + 86.), vec3(w, 7., 32.), 35);
    }
    ground
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_parcels_reach_the_hills_without_crossing_roads_or_water() {
        use SiteArchetype::*;
        for (kind, w, d, road) in [
            (ParkingLot, 32., 26., -22.),
            (ParkingLot, 68., 46., -42.),
            (GasStation, 32., 26., -22.),
            (Curbside, 32., 28., -24.),
            (Curbside, 80., 44., -40.),
            (Marina, 48., 44., 32.),
            (ScooterHub, 60., 42., 30.),
            (FleetDepot, 60., 42., -2.),
        ] {
            let mut b = Block::default();
            let verge = ground(&mut b, kind, w, d, road);
            let mut reaches_south = false;
            for mesh in [verge.0, b.walls.0].into_iter().flatten() {
                for triangle in mesh.triangles().unwrap() {
                    let [a, b, c] = triangle.vertices;
                    let lo = a.min(b).min(c);
                    let hi = a.max(b).max(c);
                    reaches_south |= hi.z >= LIMIT - 0.01;
                    if kind == Marina {
                        assert!(lo.z >= 64.84, "promenade {lo:?}");
                        continue;
                    }
                    assert!(
                        lo.x >= w || hi.x <= -w || lo.z >= d || hi.z <= -d,
                        "{kind:?} lot {lo:?}"
                    );
                    for x in [-w - 8.35, w + 8.35] {
                        assert!(hi.x <= x - 4.3 || lo.x >= x + 4.3, "{kind:?} avenue {lo:?}");
                    }
                    for z in [road, d + 8.35] {
                        assert!(hi.z <= z - 4.3 || lo.z >= z + 4.3, "{kind:?} street {lo:?}");
                    }
                    if matches!(kind, GasStation | Curbside) {
                        assert!(
                            hi.z <= -d - FAR_QUAY || lo.z >= -d - 8.,
                            "{kind:?} water {lo:?}"
                        );
                    }
                }
            }
            assert!(reaches_south, "{kind:?}");
        }
    }
}
