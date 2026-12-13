//! Service view of one actual cabinet. The same dimensions and moving
//! frames drive the meshes, the pointer hit targets and the worker's reach.
//! All coordinates are metres from the pad, with +Z towards the customer.
use super::*;
use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster};

#[path = "garage/motion.rs"]
mod motion;
use motion::{Joint, Layout};
#[allow(
    unused_imports,
    reason = "Only the live game locates interactive parts"
)]
pub(crate) use motion::{contact, target};

#[derive(Component, Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Door,
    Display,
    Isolation,
    Reader,
    Shield,
    Retainer(usize),
    Cassette(usize),
    Spare(usize),
    Old(usize),
    Guide(usize),
    Fan,
    Filter,
    FilterMedia,
    Pleats(usize),
    Rear,
    Guard,
    Branch(usize),
    Inlet,
    Output,
    Rack,
    /// DC power stage. Slot zero is physically lowest.
    Module(usize),
    ModuleControl(usize),
    ModuleCore(usize),
    Controller,
}

/// Test progress belongs to the work order. Rendering an animated sweep
/// never starts a meter or feeds energy back into the simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Diagnostic {
    #[default]
    Service,
    Startup(f32),
    Bench(f32),
    Metered {
        progress: f32,
        output_kw: f32,
        target_kw: f32,
    },
    Started,
    Passed,
    Failed,
}

/// 0 = assembled, 1 = full travel, except for fitted which travels
/// from cart to cabinet. Taking the wrong part out is fully reversible.
#[derive(Component, Debug, Copy, Clone, PartialEq, Default)]
pub(crate) struct Pose {
    pub spare: [bool; 2],
    pub door: f32,
    pub shield: f32,
    pub retainers: [f32; 2],
    /// Signed offset across the open rails, positive towards cabinet +X.
    pub alignment: [f32; 2],
    /// Unit distance still to press home on the new cartridge.
    pub short_seat: [f32; 2],
    /// Independent cam travel under the retainer handle, from 0 to 1.
    pub torque: [f32; 2],
    /// The hand solver and both sections of the telescoping slides use
    /// this same distance. Zero is fully seated, one is the outer stop.
    pub module_travel: [f32; 3],
    /// The filter carrier tips once its rear edge clears the slides.
    pub filter_travel: f32,
    pub filter_dust: [f32; 3],
    pub embedded: f32,
    pub knock: Option<(usize, f32, f32)>,
    pub filter_swap: f32,
    pub rear: f32,
    pub guard: f32,
    /// Down for standby, centre for a trip, up for enabled.
    pub branch: [f32; 3],
    /// Normalized position of the hand brush, left to right.
    pub filter_sweep: Option<f32>,
    /// Full swap gesture for the power core sitting in this drawer.
    pub module_swap: [f32; 3],
    /// Per-slot state from the energy simulation, numbered bottom first.
    /// 0 standby, 1 healthy, 2 hot, 3 tripped, 4 worn.
    pub module_status: [u8; 3],
    pub module_load: [f32; 3],
    pub module_fresh: [bool; 3],
    pub removed: [f32; 2],
    pub fitted: [f32; 2],
    pub guide: [f32; 2],
    pub cut: [bool; 2],
    pub original_upgraded: [bool; 2],
    pub upgraded: [bool; 2],
    pub powered: bool,
    pub tested: bool,
    pub diagnostic: Diagnostic,
    pub seconds: f32,
    pub finish: u8,
    pub focus: Option<Part>,
}

impl Pose {
    fn module_connected(&self, i: usize) -> bool {
        self.powered && self.module_travel[i] <= 0.018
    }

    fn signal(&self) -> usize {
        if !self.powered {
            0
        } else if self.diagnostic == Diagnostic::Failed {
            3
        } else if self.tested {
            2
        } else {
            1
        }
    }
}

#[path = "garage/body.rs"]
mod body;
#[path = "garage/cooling.rs"]
mod cooling;
#[path = "garage/detail.rs"]
mod detail;
#[path = "garage/display.rs"]
mod display;
#[path = "garage/distribution.rs"]
mod distribution;
#[path = "garage/inserts.rs"]
mod inserts;
#[path = "garage/power.rs"]
mod power;
#[path = "garage/rack.rs"]
mod rack;
#[path = "garage/tray.rs"]
pub(crate) mod tray;

