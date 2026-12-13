//! The street block surrounding Quick Charge Express. Geometry is authored in metres.
//! Bake static parts together by surface so a shelf of goods costs no extra draw calls.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::Indices,
    prelude::*,
    render::render_resource::PrimitiveTopology,
};
use rand::{Rng, rngs::StdRng};

#[derive(Default)]
pub(super) struct Batch(pub Option<Mesh>);

impl Batch {
    // Only used on axis-aligned masonry and road meshes. Project an uninterrupted
    // tile across all the parts so the courses meet at every window and corner.
    pub(super) fn tiled(self, metres: f32) -> Mesh {
        let mut mesh = self.0.expect("empty surface");
        let read = |attr| mesh.attribute(attr).unwrap().as_float3().unwrap();
        let uv = read(Mesh::ATTRIBUTE_POSITION)
            .iter()
            .zip(read(Mesh::ATTRIBUTE_NORMAL))
            .map(|(&[x, y, z], &[nx, ny, _])| {
                let (u, v) = if ny.abs() > 0.5 {
                    (x, z)
                } else if nx.abs() > 0.5 {
                    (z, -y)
                } else {
                    (x, -y)
                };
                [0.5 + u / metres, 0.5 + v / metres]
            })
            .collect::<Vec<_>>();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.generate_tangents().expect("projected surface");
        mesh
    }

    pub(super) fn add(&mut self, mut mesh: Mesh, pos: Vec3, size: Vec3, rot: Quat, rgb: u32) {
        let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
        let colors = vec![[c.red, c.green, c.blue, 1.]; mesh.count_vertices()];
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.transform_by(Transform {
            translation: pos,
            rotation: rot,
            scale: size,
        });
        if let Some(batch) = &mut self.0 {
            batch.merge(&mesh).expect("indexed triangle meshes");
        } else {
            self.0 = Some(mesh);
        }
    }

    pub(super) fn block(&mut self, pos: [f32; 3], size: [f32; 3], color: u32) {
        self.add(
            Cuboid::default().into(),
            pos.into(),
            size.into(),
            Quat::IDENTITY,
            color,
        );
    }

    pub(super) fn rod(&mut self, start: Vec3, end: Vec3, radius: f32, color: u32) {
        let axis = end - start;
        let shape = Cylinder::new(radius, axis.length())
            .mesh()
            .resolution(10)
            .build();
        self.add(
            shape,
            (start + end) * 0.5,
            Vec3::ONE,
            Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            color,
        );
    }

    pub(super) fn post(&mut self, x: f32, z: f32, bottom: f32, top: f32, radius: f32, color: u32) {
        self.rod(vec3(x, bottom, z), vec3(x, top, z), radius, color);
    }
}

#[derive(Default)]
pub(super) struct Block {
    pub walls: Batch,
    pub brick: Batch,
    pub stone: Batch,
    pub fixtures: Batch,
    pub foliage: Foliage,
    pub windows: Batch,
    pub glass: Batch,
    pub lights: Batch,
    pub paving: Batch,
    pub paint: Batch,
}

pub(super) const STEEL: u32 = 0x353b3d;
pub(super) const STONE: u32 = 0xc4b7a4;
pub(super) const IVORY: u32 = 0xf6e5c8;
pub(super) const WOOD: u32 = 0x9f6135;
pub(super) const NAVY: u32 = 0x294f79;

pub(super) fn masonry(server: &AssetServer, name: &str) -> StandardMaterial {
    let load = |suffix: &str, is_srgb: bool| {
        server.load_with_settings::<Image, ImageLoaderSettings>(
            format!("kw://v2/art/neighborhood/{name}{suffix}.png"),
            move |settings| {
                settings.is_srgb = is_srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            },
        )
    };
    StandardMaterial {
        base_color_texture: Some(load("", true)),
        normal_map_texture: Some(load("-normal", false)),
        perceptual_roughness: if name == "brick" { 0.76 } else { 0.55 },
        ..default()
    }
}

