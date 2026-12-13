use super::*;

#[test]
fn powered_service_screens_follow_the_breaker_including_the_fixed_kiosk() {
    for model in 1..=MCS {
        let parts = components(model, factory_leads(model), 4, [0, 0], 100.);
        for tested in [false, true] {
            for powered in [false, true] {
                let pose = Pose {
                    tested,
                    powered,
                    ..default()
                };
                // Module drawers have their own internal load meters.
                let screens = |joint| {
                    parts
                        .iter()
                        .filter(|group| {
                            group.joint == joint
                                && group.show.enabled(&pose)
                                && !group.parts.lcd.indices.is_empty()
                        })
                        .count()
                };
                assert_eq!(screens(Joint::Door), usize::from(powered), "model {model}");
                assert_eq!(screens(Joint::Frame), usize::from(powered && model == 5));
            }
        }
    }
}

/// Catch invalid custom geometry, accidental DC equipment inside the AC
/// pedestal and a return to per-fastener draw calls at the service lens.
#[test]
fn service_meshes_and_variants_match_every_shell() {
    for model in 1..=MCS {
        let mut triangles = 0;
        let mut draws = 0;
        let shapes = components(model, factory_leads(model), 4, [0, 8], 50.);
        let has = |part| shapes.iter().any(|group| group.part == Some(part));
        // The hinged door and the installed controller carry matching
        // variant labels. This checks the actual printed atlas rectangles.
        for part in [Part::Door, Part::Controller] {
            let labels = shapes
                .iter()
                .filter(|g| g.part == Some(part))
                .flat_map(|g| g.ink.uvs.as_chunks::<4>().0.iter());
            let mut ids = labels
                .map(|q| ((q[0][0] * 1024.) as usize, (q[0][1] * 1024.) as usize))
                .filter(|(u, v)| *v == 863 && (256..640).contains(u))
                .map(|(u, _)| (u - 256) / 64 + 1);
            assert_eq!(ids.next(), Some(model), "{part:?} label");
            assert!(ids.next().is_none());
        }
        assert!(has(Part::Door) && has(Part::Controller) && has(Part::Shield));
        assert_eq!(has(Part::Rack), model != 1);
        assert_eq!(has(Part::Fan), model != 1);
        for i in 0..2 {
            for part in [
                Part::Retainer(i),
                Part::Guide(i),
                Part::Spare(i),
                Part::Old(i),
            ] {
                assert_eq!(has(part), i == 0 || dual(model));
            }
        }
        for group in shapes {
            for batch in group
                .parts
                .into_batches()
                .into_iter()
                .chain([group.ink, group.accent])
            {
                if batch.indices.is_empty() {
                    continue;
                }
                draws += 1;
                triangles += batch.indices.len() / 3;
                assert_eq!(batch.indices.len() % 3, 0);
                assert_eq!(batch.normals.len(), batch.positions.len());
                assert_eq!(batch.colors.len(), batch.positions.len());
                assert!(batch.uvs.is_empty() || batch.uvs.len() == batch.positions.len());
                assert!(batch.uvs.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
                assert!(batch.indices.iter().all(|&j| j < batch.offset()));
                assert!(batch.positions.iter().flatten().all(|p| p.is_finite()));
                assert!(
                    batch
                        .normals
                        .iter()
                        .all(|&n| Vec3::from_array(n).is_normalized())
                );
            }
        }
        eprintln!("Service geometry {model} · {draws} draws · {triangles} triangles");
        assert!(
            draws < 145 && triangles < 180_000,
            "model {model} needs {draws} draws and {triangles} triangles"
        );
    }
}

#[test]
fn hinge_stays_fixed_and_the_harness_pays_out_without_stretch() {
    for model in 1..=MCS {
        let l = Layout::new(model);
        let initial = body::loom(l, 0.);
        let length = |line: &[Vec3]| line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        for i in 0..=48 {
            let t = i as f32 / 48.;
            let door = l.door(t);
            assert!(door.transform_point(l.hinge()).distance(l.hinge()) < 0.000_01);
            let curve = body::loom(l, t);
            if model >= 3 {
                // Include the duct's raised clamps and both hose sleeves.
                // The largest loom binding needs 12.6 mm radial clearance.
                let duct = vec3(-0.224, -0.118, 0.013);
                let half = vec3(0.0265, 0.225, 0.053);
                for &point in &curve {
                    let local = (point - l.controller()) / l.k;
                    let separation = (local - duct).abs() - half;
                    assert!(separation.max(Vec3::ZERO).length() > 0.0126);
                }
            }
            if !l.ac {
                // The largest binding clears the whole swept volume at
                // the top left of the rack. Drawers only move at full open.
                let reach = if i == 48 { 0.280 * l.k } else { 0. };
                let edge = vec3(
                    -0.5 * l.cover_width(),
                    l.module_slot(l.modules() - 1).y + 0.5 * l.module_pitch(),
                    l.rack().z + 0.010 * l.k + reach,
                );
                for &point in &curve {
                    let outside = (point - edge) * vec3(-1., 1., 1.);
                    assert!(outside.max(Vec3::ZERO).length() > 0.0126 * l.k);
                }
            }
            assert_eq!(curve[0], initial[0]);
            assert!(curve[64].distance(door.transform_point(initial[64])) < 0.000_01);
            assert!(
                (length(&initial) - length(&curve)).abs() < 0.0015,
                "model {model} at {t}"
            );
            assert!(
                curve
                    .iter()
                    .all(|p| p.z > l.front + 0.018 || p.x > -0.5 * l.width + 0.018 + 0.011 * l.k)
            );
        }
    }
}

#[test]
fn transfers_clear_the_shelf_and_leave_the_other_cartridge_untouched() {
    for model in 1..=MCS {
        let l = Layout::new(model);
        for head in 0..if dual(model) { 2 } else { 1 } {
            let original = target(model, &Pose::default(), Part::Cassette(head));
            let other = target(model, &Pose::default(), Part::Cassette(1 - head));
            let mut pose = Pose::default();
            for i in 0..=80 {
                let t = i as f32 / 80.;
                pose.removed[head] = t;
                pose.fitted[head] = 1. - t;
                for link in [Joint::Original(head), Joint::Spare(head)] {
                    let at = l.frame(&pose, link);
                    let center = at.translation;
                    if t < 0.41 {
                        assert!((center.x - l.seat(head).x).abs() < 0.0001);
                    }
                    // The rear of the module must clear the cart face
                    // before it crosses the upright or second slot.
                    let rear = at.transform_point(vec3(0., -0.08, -0.246));
                    let side = 0.087 * l.k;
                    if center.x + side > 0.633 && center.x - side < 0.67 {
                        assert!(rear.z > 0.85);
                    }
                    if dual(model) && head == 0 && (center.x - 0.828).abs() < 2. * side {
                        assert!(rear.z > 0.85);
                    }
                    if center.x > 0.63 && rear.z < 0.843 && link == Joint::Original(head) {
                        assert!(center.y + 0.09 * l.k < 0.62);
                    }
                }
                assert_eq!(target(model, &pose, Part::Cassette(1 - head)), other);
            }
            let empty = target(model, &pose, Part::Cassette(head));
            assert_eq!(empty, l.seat(head));
            pose.fitted[head] = 1.;
            assert_eq!(target(model, &pose, Part::Cassette(head)), original);
            assert!(target(model, &pose, Part::Old(head)).y < 0.545);
            assert_eq!(target(model, &pose, Part::Spare(head)), original);
        }
    }
}

#[test]
fn selected_kit_does_not_change_the_original_in_the_tray() {
    let mut pose = Pose {
        upgraded: [true, false],
        cut: [true, false],
        ..default()
    };
    assert!(Show::Enhanced(0, true).enabled(&pose));
    assert!(!Show::Exterior(0).enabled(&pose));
    assert!(!Show::Enhanced(0, false).enabled(&pose));
    pose.original_upgraded[0] = true;
    assert!(Show::Exterior(0).enabled(&pose));
    pose.removed[0] = 1.;
    assert!(!Show::Exterior(0).enabled(&pose));
    pose.original_upgraded[0] = false;
    pose.fitted[0] = 1.;
    assert!(Show::Exterior(0).enabled(&pose));
    assert!(Show::Cut(0, true).enabled(&pose));
    assert!(!Show::Enhanced(0, false).enabled(&pose));
    assert!(!Show::Screen(false).enabled(&pose) && !Show::Screen(true).enabled(&pose));
    pose.powered = true;
    pose.tested = true;
    assert!(Show::Screen(true).enabled(&pose));
    assert!(!Show::Screen(false).enabled(&pose));
}

/// Decode the actual UVs used by the live mesh. A copied atlas region or
/// a head index reversal would otherwise leave the HUD tests green.
#[test]
fn rack_and_cart_labels_use_their_respective_installation_numbers() {
    let mut labels = std::collections::HashMap::new();
    for group in components(2, factory_leads(2), 4, [0, 8], 50.) {
        let Some(part @ (Part::Spare(_) | Part::Old(_))) = group.part else {
            continue;
        };
        let serial: String = group
            .ink
            .uvs
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|quad| (864.0..960.).contains(&(quad[0][1] * 1024.)))
            .map(|quad| {
                let glyph = (quad[0][0] * 16.) as usize;
                char::from(b"0123456789AB-"[glyph])
            })
            .collect();
        if !serial.is_empty() {
            assert!(labels.insert(part, serial).is_none());
        }
    }
    assert_eq!(labels[&Part::Old(0)], "04-A-001");
    assert_eq!(labels[&Part::Spare(0)], "04-A-002");
    assert_eq!(labels[&Part::Old(1)], "04-B-009");
    assert_eq!(labels[&Part::Spare(1)], "04-B-010");
}

