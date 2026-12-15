//! Service view of one actual cabinet. The same dimensions and moving
//! frames drive the meshes, the pointer hit targets and the worker's reach.
//! All coordinates are metres from the pad, with +Z towards the customer.
use super::*;
use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster};

#[path = "garage/motion.rs"]
mod motion;
#[allow(
    unused_imports,
    reason = "Only the live game locates interactive parts"
)]
pub(crate) use motion::target;
use motion::{Joint, Layout};

#[derive(Component, Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Door,
    Display,
    Reader,
    Shield,
    Retainer(usize),
    Cassette(usize),
    Spare(usize),
    Old(usize),
    Guide(usize),
    Fan,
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
#[path = "garage/detail.rs"]
mod detail;
#[path = "garage/display.rs"]
mod display;
#[path = "garage/inserts.rs"]
mod inserts;
#[path = "garage/power.rs"]
mod power;
#[path = "garage/rack.rs"]
mod rack;
#[path = "garage/tray.rs"]
mod tray;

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
}

impl Show {
    fn enabled(self, pose: &Pose) -> bool {
        match self {
            Self::Always => true,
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

fn components(model: usize, number: usize, revision: [u32; 2], rating: f32) -> Vec<Group> {
    let l = Layout::new(model);
    let mut groups = Vec::new();
    body::build(l, number, rating, &mut groups);
    rack::build(l, &mut groups);
    inserts::build(l, number, revision, &mut groups);
    tray::build(l, &mut groups);
    groups
}

type Skin = MeshMaterial3d<StandardMaterial>;

enum Surface {
    Static,
    Indicator([Skin; 4]),
    Focus(Part, [Skin; 2]),
    Paint([Skin; 3]),
    Harness(u16),
    Impeller(motion::FanDrive),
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
    number: usize,
    revision: [u32; 2],
    rating: f32,
) {
    let mut material = |paint| MeshMaterial3d(materials.add(paint));
    let paints = finishes_for_unit(
        Status::Servicing,
        server.load("kw://v2/art/charger/atlas.png"),
    )
    .map(|(name, paint)| (name, material(paint)));
    let wrap = [
        paints[8].1.clone(),
        material(coating(1)),
        material(coating(2)),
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
            emissive: tint(0x44ead5) * 0.29,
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
    for group in components(model, number, revision, rating) {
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
                        printed: bool| {
            if batch.indices.is_empty() {
                return;
            }
            let geometry = if matches!(&surface, Surface::Meter(..) | Surface::Markings(..)) {
                retained(batch)
            } else {
                batch.finish()
            };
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
                );
                continue;
            }
            let surface = match (i, part) {
                (2, Some(p @ (Part::ModuleControl(_) | Part::ModuleCore(_)))) => {
                    Surface::Focus(p, focus.clone())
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
            );
        }
        emit(
            print,
            ink.clone(),
            "Service legends",
            if let Joint::Module(slot) | Joint::Core(slot) = joint {
                Surface::Markings(slot, power::Markings::default())
            } else {
                Surface::Static
            },
            show,
            true,
        );
        if let Some(p) = part {
            emit(
                accent,
                marker.clone(),
                "Selected component",
                Surface::Static,
                Show::Selected(p),
                true,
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
        let show = segment.show.enabled(pose);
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
            Surface::Meter(i, last) => {
                let next = power::Meter::from_pose(pose, *i);
                if next != *last
                    && let Some(gauge) = meshes.get_mut(&mesh.0)
                {
                    *gauge = retained(next.pixels(layout));
                    segment.surface = Surface::Meter(*i, next);
                }
                continue;
            }
            Surface::Markings(i, last) => {
                let next = power::Markings::from_pose(pose, *i);
                if next != *last
                    && let Some(labels) = meshes.get_mut(&mesh.0)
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
                    && let Some(screen) = meshes.get_mut(&mesh.0)
                {
                    *screen = next.mesh(segment.model, *kw);
                    segment.surface = Surface::Lcd(next, *kw);
                }
                continue;
            }
            Surface::Harness(last) => {
                let opening = (pose.door.clamp(0., 1.) * 1000.).round() as u16;
                if opening != *last
                    && let Some(line) = meshes.get_mut(&mesh.0)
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