#[derive(Default)]
pub(super) struct Foliage {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Foliage {
    // Blown leaves are close to the camera. A lobed silhouette and curled
    // edges keep them visible in grazing light on the asphalt.
    pub(super) fn maple(&mut self, p: Vec3, yaw: f32, length: f32, rgb: u32) {
        let base = self.positions.len() as u32;
        let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
        let rotation = Quat::from_rotation_y(yaw);
        for (u, v, lift) in [
            (0., 0., 0.03),
            (-0.58, 0.03, 0.07),
            (-0.19, 0.25, 0.04),
            (-0.27, 0.48, 0.12),
            (0.02, 0.30, 0.02),
            (0.29, 0.52, 0.06),
            (0.21, 0.17, 0.04),
            (0.63, 0., 0.13),
            (0.24, -0.17, 0.05),
            (0.28, -0.53, 0.12),
            (0.01, -0.33, 0.08),
            (-0.32, -0.48, 0.10),
            (-0.19, -0.20, 0.02),
        ] {
            let shade = 0.7 + 3. * lift;
            self.positions
                .push((p + rotation * vec3(u, lift, v) * length).to_array());
            self.normals
                .push((rotation * vec3(-0.3 * u, 1., -0.45 * v).normalize()).to_array());
            self.colors
                .push([c.red * shade, c.green * shade, c.blue * shade, 1.]);
        }
        for i in 0..12 {
            self.indices
                .extend([base, base + i + 1, base + (i + 1) % 12 + 1]);
        }
    }