/// A switch changes only the relevant child. Reversing an action cannot
/// reset the finish, fan, wear, tray or any of the other moving parts.
#[derive(Clone, Copy, Default)]
enum Show {
    #[default]
    Always,
    Screen(bool),
    Test,
    Cut(usize, bool),
    Proud(usize),
    Meter(usize),
    Enhanced(usize, bool),
    Exterior(usize),
    Selected(Part),
    Brushing,
    Dust,
}

impl Show {
    fn enabled(self, pose: &Pose) -> bool {
        match self {
            Self::Always => true,
            Self::Dust => pose.knock.is_some_and(|(_, t, _)| t > 0.26 && t < 1.),
            Self::Brushing => pose.filter_sweep.is_some() && pose.filter_travel > 0.99,
            Self::Screen(passed) => pose.powered && pose.tested == passed,
            Self::Test => pose.powered && pose.diagnostic != Diagnostic::Service,
            Self::Cut(i, cut) => pose.cut[i] == cut,
            Self::Meter(i) => power::Meter::from_pose(pose, i).lamp() != 0,
            // A tightened guide can mask almost all the gap. The return
            // springs still hold both witness windows open until seated.
            Self::Proud(i) => pose.fitted[i] > 0.5 && pose.short_seat[i] > 0.015,
            Self::Enhanced(i, spare) => {
                if spare {
                    pose.upgraded[i]
                } else {
                    pose.original_upgraded[i]
                }
            }
            Self::Exterior(i) => {
                // The roller comes away with its head when the casting
                // leaves the rails. A refit brings the original kit back.
                if pose.fitted[i] >= 0.75 {
                    pose.upgraded[i]
                } else {
                    pose.removed[i] <= 0.25 && pose.original_upgraded[i]
                }
            }
            Self::Selected(part) => {
                pose.focus == Some(part)
                    || match part {
                        Part::Old(i) => {
                            pose.removed[i] < 0.5 && pose.focus == Some(Part::Cassette(i))
                        }
                        Part::Spare(i) => {
                            pose.fitted[i] > 0.5 && pose.focus == Some(Part::Cassette(i))
                        }
                        _ => false,
                    }
            }
        }
    }
}

struct Group {
    joint: Joint,
    part: Option<Part>,
    show: Show,
    parts: Parts,
    ink: Batch,
    accent: Batch,
}

impl Group {
    fn new(joint: Joint, part: Option<Part>) -> Self {
        Self {
            joint,
            part,
            show: Show::Always,
            parts: default(),
            ink: default(),
            accent: default(),
        }
    }
}

fn components(
    model: usize,
    leads: LeadSet,
    number: usize,
    revision: [u32; 2],
    rating: f32,
) -> Vec<Group> {
    let l = Layout::new(model);
    let mut groups = Vec::new();
    body::build(l, leads, number, rating, &mut groups);
    rack::build(l, &mut groups);
    inserts::build(l, number, revision, &mut groups);
    combine_frame(&mut groups);
    groups
}

fn join(to: &mut Batch, from: &mut Batch) {
    let start = to.offset();
    to.indices.extend(from.indices.drain(..).map(|i| i + start));
    to.positions.append(&mut from.positions);
    to.normals.append(&mut from.normals);
    to.colors.append(&mut from.colors);
    to.uvs.append(&mut from.uvs);
    debug_assert!(to.uvs.is_empty() || to.uvs.len() == to.positions.len());
}

// Permanent fittings can share a draw per material. Decals from separate
// print sheets, moving parts and independently switched lamps stay separate.
fn combine_frame(groups: &mut Vec<Group>) {
    let mut frame = Group::new(Joint::Frame, None);
    for g in groups.iter_mut() {
        if g.joint != Joint::Frame || !matches!(g.show, Show::Always) {
            continue;
        }
        if !matches!(g.part, Some(Part::Inlet | Part::Controller)) {
            join(&mut frame.ink, &mut g.ink);
        }
        let a = &mut frame.parts;
        let b = &mut g.parts;
        for (to, from) in [
            (&mut a.steel, &mut b.steel),
            (&mut a.rubber, &mut b.rubber),
            (&mut a.enamel, &mut b.enamel),
            (&mut a.glass, &mut b.glass),
            (&mut a.led, &mut b.led),
            (&mut a.labels, &mut b.labels),
        ] {
            join(to, from);
        }
    }
    groups.push(frame);
}

