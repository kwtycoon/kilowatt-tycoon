//! Common station mouldings, plus the ink, optics and small LCD surface
//! that are specific to an individual dispenser. Twenty stations of the
//! same rating share their body meshes, including the rear service panels.
use super::*;
use bevy::light::NotShadowCaster;
use std::collections::HashMap;

impl Batch {
    fn printed(&mut self, axis: Plane, p: Vec3, w: f32, h: f32, uv: [usize; 4], paint: u32) {
        let start = self.colors.len();
        self.decal(axis, p, w, h, uv);
        self.colors[start..].fill(tint(paint).to_f32_array());
    }

    pub(super) fn number(&mut self, axis: Plane, p: Vec3, text: &str, w: f32, h: f32, paint: u32) {
        let step = |digit| if digit == b'.' { 0.45 } else { 1. };
        let scale = w / text.bytes().map(step).sum::<f32>();
        let mut left = -w * 0.5;
        for digit in text.bytes() {
            let width = scale * step(digit);
            let glyph = if digit == b'.' {
                10
            } else {
                usize::from(digit - b'0')
            };
            self.printed(
                axis,
                p + axis.map(left + width * 0.5, 0., 0.),
                scale,
                h,
                [glyph * 64, 512, 64, 96],
                paint,
            );
            left += width;
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Console {
    pub(super) k: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    pub(super) ac: bool,
}
impl Console {
    pub(super) fn for_model(model: usize) -> Self {
        let s = size(model);
        let ac = model == 1;
        Self {
            k: if ac {
                0.74
            } else {
                ((s.width - 0.205) / 0.515).min(1.115)
            },
            y: if ac { 1.074 } else { 1.255 },
            z: s.depth * 0.5 + if ac { 0. } else { 0.0135 },
            ac,
        }
    }
    pub(super) fn at(self, x: f32, h: f32, depth: f32) -> Vec3 {
        vec3(x * self.k, self.y + h * self.k, self.z + depth)
    }

    pub(super) fn layout(self) -> (f32, f32, f32, f32) {
        if self.ac {
            (0., 0.008, 0., -0.169)
        } else {
            (-0.069, -0.064, 0.154, -0.025)
        }
    }
}

/// Protected through-door test points. Their face plane is also the
/// mechanical stop for the two probe tips.
pub(super) fn isolation(model: usize) -> (Vec3, f32) {
    let depth = size(model).depth * 0.5;
    if model == 1 {
        (vec3(-0.086, 0.951, depth + 0.040), 0.63)
    } else {
        (
            vec3(
                if model == 2 { -0.111 } else { -0.151 },
                0.762,
                depth + 0.031,
            ),
            1.,
        )
    }
}

/// Shared by the street model, close-up mouldings, printed legends and
/// both hand targets. The pedestal has no DC link or third phase.
pub(super) fn test_points(model: usize) -> impl Iterator<Item = (Vec3, u32)> {
    let ac = model == 1;
    let k = isolation(model).1;
    let colors = if ac {
        [0xe8b13d, 0xe8b13d, 0x4cc19a, 0, 0, 0]
    } else {
        [0xe8b13d, 0xe8b13d, 0xe8b13d, 0xaebecd, 0xf55240, 0x4cc19a]
    };
    colors
        .into_iter()
        .enumerate()
        .filter_map(move |(i, paint)| {
            let x = (i % 3) as f32 * 0.034 - 0.034;
            let y = if ac {
                -0.007
            } else if i < 3 {
                0.014
            } else {
                -0.026
            };
            (paint != 0).then_some((vec3(x, y, 0.) * k, paint))
        })
}

impl Parts {
    pub(super) fn test_socket(&mut self, model: usize) {
        use Plane::Front;
        let (at, k) = isolation(model);
        self.rubber.case(
            Front,
            at - Vec3::Z * (0.014 * k),
            vec3(0.112, 0.086, 0.014) * k,
            0.008 * k,
            0x162632,
        );
        for side in [-1., 1.] {
            self.steel
                .screw(Front, at + vec3(side * 0.049, 0., -0.006) * k, 0.0035 * k);
        }
        for (offset, paint) in test_points(model) {
            let p = at + offset;
            self.enamel.bore(
                p,
                Vec3::Z,
                &[
                    (-0.008 * k, 0.0115 * k),
                    (-0.001 * k, 0.0115 * k),
                    (0., 0.010 * k),
                    (0., 0.007 * k),
                ],
                paint,
            );
            self.rubber.bore(
                p,
                Vec3::Z,
                &[
                    (0., 0.007 * k),
                    (-0.002 * k, 0.0055 * k),
                    (-0.006 * k, 0.0055 * k),
                    (-0.006 * k, 0.0001 * k),
                ],
                0x061016,
            );
            self.steel.bore(
                p,
                Vec3::Z,
                &[
                    (-0.006 * k, 0.003 * k),
                    (-0.005 * k, 0.0025 * k),
                    (-0.005 * k, 0.0018 * k),
                ],
                0xc9a66e,
            );
        }
    }
}

/// Surface of the contactless reader, shared by the model and the tester.
#[allow(dead_code, reason = "Only the live scene has a repair crew")]
pub(crate) fn reader(model: usize) -> Vec3 {
    let c = Console::for_model(model);
    let (_, _, x, y) = c.layout();
    c.at(x, y, 0.049)
}

/// Values are quantized to the resolution of the display. Progress is
/// a fraction of the order or of the current repair on a service screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Readout {
    pub status: Status,
    pub deci_kw: u16,
    pub deci_kwh: u16,
    pub progress: u8,
}

fn decimal(tenths: u16) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

impl Readout {
    fn panel(self, model: usize) -> Mesh {
        use Plane::Front;
        let c = Console::for_model(model);
        let (x, y, rx, ry) = c.layout();
        let mut batch = Batch::default();
        batch.decal(
            Front,
            c.at(rx, ry, 0.049),
            0.085 * c.k,
            0.085 * c.k,
            [0, 384, 128, 128],
        );
        let center = c.at(x, y, 0.043);
        let (width, height) = (0.239 * c.k, 0.177 * c.k);
        let at = |u: f32, v: f32| {
            center + vec3((u / 256. - 0.5) * width, (0.5 - v / 192.) * height, 0.00045)
        };
        let rect = match self.status {
            Status::Available => [0, 192, 256, 192],
            Status::Fault => [512, 192, 256, 192],
            Status::Servicing => [916, 800, 106, 80],
            Status::Disabled => [768, 192, 256, 192],
            Status::Reserved => [0, 800, 256, 192],
            Status::Connecting => [512, 608, 256, 192],
            Status::Returning => [768, 608, 256, 192],
            Status::Held => [256, 608, 256, 192],
            Status::Charging => [0, 608, 256, 192],
        };
        batch.decal(Front, center, width, height, rect);
        if self.status == Status::Charging {
            let power = decimal(self.deci_kw);
            let energy = decimal(self.deci_kwh);
            let w = (35. * (power.len() as f32 - 0.55)).min(152.);
            batch.number(
                Front,
                at(165. - w * 0.5, 81.),
                &power,
                w * width / 256.,
                62. * height / 192.,
                0xf3fcff,
            );
            let w = (18. * (energy.len() as f32 - 0.55)).min(96.);
            batch.number(
                Front,
                at(107. - w * 0.5, 130.),
                &energy,
                w * width / 256.,
                29. * height / 192.,
                0x84e6ff,
            );
        } else if self.status == Status::Servicing {
            let digits = self.progress.to_string();
            let w = 46. * digits.len() as f32;
            batch.number(
                Front,
                at(153. - w * 0.5, 97.),
                &digits,
                w * width / 256.,
                66. * height / 192.,
                0xc5ffec,
            );
        }
        if matches!(self.status, Status::Charging | Status::Servicing) {
            let fraction = self.progress as f32 / 100.;
            if fraction > 0. {
                let len = fraction * 224.;
                batch.printed(
                    Front,
                    at(16. + len * 0.5, 167.),
                    len * width / 256.,
                    14. * height / 192.,
                    [710, 521, 48, 69],
                    if self.status == Status::Charging {
                        0x19c7e5
                    } else {
                        0x55eebb
                    },
                );
            }
        }
        // The screen is opaque glass. Cut out the ink between the numerals
        // with alpha masking in the shared emissive material.
        let mut mesh = batch.finish();
        mesh.asset_usage = RenderAssetUsages::default();
        mesh
    }
}

pub(super) fn face_label(b: &mut Batch, model: usize, id: usize, rating: f32) {
    use Plane::Front;
    let unit = format!("{id:02}");
    let c = Console::for_model(model);
    let s = size(model);
    let cap = s.height - if c.ac { 0.088 } else { 0.168 };
    let h = (cap + c.y + 0.254 * c.k) * 0.5;
    let k = if c.ac { 0.59 } else { c.k };
    b.number(
        Front,
        vec3(0.142 * k, h, c.z + 0.0016),
        &unit,
        0.219 * k,
        0.157 * k,
        BLACK,
    );
    let label = |dy: f32, dx: f32| vec3((-0.128 + dx) * k, h + dy * k, c.z + 0.0016);
    b.decal(
        Front,
        label(0.022, 0.),
        0.212 * k,
        0.071 * k,
        [768, 512, 256, 96],
    );
    let nameplate = if rating.fract().abs() > 0.05 {
        format!("{rating:.1}")
    } else {
        format!("{rating:.0}")
    };
    let width = (nameplate.len() as f32 * 0.021).min(0.097);
    b.number(
        Front,
        label(-0.034, -0.067 + width * 0.5),
        &nameplate,
        width * k,
        0.034 * k,
        0x222329,
    );
    b.decal(
        Front,
        label(-0.034, width - 0.019),
        0.087 * k,
        0.027 * k,
        [644, if c.ac { 810 } else { 866 }, 174, 48],
    );
}

pub(super) fn rear_label(b: &mut Batch, model: usize, id: usize) {
    use Plane::Rear;
    let unit = format!("{id:02}");
    let c = Console::for_model(model);
    let s = size(model);
    let cap = s.height - if c.ac { 0.088 } else { 0.168 };
    // Repeat the same unit number for the approach lane behind the cabinet.
    let cover = s.depth * 0.5 + 0.014;
    b.number(
        Rear,
        vec3(0., cap - if c.ac { 0.184 } else { 0.302 }, -cover),
        &unit,
        if c.ac { 0.205 } else { 0.315 },
        if c.ac { 0.144 } else { 0.220 },
        0x182029,
    );
}

fn address(model: usize, id: usize, rating: f32, road_stencil: bool) -> Mesh {
    use Plane::*;
    let mut b = Batch::default();
    let unit = format!("{id:02}");
    face_label(&mut b, model, id, rating);
    rear_label(&mut b, model, id);
    // Piers and pull-throughs have their own berth identification.
    // A perpendicular road marking would otherwise float over the lake.
    if !road_stencil {
        return b.finish();
    }
    // White bay stencil is aligned to the driver's side of the entrance.
    // The slab and the rubber stop lie between this mark and the dispenser.
    let paint = 0xe0dcca;
    b.number(Top, vec3(1.29, -0.041, 4.95), &unit, 0.502, 0.475, paint);
    b.printed(
        Top,
        vec3(0., -0.043, 1.965),
        1.84,
        0.211,
        [518, 935, 488, 49],
        paint,
    );
    b.printed(
        Top,
        vec3(-1.277, -0.041, 4.95),
        0.45,
        0.344,
        [516, 805, 118, 78],
        paint,
    );
    b.finish()
}

#[derive(Default)]
pub(crate) struct Stock {
    shells: HashMap<usize, Shell>,
    lenses: HashMap<Status, MeshMaterial3d<StandardMaterial>>,
    wraps: HashMap<u8, MeshMaterial3d<StandardMaterial>>,
}
struct Shell {
    fixed: Vec<(&'static str, Mesh3d, MeshMaterial3d<StandardMaterial>)>,
    lens: Mesh3d,
    wrap: Mesh3d,
    guides: [Option<Mesh3d>; 2],
    steel: MeshMaterial3d<StandardMaterial>,
    paper: MeshMaterial3d<StandardMaterial>,
    glass: MeshMaterial3d<StandardMaterial>,
}

impl Shell {
    fn new(
        model: usize,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        atlas: Handle<Image>,
    ) -> Self {
        let mut batches = geometry(model, 0, Status::Available);
        if model == 5 {
            monitor(&mut batches);
        }
        let mut surfaces = finishes_for_unit(Status::Available, atlas);
        let lens = Mesh3d(meshes.add(std::mem::take(&mut batches[5]).finish()));
        let wrap = Mesh3d(meshes.add(std::mem::take(&mut batches[8]).finish()));
        let guides = std::array::from_fn(|head| {
            (head == 0 || dual(model))
                .then(|| Mesh3d(meshes.add(roller_guide(model, head).finish())))
        });
        // Numerals occupy their own quads in front of the dark display.
        surfaces[7].1.alpha_mode = AlphaMode::Mask(0.42);
        surfaces[7].1.emissive = LinearRgba::WHITE * 1.32;
        surfaces[7].1.perceptual_roughness = 0.28;
        let glass = MeshMaterial3d(mats.add(std::mem::take(&mut surfaces[7].1)));
        let paper = MeshMaterial3d(mats.add(std::mem::take(&mut surfaces[6].1)));
        let steel = MeshMaterial3d(mats.add(std::mem::take(&mut surfaces[2].1)));
        let mut fixed = Vec::new();
        for (index, (batch, (name, material))) in batches.into_iter().zip(surfaces).enumerate() {
            let skin = match index {
                5 | 7 | 8 => continue,
                2 => steel.clone(),
                6 => paper.clone(),
                _ => MeshMaterial3d(mats.add(material)),
            };
            fixed.push((name, Mesh3d(meshes.add(batch.finish())), skin));
        }
        Self {
            fixed,
            lens,
            wrap,
            guides,
            steel,
            paper,
            glass,
        }
    }
}

pub(crate) struct Instrument {
    model: usize,
    lamp: Entity,
    display: Handle<Mesh>,
    state: Readout,
}

impl Stock {
    fn lens(
        &mut self,
        status: Status,
        mats: &mut Assets<StandardMaterial>,
    ) -> MeshMaterial3d<StandardMaterial> {
        self.lenses
            .entry(status)
            .or_insert_with(|| MeshMaterial3d(mats.add(signal(status))))
            .clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mount(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        model: usize,
        id: usize,
        rating: f32,
        finish: u8,
        upgraded: [bool; 2],
        road_stencil: bool,
        state: Readout,
        atlas: Handle<Image>,
    ) -> Instrument {
        let lens = self.lens(state.status, mats);
        let paint = self
            .wraps
            .entry(finish)
            .or_insert_with(|| MeshMaterial3d(mats.add(coating(finish))))
            .clone();
        let shell = self
            .shells
            .entry(model)
            .or_insert_with(|| Shell::new(model, meshes, mats, atlas));
        for (name, mesh, material) in &shell.fixed {
            parent.spawn((Name::new(*name), mesh.clone(), material.clone()));
        }
        parent.spawn((Name::new("Cabinet finish"), shell.wrap.clone(), paint));
        for (kit, fitted) in shell.guides.iter().zip(upgraded) {
            if let Some(mesh) = kit
                && fitted
            {
                parent.spawn((Name::new("Roller guide"), mesh.clone(), shell.steel.clone()));
            }
        }
        parent.spawn((
            Name::new("Station identity"),
            Mesh3d(meshes.add(address(model, id, rating, road_stencil))),
            shell.paper.clone(),
            NotShadowCaster,
        ));
        let lamp = parent
            .spawn((
                Name::new("Bay signals"),
                shell.lens.clone(),
                lens,
                NotShadowCaster,
            ))
            .id();
        let display = meshes.add(state.panel(model));
        parent.spawn((
            Name::new("Session display"),
            Mesh3d(display.clone()),
            shell.glass.clone(),
            NotShadowCaster,
        ));
        Instrument {
            model,
            lamp,
            display,
            state,
        }
    }

    pub(crate) fn update(
        &mut self,
        unit: &mut Instrument,
        state: Readout,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        commands: &mut Commands,
    ) {
        if unit.state == state {
            return;
        }
        if unit.state.status != state.status {
            commands
                .entity(unit.lamp)
                .insert(self.lens(state.status, mats));
        }
        if let Some(display) = meshes.get_mut(&unit.display) {
            *display = state.panel(unit.model);
        }
        unit.state = state;
    }
}