    pub(super) fn blade(
        &mut self,
        p: Vec3,
        yaw: f32,
        pitch: f32,
        length: f32,
        width: f32,
        rgb: u32,
    ) {
        let (s, c) = yaw.sin_cos();
        let (up, flat) = pitch.sin_cos();
        let direction = vec3(c * flat, up, s * flat);
        let side = vec3(-s, 0., c);
        let normal = side.cross(direction);
        let d = direction * length;
        let w = side * width;
        let base = self.positions.len() as u32;
        let color = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
        for (offset, tilt, shade) in [
            (Vec3::ZERO, 0., 0.56),
            (d * 0.42 + w, 0.25, 0.92),
            (d, 0., 1.18),
            (d * 0.36 - w, -0.25, 0.86),
            (d * 0.49 + normal * width * 0.29, 0., 1.0),
        ] {
            self.positions.push((p + offset).to_array());
            self.normals
                .push((normal + side * tilt).normalize().to_array());
            self.colors.push([
                color.red * shade,
                color.green * shade,
                color.blue * shade,
                1.,
            ]);
        }
        for i in 0..4 {
            self.indices
                .extend([base + i, base + (i + 1) % 4, base + 4]);
        }
    }
    pub(super) fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

pub(super) const FALL: [[u32; 6]; 3] = [
    [0x682219, 0x942510, 0xbe3e11, 0xd7520b, 0xed6b10, 0xffa635],
    [0x7d3c11, 0xa8480c, 0xc7740f, 0xe89513, 0xf9ba29, 0xffdc67],
    [0x232f1a, 0x334120, 0x495c25, 0x66712a, 0x899332, 0xbbaa39],
];

pub(super) fn tree(city: &mut Block, rng: &mut StdRng, base: Vec3, height: f32, palette: [u32; 6]) {
    let mut trunk = base;
    // Bent leaders and broad lower boughs. Keep related sprays similar in
    // colour, with a darker underskirt and a few sunlit golden tips.
    let phase = rng.random_range(0.0..std::f32::consts::TAU);
    let spread = rng.random_range(0.92..1.18);
    let lean = vec3(phase.sin(), 0., phase.cos()) * height * 0.003;
    for i in 0..14 {
        let k = i as f32 / 14.;
        let a = phase + i as f32 * 2.4 + rng.random_range(-0.28..0.28);
        let (s, c) = a.sin_cos();
        let joint = trunk
            + lean
            + height
                * vec3(
                    rng.random_range(-0.011..0.011),
                    if i == 0 { 0.27 } else { 0.041 },
                    rng.random_range(-0.011..0.011),
                );
        city.walls
            .rod(trunk, joint, height * (0.022 - 0.017 * k), 0x483024);
        trunk = joint;
        let mut fork = joint;
        let reach =
            height * spread * (0.303 - (k - 0.28).powi(2) * 0.42) * rng.random_range(0.81..1.15);
        let flush = rng.random_range(0.0..1.25);
        for j in 0..3 {
            let bend = vec3(
                c * reach / 3.,
                height * (rng.random_range(0.047..0.087) - (1. - k) * j as f32 * 0.013),
                s * reach / 3.,
            );
            let end = fork + bend;
            city.walls
                .rod(fork, end, height * (0.010 - 0.003 * j as f32), 0x624233);
            fork = end;
            for sign in [-1., 1.] {
                let (sz, sx) = (a + sign * rng.random_range(0.3..1.49)).sin_cos();
                let tip = fork + vec3(sx, rng.random_range(0.25..1.24), sz) * height * 0.072;
                city.walls.rod(fork, tip, height * 0.0023, 0x785238);
                let tint = (k * 2.3 + j as f32 * 0.67 + flush) as usize;
                for _ in 0..7 {
                    let offset = vec3(
                        rng.random_range(-1.0..1.),
                        rng.random_range(-0.82..0.92),
                        rng.random_range(-1.0..1.),
                    );
                    let p = tip + offset * height * 0.058;
                    for leaf in 0..7 {
                        let yaw = leaf as f32 * 2.4 + offset.z;
                        let pitch = rng.random_range(-0.95..1.06) + offset.y * 0.31;
                        let length = height * rng.random_range(0.026..0.064);
                        let color = palette[(tint + rng.random_range(0..3)).min(5)];
                        city.foliage
                            .blade(p, yaw, pitch, length, length * 0.435, color);
                    }
                }
            }
        }
    }
}

pub(super) fn shrubs(city: &mut Block, rng: &mut StdRng, center: Vec3, radius: f32, h: f32) {
    let flowers = [0xffd35c, 0xef7715, 0xf1ddad, 0xba4318][rng.random_range(0..4)];
    for i in 0..14 {
        let a = i as f32 * 2.4;
        let (s, c) = a.sin_cos();
        let reach = radius * rng.random_range(0.42..1.);
        let stem = vec3(c * reach, h * rng.random_range(0.42..1.04), s * reach);
        let tint = rng.random_range(0..2);
        for j in 0..5 {
            let t = 0.23 + 0.185 * j as f32;
            let base = center + stem * t;
            for k in 0..7 {
                let yaw = k as f32 * 2.4 + a;
                let pitch = rng.random_range(-0.38..1.28);
                let length = rng.random_range(0.135..0.255);
                let color = FALL[2][tint + rng.random_range(0..=2)];
                city.foliage
                    .blade(base, yaw, pitch, length, length * 0.367, color);
            }
        }
        let flower = if i % 4 == 0 { 0xffce62 } else { flowers };
        for petal in 0..9 {
            city.foliage.blade(
                center + stem,
                petal as f32 * 2.4,
                0.68,
                0.112,
                0.054,
                flower,
            );
        }
    }
}

pub(super) fn bake(
    city: Block,
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    if !city.foliage.positions.is_empty() {
        commands.spawn((
            Mesh3d(meshes.add(city.foliage.mesh())),
            MeshMaterial3d(materials.add(StandardMaterial {
                double_sided: true,
                cull_mode: None,
                perceptual_roughness: 0.87,
                ..default()
            })),
        ));
    }
    for (batch, scale, material) in [
        (city.paving, 22., super::lot::wet_asphalt(server)),
        (city.brick, 2.24, masonry(server, "brick")),
        (city.stone, 2.24, masonry(server, "stone")),
    ] {
        if batch.0.is_none() {
            continue;
        }
        commands.spawn((
            Mesh3d(meshes.add(batch.tiled(scale))),
            MeshMaterial3d(materials.add(material)),
        ));
    }
    if let Some(glass) = city.glass.0 {
        commands.spawn((
            Mesh3d(meshes.add(glass)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(0.44, 0.61, 0.75, 0.18),
                alpha_mode: AlphaMode::Blend,
                reflectance: 0.78,
                perceptual_roughness: 0.11,
                ..default()
            })),
            NotShadowCaster,
        ));
    }
    let dark = LinearRgba::BLACK;
    for (batch, roughness, metallic, emissive) in [
        (city.walls, 0.86, 0., dark),
        (city.fixtures, 0.38, 0.33, dark),
        (city.paint, 0.46, 0., dark),
        (city.windows, 0.29, 0.1, LinearRgba::rgb(0.54, 0.21, 0.051)),
        (city.lights, 0.35, 0., LinearRgba::rgb(9.6, 4.6, 1.6)),
    ] {
        if let Some(mesh) = batch.0 {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(materials.add(StandardMaterial {
                    perceptual_roughness: roughness,
                    metallic,
                    emissive,
                    ..default()
                })),
            ));
        }
    }
}

