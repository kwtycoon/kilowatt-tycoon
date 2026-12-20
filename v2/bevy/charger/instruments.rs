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

/// Surface of the contactless reader, shared by the model and the tester.
#[allow(dead_code, reason = "Only the live scene has a repair crew")]
pub(crate) fn reader(model: usize) -> Vec3 {
    let c = Console::for_model(model);
    let (_, _, x, y) = c.layout();
    c.at(x, y, 0.049)
}

// The luminous bolt is real geometry between the glass and the opaque
// page. It comes on with the signal strip, even with no atlas or network.
fn bolt(lights: &mut Batch, at: Vec3, height: f32) {
    let i = lights.offset();
    for (x, y) in [
        (0.23, 0.50),
        (-0.32, -0.06),
        (-0.06, -0.06),
        (-0.23, -0.50),
        (0.32, 0.06),
        (0.06, 0.06),
    ] {
        lights.vertex(at + vec3(x, y, 0.) * height, Vec3::Z, LinearRgba::WHITE);
    }
    lights.indices.extend([
        i,
        i + 1,
        i + 2,
        i,
        i + 2,
        i + 5,
        i + 3,
        i + 4,
        i + 5,
        i + 3,
        i + 5,
        i + 2,
    ]);
}

pub(super) fn console_backlight(lights: &mut Batch, model: usize) {
    let c = Console::for_model(model);
    let (x, y, rx, ry) = c.layout();
    bolt(lights, c.at(x, y, 0.0422), 0.118 * c.k);
    bolt(lights, c.at(rx, ry, 0.0485), 0.058 * c.k);
}

pub(super) fn kiosk_backlight(lights: &mut Batch) {
    bolt(lights, DISPLAY - Vec3::Z * 0.00225, 0.138);
}

/// Values are quantized to the resolution of the display. Progress is
/// a fraction of the order or of the current repair on a service screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Readout {
    /// A charger can be out of service and still have power at the console.
    pub powered: bool,
    pub status: Status,
    pub deci_kw: u16,
    pub deci_kwh: u16,
    pub progress: u8,
}

/// The portrait display next to a 100 kW unit uses its own glass, even in
/// the catalog and when the service door swings away from the cabinet.
pub(super) fn kiosk(batch: &mut Batch, status: Status) {
    let center = DISPLAY - Vec3::Z * 0.0015;
    let ready = matches!(
        status,
        Status::Available | Status::Worn | Status::ReplaceSoon
    );
    batch.decal(
        Plane::Front,
        center + Vec3::Y * if ready { 0.073 } else { 0. },
        0.404,
        0.303,
        status_page(status),
    );
    if ready {
        batch.decal(
            Plane::Front,
            center - Vec3::Y * 0.155,
            0.404,
            0.135,
            [384, 384, 384, 128],
        );
    }
}

/// Self-contained pages for the catalog, kiosk and service door.
pub(super) fn status_page(status: Status) -> [usize; 4] {
    match status {
        // Worn leads still accept visits. The lens and plug band warn of wear.
        Status::Available | Status::Worn | Status::ReplaceSoon => [0, 192, 256, 192],
        Status::Fault => [512, 192, 256, 192],
        Status::Servicing | Status::Disabled => [768, 192, 256, 192],
        Status::Reserved => [0, 800, 256, 192],
        Status::Connecting => [512, 608, 256, 192],
        Status::Returning => [768, 608, 256, 192],
        Status::Held => [256, 608, 256, 192],
        Status::Charging => [256, 192, 256, 192],
    }
}

fn decimal(tenths: u16) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