/// Check the bottoms of the actual castings and jacket ferrules. The
/// tall fast-charger cart and the scaled AC parts share shelf geometry.
#[test]
fn stowed_parts_fit_their_cradles_and_clear_both_trays() {
    for model in 1..=MCS {
        let l = Layout::new(model);
        let pose = Pose {
            removed: [1.; 2],
            shield: 1.,
            ..default()
        };
        for group in components(model, factory_leads(model), 9, [5; 2], 50.) {
            let xf = l.frame(&pose, group.joint);
            let (floor, ceiling) = match group.joint {
                Joint::Original(_) => (motion::LOWER + 0.0025, motion::UPPER - 0.060),
                Joint::Spare(_) => (motion::UPPER + 0.0025, 1.05),
                Joint::Shield => (0.99, 1.215),
                _ => continue,
            };
            for p in group
                .parts
                .into_batches()
                .into_iter()
                .flat_map(|b| b.positions)
            {
                let v = xf.transform_point(Vec3::from_array(p));
                assert!(
                    (floor..ceiling).contains(&v.y),
                    "model {model}, part {:?} at {v:?} exceeds shelf",
                    group.part
                );
                let envelope = if group.joint == Joint::Shield {
                    0.320..0.388
                } else {
                    0.416..0.842
                };
                assert!(
                    envelope.contains(&v.z),
                    "model {model}, part {:?} at {v:?} exceeds tray depth {envelope:?}",
                    group.part
                );
            }
        }
    }
}

