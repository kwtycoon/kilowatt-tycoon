//! Smooth, tapered wood and the lightweight geometry supporting the leaf
//! atlas. All dimensions are in metres and baked into the street's batches.
use super::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
#[repr(usize)]
pub(in super::super) enum Spray {
    Maple,
    Birch,
    #[allow(
        dead_code,
        reason = "Only the live neighborhoods use this atlas row. The standalone showcase shares the atlas."
    )]
    Fir,
    Shrub,
}

// A white patch in the unused corner of the first sprite. Legacy individual
// petals, palm leaflets and cut grass share the very same draw call.
const SOLID: [f32; 2] = [0.0078125; 2];

pub(in super::super) fn leaves(server: &AssetServer) -> StandardMaterial {
    let map = |path: &'static str, is_srgb: bool| {
        server.load_with_settings::<Image, ImageLoaderSettings>(path, move |s| {
            s.is_srgb = is_srgb;
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                anisotropy_clamp: 4,
                ..ImageSamplerDescriptor::linear()
            });
        })
    };
    StandardMaterial {
        base_color_texture: Some(map("kw://v2/art/botany/leaves.ktx2", true)),
        normal_map_texture: (!cfg!(target_arch = "wasm32"))
            .then(|| map("kw://v2/art/botany/leaves-normal.ktx2", false)),
        alpha_mode: AlphaMode::Mask(0.42),
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 0.82,
        reflectance: 0.29,
        ..default()
    }
}

fn linear(rgb: u32) -> Vec3 {
    let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
    vec3(c.red, c.green, c.blue)
}

impl Batch {
    /// Transport a radial frame through all the bends, sharing normals
    /// between segments. The seam is split only for the bark coordinates.
    pub(in super::super) fn limb(
        &mut self,
        stations: &[(Vec3, f32)],
        sides: usize,
        rgb: u32,
        phase: f32,
    ) {
        if stations.len() < 2 || sides < 3 {
            return;
        }
        let count = (sides + 1) * stations.len();
        let mut pos = Vec::with_capacity(count);
        let mut normals = Vec::with_capacity(count);
        let mut colors = Vec::with_capacity(count);
        let mut uv = Vec::with_capacity(count);
        let mut indices = Vec::with_capacity((stations.len() - 1) * sides * 6);
        let mut tangent = (stations[1].0 - stations[0].0).normalize_or(Vec3::Y);
        let mut right = tangent.any_orthonormal_vector();
        let mut length = 0.;
        let tint = linear(rgb);
        let first_radius = stations[0].1.max(0.002);
        for (i, &(p, radius)) in stations.iter().enumerate() {
            let (lo, r0) = stations[i.saturating_sub(1)];
            let (hi, r1) = stations[(i + 1).min(stations.len() - 1)];
            let direction = (hi - lo).normalize_or(tangent);
            right = (right - direction * direction.dot(right))
                .normalize_or(direction.any_orthonormal_vector());
            tangent = direction;
            let front = tangent.cross(right);
            let slope = ((r0 - r1) / lo.distance(hi).max(1e-5)).clamp(-0.55, 0.55);
            length += lo.distance(p);
            for j in 0..=sides {
                let u = j as f32 / sides as f32;
                let angle = (j % sides) as f32 * TAU / sides as f32;
                let (s, c) = angle.sin_cos();
                let normal = c * right + s * front;
                let ridge = 0.046 * (3. * angle + phase + length * 0.18).sin()
                    + 0.024 * (5. * angle - phase - length * 0.32).cos();
                let shade = 0.90 + 1.5 * ridge + 0.10 * (length / 0.9).min(1.);
                pos.push((p + normal * radius * (1. + ridge)).to_array());
                normals.push((normal + tangent * slope).normalize().to_array());
                colors.push((tint * shade).extend(1.).to_array());
                uv.push([
                    u * (first_radius * TAU).round().max(1.) + phase,
                    -length * 0.95 + phase.fract(),
                ]);
                if i != 0 && j != 0 {
                    let b = (i * (sides + 1) + j) as u32;
                    let a = b - (sides + 1) as u32;
                    indices.extend([a - 1, a, b - 1, a, b, b - 1]);
                }
            }
        }
        // Cap the tip. The base always grows from another limb or the soil.
        let last = ((stations.len() - 1) * (sides + 1)) as u32;
        for j in 1..sides as u32 - 1 {
            indices.extend([last, last + j, last + j + 1]);
        }
        let wood = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(indices));
        if let Some(existing) = &mut self.0 {
            existing.merge(&wood).expect("compatible branch geometry");
        } else {
            self.0 = Some(wood);
        }
    }
}