fn shop_window(city: &mut Block, rng: &mut StdRng, side: bool, center: f32, span: f32) {
    let point = |u: f32, y: f32, depth: f32| {
        if side {
            [11.97 + depth, y, center + u]
        } else {
            [center + u, y, -2.97 - depth]
        }
    };
    let size = |width: f32, height: f32, depth: f32| {
        if side {
            [depth, height, width]
        } else {
            [width, height, depth]
        }
    };
    let f = &mut city.fixtures;
    let w = &mut city.walls;
    city.glass
        .block(point(0., 1.69, 0.), size(span, 2.28, 0.013), 0xffffff);
    city.stone
        .block(point(0., 0.56, -0.04), size(span + 0.18, 0.12, 0.34), STONE);
    for i in 0..=3 {
        let u = span * (i as f32 / 3. - 0.5);
        f.block(point(u, 1.68, 0.), size(0.065, 2.26, 0.115), STEEL);
    }
    for y in [0.64, 2.32, 2.78] {
        f.block(point(0., y, 0.), size(span, 0.063, 0.115), STEEL);
    }
    for i in [-1., 0., 1.] {
        let u = i * span / 3.;
        let [x, _, z] = point(u, 0., 0.34);
        f.post(x, z, 2.24, 2.92, 0.013, STEEL);
        f.post(x, z, 2.22, 2.29, 0.068, STEEL);
        f.post(x, z, 2.18, 2.23, 0.145, 0x885333);
        f.post(x, z, 2.15, 2.19, 0.185, STEEL);
        city.lights.post(x, z, 2.106, 2.15, 0.141, IVORY);
        city.lights.post(x, z, 2.06, 2.13, 0.061, IVORY);
    }
    let goods = [
        0xe8ac42, 0x543728, 0x426640, 0xc64726, 0xeedead, 0x5081a7, 0x7a231e,
    ];
    // Short shelving units leave sight lines into the room.
    let width = span * if side { 0.67 } else { 0.74 };
    w.block(point(0., 1.06, 1.18), size(width, 1.76, 0.045), 0x694027);
    w.block(point(0., 0.395, 0.99), size(width, 0.48, 0.43), 0x855636);
    for u in [-width / 2., width / 2.] {
        w.block(point(u, 1.06, 0.97), size(0.055, 1.76, 0.48), 0x77492c);
    }
    for shelf in 0..=4 {
        let y = 0.65 + shelf as f32 * 0.32;
        w.block(point(0., y, 0.96), size(width, 0.035, 0.47), 0x9b7249);
        f.block(point(0., y, 0.721), size(width, 0.032, 0.016), 0xd5bc97);
        if shelf == 4 {
            break;
        }
        for group in 0..5 {
            let color = goods[rng.random_range(0..goods.len())];
            let h = rng.random_range(0.13..0.223);
            let u = (group as f32 - 2.) * width / 5.;
            w.block(point(u, y, 0.708), size(0.082, 0.026, 0.01), IVORY);
            for j in -1..=1 {
                let x = u + j as f32 * width / 16.;
                let cy = y + 0.019 + h * 0.5;
                if shelf % 2 == 0 {
                    let [a, _, b] = point(x, 0., 0.86);
                    f.post(a, b, cy - h * 0.5, cy + h * 0.5, 0.047, color);
                    f.post(a, b, cy + h * 0.5, cy + h * 0.5 + 0.044, 0.022, 0xedcd8e);
                    f.post(a, b, cy - 0.03, cy + 0.021, 0.048, IVORY);
                } else {
                    w.block(point(x, cy, 0.86), size(0.109, h, 0.108), color);
                    w.block(
                        point(x, cy + 0.021, 0.802),
                        size(0.078, 0.043, 0.012),
                        IVORY,
                    );
                }
            }
        }
    }
}