#[test]
fn impellers_turn_under_power_behind_stationary_guards() {
    let l = Layout::new(2);
    let angle = |i, seconds, powered| {
        let mut drive = motion::FanDrive::default();
        let mut pose = Pose {
            powered,
            ..default()
        };
        let initial = l.frame(&pose, Joint::Fan(i));
        drive.advance(l, &pose, i);
        pose.seconds = seconds;
        assert_eq!(target(2, &pose, Part::Fan), l.fan(0) + Vec3::Z * 0.045);
        assert_eq!(l.frame(&pose, Joint::Fan(i)), initial);
        assert_eq!(initial.translation, l.fan(i));
        drive.advance(l, &pose, i)
    };
    for head in 0..2 {
        assert_eq!(angle(head, 0., false), angle(head, 1., false));
        assert_ne!(angle(head, 0., true), angle(head, 1., true));
    }
    assert_ne!(angle(0, 1., true), angle(1, 1., true));
}

#[test]
fn cooling_follows_real_module_demand_and_coasts_on_service_time() {
    let l = Layout::new(2);
    let run = |status, load, travel, frames| {
        let mut pose = Pose {
            powered: true,
            module_status: [1, 1, 0],
            ..default()
        };
        let mut drive = motion::FanDrive::default();
        drive.advance(l, &pose, 0);
        pose.module_status[0] = status;
        pose.module_load[0] = load;
        pose.module_travel[0] = travel;
        for i in 1..=frames {
            pose.seconds = 0.1 * i as f32 / frames as f32;
            drive.advance(l, &pose, 0);
        }
        let current = drive.advance(l, &pose, 0);
        pose.powered = false;
        assert_eq!(current, drive.advance(l, &pose, 0));
        pose.seconds += 0.04;
        assert_ne!(current, drive.advance(l, &pose, 0));
        pose.seconds += 4.;
        let stopped = drive.advance(l, &pose, 0);
        pose.seconds += 1.;
        assert_eq!(stopped, drive.advance(l, &pose, 0));
        current.angle_between(Quat::IDENTITY)
    };
    let idle = run(1, 0., 0., 1);
    let high = run(1, 1., 0., 1);
    assert!(idle < high && high < run(2, 0., 0., 1));
    assert!((run(1, 1., 0., 24) - high).abs() < 0.0001);
    assert_eq!(idle, run(2, 1., 1., 1));
}

