//! Once a successful incident actually takes the unit out of service, let
//! the broken loop fall. The two cut nodes initially coincide, but have no
//! length constraint between them. Only the plug and outlet remain pinned.
use super::*;
use charger::{NODES, SUPPORT};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(in crate::live) enum Damage {
    Cut,
    Stolen,
}

const STEP: f32 = 1. / 120.;
const SETTLE: f32 = 2.4;

struct Split {
    node: [Vec3; NODES + 1],
    prev: [Vec3; NODES + 1],
    length: [f32; NODES],
    hanger: Option<Vec3>,
    floor: f32,
    wall: f32,
    elapsed: f32,
    carry: f32,
}

impl Split {
    fn ends(&self) -> [Vec3; 2] {
        [self.node[CUT], self.node[CUT + 1]]
    }

    fn new(model: usize) -> Self {
        let line = charger::retracted(model, 1.);
        let node: [_; NODES + 1] = std::array::from_fn(|i| line[i - usize::from(i > CUT)]);
        let mut prev = node;
        // Release the tension outward from the dispenser. There is no
        // impulse from a paused clock or repeated sync of the same frame.
        prev[CUT] -= vec3(0.35, 0.22, -0.75) * STEP;
        prev[CUT + 1] -= vec3(0.84, -0.32, 1.08) * STEP;
        let r = charger::radius(model);
        Self {
            prev,
            length: std::array::from_fn(|i| node[i].distance(node[i + 1])),
            hanger: (model != 1).then(|| node[SUPPORT + 1] + vec3(0.055, 0.24, 0.035)),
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
            self.step();
            moved = true;
        }
        moved
    }

    fn step(&mut self) {
        for i in 2..NODES - 1 {
            let p = self.node[i];
            let friction = if p.y <= self.floor + 0.003 {
                0.69
            } else {
                0.977
            };
            let velocity = (p - self.prev[i]) * friction;
            self.prev[i] = p;
            let mut accel = Vec3::NEG_Y * 9.81;
            if i == SUPPORT + 1
                && let Some(pin) = self.hanger
            {
                // A spring on the DC hanger takes up the slack under
                // the reduced weight. The AC loop simply hits the deck.
                accel += (pin - p) * 445. - velocity * (10. / STEP);
            }
            self.node[i] += velocity + accel * (STEP * STEP);
        }
        for pass in 0..10 {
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
            for i in 2..NODES - 1 {
                if i != CUT && i != CUT + 1 {
                    let mid = self.node[i - 1].midpoint(self.node[i + 1]);
                    self.node[i] = self.node[i].lerp(mid, 0.046);
                }
                let p = &mut self.node[i];
                p.y = p.y.max(self.floor);
                p.x = p.x.max(self.wall);
            }
        }
    }

    fn mesh(&self, model: usize, missing: bool) -> Mesh {
        charger::split_wire(
            model,
            &self.node[..=CUT],
            (!missing).then_some(&self.node[CUT + 1..]),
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
        let lead = self.rigs.get(&charger)?.reels.first()?.broken.as_ref()?;
        (!lead.missing).then(|| lead.path.ends())
    }

    #[cfg(test)]
    pub(in crate::live) fn test_release(model: usize, dt: f32) -> impl Iterator<Item = [Vec3; 2]> {
        let mut path = Split::new(model);
        std::iter::from_fn(move || path.advance(dt).then(|| path.ends()))
    }
}

impl Reel {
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
        damage: Option<Damage>,
        dt: f32,
        service: bool,
    ) {
        let Some(damage) = damage else {
            if let Some(broken) = self.broken.take() {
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
        if self.broken.is_none() {
            let path = Split::new(model);
            let mesh = meshes.add(path.mesh(model, false));
            commands
                .entity(self.wire)
                .insert((Mesh3d(mesh.clone()), NoFrustumCulling));
            self.broken = Some(Box::new(Broken {
                path,
                mesh,
                missing: false,
            }));
        }
        let broken = self.broken.as_mut().unwrap();
        let mut moved = broken.path.advance(dt);
        if service && broken.path.elapsed < SETTLE {
            // The cart comes in after the cut. A freshly restored fault
            // may still be on the first frame of the falling loop.
            while broken.path.elapsed < SETTLE {
                moved |= broken.path.advance(0.25);
            }
        }
        let missing = damage == Damage::Stolen && broken.path.elapsed >= 0.78;
        let changed = missing != broken.missing;
        if (moved || changed)
            && let Some(mesh) = meshes.get_mut(&broken.mesh)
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
    fn both_free_ends_part_and_settle_without_moving_the_mounts() {
        for model in 1..=5 {
            let mut cable = Split::new(model);
            let line = charger::retracted(model, 1.);
            let p = cut_point(model);
            assert_eq!(p, cable.node[CUT]);
            assert_eq!(p, cable.node[CUT + 1]);
            let mut gap = 0_f32;
            for i in 0..180 {
                cable.advance(1. / 60.);
                let (a, b) = (cable.node[CUT], cable.node[CUT + 1]);
                gap = gap.max(a.distance(b));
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
            assert!(cable.node[CUT + 1].y < p.y - 0.26);
            assert!(!cable.advance(1. / 30.));
            assert!(
                cable.mesh(model, false).count_vertices()
                    > cable.mesh(model, true).count_vertices()
            );
        }
    }
}
