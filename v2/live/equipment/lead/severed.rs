//! Once a successful incident actually takes the unit out of service, let
//! the broken loop fall. The new ends start a blade width apart, with no
//! length constraint between them. Only the plug and outlet remain pinned.
use super::*;
use charger::{NODES, SUPPORT};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(in crate::live) enum Damage {
    Cut,
    Stolen,
}

const STEP: f32 = 1. / 120.;
const SETTLE: f32 = 3.6;
const CLAMP: usize = SUPPORT + 1;
const HALF_KERF: f32 = 0.003;

struct Split {
    side: f32,
    pin: Vec3,
    node: [Vec3; NODES + 1],
    prev: [Vec3; NODES + 1],
    length: [f32; NODES],
    hanger: Option<(Vec3, f32)>,
    released: Option<(Vec3, f32)>,
    radius: f32,
    floor: f32,
    wall: f32,
    elapsed: f32,
    carry: f32,
}

impl Split {
    fn ends(&self) -> [Vec3; 2] {
        [self.node[CUT], self.node[CUT + 1]]
    }

    #[cfg(test)]
    fn new(model: usize, grind: Option<Grind>) -> Self {
        Self::suspended(model, grind, charger::anchor(model, 1.), 1.)
    }

    fn suspended(model: usize, grind: Option<Grind>, anchor: Vec3, side: f32) -> Self {
        // Rest lengths come from the original loop. Carry over the last
        // deflected shape, never bake that stretch into the free spans.
        let line = charger::retracted(model, side);
        let tangent = cut_tangent(model) * vec3(side, 1., 1.);
        let split = |line: [Vec3; NODES]| {
            let mut node: [_; NODES + 1] = std::array::from_fn(|i| line[i - usize::from(i > CUT)]);
            node[CUT] -= tangent * HALF_KERF;
            node[CUT + 1] += tangent * HALF_KERF;
            node
        };
        let rest = split(line);
        let node = grind.map_or(rest, |g| split(g.line(model)));
        let mut prev = node;
        // Stored bend unloads into the adjacent links too. The two tips
        // initially separate along the cut normal, then swing independently.
        let kick = vec3(0.63 * side, -0.39, 0.95);
        prev[CUT] -= vec3(0.38 * side, 0.18, -0.38) * STEP;
        for (j, weight) in [1., 0.69, 0.38, 0.14].into_iter().enumerate() {
            prev[CUT + 1 + j] -= kick * (STEP * weight);
        }
        let r = charger::radius(model);
        Self {
            side,
            pin: anchor,
            prev,
            length: std::array::from_fn(|i| rest[i].distance(rest[i + 1])),
            hanger: (model != 1).then(|| (anchor, anchor.distance(node[CLAMP]))),
            released: None,
            radius: r,
            node,
            floor: r + 0.005,
            wall: charger::size(model).width * 0.5 + r + 0.011,
            elapsed: 0.,
            carry: 0.,
        }
    }

    fn advance(&mut self, dt: f32) -> bool {
        if self.elapsed >= SETTLE || dt <= 0. {
            return false;
        }
        self.carry += dt.min(0.25);
        let mut moved = false;
        while self.carry >= STEP && self.elapsed < SETTLE {
            self.carry -= STEP;
            self.elapsed += STEP;
            self.step(None);
            moved = true;
        }
        moved
    }

    // Resolve the closest pair on two spans, not just particle centers:
    // links can be more than twice as long as the jacket is wide.
    fn separate(&mut self) {
        for i in CUT + 1..NODES - 3 {
            for j in i + 3..NODES {
                let clearance = 2. * self.radius
                    + if self.hanger.is_some() && (i.abs_diff(CLAMP) <= 1 || j.abs_diff(CLAMP) <= 1)
                    {
                        0.016
                    } else {
                        0.003
                    };
                let offset = self.node[i] - self.node[j];
                if offset.length_squared() > (self.length[i] + self.length[j] + clearance).powi(2) {
                    continue;
                }
                let a = self.node[i + 1] - self.node[i];
                let b = self.node[j + 1] - self.node[j];
                let aa = a.length_squared().max(1e-8);
                let bb = b.length_squared().max(1e-8);
                let ab = a.dot(b);
                let da = offset.dot(a);
                let db = offset.dot(b);
                let u = ((ab * db - bb * da) / (aa * bb - ab * ab).max(1e-12)).clamp(0., 1.);
                let v = ((db + u * ab) / bb).clamp(0., 1.);
                let u = ((v * ab - da) / aa).clamp(0., 1.);
                let d = offset + a * u - b * v;
                if d.length_squared() >= clearance * clearance {
                    continue;
                }
                let w = [
                    1. - u,
                    u,
                    if j < NODES - 1 { v - 1. } else { 0. },
                    if j + 1 < NODES - 1 { -v } else { 0. },
                ];
                let shift = (d.normalize_or(Vec3::Z) * clearance - d)
                    / w.iter().map(|x| x * x).sum::<f32>();
                for (index, weight) in [i, i + 1, j, j + 1].into_iter().zip(w) {
                    self.node[index] += shift * weight;
                }
            }
        }
    }