/// Inspect the rendered readout, including the distinction between a
/// fractional AC rating and an integer displayed by a high-power unit.
#[test]
fn proof_display_tracks_the_meter_and_power_state() {
    use bevy::mesh::VertexAttributeValues;
    use display::{Page, demand};
    fn digits(mesh: &Mesh) -> String {
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing proof display UVs")
        };
        uv.as_chunks::<4>()
            .0
            .iter()
            .filter(|quad| quad[0][1] * 1024. > 1023. && quad[0][0] * 1024. < 440.)
            .map(|quad| char::from(b'0' + (quad[0][0] * 1024. / 44.) as u8))
            .collect()
    }
    let mut pose = Pose {
        diagnostic: Diagnostic::Bench(0.5),
        ..default()
    };
    assert!(!Show::Test.enabled(&pose));
    pose.powered = true;
    assert!(Show::Test.enabled(&pose));
    assert_eq!(Page::from(pose.diagnostic), Page::Bench(50));
    assert_eq!((demand(0.), demand(0.5), demand(1.)), (0., 1., 0.));
    for (model, rating, expected) in [(1, 7.2, "72"), (2, 50., "500"), (4, 350., "350")] {
        let mesh = Page::from(pose.diagnostic).mesh(model, rating);
        assert_eq!(digits(&mesh), expected);
        let pos = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let middle = (Vec3::from_array(pos[0]) + Vec3::from_array(pos[2])) * 0.5;
        assert!(middle.distance(target(model, &pose, Part::Display)) < 0.0001);
        assert_eq!(
            target(model, &pose, Part::Reader),
            instruments::reader(model)
        );
    }
    // During real service the measured kW can be lower than both the
    // nameplate and the requested power, even halfway through a test.
    for (output_kw, expected) in [(31.2, "312"), (12.7, "127"), (0., "00")] {
        let page = Page::from(Diagnostic::Metered {
            progress: 0.5,
            output_kw,
            target_kw: 44.,
        });
        assert_eq!(digits(&page.mesh(2, 50.)), expected);
    }
    pose.diagnostic = Diagnostic::Failed;
    assert_eq!(pose.signal(), 3);
    pose.powered = false;
    assert_eq!(pose.signal(), 0);
    pose.powered = true;
    pose.diagnostic = Diagnostic::Service;
    assert!(!Show::Test.enabled(&pose));
}

/// Both the picking ray and the fist follow the handle while the real
/// casting pivots between its runners. The part on the shelf stays put.
#[test]
fn trial_fit_tracks_the_grip_and_leaves_a_rejected_cartridge_proud() {
    for model in 1..=MCS {
        let l = Layout::new(model);
        for head in 0..if dual(model) { 2 } else { 1 } {
            let rest = Pose::default();
            let seat = target(model, &rest, Part::Cassette(head));
            let shelf = target(model, &rest, Part::Spare(head));
            let mut pose = rest;
            pose.removed[head] = 1.;
            pose.short_seat[head] = 1.;
            pose.alignment[head] = 0.65;
            assert_eq!(target(model, &pose, Part::Spare(head)), shelf);
            pose.fitted[head] = 1.;
            let old = target(model, &pose, Part::Old(head));
            let mut previous = f32::NEG_INFINITY;
            for n in -10..=10 {
                let offset = n as f32 * 0.1;
                pose.alignment[head] = offset;
                let xf = l.frame(&pose, Joint::Spare(head));
                let grip = xf.transform_point(vec3(0., 0.021, 0.067));
                let delta = (grip - seat) / l.k;
                assert!(delta.z > 0.20 && delta.z < 0.25);
                assert!(delta.x > previous);
                previous = delta.x;
                // The handle sweeps further than the centre of the
                // casting because the face rolls and yaws.
                assert!((delta.x - offset * 0.0435).abs() < 0.001);
                assert_eq!(target(model, &pose, Part::Cassette(head)), grip);
                assert_eq!(target(model, &pose, Part::Spare(head)), grip);
                assert_eq!(target(model, &pose, Part::Old(head)), old);
                // Nose of the casting remains centred even at full throw.
                let rear = xf.transform_point(vec3(0., 0., -0.221));
                assert!((rear.x - seat.x).abs() < 0.004 * l.k);
            }
            pose.alignment[head] = 0.;
            // Even a clamped misfit keeps both amber flags showing. Its
            // residual gap remains inside the closed door and its seal.
            for proud in [0.16, 0.04] {
                pose.short_seat[head] = proud;
                let part = l.frame(&pose, Joint::Spare(head));
                let face = part.transform_point(vec3(0., 0., 0.078));
                assert!(face.z < l.front - 0.024);
                assert!(Show::Proud(head).enabled(&pose));
                assert!(!Show::Proud(1 - head).enabled(&pose));
            }
            pose.short_seat[head] = 0.;
            assert!(!Show::Proud(head).enabled(&pose));
            assert_eq!(target(model, &pose, Part::Cassette(head)), seat);
        }
    }
}

#[test]
fn retainer_pointer_sweeps_the_dial_while_the_captive_spring_compresses() {
    let l = Layout::new(2);
    for head in 0..2 {
        let mut pose = Pose::default();
        let still = target(l.model, &pose, Part::Retainer(1 - head));
        let home = target(l.model, &pose, Part::Retainer(head));
        let mut last = f32::INFINITY;
        for t in [0., 0.58, 0.71, 0.84, 1.] {
            pose.torque[head] = t;
            let lever = l.frame(&pose, Joint::Retainer(head));
            let cam = l.frame(&pose, Joint::Cam(head));
            let needle = lever.rotation.inverse() * cam.rotation * Vec3::Y;
            let reading = (-needle.x).atan2(needle.y);
            assert!((reading - motion::gauge_angle(t)).abs() < 0.0001);
            assert!(reading < last);
            last = reading;
            assert_eq!(lever.translation, cam.translation);
            let grip = target(l.model, &pose, Part::Retainer(head));
            assert_eq!(
                grip,
                lever.transform_point(vec3(-0.05 * motion::side(head), 0., 0.014))
            );
            assert!((home.z - grip.z - t * 0.0045).abs() < 0.0001);
            assert_eq!(target(l.model, &pose, Part::Retainer(1 - head)), still);
        }
        pose.retainers[head] = 1.;
        let free = target(l.model, &pose, Part::Retainer(head));
        assert!(free.y > home.y + 0.048);
        pose.torque[head] = 0.;
        assert_eq!(target(l.model, &pose, Part::Retainer(head)), free);
    }
}

