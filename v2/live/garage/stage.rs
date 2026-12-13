//! Live site geometry and camera. No duplicate scene or time scale.
use super::*;
use kilowatt_tycoon::resources::{SiteArchetype, SiteGrid, SiteState, TileContent};

#[derive(Component)]
pub(in crate::live) struct Mechanic;
#[derive(Component)]
pub(super) struct Barriers;
#[derive(Component)]
pub(super) struct Lamp;

#[derive(SystemParam)]
pub(in crate::live) struct Models<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    mats: ResMut<'w, Assets<StandardMaterial>>,
    assets: Res<'w, AssetServer>,
    kit: crate::live::operators::Models<'w>,
}

impl Models<'_> {
    pub(super) fn ready_for_handover(&self) -> bool {
        self.kit.service_ready()
    }
    pub(super) fn mount(&mut self, commands: &mut Commands, s: &Session) {
        let Self {
            meshes,
            mats,
            assets,
            kit,
        } = self;
        commands
            .spawn((
                s.bay,
                ChildOf(s.root),
                cabinet::Pose::default(),
                Visibility::default(),
                Name::new("Service cabinet"),
            ))
            .with_children(|p| {
                cabinet::spawn(
                    p,
                    meshes,
                    mats,
                    assets,
                    s.model,
                    s.leads,
                    s.number,
                    s.work().revision,
                    s.rating,
                );
                panel::disconnect_label(p, meshes, mats, assets, s);
            });
        commands
            .spawn((
                s.distribution,
                ChildOf(s.root),
                panel::Pose::default(),
                Visibility::default(),
                Name::new("Lot distribution"),
            ))
            .with_children(|p| {
                let numbers: Vec<_> = s.breakers.iter().map(|&(n, _)| n).collect();
                panel::spawn(
                    p,
                    meshes,
                    mats,
                    assets,
                    &numbers,
                    s.panel_layout(),
                    &s.electrical,
                )
            });
        commands
            .spawn((
                s.barriers(),
                ChildOf(s.root),
                Barriers,
                Visibility::Hidden,
                Name::new("Service barriers"),
            ))
            .with_children(|p| panel::barriers(p, meshes, mats, assets, s.berth));
        commands.spawn((
            ChildOf(s.root),
            Lamp,
            PointLight {
                color: Color::srgb(1., 0.964, 0.9),
                intensity: 2950.,
                radius: 0.21,
                range: 3.7,
                shadow_maps_enabled: false,
                ..default()
            },
            s.bay,
        ));
        if kit.service_ready() {
            hands::spawn(commands, s.root, kit, meshes, mats);
        }
    }
}

/// One site, one service pad. Coordinates are in the authored TMX grid.
/// The twin bay rows have a service gap. The two street lots use the
/// verge, and the marina faces inland from the centre of the quay.
pub(in crate::live) fn panel_at(
    scene: &Scene,
    site: &SiteState,
    board: panel::Layout,
    floor: &mut host::walk::Floor,
) -> Transform {
    use SiteArchetype::*;
    let (x, y, south) = match site.archetype {
        ParkingLot => (7., 3., false),
        Curbside => (4.5, 1.5, false),
        GasStation => (3., 0., false),
        FleetDepot => (13.5, 16.5, true),
        ScooterHub => (14.5, 11., true),
        Marina => (11.5, 13., true),
        Frostpeak => (3.5, 8., true),
        Dirtworks => (3., 11., true),
    };
    let point = |x, y| scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
    let mut center =
        point(0, 0) + (point(1, 0) - point(0, 0)) * x + (point(0, 1) - point(0, 0)) * y;
    center.y = floor.height(center.xz());
    let pose = Transform::from_translation(center).with_rotation(if south {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(std::f32::consts::PI)
    });
    // A custom build can occupy an authored verge. Never put the board
    // through a purchased transformer or outside a smaller custom map.
    let fits = |at: Transform| {
        let point = |x, z| at.transform_point(vec3(x, 0., z)).xz();
        let reach = board.width() * 0.5 + 0.22;
        [-0.38, 0., 0.44, 1.16, 1.56]
            .into_iter()
            .all(|z| floor.clear(point(-reach, z), point(reach, z)))
    };
    let at = if fits(pose) {
        pose
    } else {
        site.grid
            .iter_tiles()
            .filter(|(_, t)| {
                matches!(
                    t.content,
                    TileContent::Empty | TileContent::Grass | TileContent::Dock
                )
            })
            .map(|((i, j), _)| {
                let mut p = point(i, j);
                p.y = floor.height(p.xz());
                Transform::from_translation(p).with_rotation(pose.rotation)
            })
            .filter(|&at| fits(at))
            .min_by(|a, b| {
                let da = a.translation.distance_squared(center);
                let db = b.translation.distance_squared(center);
                da.total_cmp(&db)
                    .then_with(|| a.translation.x.total_cmp(&b.translation.x))
                    .then_with(|| a.translation.z.total_cmp(&b.translation.z))
            })
            .unwrap_or(pose)
    };
    floor.service_pad(at, board.width());
    at
}

// Frame the entire trip in the usable part of the screen. Travel is
// predominantly horizontal on wide displays. On portrait phones, fit the
// endpoints in depth as well as height: the near one is enlarged.
fn overview(a: Vec3, b: Vec3, aspect: f32) -> (f32, f32, f32) {
    let d = b - a;
    let yaw = if d.length() < 8. || aspect < 1.15 {
        -0.27
    } else {
        let side = if d.x < 0. { -d } else { d };
        (-side.z).atan2(side.x)
    };
    let pitch = 0.86;
    let rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch);
    let half = (rotation.inverse() * d).abs() * 0.5;
    let fit = ((half.x + 2.65) / aspect.max(0.2)).max(half.y + 2.72);
    (yaw, pitch, (half.z + fit / 0.265 + 1.8).max(16.))
}

pub(super) fn is_berth(site: &SiteState, pad: (i32, i32)) -> bool {
    site.grid
        .get_tile(pad.0, pad.1)
        .and_then(|tile| tile.linked_parking_bay)
        .or_else(|| site.grid.charger_bay_for_pad(pad.0, pad.1))
        .is_some_and(|(x, y)| site.grid.get_content(x, y) == TileContent::BoatSlip)
}

// Boat slips have no road apron. A narrow folding gate sits on the
// quay, across the entrance to the finger beside this boat.
fn barrier_offset(berth: bool) -> Transform {
    if berth {
        Transform::from_xyz(2.19, 0., 1.035)
    } else {
        Transform::from_xyz(0., 0., 4.82)
    }
}

fn stand_at(base: Transform) -> Vec2 {
    base.transform_point(vec3(0.12, 0., 1.18)).xz()
}