pub(super) fn shop(city: &mut Block, rng: &mut StdRng) {
    for z in [-9., -5.] {
        shop_window(city, rng, true, z, 3.08);
    }
    for x in [13.94, 18.06] {
        shop_window(city, rng, false, x, 2.74);
    }
    let w = &mut city.stone;
    let f = &mut city.fixtures;
    let brick = &mut city.brick;
    brick.block([16., 1.89, -10.89], [8., 3.78, 0.22], 0xfadfd1);
    brick.block([19.89, 1.89, -7.], [0.22, 3.78, 8.], 0xfadfd1);
    brick.block([16., 3.38, -7.], [8., 1.18, 8.], 0xffffff);
    w.block([16., 0.042, -7.], [8., 0.22, 8.], 0xc4a586);
    w.block([12.08, 0.34, -7.], [0.21, 0.44, 8.], 0x948374);
    for x in [13.68, 18.32] {
        w.block([x, 0.34, -3.08], [3.36, 0.44, 0.21], 0x948374);
    }
    for z in [-10.77, -7., -3.23] {
        brick.block(
            [12.11, 1.66, z],
            [0.22, 2.3, if z == -7. { 0.92 } else { 0.48 }],
            0xffffff,
        );
    }
    for x in [12.28, 19.72] {
        brick.block([x, 1.66, -3.11], [0.57, 2.3, 0.22], 0xffffff);
        f.block([x, 2.12, -2.975], [0.136, 0.37, 0.08], STEEL);
        f.rod(vec3(x, 2.29, -2.97), vec3(x, 2.38, -2.73), 0.027, STEEL);
        f.post(x, -2.73, 2.28, 2.42, 0.045, STEEL);
        f.post(x, -2.73, 2.26, 2.31, 0.171, STEEL);
        city.lights.post(x, -2.73, 1.962, 2.26, 0.112, IVORY);
        f.post(x, -2.73, 1.932, 1.965, 0.13, STEEL);
        for dx in [-0.091, 0.091] {
            for dz in [-0.075, 0.075] {
                f.post(x + dx, -2.73 + dz, 1.948, 2.27, 0.012, STEEL);
            }
        }
    }
    // Illuminated back counter seen through the entry and above the shelves.
    city.windows
        .block([16., 1.62, -10.73], [6.58, 2.18, 0.04], 0x835231);
    city.windows
        .block([19.74, 1.65, -7.], [0.04, 2.16, 6.55], 0x9c6241);
    for x in [13.5, 14.75, 16., 17.25, 18.5] {
        f.block([x, 1.66, -10.66], [0.072, 2.2, 0.115], STEEL);
        f.block([x, 1.36, -10.55], [1.18, 0.079, 0.26], STEEL);
        city.lights
            .block([x, 2.61, -10.53], [1.09, 0.085, 0.141], IVORY);
    }
    w.block([16.7, 0.64, -7.5], [3.67, 0.95, 0.77], 0x8d5036);
    w.block([16.7, 1.14, -7.5], [3.77, 0.076, 0.87], STONE);
    f.block([16.35, 1.36, -7.5], [0.53, 0.35, 0.24], STEEL);
    for j in 0..4 {
        w.block(
            [14.45, 0.048, -10. + j as f32 * 2.],
            [6.84, 0.2, 1.985],
            0xc8b8a2,
        );
        w.block(
            [12. + j as f32 * 2., 0.048, -2.45],
            [1.986, 0.2, 1.1],
            0xb3a595,
        );
    }
    // Standing seams and perimeter flashing above a limestone cornice.
    w.block([16., 3.94, -7.], [8.26, 0.16, 8.24], STONE);
    w.block([16., 4., -7.], [8.17, 0.05, 8.17], 0x303949);
    for i in 0..14 {
        let x = 12.36 + i as f32 * 0.56;
        w.block([x, 4.029, -7.], [0.544, 0.021, 7.84], 0x45505e);
        f.block([x - 0.28, 4.057, -7.], [0.032, 0.072, 7.84], 0x39414c);
    }
    for sign in [-1., 1.] {
        for i in 0..8 {
            let t = i as f32 - 3.5;
            w.block([16. + t, 4.07, -7. + 4. * sign], [0.987, 0.13, 0.26], STONE);
            w.block(
                [16. + 4. * sign, 4.07, -7. + 0.97 * t],
                [0.26, 0.13, 0.957],
                STONE,
            );
        }
    }
    for x in [12.91, 18.93] {
        f.post(x, -6.42, 4., 4.6, 0.114, 0x7c8284);
        f.post(x, -6.42, 4.57, 4.62, 0.171, STEEL);
        f.block([x, 4.08, -5.41], [0.101, 0.089, 1.92], 0x90897e);
    }
    w.block([11.82, 3.03, -7.], [0.92, 0.42, 8.26], NAVY);
    w.block([11.34, 3.19, -7.], [0.04, 0.045, 8.28], 0x7898b7);
    w.block([16., 3.07, -2.87], [8.36, 0.51, 0.78], NAVY);
    w.block([16., 3.32, -2.46], [8.38, 0.045, 0.082], 0x8e9dac);
    w.block([16., 2.83, -2.46], [8.38, 0.031, 0.082], 0x8195a4);
    shop_sign(&mut city.lights);
    city.lights
        .block([11.57, 2.81, -7.], [0.09, 0.02, 7.82], IVORY);
    city.lights
        .block([16., 2.81, -2.67], [7.8, 0.02, 0.08], IVORY);

    // Glazed door, push bar and kick plate.
    city.glass
        .block([16., 1.49, -2.975], [1.28, 2.58, 0.015], 0xffffff);
    for x in [15.35, 16.65] {
        f.block([x, 1.46, -2.96], [0.1, 2.66, 0.18], STEEL);
    }
    for y in [0.25, 1.1, 2.36, 2.75] {
        f.block(
            [16., y, -2.985],
            [1.24, if y == 0.25 { 0.21 } else { 0.071 }, 0.111],
            STEEL,
        );
    }
    f.block([16., 1.83, -2.94], [0.48, 0.211, 0.026], 0xa1281b);
    city.lights
        .block([16., 1.83, -2.921], [0.34, 0.041, 0.013], IVORY);
    f.post(15.53, -2.863, 1.02, 1.43, 0.025, IVORY);
    for y in [1.08, 1.36] {
        f.block([15.53, y, -2.91], [0.046, 0.039, 0.11], IVORY);
    }
    for x in [12.02, 19.98] {
        f.post(x, -2.94, 0.13, 2.82, 0.048, STEEL);
        for y in [0.41, 1.42, 2.45] {
            f.post(x, -2.94, y, y + 0.046, 0.06, 0xa2a3a0);
        }
    }
    // Capped brick flue with paired clay pots.
    brick.block([16.5, 4.57, -8.1], [1.09, 1.27, 0.81], 0xfff1e5);
    brick.block([16.5, 5.12, -8.1], [1.19, 0.21, 0.89], 0xf0eee7);
    w.block([16.5, 5.27, -8.1], [1.27, 0.126, 0.98], STONE);
    for x in [16.25, 16.75] {
        f.post(x, -8.1, 5.32, 5.62, 0.14, 0x9b6b4f);
        f.post(x, -8.1, 5.604, 5.665, 0.17, 0x966048);
        f.post(x, -8.1, 5.665, 5.67, 0.115, 0x282320);
    }
    for z in [-8.9, -5.3] {
        let x = 11.16;
        f.post(x, z, 0.14, 0.9, 0.046, STEEL);
        f.post(x, z, 0.88, 0.95, 0.47, WOOD);
        f.post(x, z, 0.95, 1.09, 0.047, IVORY);
        for dz in [-0.75, 0.75] {
            let back = z + 1.28 * dz;
            f.block([x, 0.6, z + dz], [0.45, 0.055, 0.43], WOOD);
            for dx in [-0.19, 0.19] {
                f.post(x + dx, back, 0.15, 1.06, 0.022, STEEL);
                f.post(x + dx, z + 0.75 * dz, 0.15, 0.59, 0.022, STEEL);
            }
            f.block([x, 0.94, back], [0.45, 0.2, 0.04], WOOD);
        }
    }
}