#[test]
fn dc_slots_are_numbered_bottom_up_and_the_slides_follow_the_grip() {
    for (model, count) in [(1, 0), (2, 2), (3, 3), (4, 3), (5, 3)] {
        let l = Layout::new(model);
        let mut parts = Vec::new();
        rack::build(l, &mut parts);
        assert_eq!(l.modules(), count);
        let mut prior_y = l.cover().y;
        for i in 0..3 {
            let drawer = parts.iter().find(|g| g.joint == Joint::Module(i));
            let support = parts.iter().find(|g| g.joint == Joint::Slide(i));
            assert_eq!(drawer.is_some(), i < count);
            assert_eq!(support.is_some(), i < count);
            let Some(drawer) = drawer else { continue };
            assert_eq!(drawer.part, Some(Part::Module(i)));
            assert!(!drawer.parts.lcd.indices.is_empty());
            assert!(!drawer.parts.led.indices.is_empty());
            let first = drawer.ink.uvs[0];
            assert_eq!((first[0] * 1024.) as usize, 256 * i);
            assert_eq!((first[1] * 1024.) as usize, 287);
            let pose = Pose::default();
            let seated = target(model, &pose, Part::Module(i));
            assert!(seated.y > prior_y && seated.y < l.fan(0).y);
            prior_y = seated.y;
            // Average the two real grip rings, so a mesh-only offset
            // would also fail this test of the hand and click datum.
            let grip = &drawer.accent.positions;
            let center =
                grip.iter().copied().map(Vec3::from_array).sum::<Vec3>() / grip.len() as f32;
            for extent in [0., 0.3, 0.68, 1.] {
                let mut pulling = pose;
                pulling.module_travel[i] = extent;
                let travel = 0.280 * l.k * extent;
                let pull = target(model, &pulling, Part::Module(i));
                let slide = l.frame(&pulling, Joint::Slide(i));
                let drawer = l.frame(&pulling, Joint::Module(i));
                assert!(pull.distance(seated + Vec3::Z * travel) < 0.00001);
                assert!(pull.distance(drawer.transform_point(center)) < 0.00001);
                assert!(
                    slide
                        .translation
                        .distance(l.module_slot(i) + Vec3::Z * (travel * 0.5))
                        < 0.00001
                );
                let other = Part::Module((i + 1) % count);
                assert_eq!(target(model, &pulling, other), target(model, &pose, other));
                assert_eq!(
                    target(model, &pulling, Part::Rack),
                    target(model, &pose, Part::Rack)
                );
            }
        }
    }
}

/// Decode the actual glyphs and measure the lit part of the ten-cell
/// bar on all three displays, including a tripped slot with stale load.
#[test]
fn drawer_lamp_and_gauge_sample_only_their_own_live_load() {
    use power::Meter;
    let l = Layout::new(4);
    let mut pose = Pose {
        powered: true,
        module_status: [1, 2, 3],
        module_load: [1., 0.376, 0.8],
        ..default()
    };
    for (slot, lamp, actual) in [(0, 2, 100), (1, 1, 38), (2, 3, 0)] {
        let reading = Meter::from_pose(&pose, slot);
        assert_eq!(reading.lamp(), lamp);
        assert!(Show::Meter(slot).enabled(&pose));
        let mesh = reading.pixels(l);
        let mut digits = String::new();
        let mut lit = 0.;
        for (uv, xyz) in mesh
            .uvs
            .as_chunks::<4>()
            .0
            .iter()
            .zip(mesh.positions.as_chunks::<4>().0)
            .rev()
        {
            let u = (uv[0][0] * 1024.) as usize;
            let v = (uv[0][1] * 1024.) as usize;
            if v == 1023 && u < 440 {
                digits.push(char::from(b'0' + (u / 44) as u8));
            }
            if matches!(u, 460 | 778 | 796) {
                lit += xyz[1][0] - xyz[0][0];
            }
        }
        assert_eq!(digits, actual.to_string());
        let pct = 100. * lit / (0.90 * 0.279 * l.cover_width());
        assert!((pct - actual as f32).abs() < 0.001);
    }
    pose.module_travel[1] = 0.4;
    assert!(!Show::Meter(1).enabled(&pose));
    assert!(Show::Meter(0).enabled(&pose));
    pose.module_status[0] = 0;
    assert!(!Show::Meter(0).enabled(&pose));
    pose.powered = false;
    for i in 0..3 {
        assert!(!Show::Meter(i).enabled(&pose));
        assert_eq!(Meter::from_pose(&pose, i).lamp(), 0);
    }
}