/// Full-body views. All other working views use the close-up gloves.
enum StationShot {
    Front,
    Barriers,
    Panel,
    Rear,
    Interior,
}

/// The last step from the cart handle to the controls runs alongside
/// player input. A new trip can leave from any point in this stride.
pub(super) struct Approach {
    start: Transform,
    end: Transform,
    progress: f32,
}

#[cfg(test)]
pub(in crate::live) fn verify_service_routes(scene: &Scene, site: &SiteState) {
    let n = site.grid.get_parking_bays().len();
    let layout = panel::Layout {
        site: site.archetype,
        schedule: Board::new(n, n, 0),
        lineup: true, // Check the widest enclosure on each property.
    };
    let mut floor = host::walk::Floor::new(scene, site);
    let board = panel_at(scene, site, layout, &mut floor);
    let control = stand_at(board);
    let locker = crate::live::cart::Stop::locker(scene, site).feet;
    let entrance = host::entrance(scene, site).xz();
    assert!(
        floor.path(entrance, locker).is_some(),
        "locker at {} {locker:?}",
        site.name
    );
    let name = &site.name;
    let pads = site.grid.get_charger_bays();
    assert_eq!(pads.len(), n);
    for (i, j, _) in pads {
        let pad = site
            .grid
            .get_tile(i, j)
            .unwrap()
            .linked_charger_pad
            .unwrap();
        let bay = equipment::mounting(scene, site, pad);
        let charger = stand_at(bay);
        let berth = is_berth(site, pad);
        assert_eq!(berth, site.grid.get_content(i, j) == TileContent::BoatSlip);
        if berth {
            let gate = bay.mul_transform(barrier_offset(true));
            for x in [-0.84, 0., 0.84] {
                let back = gate.transform_point(vec3(x, 0., -0.34)).xz();
                let front = gate.transform_point(vec3(x, 0., 0.34)).xz();
                assert!(floor.clear(back, front), "wet gate at {name} {pad:?}");
            }
        }
        // Test the actual round trip, including the narrower gate on a finger.
        let gate = bay.mul_transform(barrier_offset(berth));
        let half = panel::barrier_half_size(berth);
        let mut marked = floor.clone();
        marked.barricade(gate, half);
        for (a, b) in [
            (control, charger),
            (charger, control),
            (locker, charger),
            (charger, locker),
        ] {
            for (route_floor, barriers) in [(&floor, false), (&marked, true)] {
                let mut prev = a;
                let path = route_floor.path(a, b).unwrap_or_else(|| {
                    panic!("no service route at {name}, {pad:?}, {a:?} to {b:?} with gate {gate:?}")
                });
                for next in path.into_iter().rev() {
                    assert!(
                        route_floor.clear(prev, next),
                        "{name} crossed an obstacle, {pad:?}"
                    );
                    if barriers {
                        let samples = (prev.distance(next) / 0.05).ceil().max(1.) as usize;
                        for t in 0..=samples {
                            let p = prev.lerp(next, t as f32 / samples as f32);
                            let local =
                                gate.rotation.inverse() * (vec3(p.x, 0., p.y) - gate.translation);
                            assert!(
                                (local.xz().abs() - half).max_element() > 0.25,
                                "{name} clipped the gate near {pad:?} at {p:?}"
                            );
                        }
                    }
                    prev = next;
                }
                assert!(prev.distance(b) < 0.01);
            }
        }
        for aspect in [0.72, 1., 1.5, 2.2] {
            let (a, b) = (board.translation, bay.translation);
            let (yaw, pitch, distance) = overview(a, b, aspect);
            let center = a.midpoint(b).with_y(0.85);
            let view = (Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)).inverse();
            for p in [a, b] {
                for h in [0., 2.2] {
                    let d = view * (p + Vec3::Y * h - center);
                    let projected =
                        vec2(d.x / aspect, d.y).abs() / ((distance - d.z) * (0.63f32 * 0.5).tan());
                    assert!(
                        projected.max_element() < 0.91,
                        "{name} {pad:?} {aspect} {projected:?}"
                    );
                }
            }
        }
    }
}

