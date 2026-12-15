//! Live site geometry and camera. No duplicate scene or time scale.
use super::*;
use kilowatt_tycoon::resources::{SiteGrid, SiteState, TileContent};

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
                    s.number,
                    s.work().revision,
                    s.rating,
                )
            });
        commands
            .spawn((
                s.distribution,
                ChildOf(s.root),
                panel::Pose::default(),
                Visibility::default(),
                Name::new("Lot distribution"),
            ))
            .with_children(|p| panel::spawn(p, meshes, mats, assets, [Some(s.number), s.other]));
        commands
            .spawn((
                s.barriers(),
                ChildOf(s.root),
                Barriers,
                Visibility::Hidden,
                Name::new("Service barriers"),
            ))
            .with_children(|p| panel::barriers(p, meshes, mats, assets));
        commands.spawn((
            ChildOf(s.root),
            Lamp,
            PointLight {
                color: Color::srgb(1., 0.964, 0.9),
                intensity: 2950.,
                radius: 0.21,
                range: 3.7,
                shadows_enabled: false,
                ..default()
            },
            s.bay,
        ));
        if kit.service_ready() {
            hands::spawn(commands, s.root, kit, meshes, mats);
        }
    }
}

/// Put the panel on a clear, walkable verge. Exclude parking spaces,
/// traffic lanes and other building footprints. An island with no dry
/// verge uses its own maintenance edge.
pub(super) fn panel_at(
    scene: &Scene,
    site: &SiteState,
    grid: (i32, i32),
    base: Transform,
    floor: &host::walk::Floor,
) -> Transform {
    let origin = base.transform_point(vec3(0., 0., 1.25));
    let mut choice = None;
    let mut cost = (f32::MAX, i32::MAX, i32::MAX);
    for ((x, y), tile) in site.grid.iter_tiles() {
        if !matches!(
            tile.content,
            TileContent::Empty | TileContent::Grass | TileContent::Dock
        ) || (x, y) == grid
        {
            continue;
        }
        let mut at = scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
        let delta = origin - at;
        let distance = delta.xz().length();
        if !(3.3..=14.5).contains(&distance) {
            continue;
        }
        // Stable tie-breaker keeps the same board on a restored site.
        let score = (
            (distance - 5.5).abs() + f32::from(tile.content == TileContent::Grass) * 2.8,
            x,
            y,
        );
        if score >= cost {
            continue;
        }
        let angle = delta.x.atan2(delta.z);
        let rot = Quat::from_rotation_y(angle);
        at.y = floor.height(at.xz());
        let goal = (at + rot * Vec3::Z * 1.25).xz();
        if !floor.clear(at.xz(), goal) || floor.path(origin.xz(), goal).is_none() {
            continue;
        }
        cost = score;
        choice = Some(Transform::from_translation(at).with_rotation(rot));
    }
    choice.unwrap_or_else(|| {
        let mut point = base.transform_point(vec3(-1.72, 0., -0.96));
        point.y = floor.height(point.xz());
        Transform::from_translation(point)
            .with_rotation(base.rotation * Quat::from_rotation_y(0.25))
    })
}