impl Readout {
    fn panel(self, model: usize, advertising: bool) -> Mesh {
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
        // Only the primary LCD composes numbers over a page template.
        let page = match self.status {
            Status::Charging => [0, 608, 256, 192],
            Status::Servicing => [916, 800, 106, 80],
            _ => status_page(self.status),
        };
        batch.decal(Front, center, width, height, page);
        if model == 5 && !advertising {
            kiosk(&mut batch, self.status);
        }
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
    shells: HashMap<(usize, LeadSet), Shell>,
    lenses: HashMap<Status, MeshMaterial3d<StandardMaterial>>,
    wraps: HashMap<u8, MeshMaterial3d<StandardMaterial>>,
}
struct Shell {
    fixed: Vec<(&'static str, Mesh3d, MeshMaterial3d<StandardMaterial>)>,
    lens: Mesh3d,
    video_lens: Option<Mesh3d>,
    wrap: Mesh3d,
    guides: [Option<Mesh3d>; 2],
    steel: MeshMaterial3d<StandardMaterial>,
    paper: MeshMaterial3d<StandardMaterial>,
    glass: MeshMaterial3d<StandardMaterial>,
}

impl Shell {
    fn new(
        model: usize,
        leads: LeadSet,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        atlas: Handle<Image>,
    ) -> Self {
        let mut batches = geometry(model, leads, 0, Status::Available);
        let video_lens = (model == 5).then(|| {
            monitor(&mut batches);
            // The GIF has transparent pixels. Leave the kiosk bolt out of
            // the shared light mesh during playback.
            let video = Mesh3d(meshes.add(batches[5].clone().finish()));
            kiosk_backlight(&mut batches[5]);
            video
        });
        let mut surfaces = finishes_for_unit(Status::Available, atlas);
        let lens = Mesh3d(meshes.add(std::mem::take(&mut batches[5]).finish()));
        let wrap = Mesh3d(meshes.add(std::mem::take(&mut batches[8]).finish()));
        let guides = std::array::from_fn(|head| {
            (head < leads.count()).then(|| Mesh3d(meshes.add(roller_guide(model, head).finish())))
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
            video_lens,
            wrap,
            guides,
            steel,
            paper,
            glass,
        }
    }
}

pub(crate) struct Instrument {
    leads: LeadSet,
    model: usize,
    lamp: Entity,
    display: Handle<Mesh>,
    ad: Option<Handle<StandardMaterial>>,
    state: Readout,
}

impl Readout {
    fn visibility(self) -> Visibility {
        if self.powered {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }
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
        leads: LeadSet,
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
            .entry((model, leads))
            .or_insert_with(|| Shell::new(model, leads, meshes, mats, atlas));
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
        let display = meshes.add(state.panel(model, false));
        // The halo, card reader and both screens share the same supply.
        let lamp = parent
            .spawn((
                Name::new("Bay signals"),
                shell.lens.clone(),
                lens,
                NotShadowCaster,
                state.visibility(),
            ))
            .with_child((
                Name::new("Session display"),
                Mesh3d(display.clone()),
                shell.glass.clone(),
                NotShadowCaster,
            ))
            .id();
        let ad = (model == 5).then(|| {
            let material = mats.add(StandardMaterial {
                base_color: Color::NONE,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            parent.spawn((
                Name::new("Kiosk video"),
                Mesh3d(meshes.add(Rectangle::new(0.417, 0.411))),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(DISPLAY),
                NotShadowCaster,
            ));
            material
        });
        Instrument {
            model,
            leads,
            lamp,
            display,
            ad,
            state,
        }
    }

    pub(crate) fn update(
        &mut self,
        unit: &mut Instrument,
        state: Readout,
        frame: Option<&Handle<Image>>,
        meshes: &mut Assets<Mesh>,
        mats: &mut Assets<StandardMaterial>,
        commands: &mut Commands,
    ) {
        // Swapping GIF frames only changes the texture. Rebuild the LCD
        // geometry when playback begins or ends, never for each video frame.
        let frame = frame.filter(|_| state.powered && state.status == Status::Charging);
        let mut switched = false;
        if let Some(ad) = &unit.ad
            && mats
                .get(ad)
                .is_some_and(|mat| mat.base_color_texture.as_ref() != frame)
            && let Some(mut mat) = mats.get_mut(ad)
        {
            switched = mat.base_color_texture.is_some() != frame.is_some();
            mat.base_color = if frame.is_some() {
                Color::WHITE
            } else {
                Color::NONE
            };
            mat.base_color_texture = frame.cloned();
        }
        if unit.state == state && !switched {
            return;
        }
        if switched {
            let shell = &self.shells[&(unit.model, unit.leads)];
            let lens = shell
                .video_lens
                .as_ref()
                .filter(|_| frame.is_some())
                .unwrap_or(&shell.lens);
            commands.entity(unit.lamp).insert(lens.clone());
        }
        if unit.state.powered != state.powered {
            commands.entity(unit.lamp).insert(state.visibility());
        }
        if unit.state.status != state.status {
            commands
                .entity(unit.lamp)
                .insert(self.lens(state.status, mats));
        }
        if let Some(mut display) = meshes.get_mut(&unit.display) {
            *display = state.panel(unit.model, frame.is_some());
        }
        unit.state = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kiosk_swaps_only_its_own_page_for_video_and_recovers_after_isolation() {
        let mut stock = Stock::default();
        let mut world = World::new();
        let mut meshes = Assets::default();
        let mut materials = Assets::default();
        let mut state = Readout {
            powered: true,
            status: Status::Charging,
            deci_kw: 920,
            deci_kwh: 17,
            progress: 15,
        };
        let mut mounted = None;
        world.commands().spawn_empty().with_children(|parent| {
            mounted = Some(stock.mount(
                parent,
                &mut meshes,
                &mut materials,
                5,
                factory_leads(5),
                4,
                100.,
                0,
                [false; 2],
                false,
                state,
                Handle::default(),
            ));
        });
        world.flush();
        let mut unit = mounted.unwrap();
        let frame = Handle::default();
        let both = meshes.get(&unit.display).unwrap().count_vertices();
        let primary = state.panel(3, false).count_vertices();
        assert!(both > primary);
        for (powered, image, visible, vertices) in [
            (true, Some(&frame), Visibility::Inherited, primary),
            (true, None, Visibility::Inherited, both),
            (true, Some(&frame), Visibility::Inherited, primary),
            (false, Some(&frame), Visibility::Hidden, both),
            (true, None, Visibility::Inherited, both),
        ] {
            state.powered = powered;
            stock.update(
                &mut unit,
                state,
                image,
                &mut meshes,
                &mut materials,
                &mut world.commands(),
            );
            world.flush();
            assert_eq!(world.get::<Visibility>(unit.lamp), Some(&visible));
            assert_eq!(
                meshes.get(&unit.display).unwrap().count_vertices(),
                vertices
            );
            let video = materials.get(unit.ad.as_ref().unwrap()).unwrap();
            assert_eq!(video.base_color_texture.as_ref(), image.filter(|_| powered));
            // The transparent ad must never expose a boot symbol behind it.
            let lens = world.get::<Mesh3d>(unit.lamp).unwrap();
            assert_eq!(
                lens == &stock.shells[&(5, factory_leads(5))].lens,
                video.base_color_texture.is_none()
            );
        }
    }
}