type Skin = MeshMaterial3d<StandardMaterial>;

enum Surface {
    Static,
    Indicator([Skin; 4]),
    Focus(Part, [Skin; 2]),
    Paint([Skin; 3]),
    Harness(u16),
    Impeller(motion::FanDrive),
    Media(cooling::Loading),
    Dust(Option<cooling::Puff>),
    Lcd(display::Page, f32),
    Meter(usize, power::Meter),
    Markings(usize, power::Markings),
}

fn retained(batch: Batch) -> Mesh {
    let mut mesh = batch.finish();
    mesh.asset_usage = RenderAssetUsages::default();
    mesh
}

#[derive(Component)]
pub(crate) struct Segment {
    model: usize,
    joint: Joint,
    show: Show,
    surface: Surface,
}

/// All meter coordinates use the fixed distribution frame. The portable
/// kit stays full-size on the smaller pedestal, only its terminal pitch varies.
pub(crate) fn test_block(model: usize) -> Transform {
    let layout = Layout::new(model);
    let frame = layout.distribution();
    Transform::from_translation(frame.transform_point(layout.test_center()))
        .with_rotation(frame.rotation)
}

pub(crate) fn terminal_scale(model: usize) -> f32 {
    Layout::new(model).k
}

pub(crate) fn terminal(model: usize, index: usize) -> Vec3 {
    let layout = Layout::new(model);
    layout.test_offset(index) * layout.k
}

/// The circuit ID stays on the customer door, independent of the test bay.
pub(crate) fn disconnect_plate(model: usize) -> Vec3 {
    let front = Layout::new(model).front;
    if model == 1 {
        vec3(0., 0.866, front + 0.014)
    } else {
        vec3(0., 0.756, front + 0.019)
    }
}