    // Move both boot samples through the substeps. Driving only the last
    // point lets the line fold backwards through the strain relief. On
    // very fast turns, advance the pins gradually instead of teleporting.
    fn tow(&mut self, model: usize, take: Deployment, dt: f32) -> bool {
        let end = take.plug.transform_point(charger::tail(model));
        let up = take.plug.rotation * charger::grip(model).rotation * Vec3::Y;
        let start = self.node[NODES];
        let old = self.node[NODES - 1];
        let next = end - up * self.length[NODES - 1];
        let clearance = dynamics::Clearance::suspended(model, take, self.pin);
        if self.released.is_none() {
            if end
                .distance(charger::holster(model, self.side).transform_point(charger::tail(model)))
                < 0.0001
            {
                return self.advance(dt);
            }
            self.released = Some((self.node[CLAMP], self.elapsed));
            self.hanger = None;
        }
        if dt <= 0. {
            return false;
        }
        self.carry += dt.min(0.25);
        let steps = (self.carry / STEP) as usize;
        for i in 1..=steps {
            self.carry -= STEP;
            self.elapsed += STEP;
            let u = i as f32 / steps as f32;
            self.node[NODES] = start.lerp(end, u);
            self.node[NODES - 1] = old.lerp(next, u);
            self.step(Some(&clearance));
        }
        self.node[NODES - 1] = next;
        self.node[NODES] = end;
        true
    }

    fn step(&mut self, towing: Option<&dynamics::Clearance>) {
        let damping = (-STEP * (1.86 + 3.8 * (self.elapsed - 1.4).max(0.))).exp();
        for i in 2..NODES - 1 {
            let p = self.node[i];
            let moving = i > CUT && towing.is_some();
            let floor = if moving {
                use crate::live::bay;
                bay::floor_under(p.xz(), self.radius + 0.024) - bay::DECK + self.radius + 0.007
            } else {
                self.floor + 0.001
            };
            let friction = if p.y <= floor {
                0.78
            } else if moving {
                0.991
            } else {
                damping
            };
            // A changing knee or kerb contact may project a particle
            // several diameters in one step. Don't convert the entire
            // separation correction to momentum on the next frame.
            let velocity = (p - self.prev[i]) * friction;
            let velocity = if moving {
                // Dampen the wave from the initial release. Once the
                // lead is trailing, air drag is small compared to the
                // friction from the jacket sliding on the pavement.
                let axis = (self.node[i + 1] - p).normalize_or(Vec3::Y);
                let cross = velocity.reject_from_normalized(axis);
                let unload = self.released.map_or(0., |(_, t)| {
                    ((t + 0.96 - self.elapsed) / 0.25).clamp(0., 1.)
                });
                (velocity - (velocity * 0.016 + cross * 0.044) * unload)
                    .clamp_length_max(5.7 * STEP)
            } else {
                velocity
            };
            self.prev[i] = p;
            self.node[i] += velocity - Vec3::Y * (9.81 * STEP * STEP);
        }
        // The reel draws in a limited length of line. It can only pull
        // toward the real overhead anchor, never push the saddle sideways.
        let tether = self.hanger.map(|(anchor, paid)| {
            let t = (self.elapsed / 0.72).min(1.);
            (anchor, paid - 0.205 * t * t * (3. - 2. * t))
        });
        for pass in 0..14 {
            if let Some((anchor, length)) = tether {
                self.node[CLAMP] = anchor + (self.node[CLAMP] - anchor).clamp_length_max(length);
            }
            if pass < 8 {
                // Resist changes of direction without pulling each sample
                // toward the midpoint of two unequal links (which removes
                // length and can fold the free tip back over the saddle).
                for i in 2..NODES - 1 {
                    if i == CUT || i == CUT + 1 {
                        continue;
                    }
                    let a = self.length[i - 1];
                    let b = self.length[i];
                    let f = a / (a + b);
                    let k = if i.abs_diff(CLAMP) <= 1 && tether.is_some() {
                        0.15
                    } else {
                        0.047
                    };
                    let d = (self.node[i - 1].lerp(self.node[i + 1], f) - self.node[i]) * k;
                    self.node[i] += d;
                    if i > 2 {
                        self.node[i - 1] -= d * (1. - f);
                    }
                    if i < NODES - 2 {
                        self.node[i + 1] -= d * f;
                    }
                }
            }
            for j in 1..NODES - 1 {
                let i = if pass % 2 == 0 { j } else { NODES - 1 - j };
                if i == CUT {
                    continue;
                }
                let delta = self.node[i + 1] - self.node[i];
                let shift = delta * (1. - self.length[i] / delta.length().max(1e-6));
                if i > 1 {
                    self.node[i] += shift * if i == NODES - 2 { 1. } else { 0.5 };
                }
                if i < NODES - 2 {
                    self.node[i + 1] -= shift * if i == 1 { 1. } else { 0.5 };
                }
            }
            if pass % 4 == 0 {
                self.separate();
            }
            for i in 2..NODES - 1 {
                let p = &mut self.node[i];
                if i > CUT
                    && let Some(clearance) = towing
                {
                    clearance.project(p);
                    continue;
                }
                p.y = p.y.max(self.floor);
                p.x = self.side
                    * (p.x * self.side).max(
                        self.wall
                            + if i == CLAMP && tether.is_some() {
                                0.014
                            } else {
                                0.
                            },
                    );
            }
        }
        if let Some(clearance) = towing {
            // This half has only one fixed end. Propagate tension from
            // the boot down to the free tip in one backwards sweep.
            for i in (CUT + 1..NODES - 1).rev() {
                let anchor = self.node[i + 1];
                let mut dir = (self.node[i] - anchor).normalize_or(Vec3::NEG_Y);
                if i >= NODES - 5 {
                    // The moulded strain relief cannot hinge back over
                    // the grip when the wrist changes direction.
                    let incoming = (anchor - self.node[i + 2]).normalize_or(Vec3::NEG_Y);
                    dir = incoming.rotate_towards(dir, self.length[i] / 0.155);
                }
                self.node[i] = anchor + dir * self.length[i];
                clearance.project(&mut self.node[i]);
            }
        }
    }