impl Foliage {
    // A solid-colour blade has no texture gradient. Supply an orthogonal
    // tangent frame explicitly to avoid solving for a degenerate UV basis.
    pub(super) fn solid(&mut self, normal: [f32; 3]) {
        self.uv.push(SOLID);
        self.normals.push(normal);
        self.tangents.push(
            Vec3::from(normal)
                .any_orthonormal_vector()
                .extend(1.)
                .to_array(),
        );
    }

    fn pair(&mut self, offset: u32) {
        for j in 0..2 {
            let a = offset + j;
            self.indices.extend([a, a + 1, a + 3, a + 1, a + 4, a + 3]);
        }
    }

    /// A folded blade, pinna or blade of grass. Spine samples give the
    /// centre and vector to one edge, from sheath towards the tip.
    pub(in super::super) fn ribbon(&mut self, spine: &[(Vec3, Vec3)], rgb: u32) {
        if spine.len() < 2 {
            return;
        }
        let tint = linear(rgb);
        let mut last = Vec3::Y;
        for (i, &(p, half)) in spine.iter().enumerate() {
            let t = i as f32 / (spine.len() - 1) as f32;
            let axis = spine[(i + 1).min(spine.len() - 1)].0 - spine[i.saturating_sub(1)].0;
            let width = half.length();
            let side = half.normalize_or(Vec3::X);
            let n = side.cross(axis).normalize_or(last);
            last = n;
            let base = self.positions.len() as u32;
            for (s, fold, light) in [(-1., 0., 0.92), (0., 0.21, 1.13), (1., 0., 1.)] {
                self.positions
                    .push((p + s * half + n * width * fold).to_array());
                let normal = (n + side * (s * 0.38)).normalize_or(n);
                let tangent = (axis - normal * normal.dot(axis))
                    .normalize_or(normal.any_orthonormal_vector());
                self.normals.push(normal.to_array());
                self.tangents.push(tangent.extend(-1.).to_array());
                self.uv
                    .push([(76. + t * 416.) / 2048., (32. + s * 21.) / 2048.]);
                self.colors.push(
                    (tint * light * (0.62 + 0.68 * t.sqrt()))
                        .extend(1.)
                        .to_array(),
                );
            }
            if i > 0 {
                self.pair(base - 3);
            }
        }
    }

    /// One physical twig, arranged in a bent and folded 3 × 3 grid. A
    /// projected branch atlas supplies the leaf silhouettes, gaps and veins.
    #[allow(clippy::too_many_arguments)]
    pub(in super::super) fn spray(
        &mut self,
        root: Vec3,
        axis: Vec3,
        half_side: Vec3,
        outward: Vec3,
        rgb: u32,
        kind: Spray,
        variant: usize,
    ) {
        let row = kind as usize;
        let column = variant % 4;
        let tint = linear(rgb) * 1.39;
        let side = half_side.normalize_or(Vec3::X);
        let face = side.cross(axis).normalize_or(Vec3::Y);
        let out = outward.normalize_or(Vec3::Y);
        let face = if face.dot(out) < 0. { -face } else { face };
        let n = (0.38 * face + 0.62 * out + 0.24 * Vec3::Y).normalize_or(out);
        let half = half_side.length();
        let flip = if variant & 4 == 0 { 1. } else { -1. };
        let inset = if row == 0 && column == 0 { 72. } else { 16. } / 512.;
        let span = 1. - 2. * inset;
        let base = self.positions.len() as u32;
        for (i, (t, arch)) in [(0., 0.), (0.5, 0.17), (1., -0.12)].into_iter().enumerate() {
            for s in [-1_f32, 0., 1.] {
                let offset = half_side * s
                    + face * (half * (arch - (0.13 + 0.10 * t) * s.abs() + s * flip * 0.19 * t));
                self.positions.push((root + axis * t + offset).to_array());
                let normal = (n + 0.28 * s * side + (t - 0.5) * 0.19 * face).normalize_or(n);
                let tangent = (side - normal * side.dot(normal))
                    .normalize_or(normal.any_orthonormal_vector())
                    * flip;
                let sign = if normal.cross(tangent).dot(axis) > 0. {
                    -1.
                } else {
                    1.
                };
                self.normals.push(normal.to_array());
                self.tangents.push(tangent.extend(sign).to_array());
                self.colors.push(
                    (tint * (0.76 + 0.41 * t + 0.05 * flip * s))
                        .extend(1.)
                        .to_array(),
                );
                self.uv.push([
                    (column as f32 + 0.50 + flip * s * span * 0.5) * 0.25,
                    (row as f32 + 1. - inset - t * span) * 0.25,
                ]);
            }
            if i > 0 {
                self.pair(base + (i - 1) as u32 * 3);
            }
        }
    }
}