impl Segment {
    pub(crate) fn door_label(model: usize) -> Self {
        Self {
            model,
            joint: Joint::Door,
            show: Show::Always,
            surface: Surface::Static,
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(PostUpdate, animate.before(TransformSystems::Propagate));
}

/// Allocate once when entering the job. Each rigid assembly shares the
/// original enamel, steel, glass and rubber finishes with the closed unit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    model: usize,
    leads: LeadSet,
    number: usize,
    revision: [u32; 2],
    rating: f32,
) {
    let mut material = |paint| MeshMaterial3d(materials.add(paint));
    let paints = finishes_for_unit(
        Status::Servicing,
        server.load("kw://v2/art/charger/atlas.png"),
    )
    .into_iter()
    .enumerate()
    .map(|(index, (name, mut paint))| {
        if matches!(index, 0 | 2 | 8) {
            paint.perceptual_roughness = if index == 2 { 0.49 } else { 0.61 };
            paint.clearcoat *= 0.62;
            paint = finish::coated(server, paint);
        }
        (name, material(paint))
    })
    .collect::<Vec<_>>();
    let jacket = |n| {
        finish::coated(
            server,
            StandardMaterial {
                perceptual_roughness: 0.61,
                clearcoat: 0.54,
                ..coating(n)
            },
        )
    };
    let wrap = [
        paints[8].1.clone(),
        material(jacket(1)),
        material(jacket(2)),
    ];
    let lamps = [
        material(StandardMaterial {
            base_color: Color::srgb(0.22, 0.25, 0.26),
            perceptual_roughness: 0.29,
            ..default()
        }),
        paints[5].1.clone(),
        material(signal(Status::Available)),
        material(signal(Status::Fault)),
    ];
    let atlas: Handle<Image> = server.load("kw://v2/art/charger/service.png");
    let ink = material(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
        perceptual_roughness: 0.44,
        ..default()
    });
    let distribution_ink = material(StandardMaterial {
        base_color_texture: Some(server.load("kw://v2/art/charger/distribution.png")),
        perceptual_roughness: 0.52,
        ..default()
    });
    let dust = material(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let marker = material(StandardMaterial {
        base_color: Color::srgb(0.4, 1., 0.88),
        emissive: tint(0x51ffd6) * 2.6,
        perceptual_roughness: 0.25,
        ..default()
    });
    // The control and the power core already have dedicated rigid
    // meshes. Reuse those castings for focus without another draw.
    let focus = [
        paints[2].1.clone(),
        material(StandardMaterial {
            base_color: Color::LinearRgba(tint(0xafffe4)),
            emissive: tint(0x44ead5) * 0.16,
            metallic: 0.46,
            perceptual_roughness: 0.31,
            ..default()
        }),
    ];
    let display = material(StandardMaterial {
        base_color_texture: Some(atlas.clone()),
        emissive_texture: Some(atlas),
        emissive: LinearRgba::WHITE * 1.24,
        perceptual_roughness: 0.3,
        clearcoat: 0.32,
        clearcoat_perceptual_roughness: 0.16,
        ..default()
    });
    for group in components(model, leads, number, revision, rating) {
        let Group {
            joint,
            part,
            show,
            parts,
            ink: print,
            accent,
        } = group;
        let mut emit = |batch: Batch,
                        skin: Skin,
                        name: &'static str,
                        surface: Surface,
                        when: Show,
                        printed: bool,
                        texture: Option<bool>| {
            if batch.indices.is_empty() {
                return;
            }
            let mut geometry = if matches!(
                &surface,
                Surface::Meter(..) | Surface::Markings(..) | Surface::Media(_) | Surface::Dust(_)
            ) {
                retained(batch)
            } else {
                batch.finish()
            };
            if let Some(brushed) = texture {
                finish::grain(&mut geometry, brushed);
            }
            let mut child = parent.spawn((
                Name::new(name),
                Mesh3d(meshes.add(geometry)),
                skin,
                Segment {
                    model,
                    joint,
                    show: when,
                    surface,
                },
                Pickable::IGNORE,
            ));
            if let Some(p) = part {
                child.insert(p);
            }
            if printed {
                child.insert(NotShadowCaster);
            }
            if matches!(when, Show::Dust) {
                // Its first mesh is only a placeholder. A later burst
                // can be over a different third of a zoomed-in tray.
                child.insert(NoFrustumCulling);
            }
        };
        for (i, batch) in parts.into_batches().into_iter().enumerate() {
            if batch.indices.is_empty() {
                continue;
            }
            if i == 7
                && let Joint::Module(slot) = joint
            {
                emit(
                    batch,
                    display.clone(),
                    "Module load",
                    Surface::Meter(slot, power::Meter::default()),
                    Show::Meter(slot),
                    true,
                    None,
                );
                continue;
            }
            if matches!(show, Show::Dust) {
                emit(
                    batch,
                    dust.clone(),
                    "Dust released",
                    Surface::Dust(None),
                    show,
                    true,
                    None,
                );
                continue;
            }
            let surface = match (i, part) {
                (
                    2,
                    Some(
                        p @ (Part::ModuleControl(_)
                        | Part::ModuleCore(_)
                        | Part::Guard
                        | Part::Branch(_)),
                    ),
                ) => Surface::Focus(p, focus.clone()),
                (3, Some(Part::FilterMedia)) if joint == Joint::Element => {
                    Surface::Media(default())
                }
                (3, _) if matches!(joint, Joint::Fan(_)) => Surface::Impeller(default()),
                (5, _) => Surface::Indicator(lamps.clone()),
                (8, _) => Surface::Paint(wrap.clone()),
                _ => Surface::Static,
            };
            let (name, paint) = &paints[i];
            emit(
                batch,
                paint.clone(),
                name,
                surface,
                show,
                matches!(i, 5..=7),
                match i {
                    0 | 8 => Some(false),
                    2 => Some(true),
                    _ => None,
                },
            );
        }
        emit(
            print,
            if matches!(part, Some(Part::Inlet | Part::Rear | Part::Guard)) {
                distribution_ink.clone()
            } else {
                ink.clone()
            },
            "Service legends",
            if let Joint::Module(slot) | Joint::Core(slot) = joint {
                Surface::Markings(slot, power::Markings::default())
            } else {
                Surface::Static
            },
            show,
            true,
            None,
        );
        if let Some(p) = part {
            emit(
                accent,
                marker.clone(),
                "Selected component",
                Surface::Static,
                Show::Selected(p),
                true,
                None,
            );
        }
    }
    let page = display::Page::Startup(0);
    parent.spawn((
        Name::new("Cabinet diagnostics"),
        Part::Display,
        Mesh3d(meshes.add(page.mesh(model, rating))),
        display,
        Segment {
            model,
            joint: Joint::Door,
            show: Show::Test,
            surface: Surface::Lcd(page, rating),
        },
        Pickable::IGNORE,
        NotShadowCaster,
    ));
    parent.spawn((
        Name::new("Door loom"),
        Mesh3d(meshes.add(body::harness(Layout::new(model), 0.))),
        paints[3].1.clone(),
        Segment {
            model,
            joint: Joint::Frame,
            show: Show::Always,
            surface: Surface::Harness(0),
        },
        Pickable::IGNORE,
        NoFrustumCulling,
    ));
}

/// Each node is a direct child of the same Pose. Only the moving loom,
/// readouts and changed module markings need new vertices.
#[allow(clippy::type_complexity)]
pub(crate) fn animate(
    cabinets: Query<&Pose>,
    mut nodes: Query<(
        &ChildOf,
        &mut Segment,
        &Mesh3d,
        &mut Skin,
        &mut Transform,
        &mut Visibility,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if cabinets.is_empty() {
        return;
    }
    for (parent, mut segment, mesh, mut paint, mut transform, mut visible) in &mut nodes {
        let Ok(pose) = cabinets.get(parent.parent()) else {
            continue;
        };
        let show = segment.show.enabled(pose)
            && match segment.joint {
                Joint::Spare(i) => pose.spare[i],
                _ => true,
            };
        visible.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if !show {
            continue;
        }
        let layout = Layout::new(segment.model);
        let joint = segment.joint;
        if joint != Joint::Frame {
            let mut placement = layout.frame(pose, joint);
            if let Joint::Fan(i) = joint
                && let Surface::Impeller(drive) = &mut segment.surface
            {
                placement.rotation = drive.advance(layout, pose, i);
            }
            transform.set_if_neq(placement);
        }
        let desired = match &segment.surface {
            Surface::Static | Surface::Impeller(_) => continue,
            Surface::Paint(colors) => &colors[usize::from(pose.finish).min(2)],
            Surface::Focus(part, colors) => &colors[usize::from(pose.focus == Some(*part))],
            Surface::Indicator(colors) => {
                let signal = if let Joint::Module(i) = segment.joint {
                    power::Meter::from_pose(pose, i).lamp()
                } else {
                    pose.signal()
                };
                &colors[signal]
            }
            Surface::Dust(last) => {
                if let Some(next) = cooling::Puff::from_pose(pose)
                    && Some(next) != *last
                    && let Some(mut dust) = meshes.get_mut(&mesh.0)
                {
                    *dust = retained(next.particles(layout));
                    segment.surface = Surface::Dust(Some(next));
                }
                continue;
            }
            Surface::Media(last) => {
                let next = cooling::Loading::from_pose(pose);
                if next != *last
                    && let Some(mut media) = meshes.get_mut(&mesh.0)
                {
                    *media = retained(next.fold(layout));
                    segment.surface = Surface::Media(next);
                }
                continue;
            }
            Surface::Meter(i, last) => {
                let next = power::Meter::from_pose(pose, *i);
                if next != *last
                    && let Some(mut gauge) = meshes.get_mut(&mesh.0)
                {
                    *gauge = retained(next.pixels(layout));
                    segment.surface = Surface::Meter(*i, next);
                }
                continue;
            }
            Surface::Markings(i, last) => {
                let next = power::Markings::from_pose(pose, *i);
                if next != *last
                    && let Some(mut labels) = meshes.get_mut(&mesh.0)
                {
                    *labels = retained(if matches!(joint, Joint::Core(_)) {
                        next.core_label(layout, *i)
                    } else {
                        next.print(layout, *i)
                    });
                    segment.surface = Surface::Markings(*i, next);
                }
                continue;
            }
            Surface::Lcd(last, kw) => {
                let next = display::Page::from(pose.diagnostic);
                if *last != next
                    && let Some(mut screen) = meshes.get_mut(&mesh.0)
                {
                    *screen = next.mesh(segment.model, *kw);
                    segment.surface = Surface::Lcd(next, *kw);
                }
                continue;
            }
            Surface::Harness(last) => {
                let opening = (pose.door.clamp(0., 1.) * 1000.).round() as u16;
                if opening != *last
                    && let Some(mut line) = meshes.get_mut(&mesh.0)
                {
                    *line = body::harness(layout, pose.door);
                    segment.surface = Surface::Harness(opening);
                }
                continue;
            }
        };
        if paint.0 != desired.0 {
            *paint = desired.clone();
        }
    }
}

#[cfg(test)]
#[path = "garage/tests.rs"]
mod tests;