    fn mesh(&self, model: usize, missing: bool) -> Mesh {
        let returned = self.pin - Vec3::Y * 0.15;
        let eye = if missing {
            Some(returned)
        } else {
            self.released.map(|(at, start)| {
                let u = ((self.elapsed - start) / 0.52).clamp(0., 1.);
                at.lerp(returned, 1. - (1. - u).powi(2))
            })
        };
        charger::split_wire(
            model,
            &self.node[..=CUT],
            (!missing).then_some(&self.node[CUT + 1..]),
            eye,
            self.pin,
        )
    }
}

pub(super) struct Broken {
    path: Split,
    mesh: Handle<Mesh>,
    missing: bool,
}

impl Leads {
    /// Both cut faces in cabinet space, sampled from the displayed jacket.
    pub(in crate::live) fn loose_ends(&self, charger: Entity) -> Option<[Vec3; 2]> {
        let lead = self
            .rigs
            .get(&charger)?
            .reels
            .iter()
            .find_map(|r| r.broken.as_ref())?;
        (!lead.missing).then(|| lead.path.ends())
    }

    #[cfg(test)]
    pub(in crate::live) fn test_release(model: usize, dt: f32) -> impl Iterator<Item = [Vec3; 2]> {
        let mut path = Split::new(model, None);
        std::iter::from_fn(move || path.advance(dt).then(|| path.ends()))
    }
}

impl Reel {
    pub(super) fn score(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        model: usize,
        grind: Option<Grind>,
    ) {
        let Some(grind) = grind else {
            self.scoring = None;
            if self.moving.is_none() {
                commands
                    .entity(self.wire)
                    .insert(self.stored.clone())
                    .remove::<NoFrustumCulling>();
            }
            return;
        };
        let groove = || charger::scored_wire(model, &grind.line(model), grind.kerf, self.pin);
        if let Some((last, handle)) = &mut self.scoring {
            if grind != *last
                && let Some(mut mesh) = meshes.get_mut(&*handle)
            {
                *mesh = groove();
                *last = grind;
            }
        } else {
            let mesh = meshes.add(groove());
            commands
                .entity(self.wire)
                .insert((Mesh3d(mesh.clone()), NoFrustumCulling));
            self.scoring = Some((grind, mesh));
        }
    }

    pub(super) fn damaged(&self) -> bool {
        self.broken.is_some()
    }