fn eased(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Session {
    pub(super) fn arrive(&mut self, loc: Location) {
        self.order.work.arrive(loc);
        self.route_to = None;
        self.frame();
        let (base, offset) = match loc {
            Location::Bay if self.work().off => (self.bay, vec3(-0.83, 0., 1.18)),
            Location::Bay => (self.bay, vec3(-0.51, 0., 1.01)),
            Location::Panel => (self.distribution, vec3(-0.79, 0., 1.18)),
        };
        let start = self.worker_pose;
        let mut feet = base.transform_point(offset).xz();
        if !self.floor.clear(start.translation.xz(), feet) {
            feet = start.translation.xz();
        }
        let face = base.translation.xz() - feet;
        let end = Transform::from_xyz(feet.x, self.floor.height(feet), feet.y)
            .with_rotation(Quat::from_rotation_y(face.x.atan2(face.y)));
        self.approach = Some(Approach {
            start,
            end,
            progress: 0.,
        });
    }

    fn settle(&mut self, dt: f32) {
        let Some(step) = &mut self.approach else {
            return;
        };
        // An immediate display tap can start before the feet have settled.
        // Square up in time for contact without delaying the button.
        let tapping =
            self.order.work.last == Some(Action::Suspend) && self.order.work.remaining > 0.;
        step.progress += dt / if tapping { 0.22 } else { 0.46 };
        let t = eased(step.progress);
        self.worker_pose.translation = step.start.translation.lerp(step.end.translation, t);
        self.worker_pose.rotation = step
            .start
            .rotation
            .slerp(step.end.rotation, eased(step.progress * 1.38));
        if t >= 1. {
            self.approach = None;
        }
    }

    pub(super) fn barriers(&self) -> Transform {
        let mut pose = self.bay.mul_transform(barrier_offset(self.berth));
        pose.translation.y = self.floor.height(pose.translation.xz());
        pose
    }

    pub(super) fn walk(&mut self, dt: f32, input: &Input, drivers: &Query<&Driver>) {
        let Some(loc) = self.work().walking else {
            self.settle(dt);
            return;
        };
        self.approach = None;
        let base = if loc == Location::Bay {
            self.bay
        } else {
            self.distribution
        };
        let here = self.worker_pose.translation.xz();
        let goal = stand_at(base);
        let new_trip = self.route_to != Some(loc);
        if new_trip {
            self.travel = host::walk::Travel::new(host::walk::Travel::REPAIR);
        }
        self.travel.cut = false;
        let midpoint = self.travel.midpoint(dt);
        self.route_check -= dt;
        if new_trip || midpoint || self.route_check <= 0. {
            let mut walk = self.floor.clone();
            if self.work().barriers {
                walk.barricade(self.barriers(), panel::barrier_half_size(self.berth));
            }
            walk.traffic(&input.traffic, drivers, &input.handling);
            if new_trip || midpoint || self.path.last().is_none_or(|&p| !walk.clear(here, p)) {
                self.path = walk.path(here, goal).unwrap_or_default();
                self.route_to = Some(loc);
                let distance = host::walk::length(here, &self.path);
                let covered = if new_trip {
                    0.
                } else {
                    self.route_length - self.distance_left
                };
                self.route_length = covered + distance;
                self.distance_left = distance;
            }
            self.route_check = 0.24;
        }
        if self.path.is_empty() {
            // A vehicle can briefly seal an aisle. Keep the trip pending,
            // including during pack-up. Never substitute a straight line.
            return;
        }
        let speed = if self.work().tech {
            host::WALK_SPEED
        } else {
            host::walk::service_speed(self.distance_left)
        };
        let budget = self.travel.budget(
            dt,
            self.distance_left,
            speed,
            host::walk::TravelView::Garage,
        );
        let next = host::walk::step(here, &mut self.path, budget);
        self.distance_left = (self.distance_left - budget).max(0.);
        let heading = if self.travel.cut {
            self.path.last().copied().unwrap_or(goal) - next
        } else {
            next - here
        };
        let facing = if heading.length_squared() > 1e-6 {
            Quat::from_rotation_y(heading.x.atan2(heading.y))
        } else {
            self.worker_pose.rotation
        };
        self.worker_pose.rotation = if self.travel.cut {
            facing
        } else {
            self.worker_pose
                .rotation
                .slerp(facing, 1. - (-11. * dt).exp())
        };
        self.worker_pose.translation = vec3(next.x, self.floor.height(next), next.y);
        if self.path.is_empty() {
            self.arrive(loc);
        }
    }

    pub(super) fn poses(&self) -> (cabinet::Pose, panel::Pose) {
        let w = self.moving();
        let b = self.starting_pose();
        let t = if w.last == Some(Action::Switch) {
            panel::stroke(w.progress())
        } else {
            eased((w.progress() - 0.23) / 0.55)
        };
        let blend = |was: bool, yes: bool| {
            if was == yes {
                f32::from(yes)
            } else if yes {
                t
            } else {
                1. - t
            }
        };
        let pair =
            |f: fn(Slot) -> bool| std::array::from_fn(|i| blend(f(b.slots[i]), f(w.slots[i])));
        let focus = if self.fatal() || self.paused {
            None
        } else if w.remaining > 0. {
            w.last.and_then(|a| self.spot(ButtonAction::Do(a)))
        } else {
            self.hot
                .map(|t| t.point)
                .or_else(|| self.suggested_spot().and_then(|a| self.spot(a)))
        };
        let cut = std::array::from_fn(|i| self.cut && w.quote.target == i);
        use cabinet::Diagnostic as D;
        let diagnostic = match (w.last, w.remaining > 0.) {
            (Some(Action::Startup), true) => D::Startup(w.progress()),
            (Some(Action::LoadTest), true) => match w.pulse {
                Some(pulse) => D::Metered {
                    progress: w.progress(),
                    output_kw: pulse.output_kw,
                    target_kw: pulse.target_kw,
                },
                None => D::Bench(w.progress()),
            },
            _ => match w.test {
                Test::Pending if self.primary() == Some(ButtonAction::Do(Action::Startup)) => {
                    D::Startup(0.)
                }
                Test::Pending => D::Service,
                Test::Startup => D::Started,
                Test::Loaded => D::Passed,
                Test::Failed(_) => D::Failed,
            },
        };
        let module = |i| {
            if w.remaining > 0.
                && matches!(
                    w.last,
                    Some(Action::ModuleSwitch(_) | Action::ReplaceModule(_))
                )
                && t < 0.55
            {
                b.power.rack.modules[i]
            } else {
                w.power.rack.modules[i]
            }
        };
        let sweeping = w.last == Some(Action::CleanFilter) && w.remaining > 0.;
        let knock = match w.last {
            Some(Action::KnockFilter(i)) if w.remaining > 0. => {
                let loose = b.power.rack.filter.loose(i);
                Some((
                    i,
                    w.progress(),
                    (loose - w.power.rack.filter.loose(i)).max(0.) as f32,
                ))
            }
            _ => None,
        };
        let swap = if w.last == Some(Action::ReplaceFilter) && w.remaining > 0. {
            w.progress()
        } else {
            0.
        };
        let original = sweeping
            || knock.is_some_and(|(_, t, _)| t < 0.26)
            || (0.0..0.5).contains(&swap) && swap > 0.;
        let filter = (if original { b } else { w }).power.rack.filter;
        let mut pose = cabinet::Pose {
            spare: std::array::from_fn(|i| {
                w.tech
                    || w.slots[i].purchased
                    || (self.repair_tray().is_some()
                        && i == w.head
                        && self
                            .delivery
                            .stock
                            .has(kilowatt_tycoon::resources::Spare::Cable))
            }),
            rear: w.measuring().map_or_else(
                || blend(b.power.rear_open, w.power.rear_open),
                |m| eased((m.hatch() - 0.16) / 0.66),
            ),
            guard: blend(b.power.guard_up, w.power.guard_up),
            branch: std::array::from_fn(|i| {
                let setting = |w: &Work| {
                    let m = w.power.rack.modules[i];
                    if m.tripped {
                        0_f32
                    } else if m.isolated {
                        -1.
                    } else {
                        1.
                    }
                };
                let turn = eased(((t - 0.30) / 0.39).clamp(0., 1.));
                setting(b) + (setting(w) - setting(b)) * turn
            }),
            filter_travel: blend(b.power.filter_out, w.power.filter_out),
            filter_sweep: sweeping.then_some(w.progress()),
            filter_dust: filter.zones.map(|v| v as f32),
            embedded: filter.embedded as f32,
            knock,
            filter_swap: swap,
            module_swap: std::array::from_fn(|i| {
                if w.remaining > 0. && w.last == Some(Action::ReplaceModule(i)) {
                    w.progress()
                } else {
                    0.
                }
            }),
            module_travel: std::array::from_fn(|i| {
                blend(b.power.drawer == Some(i), w.power.drawer == Some(i))
            }),
            module_status: std::array::from_fn(|i| {
                let m: kilowatt_tycoon::components::PowerModule = module(i);
                if m.tripped {
                    3
                } else if m.isolated {
                    0
                } else if m.limited {
                    2
                } else if m.worn() {
                    4
                } else {
                    1
                }
            }),
            module_load: std::array::from_fn(|i| {
                let rated = w.power.spec.slot_kw(module(i));
                if rated > 0. && w.power.spec.count > i {
                    (self.module_kw[i] / rated).clamp(0., 1.)
                } else {
                    0.
                }
            }),
            module_fresh: std::array::from_fn(|i| module(i).revision > 0),
            diagnostic,
            door: blend(b.door, w.door),
            shield: blend(b.shield_out, w.shield_out),
            retainers: pair(|s| s.loose),
            guide: pair(|s| s.free),
            removed: pair(|s| s.assembly != Assembly::Original),
            fitted: pair(|s| s.assembly == Assembly::Replacement),
            short_seat: pair(|s| s.proud),
            torque: [0.; 2],
            alignment: [0.; 2],
            cut,
            upgraded: w.stock,
            original_upgraded: w.guides,
            powered: w.powered(),
            tested: w.tested() && w.remaining == 0.,
            seconds: w.elapsed,
            finish: w.finish,
            focus: match focus {
                Some(Point::Equipment(part)) => Some(part),
                _ => None,
            },
        };
        self.precision_pose(&mut pose);
        if let Some((i, t)) = self.catch {
            // The rails give a few millimetres against a closed retainer.
            let give = 0.012 * (t * std::f32::consts::PI / 0.34).sin().max(0.);
            if w.slots[i].assembly == Assembly::Replacement {
                pose.fitted[i] -= give;
            } else {
                pose.removed[i] += give;
            }
            pose.focus = Some(if w.slots[i].loose {
                cabinet::Part::Guide(i)
            } else {
                cabinet::Part::Retainer(i)
            });
        }
        let panel = panel::Pose {
            door: blend(b.directory, w.directory),
            selected: self.breaker_index(w.circuit),
            layout: self.panel_layout(),
            load: 0.,
            output_kw: 0.,
            drawing: 0,
            unpowered: 0,
            chosen: self.chosen || w.off,
            off: blend(b.off, w.off),
            trip: blend(b.local_trip, w.local_trip),
            lock: blend(b.lock, w.lock),
            tag: blend(b.tag, w.tag),
            seconds: w.elapsed,
            owner: (!w.tech).then_some(self.worker),
        };
        (pose, panel)
    }

    pub(super) fn world(&self, point: Point, pose: &cabinet::Pose, d: &panel::Pose) -> Vec3 {
        match point {
            Point::Equipment(part) => self
                .bay
                .transform_point(cabinet::target(self.model, pose, part)),
            Point::Directory(part) => self.distribution.transform_point(panel::target(d, part)),
            Point::Barricade => self.barriers().transform_point(vec3(0., 0.95, 0.)),
            Point::Panel => self.distribution.transform_point(vec3(0., 1.52, 0.31)),
            Point::Cart => self
                .delivery
                .parked
                .cart
                .transform_point(vec3(0., 0.85, 0.)),
            Point::Cabinet => self.bay.transform_point(vec3(0., 1.24, 0.29)),
        }
    }

    pub(in crate::live) fn show_worker(&self) -> bool {
        !self.briefing
            && !self.fatal()
            && (self.travelling()
                || self.placing()
                || self.wide
                || self.locating()
                || self.station_shot().is_some())
    }

    /// Keep the operator and the lens in the same shot. During a drag the
    /// player still owns the outside view until they commit the gesture.
    fn station_shot(&self) -> Option<StationShot> {
        use StationShot::*;
        let w = self.work();
        if self.parking().is_some() {
            return Some(Front);
        }
        if self.briefing
            || self.travelling()
            || self.detail.is_some()
            || self.tool.is_some()
            || w.status != Status::Working
            || w.measuring().is_some()
            || w.remaining > 0. && !matches!(w.last, Some(Action::Suspend | Action::Barriers))
        {
            return None;
        }
        if w.location == Location::Panel {
            return (!w.directory).then_some(Panel);
        }
        if self.at_test_bay() {
            return Some(Rear);
        }
        if w.door {
            return (self.model != 1
                && !w.shield_out
                && !self.behind()
                && !self.cooling_open()
                && !self.rack_open())
            .then_some(Interior);
        }
        if w.test != Test::Pending || w.serviced() && !w.off {
            return None;
        }
        if w.suspended
            && !w.off
            && !self.empty_at_bay()
            && !(w.last == Some(Action::Suspend) && w.remaining > 0.)
        {
            Some(Barriers)
        } else {
            Some(Front)
        }
    }

    pub(in crate::live) fn display_press(&self) -> Option<(Vec3, f32)> {
        let w = self.work();
        if w.last != Some(Action::Suspend) || w.remaining <= 0. || w.tech || !self.show_worker() {
            return None;
        }
        let screen = cabinet::target(
            self.model,
            &cabinet::Pose::default(),
            cabinet::Part::Display,
        );
        let t = w.progress();
        Some((
            self.bay.transform_point(screen),
            eased(t / 0.48) * eased((1. - t) / 0.38),
        ))
    }

    fn lens(
        &self,
        fit: f32,
        window: &Window,
        scale: f32,
        pose: &cabinet::Pose,
        dir: &panel::Pose,
    ) -> Orbit {
        let w = self.work();
        let panel = w.location == Location::Panel;
        let rect = overlay::canvas(window, scale, self);
        let aspect = rect.width().max(1.) / rect.height().max(1.);
        let outer = if self.model == 1 {
            0.89
        } else if self.model == 2 {
            1.
        } else {
            1.13
        };
        let test = matches!(w.last, Some(Action::LoadTest | Action::Startup)) && w.remaining > 0.;
        let startup = self.primary() == Some(ButtonAction::Do(Action::Startup));
        let (base, focus, angle, pitch, distance, min_aspect) = if self.wide {
            // Frame the property beside the work card, even when the
            // cabinet and panel are on the same pad.
            (
                Transform::IDENTITY,
                Vec3::ZERO,
                -0.28,
                0.82,
                Orbit::lot_distance(self.lot_extent, aspect),
                0.,
            )
        } else if self.placing() {
            let a = self.delivery.parked.cart.translation;
            let b = self.bay.translation;
            let (yaw, pitch, dist) = overview(a, b, aspect);
            let dist = if a.distance(b) < 7. {
                ((a.distance(b) + 2.0) * 1.44).max(7.4)
            } else {
                dist
            };
            (
                Transform::IDENTITY,
                a.midpoint(b).with_y(0.75),
                yaw,
                pitch,
                dist,
                1.,
            )
        } else if self.fatal() || self.locating() {
            let a = self.bay.translation;
            let b = self.distribution.translation;
            let (yaw, pitch, range) = overview(a, b, aspect);
            (
                Transform::IDENTITY,
                a.midpoint(b).with_y(0.85),
                yaw,
                pitch,
                range,
                0.,
            )
        } else if let Some(run) = &self.delivery.run
            && run.to.address == kilowatt_tycoon::resources::CartStop::Locker
            && !run.fetching()
            && self.worker_pose.translation.xz().distance(run.to.feet) < 1.6
        {
            // Look across the open side of the cart as it comes to rest.
            // Keep the rack, the glove and both shelves in the same shot.
            let locker = run.to.counter().translation;
            let cart = run.to.cart.translation;
            (
                Transform::IDENTITY,
                locker.midpoint(cart) + vec3(0.13, 1.02, -0.13),
                0.98,
                0.33,
                4.65,
                1.03,
            )
        } else if let Some(shot) = self.station_shot() {
            match shot {
                // Lower the lens as the wheels turn. Keep the display
                // clear above the hand and the cases beside the worker.
                StationShot::Front => (self.bay, vec3(0.14, 0.98, 0.54), 0.26, 0.25, 4.65, 1.14),
                StationShot::Barriers => (self.bay, vec3(0., 0.72, 2.42), -0.43, 0.54, 9.42, 1.24),
                StationShot::Panel => {
                    let b = self.panel_layout();
                    (
                        self.distribution,
                        vec3(-0.11, b.center() - 0.16, 0.52),
                        0.27,
                        0.19,
                        4.75,
                        (b.width() + 0.64) / 2.55,
                    )
                }
                // Show both the returning operator and the test hatch.
                StationShot::Rear => (self.bay, vec3(-0.12, 1.01, 0.08), -2.29, 0.23, 4.16, 1.15),
                StationShot::Interior => (
                    self.bay,
                    vec3(0.04, 0.99 * outer, 0.25),
                    0.26,
                    0.13,
                    3.49 * outer,
                    1.28,
                ),
            }
        } else if self.travelling() {
            let dest = if let Some(h) = &self.delivery.run {
                let p = h.goal();
                Transform::from_xyz(p.x, 0., p.y)
            } else if w.walking == Some(Location::Bay) {
                self.bay
            } else {
                self.distribution
            };
            let offset = (dest.translation - self.worker_pose.translation).clamp_length_max(3.8);
            // Look out toward the sidewalk on entry so the EV sign is
            // behind the worker, then ease over to the usual service side.
            let at = self.worker_pose.translation;
            let entry = 1. - eased((at.x + self.lot_extent.x) / 7.);
            let p = at + offset * 0.18 + Vec3::Y * 0.88;
            if self
                .delivery
                .run
                .as_ref()
                .is_some_and(|h| h.approaching_bay())
            {
                // The opposite row faces away from the entrance. Pick
                // up the final push on the cart side of the charger.
                let follow = Transform::from_translation(p).with_rotation(self.bay.rotation);
                (follow, Vec3::ZERO, -0.36, 0.64, 8.1, 1.)
            } else if self.delivery.run.is_none() && w.walking != Some(w.location) {
                // Follow from the working side of each station. Switch
                // sides at the existing travel cut rather than orbiting
                // through the back of the board at the last step.
                let arriving = self
                    .travel
                    .progress(self.distance_left, self.route_length, w.tech)
                    >= 0.5;
                let station = if arriving {
                    w.walking
                } else {
                    Some(w.location)
                };
                let (base, angle) = if station == Some(Location::Panel) {
                    (self.distribution, 0.32)
                } else {
                    (self.bay, -0.67)
                };
                let follow = Transform::from_translation(p).with_rotation(base.rotation);
                (follow, Vec3::ZERO, angle, 0.59, 7.55, 1.)
            } else if let Some(h) = &self.delivery.run
                && h.to.address == kilowatt_tycoon::resources::CartStop::Locker
                && h.pushing()
                && (0.24..0.72).contains(&h.progress())
            {
                // Track the detour from the side before cutting to the rack.
                (Transform::IDENTITY, p, 0.58, 0.38, 6.2, 1.)
            } else {
                (Transform::IDENTITY, p, -0.36 + entry * 1.19, 0.64, 8.1, 1.)
            }
        } else if self.at_test_bay() {
            // Follow the latch as the worker opens the rear hatch, then
            // frame the fixed test barrier, proving source and meter together.
            let rear = std::f32::consts::PI;
            let block = cabinet::test_block(self.model);
            let open = w.measuring().is_some_and(|m| m.kit_out());
            if open {
                let side = panel::kit::meter(self.model).x.signum();
                (
                    self.bay,
                    block.transform_point(vec3(side * 0.050, 0.052, 0.035)),
                    rear - side * 0.09,
                    0.105,
                    0.555,
                    1.12,
                )
            } else {
                let ac = self.model == 1;
                let center = if ac { 1.10 } else { 0.905 };
                let focus = vec3(-pose.rear * 0.10 * outer, center, block.translation.z);
                (
                    self.bay,
                    focus,
                    rear - 0.15,
                    0.125,
                    if ac { 1.18 } else { 2.45 * outer },
                    1.14,
                )
            }
        } else if self.behind() || pose.rear > 0. {
            use cabinet::Part as C;
            let rear = std::f32::consts::PI;
            let at = |p| cabinet::target(self.model, pose, p);
            let centre = at(C::Branch(0)).with_x(0.);
            match self.detail {
                Some(C::Inlet) => (
                    self.bay,
                    at(C::Inlet),
                    rear + 0.12,
                    0.12,
                    0.99 * outer,
                    1.07,
                ),
                Some(C::Output) => (
                    self.bay,
                    at(C::Output) + Vec3::Y * 0.040 * outer,
                    rear - 0.13,
                    0.135,
                    0.82 * outer,
                    1.22,
                ),
                _ if w.power.guard_up || pose.guard > 0. => (
                    self.bay,
                    centre - Vec3::Y * 0.023 * outer,
                    rear - 0.045,
                    0.06,
                    0.57 * outer,
                    1.47,
                ),
                _ => (
                    self.bay,
                    centre - Vec3::X * (pose.rear * 0.135 * outer),
                    rear + 0.085,
                    0.095,
                    2.74 * outer,
                    1.,
                ),
            }
        } else if self.cooling_open() || pose.filter_travel > 0. {
            let bank = cabinet::target(self.model, pose, cabinet::Part::Fan).with_x(0.);
            let tray = cabinet::target(
                self.model,
                &cabinet::Pose {
                    filter_sweep: None,
                    filter_swap: 0.,
                    ..*pose
                },
                cabinet::Part::FilterMedia,
            );
            let t = eased(pose.filter_travel);
            (
                self.bay,
                (bank - Vec3::Y * 0.041 * outer).lerp(tray, t),
                -0.10 - 0.08 * t,
                0.12 + 0.24 * t,
                (0.73 - 0.05 * t) * outer,
                1.34,
            )
        } else if self.rack_open() || pose.module_travel.iter().any(|&v| v > 0.) {
            let center = cabinet::target(self.model, pose, cabinet::Part::Rack);
            if let Some(i) = w
                .power
                .drawer
                .or_else(|| pose.module_travel.iter().position(|&t| t > 0.))
            {
                // Lean over the extended drawer as the rails come out.
                // Anchor the view on the stationary switch, even during a
                // swap, so the worker can lift the core out of frame.
                let top = cabinet::target(self.model, pose, cabinet::Part::ModuleControl(i));
                let t = eased(pose.module_travel[i]);
                (
                    self.bay,
                    center.lerp(top.with_x(0.) - Vec3::Y * 0.044 * outer, t),
                    0.15 + 0.065 * t,
                    0.19 + 0.60 * t,
                    (1.15 - 0.43 * t) * outer,
                    1.21 + 0.20 * t,
                )
            } else {
                (self.bay, center, 0.15, 0.19, 1.15 * outer, 1.21)
            }
        } else if let Some(part) = self.detail {
            (
                self.bay,
                cabinet::target(self.model, pose, part),
                0.08,
                0.125,
                0.70 * outer,
                1.46,
            )
        } else if (self.preview.is_none() || self.tool.is_some())
            && let Some(p) = self.reach(pose, dir)
        {
            // Bring the camera to the worker, including the horizontal
            // transfer between cassette rails and the returns tray.
            let base = if panel { self.distribution } else { self.bay };
            let grip = if test {
                cabinet::target(self.model, pose, cabinet::Part::Display).lerp(
                    cabinet::target(self.model, pose, cabinet::Part::Reader),
                    0.4,
                )
            } else {
                base.rotation.inverse() * (p - base.translation)
            };
            let framing = match self.moving().last {
                Some(
                    Action::Remove | Action::Refit | Action::Fit | Action::FitProud | Action::Seat,
                ) => (0.13, 0.20, 1.26),
                Some(Action::Shield) => (0.12, 0.18, 1.44),
                Some(Action::Door | Action::ContinueLive | Action::Directory) => {
                    (0.21, 0.115, 1.72)
                }
                Some(Action::Guide | Action::Retainer | Action::Slip) => (-0.14, 0.14, 0.98),
                Some(Action::LoadTest | Action::Startup) => (-0.27, 0.10, 0.80 * outer),
                _ => (-0.13, 0.12, 1.12),
            };
            (
                base,
                grip - Vec3::Y * 0.058,
                framing.0,
                framing.1,
                framing.2,
                1.08,
            )
        } else if panel && self.breaker_close && w.directory {
            // Stay on the hinge side of the lever. Lean in from the middle
            // of the board on outer bays to keep both doors clear of the lens.
            let at = dir.layout.mount(dir.selected);
            let side = if at.translation.x > 0. { -1. } else { 1. };
            (
                self.distribution,
                at.transform_point(vec3(0., 0.002, 0.022)),
                side * 0.156,
                0.096,
                0.828 * at.scale.x,
                1.05,
            )
        } else if panel {
            let b = self.panel_layout();
            let height = b.height() - 0.21;
            let depth = if w.directory { 0.136 } else { 0.36 };
            let dist = height / 0.65;
            (
                self.distribution,
                vec3(0., b.center(), depth),
                if w.directory { -0.012 } else { 0.17 },
                if w.directory { 0.025 } else { 0.103 },
                dist,
                (b.width() + 0.27) / height,
            )
        } else if self.briefing && self.cut && self.occupancy == BayStatus::Free {
            // Look between the cabinet and the spares cart on A. On B
            // there is room for a side view of the severed lead.
            let (side, yaw) = if w.quote.target == 0 {
                (1., 0.12)
            } else {
                (-1., -0.52)
            };
            let outlet = crate::live::charger::outlet(self.model);
            (
                self.bay,
                vec3(side * (outlet.x - 0.06), outlet.y * 0.61, 0.045),
                yaw,
                0.12,
                2.24 * outlet.y,
                0.91,
            )
        } else if (!self.briefing || self.occupancy != BayStatus::Free)
            && w.test == Test::Pending
            && !w.door
            && !w.verified
            && !w.skipped_check()
            && !w.off
            && !test
            && !startup
            && !matches!(w.status, Status::Warning)
        {
            (self.bay, vec3(0., 0.72, 2.42), -0.43, 0.54, 9.42, 1.24)
        } else if !w.complete()
            && !w.door
            && (startup || !matches!(w.test, Test::Pending))
            && w.last != Some(Action::Barriers)
        {
            (
                self.bay,
                cabinet::target(self.model, pose, cabinet::Part::Display),
                -0.10,
                0.11,
                1.22 * outer,
                1.,
            )
        } else if test || w.tested() {
            (
                self.bay,
                vec3(0., 1.10 * outer, 0.31),
                0.27,
                0.12,
                2.72 * outer,
                1.,
            )
        } else if w.shield_out && !needs_cart(w) {
            // Keep both attachment points large until the next part
            // (a spare or the cover) has to come from the cart.
            let a = cabinet::target(self.model, pose, cabinet::Part::Retainer(w.head));
            let b = cabinet::target(self.model, pose, cabinet::Part::Guide(w.head));
            let mut center = a.midpoint(b);
            center.x *= 0.38;
            (
                self.bay,
                center,
                0.105,
                0.155,
                if self.model == 1 { 0.86 } else { 1.12 * outer },
                1.16,
            )
        } else if w.shield_out || w.last == Some(Action::Shield) && w.remaining > 0. {
            (
                self.bay,
                vec3(
                    0.45,
                    if self.model == 1 { 0.77 } else { 0.64 * outer },
                    0.36,
                ),
                -0.12,
                0.195,
                if self.model == 1 { 2.55 } else { 2.38 * outer },
                1.46,
            )
        } else if w.door || w.last == Some(Action::Door) && w.remaining > 0. {
            if self.model == 1 {
                (self.bay, vec3(-0.023, 1.148, 0.14), 0.11, 0.11, 1.57, 1.19)
            } else {
                (
                    self.bay,
                    vec3(-0.08, 0.98 * outer, 0.25),
                    0.14,
                    0.104,
                    3.32 * outer,
                    1.22,
                )
            }
        } else {
            (
                self.bay,
                vec3(0.31, 0.94 * outer, 0.22),
                -0.34,
                0.16,
                3.73 * outer,
                1.06,
            )
        };
        let dir = base.rotation * Vec3::Z;
        let yaw = dir.x.atan2(dir.z) + angle + self.yaw;
        let pitch = (pitch + self.pitch).clamp(-0.31, 1.4);
        let distance = distance * self.zoom * (min_aspect / aspect).max(1.);
        // Keep the lens at the worker even on a tall phone. The renderer
        // offsets its optical centre into the uncovered part of the screen.
        let spot = base.transform_point(focus);
        Orbit {
            focus: spot,
            distance,
            pitch,
            yaw,
            fit,
        }
    }

    fn map_targets(
        &mut self,
        eye: Transform,
        win: &Window,
        scale: f32,
        cab: &cabinet::Pose,
        dir: &panel::Pose,
    ) {
        self.targets.clear();
        if self.paused
            || self.briefing
            || self.tool.is_some()
            || self.incident()
            || self.work().complete()
            || self.travelling()
            || self.work().remaining > 0.
            || self.work().status == Status::Warning
        {
            return;
        }
        let mut actions = Vec::with_capacity(10);
        if self.placing() {
            actions.push(ButtonAction::BringCart);
        } else if self.work().recheck || self.work().recovery {
            actions.extend(self.primary());
        } else if self.wide {
            actions.push(ButtonAction::Return);
            if !self.work().door {
                actions.push(ButtonAction::Do(Action::Go(
                    if self.work().location == Location::Panel {
                        Location::Bay
                    } else {
                        Location::Panel
                    },
                )));
            }
        } else {
            actions.extend(self.primary());
            actions.extend(self.options());
            let w = self.work();
            if w.power.filter_out {
                // Never make a purchase by pressing the part. Only the
                // visible price button buys an element.
                actions.retain(|a| {
                    !matches!(
                        a,
                        ButtonAction::Do(Action::ReplaceFilter | Action::CleanFilter)
                    )
                });
                if w.power.rack.filter.dirtiest().is_some() {
                    actions.extend((0..3).map(|i| ButtonAction::Do(Action::KnockFilter(i))));
                }
            }
            if w.location == Location::Panel && w.directory && !w.off {
                actions.extend(
                    (0..w.board.switch_count())
                        .map(|i| ButtonAction::Do(Action::SelectCircuit(w.board.switch(i)))),
                );
            }
            if w.door
                && !self.rear_view()
                && self.detail.is_none()
                && w.power.drawer.is_none()
                && !w.power.filter_out
            {
                if !self.work().shield_out {
                    for i in 0..self.work().power.spec.count {
                        actions.push(ButtonAction::Do(Action::Drawer(i)));
                    }
                    for part in [
                        cabinet::Part::Fan,
                        cabinet::Part::Controller,
                        cabinet::Part::Rack,
                    ] {
                        if self.model == 1 && part != cabinet::Part::Controller {
                            continue;
                        }
                        actions.push(ButtonAction::Inspect(part));
                    }
                }
                let i = self.work().head;
                if self.work().shield_out && self.work().slots[i].assembly != Assembly::Empty {
                    actions.push(ButtonAction::Do(Action::Remove));
                }
            }
        }
        let rect = overlay::canvas(win, scale, self);
        let center = rect.center();
        let focal = rect.height() * 0.5 / (0.63f32 * 0.5).tan();
        for a in actions {
            // An occluded front latch must never be clickable through the
            // rear hatch. A repeat test remains available from the toolbar.
            if !self.wide
                && matches!(a, ButtonAction::Do(Action::Door | Action::Check))
                && self.at_test_bay() != (a == ButtonAction::Do(Action::Check))
            {
                continue;
            }
            let Some(point) = self.spot(a) else {
                continue;
            };
            let pos = eye.rotation.inverse() * (self.world(point, cab, dir) - eye.translation);
            if pos.z >= -0.05 {
                continue;
            }
            let xy = center + vec2(pos.x, -pos.y) * focal / (-pos.z);
            if !rect.contains(xy) || self.targets.iter().any(|t| t.point == point) {
                continue;
            }
            let plate = match point {
                Point::Directory(panel::Part::Switch(i)) if !self.work().off => {
                    let view = dir.layout.legend(i).map(|p| {
                        eye.rotation.inverse()
                            * (self.distribution.transform_point(p) - eye.translation)
                    });
                    view.iter()
                        .all(|p| p.z < -0.05)
                        .then(|| view.map(|p| center + vec2(p.x, -p.y) * focal / (-p.z)))
                }
                Point::Equipment(cabinet::Part::Module(_)) if !self.rack_open() => None,
                Point::Equipment(part) => {
                    cabinet::contact(self.model, cab, part).and_then(|corners| {
                        let view = corners.map(|p| {
                            eye.rotation.inverse() * (self.bay.transform_point(p) - eye.translation)
                        });
                        view.iter()
                            .all(|p| p.z < -0.05)
                            .then(|| view.map(|p| center + vec2(p.x, -p.y) * focal / (-p.z)))
                    })
                }
                _ => None,
            };
            // Project both ends so a pull follows the lever even after
            // rotating or moving close. A press remembers its initial arc.
            let stroke = match point {
                Point::Directory(panel::Part::Switch(i)) => {
                    let to = panel::other_end(dir, i);
                    let p = eye.rotation.inverse()
                        * (self.distribution.transform_point(to) - eye.translation);
                    (p.z < -0.05).then(|| center + vec2(p.x, -p.y) * focal / (-p.z) - xy)
                }
                Point::Equipment(cabinet::Part::Pleats(_)) => plate.map(|q| (q[1] - q[0]) * 1.96),
                Point::Equipment(part @ (cabinet::Part::Branch(_) | cabinet::Part::Guard)) => {
                    let mut end = *cab;
                    if let cabinet::Part::Branch(i) = part {
                        end.branch[i] = if cab.branch[i] > 0. { -1. } else { 1. };
                    } else {
                        end.guard = 1. - cab.guard;
                    }
                    let p = eye.rotation.inverse()
                        * (self
                            .bay
                            .transform_point(cabinet::target(self.model, &end, part))
                            - eye.translation);
                    let slide = center + vec2(p.x, -p.y) * focal / (-p.z).max(0.05) - xy;
                    Some(slide.clamp_length(36. * scale, 92. * scale))
                }
                Point::Equipment(part @ (cabinet::Part::Filter | cabinet::Part::Module(_))) => {
                    let mut end = *cab;
                    let out = if let cabinet::Part::Module(i) = part {
                        end.module_travel[i] = 1. - cab.module_travel[i];
                        end.module_travel[i] > 0.5
                    } else {
                        end.filter_travel = 1. - cab.filter_travel;
                        end.filter_travel > 0.5
                    };
                    let p = eye.rotation.inverse()
                        * (self
                            .bay
                            .transform_point(cabinet::target(self.model, &end, part))
                            - eye.translation);
                    let line = center + vec2(p.x, -p.y) * focal / (-p.z).max(0.05) - xy;
                    // Straight-on, a depth pull has almost no projected
                    // motion. Use down to withdraw and up to seat.
                    Some(if line.length() < 38. * scale {
                        Vec2::Y * (if out { 64. } else { -64. }) * scale
                    } else {
                        line.clamp_length_max(98. * scale)
                    })
                }
                _ => None,
            };
            if a == ButtonAction::BringCart {
                let p =
                    eye.rotation.inverse() * (self.world(Point::Cart, cab, dir) - eye.translation);
                if p.z < -0.05 {
                    let start = center + vec2(p.x, -p.y) * focal / (-p.z);
                    self.targets.push(Target {
                        point: Point::Cart,
                        action: a,
                        plate: None,
                        stroke: Some(xy - start),
                        pos: start,
                        radius: 48. * scale,
                    });
                }
            }
            let mut radius = (scale * 25.).max(15.);
            if matches!(point, Point::Directory(_)) {
                radius = radius.max(stroke.map_or(0., |v| v.length() * 0.74));
            }
            self.targets.push(Target {
                point,
                plate,
                stroke,
                pos: xy,
                radius,
                action: a,
            });
        }
    }
}

fn needs_cart(w: &Work) -> bool {
    let slot = w.slots[w.head];
    slot.assembly == Assembly::Empty
        || (slot.assembly == Assembly::Replacement && !slot.proud && !slot.loose && !slot.free)
}

fn wip_transfer(w: &Work) -> bool {
    w.remaining > 0.
        && matches!(
            w.last,
            Some(
                Action::Fit
                    | Action::FitProud
                    | Action::Seat
                    | Action::Remove
                    | Action::Refit
                    | Action::Shield
            )
        )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn project(
    mut garage: ResMut<Garage>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    time: Res<Time<Real>>,
    mut camera: Single<(&mut Orbit, &mut Camera, &mut Transform)>,
    mut units: Query<&mut cabinet::Pose>,
    mut panel: Query<&mut panel::Pose>,
    utilities: Res<kilowatt_tycoon::resources::MultiSiteManager>,
    chargers: Query<&Charger>,
    mut items: Query<
        (&mut Transform, &mut Visibility, Option<&mut PointLight>),
        (Without<Orbit>, Or<(With<Barriers>, With<Lamp>)>),
    >,
) {
    let Some(s) = garage.active.as_mut() else {
        return;
    };
    let (mut pose, mut dir) = s.poses();
    let mut readings = panel::Readings::default();
    if let Some(site) = utilities.get_site(s.order.site) {
        if site.supply.energized() {
            dir.load = site.phase_loads.total_load() / site.grid_capacity_kva.max(1.);
        } else {
            dir.unpowered = u64::MAX;
        }
        for (i, (id, _)) in s.order.breakers().enumerate() {
            if let Ok(unit) = chargers.get(id) {
                if !site.supply.feeds(unit) {
                    dir.unpowered |= 1u64 << i;
                    if id == s.order.unit {
                        pose.powered = false;
                    }
                    continue;
                }
                readings.record(i, s.work().board.feeds(s.work().circuit, i), unit);
            }
        }
    }
    s.readings = readings;
    dir.drawing = readings.drawing;
    dir.output_kw = readings.output_kw;
    if let Ok(mut p) = units.single_mut() {
        p.set_if_neq(pose);
    }
    if let Ok(mut p) = panel.single_mut() {
        *p = dir;
    }
    let (orbit, cam, eye) = &mut *camera;
    let rect = overlay::canvas(&window, scale.0, s);
    let factor = window.scale_factor();
    cam.sub_camera_view = Some(bevy::camera::SubCameraView {
        full_size: (rect.size() * factor).round().max(Vec2::ONE).as_uvec2(),
        size: window.physical_size().max(UVec2::ONE),
        offset: -(rect.min * factor),
    });
    let to = s.lens(orbit.fit, &window, scale.0, &pose, &dir);
    let speed = if let Some(t) = s.parking() {
        0.66 * eased(t / 0.83)
    } else if s.station_shot().is_some() && !s.locating() {
        0.64
    } else if wip_transfer(s.moving()) {
        1.7
    } else {
        1.
    };
    let cut = s.travelling()
        && s.delivery
            .run
            .as_ref()
            .map_or(s.travel.cut, |run| run.cut());
    // A close insert uses the operator's gloves. Change both the camera
    // and the visible rig on that frame, never midway through a wide shot.
    let exterior = s.show_worker();
    let change = s.exterior.is_some_and(|was| was != exterior);
    s.exterior = (!s.briefing).then_some(exterior);
    if cut || change || s.drag.is_some_and(|d| d.target.is_none()) {
        **orbit = to;
    } else {
        orbit.approach(to, time.delta_secs().min(0.1) * speed);
    }
    **eye = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
    let w = s.work();
    for (mut xf, mut show, lamp) in &mut items {
        if let Some(mut lamp) = lamp {
            // The wider panel is recessed behind two shade-casting doors.
            // Back the work light up so the far strips stay legible too.
            let (base, offset, intensity) = if w.location == Location::Panel {
                (s.distribution, vec3(-0.28, 1.59, 1.78), 94000.)
            } else if w.measuring().is_some_and(|m| m.kit_out()) {
                let block = cabinet::test_block(s.model);
                (
                    s.bay,
                    block.transform_point(vec3(-0.14, 0.44, 0.77)),
                    13400.,
                )
            } else if s.at_test_bay() || s.behind() || pose.rear > 0. {
                let y = match s.detail {
                    Some(cabinet::Part::Output) => 1.85,
                    Some(cabinet::Part::Inlet) => 0.85,
                    _ => 1.35,
                };
                (s.bay, vec3(0.25, y, -1.37), 42500.)
            } else if let Some(i) = w.power.drawer {
                let top = cabinet::target(s.model, &pose, cabinet::Part::ModuleControl(i));
                (s.bay, vec3(-0.19, top.y + 0.78, 1.28), 41200.)
            } else {
                let height = if w.shield_out && s.model != 1 {
                    0.94
                } else {
                    1.43
                };
                if w.door || w.last == Some(Action::Door) && w.remaining > 0. {
                    (s.bay, vec3(-0.32, height + 0.15, 1.44), 37400.)
                } else {
                    (s.bay, vec3(-0.24, height, 1.09), 2950.)
                }
            };
            if lamp.intensity != intensity {
                lamp.intensity = intensity;
            }
            xf.translation = base.transform_point(offset);
            *show = if s.travelling() || s.wide || s.locating() {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        } else {
            let visible = if w.last == Some(Action::Barriers) && w.remaining > 0. {
                eased(if w.barriers {
                    w.progress()
                } else {
                    1. - w.progress()
                })
            } else {
                f32::from(w.barriers)
            };
            // A pulled-back service lens can cross the safety rail on
            // narrow screens. It always remains in overview / walk shots.
            let at_cabinet = !s.wide
                && !s.travelling()
                && !s.locating()
                && w.location == Location::Bay
                && (w.verified
                    || w.door
                    || w.skipped_check()
                    || w.slots.iter().any(|v| v.purchased))
                && w.last != Some(Action::Barriers);
            *show = if visible > 0.001 && !at_cabinet {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            xf.scale.y = visible.max(0.001);
        }
    }
    s.map_targets(**eye, &window, scale.0, &pose, &dir);
}