#[test]
fn physical_heat_and_replacement_markers_survive_isolation() {
    use power::Markings;
    let l = Layout::new(4);
    let mut pose = Pose {
        module_status: [1, 2, 3],
        module_fresh: [true, false, false],
        module_travel: [0., 0., 1.],
        ..default()
    };
    for (slot, label) in [(0, 184), (1, 440), (2, 696)] {
        let marks = Markings::from_pose(&pose, slot);
        pose.powered = true;
        let energized = Markings::from_pose(&pose, slot);
        pose.powered = false;
        for (b, active) in [
            (marks.print(l, slot), energized.print(l, slot)),
            (marks.core_label(l, slot), energized.core_label(l, slot)),
        ] {
            assert!(
                b.uvs
                    .iter()
                    .any(|&[x, y]| (x * 1024.) as usize == label && (y * 1024.) as usize == 235)
            );
            assert_eq!(b.positions.len(), b.uvs.len());
            assert!(b.indices.iter().all(|&i| i < b.offset()));
            assert!(b.colors.iter().flatten().all(|&c| c.is_finite()));
            assert_eq!(b.uvs, active.uvs);
            assert_eq!(b.colors, active.colors);
        }
    }
}

#[test]
fn drawer_controls_clear_the_shelf_and_follow_the_selected_state() {
    for model in 2..=MCS {
        let l = Layout::new(model);
        let mut groups = Vec::new();
        power::build(l, &mut groups);
        for slot in 0..l.modules() {
            let rocker = groups
                .iter()
                .find(|g| g.joint == Joint::Control(slot))
                .unwrap();
            assert_eq!(rocker.part, Some(Part::ModuleControl(slot)));
            let ceiling = l.module_slot(slot).y + 0.484 * l.module_pitch() - 0.002;
            let mut pose = Pose::default();
            for (state, sign) in [(0, 1.), (1, -1.), (2, -1.), (3, 0.), (4, -1.)] {
                pose.module_status[slot] = state;
                for travel in [0., 1.] {
                    pose.module_travel[slot] = travel;
                    let xf = l.frame(&pose, Joint::Control(slot));
                    let side = xf.rotation * Vec3::X;
                    assert!((side.y - sign * 0.14).abs() < 0.001);
                    let finger = target(model, &pose, Part::ModuleControl(slot));
                    assert!((xf.translation - finger).length() < 0.0025);
                    if travel == 1. {
                        assert!(finger.z > l.front + 0.090);
                    }
                    for &p in &rocker.parts.steel.positions {
                        assert!(xf.transform_point(Vec3::from_array(p)).y < ceiling);
                    }
                }
            }
        }
    }
}

#[test]
fn worn_is_derated_and_does_not_claim_that_the_module_is_hot() {
    let l = Layout::new(2);
    let pose = Pose {
        powered: true,
        module_status: [4, 2, 0],
        module_load: [0.62, 0.62, 0.],
        ..default()
    };
    let worn = power::Meter::from_pose(&pose, 0);
    let hot = power::Meter::from_pose(&pose, 1);
    assert_eq!(worn.lamp(), 1);
    assert_eq!(worn.pixels(l).uvs, hot.pixels(l).uvs);
    let label = power::Markings::from_pose(&pose, 0).print(l, 0);
    let contains = |u, v| {
        label
            .uvs
            .iter()
            .any(|&[x, y]| (x * 1024.) as usize == u && (y * 1024.) as usize == v)
    };
    assert!(contains(696, 287));
    assert!(!contains(440, 235));
}