    pub(super) fn show_handle(&self, commands: &mut Commands, visible: bool) {
        let value = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for e in self.plug.into_iter().chain([self.trigger, self.lamp]) {
            commands.entity(e).insert(value);
        }
    }

    pub(super) fn damage(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        model: usize,
        station: Station,
        dt: f32,
    ) {
        let Some(damage) = station.damage[usize::from(self.side < 0.)] else {
            if let Some(broken) = self.broken.take() {
                if broken.path.released.is_some() && self.moving.is_none() {
                    self.position_plug(commands, model, charger::holster(model, self.side), 0.);
                }
                if broken.missing {
                    self.show_handle(commands, true);
                }
                commands
                    .entity(self.wire)
                    .insert(self.stored.clone())
                    .remove::<NoFrustumCulling>();
            }
            return;
        };
        let just_broken = self.broken.is_none();
        if just_broken {
            // Keep the scored mesh resident through the break. Switching
            // assets here can leave a frame with neither span drawn.
            let (grind, mesh) = self.scoring.take().unzip();
            let path = Split::suspended(model, grind, self.pin, self.side);
            let mesh = mesh.unwrap_or_else(|| {
                let mesh = meshes.add(path.mesh(model, false));
                commands
                    .entity(self.wire)
                    .insert((Mesh3d(mesh.clone()), NoFrustumCulling));
                mesh
            });
            self.broken = Some(Box::new(Broken {
                path,
                mesh,
                missing: false,
            }));
        }
        let take = station
            .loot
            .filter(|_| damage == Damage::Stolen)
            .map(|d| d.local(station.base, model));
        if let Some(take) = take {
            self.position_plug(commands, model, take.plug, take.latch);
        }
        let broken = self.broken.as_mut().unwrap();
        let mut moved = match take {
            Some(take) => broken.path.tow(model, take, dt),
            None => broken.path.advance(dt),
        };
        if station.service && take.is_none() && broken.path.elapsed < SETTLE {
            // The cart comes in after the cut. A freshly restored fault
            // may still be on the first frame of the falling loop.
            while broken.path.elapsed < SETTLE {
                moved |= broken.path.advance(0.25);
            }
        }
        let missing = damage == Damage::Stolen && take.is_none();
        let changed = missing != broken.missing;
        if (just_broken || moved || changed)
            && let Some(mut mesh) = meshes.get_mut(&broken.mesh)
        {
            *mesh = broken.path.mesh(model, missing);
        }
        if changed {
            broken.missing = missing;
            self.show_handle(commands, !missing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_with_a_stolen_lead_keeps_the_stub_fixed_and_the_tip_free() {
        for model in 1..=5 {
            let mut cable = Split::new(model, None);
            let seat = charger::holster(model, 1.);
            let rest: f32 = cable.length[CUT + 1..].iter().sum();
            for i in 0..180 {
                let t = i as f32 / 30.;
                let mut plug = seat;
                plug.translation += vec3(
                    ((t - 0.8) * 0.67).clamp(0., 0.29),
                    0.,
                    4.4 * (t - 1.4).max(0.),
                );
                let held = Deployment {
                    plug,
                    side: 1.,
                    vehicle: None,
                    actor: None,
                    legs: None,
                    latch: 0.,
                    engaged: false,
                    indicator: 0,
                    pull: 0.,
                };
                cable.tow(model, held, 1. / 30.);
                assert_eq!(cable.node[0], charger::outlet(model));
                let end = plug.transform_point(charger::tail(model));
                assert!(cable.node[NODES].distance(end) < 0.0001);
                if t > 1. {
                    assert!(cable.node[NODES].distance(end) < 1e-5);
                    assert!(cable.hanger.is_none());
                    assert!(cable.released.is_some());
                    let line = &cable.node[CUT + 1..];
                    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
                    assert!(
                        (length - rest).abs() < 0.03,
                        "model {model}, t={t}, {length} vs {rest}"
                    );
                    assert!(
                        line.iter()
                            .all(|p| p.is_finite() && p.y >= cable.radius - crate::live::bay::DECK)
                    );
                }
            }
            let [stub, tip] = cable.ends();
            assert!(stub.distance(tip) > 16.);
            assert!(tip.z < cable.node[NODES].z - 0.5);
            assert!(tip.y < 0.10, "model {model} tip above the roadway: {tip:?}");
            assert!(
                cable.mesh(model, false).count_vertices()
                    > cable.mesh(model, true).count_vertices()
            );
        }
    }

    #[test]
    fn a_cut_on_the_second_lead_stays_on_its_own_side() {
        for model in (1..=5).filter(|&m| charger::dual(m)) {
            let line = charger::retracted(model, -1.);
            let mut cable = Split::suspended(model, None, charger::anchor(model, -1.), -1.);
            for _ in 0..120 {
                cable.advance(1. / 60.);
                assert_eq!(cable.node[0], line[0]);
                assert_eq!(cable.node[NODES], line[NODES - 1]);
                assert!(cable.ends().iter().all(|p| p.is_finite() && p.x < 0.));
            }
            assert!(cable.ends()[0].distance(cable.ends()[1]) > 0.38);
            assert!(
                cable.mesh(model, false).count_vertices()
                    > cable.mesh(model, true).count_vertices()
            );
        }
    }

    #[test]
    fn both_free_ends_part_and_settle_without_moving_the_mounts() {
        for model in 1..=5 {
            let mut cable = Split::new(model, None);
            let line = charger::retracted(model, 1.);
            let p = cut_point(model);
            assert!(p.distance(cable.node[CUT].midpoint(cable.node[CUT + 1])) < 1e-6);
            assert!((cable.node[CUT].distance(cable.node[CUT + 1]) - 2. * HALF_KERF).abs() < 1e-6);
            let mut gap = 0_f32;
            for i in 0..240 {
                cable.advance(1. / 60.);
                let (a, b) = (cable.node[CUT], cable.node[CUT + 1]);
                gap = gap.max(a.distance(b));
                let length = cable.node[CUT + 1..]
                    .windows(2)
                    .map(|p| p[0].distance(p[1]))
                    .sum::<f32>();
                let rest: f32 = cable.length[CUT + 1..].iter().sum();
                assert!(
                    (length - rest).abs() < 0.015,
                    "model {model} frame {i}: {length} vs {rest}"
                );
                assert_eq!(cable.node[1], line[1]);
                assert_eq!(cable.node[NODES - 1], line[NODES - 2]);
                if i > 45 {
                    assert!(a.distance(b) > 0.38);
                }
                assert_eq!(cable.node[0], line[0]);
                assert_eq!(cable.node[NODES], line[NODES - 1]);
                assert!(
                    cable
                        .node
                        .iter()
                        .all(|p| p.is_finite() && p.y >= cable.floor)
                );
                if i == 19 {
                    let frozen = cable.node;
                    assert!(!cable.advance(0.));
                    assert_eq!(frozen, cable.node);
                }
            }
            assert!(gap > 0.28);
            if let Some((anchor, length)) = cable.hanger {
                assert!((anchor.distance(cable.node[CLAMP]) - (length - 0.205)).abs() < 0.006);
                assert!(cable.node[CLAMP].y > line[SUPPORT].y + 0.17);
            } else {
                assert!((cable.node[CUT + 1].y - cable.floor).abs() < 0.002);
            }
            assert!(cable.node[CUT + 1].y < p.y - 0.26);
            assert!(!cable.advance(1. / 30.));
            assert!(
                cable.mesh(model, false).count_vertices()
                    > cable.mesh(model, true).count_vertices()
            );
        }
    }
    #[test]
    fn the_last_stroke_carries_into_a_frame_rate_independent_release() {
        for model in 1..=5 {
            let grind = Grind::new(model, 0.996, 2.);
            let mut slow = Split::new(model, Some(grind));
            let mut fast = Split::new(model, Some(grind));
            let [a, b] = slow.ends();
            assert!(a.midpoint(b).distance(grind.line(model)[CUT]) < 1e-6);
            for _ in 0..115 {
                slow.advance(1. / 30.);
                for _ in 0..4 {
                    fast.advance(STEP);
                }
                for (a, b) in slow.node.iter().zip(fast.node) {
                    assert!(a.distance(b) < 0.0001);
                }
            }
            let [stub, tail] = slow.ends();
            assert!(stub.y > tail.y + 0.55);
            let mesh = slow.mesh(model, false);
            let pos = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert_eq!(
                pos.len(),
                mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap().len()
            );
            assert!(
                pos.iter()
                    .all(|&p| Vec3::from_array(p).is_finite() && p[1] > -0.001)
            );
            // No remnant tube or cap triangle spans the gap.
            let idx = mesh.indices().unwrap().iter().collect::<Vec<_>>();
            for tri in idx.as_chunks::<3>().0 {
                for j in 0..3 {
                    let a = Vec3::from_array(pos[tri[j]]);
                    let b = Vec3::from_array(pos[tri[(j + 1) % 3]]);
                    // The separate overhead cord has long edges.
                    if a.y < 1.1 && b.y < 1.1 {
                        assert!(a.distance(b) < 0.12);
                    }
                }
            }
        }
    }
}