fn eased(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Session {
    fn barriers(&self) -> Transform {
        let mut pose = self.bay.mul_transform(Transform::from_xyz(0., 0., 4.82));
        pose.translation.y = self.floor.height(pose.translation.xz());
        pose
    }

    pub(super) fn walk(&mut self, dt: f32, input: &Input, drivers: &Query<&Driver>) {
        let Some(loc) = self.work().walking else {
            return;
        };
        let base = if loc == Location::Bay {
            self.bay
        } else {
            self.distribution
        };
        let here = self.worker_pose.translation.xz();
        let goal = base.transform_point(vec3(0.12, 0., 1.18)).xz();
        if self.route_to != Some(loc) {
            let mut walk = self.floor.clone();
            walk.traffic(&input.traffic, drivers, &input.handling);
            self.path = walk
                .path(here, goal)
                .or_else(|| self.floor.path(here, goal))
                .unwrap_or_else(|| vec![goal]);
            self.route_to = Some(loc);
            self.route_length = std::iter::once(here)
                .chain(self.path.iter().rev().copied())
                .zip(self.path.iter().rev().copied())
                .map(|(a, b)| a.distance(b))
                .sum::<f32>();
            self.distance_left = self.route_length;
        }
        let next = host::walk::step(here, &mut self.path, dt * host::WALK_SPEED);
        self.distance_left = (self.distance_left - dt * host::WALK_SPEED).max(0.);
        let heading = next - here;
        let facing = if self.path.is_empty() {
            base.rotation * Quat::from_rotation_y(std::f32::consts::PI)
        } else if heading.length_squared() > 1e-6 {
            Quat::from_rotation_y(heading.x.atan2(heading.y))
        } else {
            self.worker_pose.rotation
        };
        self.worker_pose.rotation = self
            .worker_pose
            .rotation
            .slerp(facing, 1. - (-11. * dt).exp());
        self.worker_pose.translation = vec3(next.x, self.floor.height(next), next.y);
        if self.path.is_empty() {
            self.order.work.arrive(loc);
            self.route_to = None;
            self.frame();
        }
    }

    pub(super) fn poses(&self) -> (cabinet::Pose, panel::Pose) {
        let w = self.moving();
        let b = self.starting_pose();
        let t = eased((w.progress() - 0.23) / 0.55);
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
        let mut pose = cabinet::Pose {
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
            selected: w.circuit.index(),
            off: std::array::from_fn(|i| {
                blend(
                    (b.off && b.circuit.index() == i) || (i == 0 && b.local_trip),
                    (w.off && w.circuit.index() == i) || (i == 0 && w.local_trip),
                )
            }),
            lock: blend(b.lock, w.lock),
            tag: blend(b.tag, w.tag),
            verified: w.verified && !(w.remaining > 0. && w.last == Some(Action::Check)),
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
            Point::Cabinet => self.bay.transform_point(vec3(0., 1.24, 0.29)),
        }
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
        let rect = overlay::canvas(window, scale);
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
        let (base, focus, angle, pitch, distance, min_aspect) = if self.wide
            || self.fatal()
            || self.locating()
        {
            let center = self
                .bay
                .translation
                .lerp(self.distribution.translation, 0.43)
                .with_y(0.55);
            (
                Transform::IDENTITY,
                center,
                -0.27,
                0.83,
                ((self.bay.translation - self.distribution.translation).length() * 1.7 + 7.)
                    .clamp(17., 35.),
                1.44,
            )
        } else if self.travelling() {
            let dest = if w.walking == Some(Location::Bay) {
                self.bay
            } else {
                self.distribution
            };
            let offset = (dest.translation - self.worker_pose.translation).clamp_length_max(3.8);
            let p = self.worker_pose.translation + offset * 0.30 + Vec3::Y * 0.82;
            (Transform::IDENTITY, p, -0.36, 0.49, 7.5, 1.)
        } else if self.rack_open() || pose.module_travel.iter().any(|&v| v > 0.) {
            let center = cabinet::target(self.model, pose, cabinet::Part::Rack);
            if let Some(i) = w
                .power
                .drawer
                .or_else(|| pose.module_travel.iter().position(|&t| t > 0.))
            {
                let handle = cabinet::target(self.model, pose, cabinet::Part::Module(i));
                (
                    self.bay,
                    vec3(0.016, handle.y + 0.029, center.z + 0.148 * outer),
                    0.39,
                    0.50,
                    1.11 * outer,
                    1.23,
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
                1.25 * outer,
                1.,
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
                Some(Action::Check) => (-0.39, 0.07, 1.02),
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
        } else if panel {
            (
                self.distribution,
                vec3(-0.14, 1.19, 0.23),
                0.21,
                0.073,
                2.62,
                1.14,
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
        if self.wide {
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
            if self.work().door && self.detail.is_none() && self.work().power.drawer.is_none() {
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
        let rect = overlay::canvas(win, scale);
        let center = rect.center();
        let focal = rect.height() * 0.5 / (0.63f32 * 0.5).tan();
        for a in actions {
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
            self.targets.push(Target {
                point,
                pos: xy,
                radius: (scale * 25.).max(15.),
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
    mut items: Query<
        (&mut Transform, &mut Visibility, Has<Lamp>),
        (Without<Orbit>, Or<(With<Barriers>, With<Lamp>)>),
    >,
) {
    let Some(s) = garage.active.as_mut() else {
        return;
    };
    let (pose, dir) = s.poses();
    if let Ok(mut p) = units.single_mut() {
        p.set_if_neq(pose);
    }
    if let Ok(mut p) = panel.single_mut() {
        *p = dir;
    }
    let (orbit, cam, eye) = &mut *camera;
    let rect = overlay::canvas(&window, scale.0);
    let factor = window.scale_factor();
    cam.sub_camera_view = Some(bevy::camera::SubCameraView {
        full_size: (rect.size() * factor).round().max(Vec2::ONE).as_uvec2(),
        size: window.physical_size().max(UVec2::ONE),
        offset: -(rect.min * factor),
    });
    let to = s.lens(orbit.fit, &window, scale.0, &pose, &dir);
    let speed = if wip_transfer(s.moving()) { 1.7 } else { 1. };
    if s.drag.is_some_and(|d| d.target.is_none()) {
        **orbit = to;
    } else {
        orbit.approach(to, time.delta_secs().min(0.1) * speed);
    }
    **eye = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
    let w = s.work();
    for (mut xf, mut show, lamp) in &mut items {
        if lamp {
            let base = if w.location == Location::Bay {
                s.bay
            } else {
                s.distribution
            };
            let height = if w.shield_out && s.model != 1 {
                0.94
            } else {
                1.43
            };
            xf.translation = base.transform_point(vec3(-0.24, height, 1.09));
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
