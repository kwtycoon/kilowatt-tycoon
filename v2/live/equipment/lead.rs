//! Charging leads are keyed by cabinet, independent of changing UI state
//! or screen graphics. The two hands and the nose follow the same rigid pose.
use super::charger;
use crate::live::connector_status::Severity;
use bevy::prelude::*;
use kilowatt_tycoon::components::LeadSet;
use std::collections::HashMap;

type Wear = ([u8; 7], u8);

mod severed;
pub(in crate::live) use severed::Damage;

// Use a real material point on the displayed loop. The actor, particles
// and two free ends all meet in the same cabinet-local coordinate frame.
const CUT: usize = 3;

pub(in crate::live) fn cut_point(model: usize) -> Vec3 {
    charger::retracted(model, 1.)[CUT]
}

pub(in crate::live) fn cut_tangent(model: usize) -> Vec3 {
    let line = charger::retracted(model, 1.);
    ((line[CUT] - line[CUT - 1]).normalize() + (line[CUT + 1] - line[CUT]).normalize()).normalize()
}

/// One cabinet-local sample drives the tool, groove and flex of the jacket.
/// Keep the kerf in one plane while the operator rocks the motor around it.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::live) struct Grind {
    pub kerf: charger::Kerf,
    pub flex: Vec3,
}

impl Grind {
    pub(in crate::live) fn new(model: usize, progress: f32, time: f32) -> Self {
        let tangent = cut_tangent(model);
        let feed = vec3(-0.88, 0., -0.475)
            .reject_from_normalized(tangent)
            .normalize();
        let r = charger::radius(model);
        let p = progress.clamp(0., 1.);
        let weight = (p * 9.).min(1.);
        let pressure = 0.009 + 0.0035 * (time * 5.7).sin() + 0.0012 * (time * 31.).sin();
        Self {
            kerf: charger::Kerf {
                index: CUT,
                feed,
                depth: 2. * r * p,
            },
            flex: feed * (weight * pressure),
        }
    }

    pub(in crate::live) fn rim_offset(self, model: usize) -> Vec3 {
        self.flex + self.kerf.feed * (self.kerf.depth - charger::radius(model))
    }

    fn line(self, model: usize) -> [Vec3; charger::NODES] {
        let mut line = charger::retracted(model, 1.);
        for (point, weight) in line[CUT - 1..]
            .iter_mut()
            .zip([0.68, 1., 0.68, 0.39, 0.15, 0.04])
        {
            *point += self.flex * weight;
        }
        line
    }
}

/// A common hard point for the physical counterweight, the jacket mesh,
/// the cut-cable simulation and the castings on the overhead rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(in crate::live) enum Suspension {
    #[default]
    Cabinet,
    Gantry,
}

impl Suspension {
    pub(in crate::live) fn at(site: &kilowatt_tycoon::resources::SiteState) -> Self {
        match site.archetype {
            kilowatt_tycoon::resources::SiteArchetype::Dirtworks => Self::Gantry,
            _ => Self::Cabinet,
        }
    }

    #[cfg(test)]
    pub(in crate::live) fn for_vehicle(vehicle: kilowatt_tycoon::components::VehicleType) -> Self {
        if vehicle.is_quarry() {
            Self::Gantry
        } else {
            Self::Cabinet
        }
    }

    pub(in crate::live) fn overhead(side: f32) -> Vec3 {
        vec3(0.827 * side, 5.415, 0.895)
    }
    pub(in crate::live) fn pin(self, model: usize, side: f32) -> Vec3 {
        match self {
            Self::Cabinet => charger::anchor(model, side),
            Self::Gantry => Self::overhead(side),
        }
    }