// Raised channel letters follow the fascia, including when the camera orbits.
fn shop_sign(lights: &mut Batch) {
    let letters: [&[(f32, f32)]; 6] = [
        &[(0., 0.), (0., 1.), (0.5, 0.45), (1., 1.), (1., 0.)],
        &[(0., 0.), (0.5, 1.), (1., 0.)],
        &[
            (0., 0.),
            (0., 1.),
            (0.76, 1.),
            (1., 0.79),
            (1., 0.62),
            (0.76, 0.45),
            (0., 0.45),
        ],
        &[(0., 0.), (0., 1.)],
        &[(1., 0.), (0., 0.), (0., 1.), (1., 1.)],
        &[(0., 1.), (1., 1.)],
    ];
    let mut stroke = |i: usize, a: (f32, f32), b: (f32, f32)| {
        let point = |(u, v)| {
            vec3(
                14.724 + i as f32 * 0.45 + u * 0.302,
                2.914 + v * 0.32,
                -2.43,
            )
        };
        lights.rod(point(a), point(b), 0.027, IVORY);
    };
    for (i, letter) in letters.iter().enumerate() {
        for pair in letter.windows(2) {
            stroke(i, pair[0], pair[1]);
        }
    }
    stroke(1, (0.19, 0.38), (0.81, 0.38));
    stroke(2, (0.5, 0.45), (1., 0.));
    stroke(3, (0., 0.39), (1., 1.));
    stroke(3, (0.28, 0.55), (1., 0.));
    stroke(4, (0., 0.5), (0.83, 0.5));
    stroke(5, (0.5, 1.), (0.5, 0.));
}