/// Pull a core through an entire swap on each physical rack. The outer
/// drawer and its control stay still. Check the metal itself against the
/// pocket, access opening and flexible loom, not just the hand anchor.
#[test]
fn module_core_lifts_clear_before_turning_and_returns_to_its_own_bed() {
    for model in 2..=MCS {
        let l = Layout::new(model);
        let loom = body::loom(l, 1.);
        let mut parts = Vec::new();
        power::build(l, &mut parts);
        for i in 0..l.modules() {
            let part = Part::ModuleCore(i);
            let core = parts.iter().find(|g| g.joint == Joint::Core(i)).unwrap();
            assert_eq!(core.part, Some(part));
            let mut pose = Pose::default();
            let closed = target(model, &pose, part);
            pose.module_swap[i] = 0.5;
            assert_eq!(target(model, &pose, part), closed);
            pose.module_swap[i] = 0.;
            pose.module_travel[i] = 1.;
            let home = l.frame(&pose, Joint::Core(i)).translation;
            let handle = target(model, &pose, Part::Module(i));
            let rocker = target(model, &pose, Part::ModuleControl(i));
            let pull = target(model, &pose, part);
            assert!(pull.distance(rocker) > 0.125 && pull.distance(handle) > 0.19);
            for step in 0..=80 {
                pose.module_swap[i] = step as f32 / 80.;
                let frame = l.frame(&pose, Joint::Core(i));
                assert_eq!(
                    target(model, &pose, part),
                    frame.transform_point(l.core_pull())
                );
                assert_eq!(target(model, &pose, Part::Module(i)), handle);
                assert_eq!(target(model, &pose, Part::ModuleControl(i)), rocker);
                match step {
                    0..=8 | 72..=80 => assert_eq!(target(model, &pose, part), pull),
                    16 | 64 => assert!(frame.translation.y > home.y + 0.11 * l.k),
                    36..=44 => {
                        assert!(frame.translation.z > home.z + 0.46 * l.k);
                        assert!(frame.translation.y < home.y - 0.41 * l.k);
                    }
                    _ => {}
                }
                for &p in &core.parts.steel.positions {
                    let at = frame.transform_point(Vec3::from_array(p));
                    assert!(at.z > l.front + 0.009 * l.k);
                    let from_bed = (at - home) / l.k;
                    if from_bed.y <= 0. && from_bed.z < 0.140 {
                        assert!(from_bed.y > -0.063);
                        assert!(from_bed.z.abs() < 0.056);
                        assert!((at.x - home.x).abs() < 0.215 * l.cover_width());
                    }
                }
                let half = vec3(0.212 * l.cover_width(), 0.0345 * l.k, 0.0545 * l.k);
                for &p in &loom {
                    let local = frame.rotation.inverse() * (p - frame.translation);
                    let offset = local + Vec3::Y * 0.0265 * l.k;
                    assert!((offset.abs() - half).max(Vec3::ZERO).length() > 0.0126 * l.k);
                }
            }
        }
    }
}

/// Cast from the rear along the probe axis. A terminal can be at the
/// correct coordinate and still be buried inside a front cassette rail.
fn occludes_terminal(batch: &Batch, frame: Transform, tip: Vec3) -> bool {
    batch.indices.as_chunks::<3>().0.iter().any(|face| {
        let [a, b, c] =
            face.map(|i| frame.transform_point(Vec3::from(batch.positions[i as usize])) - tip);
        if a.z.min(b.z).min(c.z) >= -0.0001 {
            return false;
        }
        let u = b - a;
        let v = c - a;
        let det = u.xy().perp_dot(v.xy());
        if det.abs() < 1e-10 {
            return false;
        }
        let x = v.xy().perp_dot(a.xy()) / det;
        let y = a.xy().perp_dot(u.xy()) / det;
        x >= 0. && y >= 0. && x + y <= 1. && a.z + x * u.z + y * v.z < -0.0001
    })
}

#[test]
fn voltage_contacts_are_recessed_in_the_stationary_rear_compartment() {
    for model in 1..=MCS {
        let layout = Layout::new(model);
        let block = test_block(model);
        let shapes = components(model, factory_leads(model), 1, [0; 2], 50.);
        let mouths = if layout.ac { 3 } else { 6 };
        for i in 0..mouths {
            let p = block.transform_point(terminal(model, i));
            assert!(p.z > -layout.front + 0.006 && p.z < 0.);
            assert!(p.y > layout.bottom && p.y < layout.top);
            // Look for the actual ring vertices, not just the projection
            // used by the hands. Neither door should own these collars.
            let on_ring = |v: &[f32; 3]| {
                let delta = Vec3::from_array(*v) - p;
                delta.z.abs() < 1e-5 && (delta.xy().length() - 0.010 * layout.k).abs() < 1e-5
            };
            let collars = |joint| {
                shapes
                    .iter()
                    .filter(|g| g.joint == joint)
                    .flat_map(|g| g.parts.enamel.positions.iter())
                    .filter(|v| on_ring(v))
                    .count()
            };
            assert!(collars(Joint::Frame) >= 6, "model {model} terminal {i}");
            assert_eq!(collars(Joint::Door) + collars(Joint::Rear), 0);
            let blocked = |rear| {
                let pose = Pose { rear, ..default() };
                shapes.iter().any(|g| {
                    if !matches!(g.joint, Joint::Rear | Joint::Frame | Joint::Original(_)) {
                        return false;
                    }
                    let frame = layout.frame(&pose, g.joint);
                    let parts = &g.parts;
                    [
                        &parts.rubber,
                        &parts.enamel,
                        &parts.steel,
                        &parts.glass,
                        &parts.wrap,
                    ]
                    .iter()
                    .any(|b| occludes_terminal(b, frame, p))
                })
            };
            assert!(
                blocked(0.),
                "model {model} terminal {i} exposed with the hatch closed"
            );
            assert!(
                !blocked(1.),
                "model {model} terminal {i} obstructed with the hatch open"
            );
        }
        for t in [0., 0.5, 1.] {
            let pose = Pose {
                door: 1. - t,
                rear: t,
                ..default()
            };
            let hinge = layout.rear_hinge();
            assert!(
                layout
                    .frame(&pose, Joint::Rear)
                    .transform_point(hinge)
                    .distance(hinge)
                    < 1e-5
            );
            assert_eq!(target(model, &pose, Part::Isolation), block.translation);
        }
    }
}