    fn wire(self, model: usize, side: f32, points: &[Vec3; charger::NODES]) -> Mesh {
        charger::suspended_wire(model, side, points, self.pin(model, side))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Station {
    pub leads: LeadSet,
    pub(in crate::live) condition: [Severity; 2],
    pub(in crate::live) suspension: Suspension,
    pub entity: Entity,
    pub model: usize,
    pub base: Transform,
    pub active: Option<Deployment>,
    pub damage: [Option<Damage>; 2],
    pub loot: Option<Deployment>,
    pub(in crate::live) grind: Option<Grind>,
    pub wear: [Wear; 2],
    pub out: [bool; 2],
    pub service: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Deployment {
    pub side: f32,
    pub plug: Transform,
    /// World pose and (minimum Z, maximum Z, width) in metres.
    pub vehicle: Option<(Transform, (f32, f32, f32))>,
    pub actor: Option<Vec3>,
    /// World hip, knee, ankle and toe on each side.
    pub legs: Option<[[Vec3; 4]; 2]>,
    pub latch: f32,
    pub engaged: bool,
    pub indicator: usize,
    /// Hand force transmitted into the flexible span at the ferrule.
    pub pull: f32,
}

impl Deployment {
    pub(in crate::live) fn local(self, base: Transform, model: usize) -> Self {
        let inv = base.rotation.inverse();
        let point = |p: Vec3| inv * (p - base.translation);
        let local = |pose: Transform| {
            Transform::from_translation(point(pose.translation)).with_rotation(inv * pose.rotation)
        };
        // A waiting visitor stands beyond the inlet. Their idle
        // animation shouldn't continually rebuild a settled lead.
        let actor = self.actor.filter(|p| {
            !self.engaged || p.xz().distance_squared(self.plug.translation.xz()) < 0.84 * 0.84
        });
        Self {
            side: if charger::dual(model) && self.side < 0. {
                -1.
            } else {
                1.
            },
            plug: local(self.plug),
            vehicle: self.vehicle.map(|(pose, bounds)| (local(pose), bounds)),
            actor: actor.map(point),
            legs: actor
                .and(self.legs)
                .map(|legs| legs.map(|leg| leg.map(point))),
            latch: self.latch,
            engaged: self.engaged,
            indicator: self.indicator,
            pull: self.pull,
        }
    }
}

mod dynamics;
use bevy::camera::visibility::NoFrustumCulling;
pub(in crate::live) use dynamics::{Cable, departure};

struct Stock {
    model: usize,
    suspension: Suspension,
    body: [[Mesh3d; 3]; 2],
    lamp: Mesh3d,
    trigger: [Mesh3d; 2],
    lights: [MeshMaterial3d<StandardMaterial>; 4],
    finishes: [MeshMaterial3d<StandardMaterial>; 3],
    parked: [Mesh3d; 2],
    jacket: MeshMaterial3d<StandardMaterial>,
}

impl Stock {
    fn build(
        model: usize,
        leads: LeadSet,
        suspension: Suspension,
        jacket: MeshMaterial3d<StandardMaterial>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let parked = |side| suspension.wire(model, side, &charger::retracted(model, side));
        let right = Mesh3d(meshes.add(parked(1.)));
        let left = if leads.b.is_some() {
            Mesh3d(meshes.add(parked(-1.)))
        } else {
            right.clone()
        };
        let mut head = |standard| {
            let style = charger::plug_model(model, standard);
            (
                charger::plug(style).map(|m| Mesh3d(meshes.add(m))),
                Mesh3d(meshes.add(charger::rocker(style))),
            )
        };
        let a = head(leads.a);
        let b = leads
            .b
            .filter(|&b| b != leads.a)
            .map(head)
            .unwrap_or_else(|| a.clone());
        Self {
            model,
            suspension,
            body: [a.0, b.0],
            lamp: Mesh3d(meshes.add(charger::lamp(model))),
            trigger: [a.1, b.1],
            lights: charger::lamps().map(|m| MeshMaterial3d(materials.add(m))),
            finishes: charger::finishes().map(|finish| MeshMaterial3d(materials.add(finish))),
            parked: [right, left],
            jacket,
        }
    }
}

struct Moving {
    mesh: Handle<Mesh>,
    cable: Cable,
    last: Deployment,
    settled: f32,
}

struct Reel {
    pin: Vec3,
    plug: [Entity; 3],
    wear: Wear,
    lamp: Entity,
    trigger: Entity,
    signal: usize,
    returned: f32,
    pressed: f32,
    mount: GlobalTransform,
    wire: Entity,
    stored: Mesh3d,
    side: f32,
    moving: Option<Box<Moving>>,
    broken: Option<Box<severed::Broken>>,
    scoring: Option<(Grind, Handle<Mesh>)>,
    out: bool,
}

struct Rig {
    suspension: Suspension,
    leads: LeadSet,
    root: Entity,
    base: Transform,
    model: usize,
    reels: Vec<Reel>,
    visited: bool,
}

impl Rig {
    fn new(commands: &mut Commands, station: Station, stock: &Stock) -> Self {
        let model = station.model;
        let mount = GlobalTransform::from(station.base);
        let mut reels = Vec::with_capacity(station.leads.count());
        let root = commands
            .spawn((
                station.base,
                mount,
                Visibility::Inherited,
                Name::new("Lead rack"),
            ))
            .with_children(|rack| {
                for (index, side) in [1., -1.]
                    .into_iter()
                    .take(station.leads.count())
                    .enumerate()
                {
                    let seat = charger::holster(model, side);
                    let plug = std::array::from_fn(|i| {
                        rack.spawn((
                            seat,
                            mount.mul_transform(seat),
                            stock.body[index][i].clone(),
                            stock.finishes[i].clone(),
                            Pickable::IGNORE,
                            Name::new("Connector"),
                        ))
                        .id()
                    });
                    let stored = stock.parked[index].clone();
                    let lamp = rack
                        .spawn((
                            seat,
                            mount.mul_transform(seat),
                            stock.lamp.clone(),
                            stock.lights[0].clone(),
                            Pickable::IGNORE,
                            Name::new("Connector status"),
                        ))
                        .id();
                    let latch = seat.mul_transform(charger::latch(model, 0.));
                    let trigger = rack
                        .spawn((
                            latch,
                            mount.mul_transform(latch),
                            stock.trigger[index].clone(),
                            stock.finishes[1].clone(),
                            Pickable::IGNORE,
                            Name::new("Thumb latch"),
                        ))
                        .id();
                    let wire = rack
                        .spawn((
                            stored.clone(),
                            stock.jacket.clone(),
                            mount,
                            Pickable::IGNORE,
                            Name::new("Lead and retractor"),
                        ))
                        .id();
                    reels.push(Reel {
                        pin: stock.suspension.pin(model, side),
                        plug,
                        wear: default(),
                        lamp,
                        trigger,
                        pressed: 0.,
                        returned: 0.,
                        signal: 0,
                        mount,
                        wire,
                        stored,
                        side,
                        moving: None,
                        broken: None,
                        scoring: None,
                        out: false,
                    });
                }
            })
            .id();
        Self {
            root,
            suspension: station.suspension,
            leads: station.leads,
            base: station.base,
            model,
            reels,
            visited: true,
        }
    }
}

impl Reel {
    fn place(&self, commands: &mut Commands, pose: Transform) {
        // Handling samples after transform propagation. Write both transforms
        // so that the hand, boot and moving wire all use this frame's pose.
        let world = self.mount.mul_transform(pose);
        for part in self.plug.into_iter().chain([self.lamp]) {
            commands.entity(part).insert((pose, world));
        }
    }

    fn position_plug(&self, commands: &mut Commands, model: usize, pose: Transform, pressed: f32) {
        self.place(commands, pose);
        let latch = pose.mul_transform(charger::latch(model, pressed));
        commands
            .entity(self.trigger)
            .insert((latch, self.mount.mul_transform(latch)));
    }

    fn sync(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        stock: &Stock,
        active: Option<Deployment>,
        condition: Severity,
        dt: f32,
    ) {
        let model = stock.model;
        let rest = charger::holster(model, self.side);
        // Return to the shared parked mesh at the latch, even while the
        // visit remains active as the driver walks back to the vehicle.
        let active = active.filter(|d| d.side == self.side);
        let target = active.filter(|d| {
            rest.translation.distance_squared(d.plug.translation) > 1e-9
                || rest.rotation.dot(d.plug.rotation).abs() < 0.999999
        });
        let pose = target.map_or(rest, |d| d.plug);
        let changed = self.moving.as_ref().map(|m| m.last.plug) != target.map(|d| d.plug);
        let pressed = active.map_or(0., |d| d.latch);
        if changed || self.pressed != pressed {
            self.position_plug(commands, model, pose, pressed);
            self.pressed = pressed;
        }
        // Confirm a successful return on the connector itself. All lights
        // reuse four immutable materials shared by the entire product line.
        self.returned = if changed && target.is_none() && active.is_some() {
            0.57
        } else {
            (self.returned - dt).max(0.)
        };
        let signal = match (active.map_or(0, |d| d.indicator), condition) {
            (_, Severity::Failed) | (0, Severity::Urgent) => 3,
            (0, Severity::Worn) => 1,
            (0, _) if self.returned > 0. => 2,
            (indicator, _) => indicator,
        };
        if self.signal != signal {
            commands
                .entity(self.lamp)
                .insert(stock.lights[signal].clone());
            self.signal = signal;
        }
        let Some(target) = target else {
            if self.moving.take().is_some() {
                commands
                    .entity(self.wire)
                    .insert(self.stored.clone())
                    .remove::<NoFrustumCulling>();
            }
            return;
        };
        if let Some(moving) = self.moving.as_mut() {
            if moving.last == target {
                if dt <= 0. || moving.settled >= 1.65 {
                    return;
                }
                moving.settled += dt;
            } else {
                moving.settled = 0.;
                moving.last = target;
            }
            moving.cable.advance(target, dt);
            if let Some(mut mesh) = meshes.get_mut(&moving.mesh) {
                *mesh = stock
                    .suspension
                    .wire(model, self.side, &moving.cable.points);
            }
        } else {
            let cable = Cable::suspended(model, target, self.pin);
            let mesh = meshes.add(stock.suspension.wire(model, self.side, &cable.points));
            // The stretched cord can leave its parked AABB. Only deployed
            // leads bypass that small static box; they settle to one mesh.
            commands
                .entity(self.wire)
                .insert((Mesh3d(mesh.clone()), NoFrustumCulling));
            self.moving = Some(Box::new(Moving {
                mesh,
                cable,
                last: target,
                settled: 0.,
            }));
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Leads {
    jacket: Option<MeshMaterial3d<StandardMaterial>>,
    stock: HashMap<(usize, Suspension, LeadSet), Stock>,
    // Keep one mesh set per currently visible wear pattern. A condition
    // change swaps the three existing drawables without touching physics.
    worn: HashMap<(usize, Wear), ([Mesh3d; 3], bool)>,
    rigs: HashMap<Entity, Rig>,
}

impl Leads {
    /// Length paid out at a particular gantry above the parked mark.
    /// The drum follows the same SUPPORT node as the tension solver.
    pub(in crate::live) fn payout(&self, base: Vec3, side: f32) -> f32 {
        let Some(rig) = self.rigs.values().find(|r| {
            r.suspension == Suspension::Gantry && r.base.translation.distance_squared(base) < 0.0001
        }) else {
            return 0.;
        };
        let Some(reel) = rig.reels.get(usize::from(side < 0.)) else {
            return 0.;
        };
        let Some(cable) = &reel.moving else {
            return 0.;
        };
        let rest = charger::retracted(rig.model, side)[charger::SUPPORT];
        reel.pin.distance(cable.cable.points[charger::SUPPORT]) - reel.pin.distance(rest)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::live) fn severed(&self, charger: Entity) -> bool {
        self.rigs
            .get(&charger)
            .is_some_and(|r| r.reels.iter().any(Reel::damaged))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::live) fn endpoint(&self, charger: Entity, side: f32) -> Option<Vec3> {
        let rig = self.rigs.get(&charger)?;
        let end = self.points(charger, side)?.last()?;
        Some(rig.base.transform_point(*end))
    }

    /// The very same sample which generated the flexible jacket, in
    /// cabinet-local metres. A resting reel uses the shared stock mesh.
    pub(in crate::live) fn points(
        &self,
        charger: Entity,
        side: f32,
    ) -> Option<&[Vec3; charger::NODES]> {
        let reel = self.rigs.get(&charger)?.reels.get(usize::from(side < 0.))?;
        Some(&reel.moving.as_ref()?.cable.points)
    }

    pub(crate) fn sync(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        dt: f32,
        stations: impl IntoIterator<Item = Station>,
    ) {
        let jacket = self
            .jacket
            .get_or_insert_with(|| MeshMaterial3d(materials.add(charger::jacket_material(images))));
        for station in stations {
            let model = station.model;
            let stock = self
                .stock
                .entry((model, station.suspension, station.leads))
                .or_insert_with(|| {
                    Stock::build(
                        model,
                        station.leads,
                        station.suspension,
                        jacket.clone(),
                        meshes,
                        materials,
                    )
                });
            let rig = self
                .rigs
                .entry(station.entity)
                .or_insert_with(|| Rig::new(commands, station, stock));
            if rig.model != model
                || rig.leads != station.leads
                || rig.base != station.base
                || rig.suspension != station.suspension
            {
                commands.entity(rig.root).try_despawn();
                *rig = Rig::new(commands, station, stock);
            }
            rig.visited = true;
            let active = station.active.map(|d| d.local(station.base, model));
            for (index, reel) in rig.reels.iter_mut().enumerate() {
                // The contact faces are inside the inlet until extraction.
                // Keep the seated shell resident while heat and contact wear
                // change, then expose the new finish as the plug is removed.
                let wear = if active.is_some_and(|p| p.side == reel.side && p.engaged) {
                    reel.wear
                } else {
                    station.wear[index]
                };
                let body = if wear == Wear::default() {
                    &stock.body[index]
                } else {
                    let model = charger::plug_model(model, station.leads.standard(index));
                    let (parts, used) = self.worn.entry((model, wear)).or_insert_with(|| {
                        let body = charger::live_plug(model, wear.0, wear.1);
                        (body.map(|mesh| Mesh3d(meshes.add(mesh))), true)
                    });
                    *used = true;
                    &*parts
                };
                if reel.wear != wear {
                    for (part, mesh) in reel.plug.into_iter().zip(body) {
                        commands.entity(part).insert(mesh.clone());
                    }
                    // Mesh assets can change on a stationary frame. Refresh
                    // the instance transform together with its draw handle.
                    let at = active
                        .filter(|p| p.side == reel.side)
                        .map_or_else(|| charger::holster(model, reel.side), |p| p.plug);
                    reel.place(commands, at);
                    reel.wear = wear;
                }
                reel.sync(
                    commands,
                    meshes,
                    stock,
                    active,
                    station.condition[index],
                    dt,
                );
                if station.damage[index].is_some() || reel.damaged() {
                    reel.damage(
                        commands,
                        meshes,
                        model,
                        station,
                        dt / crate::live::handling::ACTION_RATE,
                    );
                }
                if index == 0
                    && station.damage[index].is_none()
                    && (station.grind.is_some() || reel.scoring.is_some())
                {
                    reel.score(
                        commands,
                        meshes,
                        model,
                        station.grind.filter(|_| active.is_none()),
                    );
                }
                // Match the physical lead to the cassette on its rails.
                // Keep the opposite reel and its condition untouched.
                if reel.out != station.out[index] {
                    reel.out = station.out[index];
                    reel.show_handle(commands, !reel.out);
                    commands.entity(reel.wire).insert(if reel.out {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
                }
            }
        }
        self.worn.retain(|_, (_, used)| std::mem::take(used));
        self.rigs.retain(|_, rig| {
            if std::mem::take(&mut rig.visited) {
                true
            } else {
                commands.entity(rig.root).try_despawn();
                false
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::{components::Charger, resources::ChargerPadType::*};

    #[test]
    fn live_meshes_follow_each_installed_plug_through_refits_and_wear() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let mut rigs = Leads::default();
        let mut meshes = Assets::default();
        let mut materials = Assets::default();
        let mut images = Assets::default();
        let mut previous = None;
        for pad in [
            L2,
            L2Nacs,
            DCFC100,
            DCFC100Nacs,
            DCFC50,
            DCFC150,
            DCFC150Mixed,
            DCFC150Nacs,
            DCFC350Nacs,
            DCFC350Mixed,
            DCFC350,
            MCS1000,
        ] {
            let leads = pad.lead_set();
            let c = Charger {
                charger_type: pad.to_charger_type(),
                rated_power_kw: pad.power_kw(),
                leads: Some(leads),
                ..default()
            };
            let model = super::super::model_for(&c);
            assert_eq!(charger::dual(model), leads.b.is_some(), "{pad:?} docks");
            for grade in [0, 2] {
                let wear = ([grade; 7], grade);
                let station = Station {
                    entity,
                    model,
                    leads,
                    base: default(),
                    suspension: default(),
                    active: None,
                    condition: [
                        if grade == 0 {
                            Severity::Normal
                        } else {
                            Severity::Worn
                        },
                        Severity::Failed,
                    ],
                    damage: [None; 2],
                    loot: None,
                    grind: None,
                    wear: [wear; 2],
                    out: [false; 2],
                    service: false,
                };
                rigs.sync(
                    &mut world.commands(),
                    &mut meshes,
                    &mut materials,
                    &mut images,
                    0.,
                    [station],
                );
                world.flush();
                let rig = &rigs.rigs[&entity];
                if let Some(old) = previous.replace(rig.root) {
                    assert_eq!(world.entities().contains(old), grade != 0, "{pad:?} rack");
                }
                assert_eq!(rig.reels.len(), leads.count(), "{pad:?}");
                for (i, reel) in rig.reels.iter().enumerate() {
                    let standard = leads.standard(i);
                    let style = charger::plug_model(model, standard);
                    assert_eq!(charger::used_pins(style), standard.terminals());
                    assert_eq!(reel.side, [1., -1.][i]);
                    assert_eq!(reel.signal, if i == 1 { 3 } else { usize::from(grade > 0) });
                    let expected = if grade == 0 {
                        charger::plug(style)
                    } else {
                        charger::live_plug(style, wear.0, wear.1)
                    };
                    for (part, reference) in reel.plug.iter().zip(expected) {
                        let mesh = meshes.get(&world.get::<Mesh3d>(*part).unwrap().0).unwrap();
                        assert_eq!(
                            mesh.count_vertices(),
                            reference.count_vertices(),
                            "{pad:?} {i} {grade}"
                        );
                    }
                }
            }
        }
    }
}