#[test]
fn every_dc_shell_has_a_reversible_intake_and_a_branch_per_drawer() {
    for model in 1..=MCS {
        let l = Layout::new(model);
        let groups = components(model, factory_leads(model), 3, [0; 2], 100.);
        assert!(groups.iter().any(|g| g.joint == Joint::Rear));
        for joint in [Joint::Filter, Joint::Guard, Joint::Brush] {
            assert_eq!(groups.iter().any(|g| g.joint == joint), !l.ac);
        }
        let levers = groups
            .iter()
            .filter(|g| matches!(g.joint, Joint::Branch(_)))
            .count();
        assert_eq!(levers, l.modules());
        if l.ac {
            continue;
        }
        for step in 0..=40 {
            let t = step as f32 / 40.;
            let p = Pose {
                rear: t,
                filter_travel: t,
                ..default()
            };
            let h = l.rear_hinge();
            assert!(l.frame(&p, Joint::Rear).transform_point(h).distance(h) < 1e-5);
            let points = contact(model, &p, Part::FilterMedia).unwrap();
            let center = (points[0] + points[1] + points[2] + points[3]) * 0.25;
            assert!(target(model, &p, Part::FilterMedia).distance(center) < 0.004);
            // The carrier cannot tip until the back has cleared the frame.
            if (points[0].y - points[2].y).abs() > 1e-5 {
                assert!(points.iter().all(|p| p.z > l.front));
            }
            assert!(points.iter().all(|p| p.x.abs() < 0.5 * l.width));
        }
        for i in 0..l.modules() {
            let hand = |state| {
                target(
                    model,
                    &Pose {
                        branch: [state; 3],
                        ..default()
                    },
                    Part::Branch(i),
                )
            };
            assert!(hand(1.).y > hand(0.).y && hand(0.).y > hand(-1.).y);
            assert!(hand(0.).z > -l.front && hand(0.).x.abs() < l.width * 0.5);
        }
        let dusty = |t| {
            cooling::Loading::from_pose(&Pose {
                filter_dust: [0.85; 3],
                filter_sweep: t,
                ..default()
            })
            .fold(l)
        };
        let clean = cooling::Loading::default().fold(l);
        let cleared = dusty(Some(1.));
        assert_eq!(cleared.colors, clean.colors);
        assert_eq!(cleared.positions, clean.positions);
        assert!(dusty(None).indices.len() > dusty(Some(0.5)).indices.len());
        assert!(dusty(Some(0.5)).indices.len() > clean.indices.len());
    }
}

#[test]
fn knocking_a_pleat_keeps_touch_mesh_glove_and_particles_on_the_same_section() {
    for model in 2..=MCS {
        let layout = Layout::new(model);
        let resting = Pose {
            filter_travel: 1.,
            ..default()
        };
        let mut right: Option<Vec3> = None;
        for i in 0..3 {
            let pleats = Part::Pleats(i);
            let target_at_rest = target(model, &resting, pleats);
            let corners = contact(model, &resting, pleats).unwrap();
            assert!(corners[0].midpoint(corners[2]).distance(target_at_rest) < 0.001);
            if let Some(edge) = right {
                assert!(corners[0].distance(edge) < 0.00001);
            }
            right = Some(corners[1]);

            let strike = |t| Pose {
                knock: Some((i, t, 0.52)),
                ..resting
            };
            assert!(!Show::Dust.enabled(&strike(0.18)));
            assert!(Show::Dust.enabled(&strike(0.52)));
            assert!(!Show::Dust.enabled(&strike(1.)));
            let pressed = target(model, &strike(0.26), pleats);
            let axis = layout.frame(&resting, Joint::Filter).rotation * Vec3::Y;
            assert!((pressed - target_at_rest).dot(axis) < -0.004);
            assert_eq!(target(model, &strike(0.88), pleats), target_at_rest);

            let puff = |t| {
                cooling::Puff::from_pose(&strike(t))
                    .unwrap()
                    .particles(layout)
            };
            let first = puff(0.31);
            let peak = puff(0.52);
            assert_eq!(
                peak.positions,
                puff(0.52).positions,
                "pause must freeze the burst"
            );
            assert_ne!(peak.positions, first.positions);
            assert!(peak.colors.iter().any(|c| c[3] > 0.45));
            assert!(peak.colors.iter().all(|c| (0.0..=1.).contains(&c[3])));
            let centre =
                first.positions.iter().map(|v| v[0]).sum::<f32>() / first.positions.len() as f32;
            assert!((centre - layout.section(i).x).abs() < 0.03);
            assert!(puff(1.).colors.iter().all(|c| c[3] < 0.001));
        }
    }
}
