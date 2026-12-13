//! The build drawer and the full product card share the same 4:3 cutout.
//! All items use the real equipment meshes and the same studio lights as
//! the five dispensers. No active site or progression state is required.
use super::*;
use crate::live::{hud, scenery, terrain};
use kilowatt_tycoon::resources::{
    BuildTool, ChargerPadType, SiteGrid,
    TileContent::{self, *},
};
use kilowatt_tycoon::ui::build_catalog;

#[derive(Clone, Copy)]
enum Product {
    Ground(TileContent, f32),
    Canopy,
    Lead,
}

const TOOLS: [BuildTool; 13] = [
    BuildTool::AmenityWifiRestrooms,
    BuildTool::AmenityLoungeSnacks,
    BuildTool::AmenityRestaurant,
    BuildTool::AmenityDriverRestLounge,
    BuildTool::RfBooster,
    BuildTool::SecuritySystem,
    BuildTool::BatteryStorage,
    BuildTool::SolarCanopy,
    BuildTool::PhotovoltaicCanopy,
    BuildTool::Transformer100kVA,
    BuildTool::Transformer500kVA,
    BuildTool::Transformer1000kVA,
    BuildTool::Transformer2500kVA,
];
pub(super) const COUNT: usize = TOOLS.len() + 1;
pub(super) const WIDTH: u32 = 640;
pub(super) const HEIGHT: u32 = 480;

fn subject(index: usize) -> (&'static str, Product) {
    let Some(&tool) = TOOLS.get(index) else {
        return ("anti-theft", Product::Lead);
    };
    let product = match tool {
        BuildTool::PhotovoltaicCanopy => Product::Canopy,
        _ => Product::Ground(
            hud::addon_tile(tool).unwrap(),
            tool.transformer_kva().unwrap_or_default(),
        ),
    };
    (build_catalog::key(tool).unwrap(), product)
}

// The broad enamel roofs catch the studio key. Keep the lettering and
// roof seams visible without changing the lighting in the playable station.
pub(super) fn exposure(index: usize) -> f32 {
    match TOOLS.get(index) {
        Some(
            BuildTool::AmenityLoungeSnacks
            | BuildTool::AmenityRestaurant
            | BuildTool::AmenityDriverRestLounge,
        ) => 10.45,
        Some(BuildTool::RfBooster) => 9.85,
        _ => 8.95,
    }
}

fn orientation(product: Product) -> Transform {
    // Keep physical scale inside each assembly. Frame a rotated bounding
    // box with a little overscan for perspective, overhangs and bolt heads.
    let (span, yaw, pitch) = match product {
        Product::Canopy => (vec3(4., 5., 7.36), -0.715_f32, 0.483_f32),
        Product::Lead => (vec3(0.575, 0.411, 0.28), -0.327, 0.178),
        Product::Ground(BoosterPad, _) => (vec3(3.6, 6.65, 3.6), -0.57, 0.435),
        Product::Ground(SecurityPad, _) => (vec3(8., 5.5, 8.), -0.535, 0.363),
        Product::Ground(BatteryPad, _) => (vec3(8., 3.5, 8.), -0.476, 0.369),
        Product::Ground(TransformerPad, _) => (vec3(8., 4.3, 8.), -0.468, 0.351),
        // The conversion cabinet sits on the left post, below the eave.
        Product::Ground(SolarPad, _) => (vec3(12., 4., 8.), 0.522, 0.398),
        Product::Ground(tile, _) => {
            let (w, d) = tile.structure_size().unwrap().dimensions();
            // See the tables over the café sign and the lettering under the lodge gable.
            let (height, yaw, pitch) = match tile {
                AmenityLoungeSnacks => (7., -0.335, 0.49),
                AmenityDriverRestLounge => (7., -0.35, 0.31),
                _ => (6.5, -0.435, 0.36),
            };
            (vec3(4. * w as f32, height, 4. * d as f32), yaw, pitch)
        }
    };
    let center = if matches!(product, Product::Lead) {
        Vec3::ZERO
    } else {
        Vec3::Y * span.y * 0.5
    };
    let (sy, cy) = yaw.abs().sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let width = span.x * cy + span.z * sy;
    let height = span.y * cp + (span.z * cy + span.x * sy) * sp;
    let scale = (2.78 / width).min(2.05 / height);
    let camera_pitch = (1.68_f32 / 7.35).atan();
    let q = Quat::from_rotation_x(pitch - camera_pitch) * Quat::from_rotation_y(yaw);
    Transform {
        translation: Vec3::Y - q * center * scale,
        rotation: q,
        scale: Vec3::splat(scale),
    }
}

/// Request a real one-bay canopy on an isolated, disposable two-tile pair.
/// Only the purchased module and its supports appear in the photograph.
fn canopy(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut grid = SiteGrid::new(5, 6);
    grid.set_tile_content(2, 1, ParkingBaySouth);
    grid.set_tile_content(2, 2, Lot);
    grid.place_charger(2, 1, ChargerPadType::DCFC150).unwrap();
    grid.place_photovoltaic_canopy(2, 1).unwrap();
    terrain::catalog_canopy(
        &grid,
        |x, _| vec3((x - 2) as f32 * 4., 0., 1.36),
        parent,
        meshes,
        materials,
        server,
    );
}

fn coiled(pose: Transform) -> [Vec3; charger::NODES] {
    // A pair of loose turns, then a tangential return to the actual AC
    // handpiece. Each successive turn advances toward the camera.
    const RUN: usize = charger::NODES - 7;
    let a = pose.transform_point(charger::tail(1));
    let b = a - pose.rotation * charger::grip(1).rotation * Vec3::Y * 0.12;
    const TURN: f32 = 5.04;
    let spiral = |t: f32| {
        let (s, c) = (TURN + 1.67 * std::f32::consts::TAU * (1. - t)).sin_cos();
        let r = 0.133 + 0.031 * t;
        vec3(0.061 + c * r, 0.018 + s * r, -0.123 + t * 0.104)
    };
    let d = spiral(1.);
    let c = d + vec3(TURN.sin() * 0.082, -TURN.cos() * 0.082, 0.013);
    std::array::from_fn(|i| {
        if i <= RUN {
            spiral(i as f32 / RUN as f32)
        } else {
            let t = (charger::NODES - 1 - i) as f32 / 6.;
            let u = 1. - t;
            a * u * u * u + b * 3. * u * u * t + c * 3. * u * t * t + d * t * t * t
        }
    })
}

fn head() -> Transform {
    Transform::from_xyz(-0.235, 0.154, 0.205)
        .with_rotation(Quat::from_rotation_z(0.215) * Quat::from_rotation_y(2.50))
}

fn lead(
    root: &mut ChildSpawnerCommands,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let pose = head();
    let model = 1;
    let paint = charger::finishes().map(|f| MeshMaterial3d(materials.add(f)));
    for (mesh, finish) in charger::worn_plug(model, [0; 7], 0).into_iter().zip(&paint) {
        root.spawn((Mesh3d(meshes.add(mesh)), finish.clone(), pose));
    }
    root.spawn((
        Mesh3d(meshes.add(charger::rocker(model))),
        paint[1].clone(),
        pose.mul_transform(charger::latch(model, 0.)),
    ));
    let [ring, ..] = charger::lamps();
    root.spawn((
        Mesh3d(meshes.add(charger::lamp(model))),
        MeshMaterial3d(materials.add(ring)),
        pose,
    ));
    root.spawn((
        Mesh3d(meshes.add(charger::wire(model, 1., &coiled(pose)))),
        MeshMaterial3d(materials.add(charger::jacket_material(images))),
    ));
}

pub(super) fn setup(
    commands: &mut Commands,
    server: &AssetServer,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for index in 0..COUNT {
        let (_, product) = subject(index);
        commands
            .spawn((
                Unit(index + 1),
                orientation(product),
                if index == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ))
            .with_children(|root| match product {
                Product::Ground(tile, kva) => scenery::bake(
                    terrain::catalog_block(tile, kva),
                    root,
                    meshes,
                    materials,
                    server,
                ),
                Product::Canopy => canopy(root, meshes, materials, server),
                Product::Lead => lead(root, images, meshes, materials),
            });
    }
}

fn thumbnail(mut source: RgbaImage) -> RgbaImage {
    let (w, h) = source.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in source.enumerate_pixels_mut() {
        if p[3] == 0 {
            *p = Rgba([0; 4]);
        } else {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    assert!(x1 > x0 && y1 > y0, "Empty add-on studio render");
    assert!(
        x0 > 0 && y0 > 0 && x1 < w && y1 < h,
        "Clipped add-on at ({x0},{y0})–({x1},{y1})"
    );
    // Keep the object centred regardless of the balance of its silhouette.
    // Filter in premultiplied alpha, then restore straight-alpha PNG data.
    let width = x1 - x0;
    let height = y1 - y0;
    let fit = (WIDTH as f32 / width as f32).min(HEIGHT as f32 / height as f32) * 0.898;
    let target_w = (width as f32 * fit).round() as u32;
    let target_h = (height as f32 * fit).round() as u32;
    let crop = imageops::crop_imm(&source, x0, y0, width, height);
    let mut body = imageops::resize(&*crop, target_w, target_h, imageops::FilterType::CatmullRom);
    straighten(&mut body);
    let mut output = RgbaImage::new(WIDTH, HEIGHT);
    imageops::replace(
        &mut output,
        &body,
        i64::from((WIDTH - target_w) / 2),
        i64::from((HEIGHT - target_h) / 2),
    );
    output
}

// Bevy's UI sampler filters adjacent texels, but the original 640 px
// products are much wider than a 56 px row. Downsample the transparent
// cutout in premultiplied space so latticework and railings survive.
fn miniature(source: &RgbaImage) -> RgbaImage {
    let mut source = source.clone();
    for px in source.pixels_mut() {
        let alpha = u16::from(px[3]);
        for c in &mut px.0[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    let mut icon = imageops::resize(
        &source,
        WIDTH / 4,
        HEIGHT / 4,
        imageops::FilterType::Gaussian,
    );
    straighten(&mut icon);
    icon
}

pub(super) fn save(source: RgbaImage, index: usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("v2/art/addons");
    std::fs::create_dir_all(&dir).unwrap();
    let (slug, product) = subject(index - 1);
    let path = dir.join(format!("{slug}.png"));
    let cutout = thumbnail(source);
    cutout.save(&path).unwrap();
    if !matches!(product, Product::Lead) {
        let small = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(build_catalog::thumbnail(slug));
        std::fs::create_dir_all(small.parent().unwrap()).unwrap();
        miniature(&cutout).save(small).unwrap();
    }
    info!("Catalog add-on saved to {}", path.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutouts_are_framed_for_both_wide_and_tall_equipment() {
        for (w, h) in [(400, 180), (120, 385)] {
            let mut source = RgbaImage::new(w + 32, h + 32);
            for x in 16..(w + 16) {
                for y in 16..(h + 16) {
                    source.put_pixel(x, y, Rgba([77, 114, 155, 255]));
                }
            }
            let image = thumbnail(source);
            assert_eq!(image.dimensions(), (640, 480));
            let compact = miniature(&image);
            assert_eq!(compact.dimensions(), (160, 120));
            assert_eq!(compact.get_pixel(0, 0)[3], 0);
            assert_eq!(compact.get_pixel(80, 60)[3], 255);
            assert_eq!(image.get_pixel(320, 240)[3], 255);
            assert!(
                image.enumerate_pixels().all(
                    |(x, y, p)| p[3] == 0 || ((32..608).contains(&x) && (24..456).contains(&y))
                )
            );
        }
    }

    #[test]
    fn amenity_sprites_booster_and_catalog_cutouts_keep_the_ground_visible() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (tool, sprite, size) in [
            (BuildTool::RfBooster, "rf_booster", (256, 256)),
            (
                BuildTool::AmenityWifiRestrooms,
                "amenity_wifi_restrooms",
                (512, 512),
            ),
            (
                BuildTool::AmenityDriverRestLounge,
                "amenity_driver_rest_lounge",
                (512, 512),
            ),
            (
                BuildTool::AmenityLoungeSnacks,
                "amenity_lounge_snacks",
                (768, 512),
            ),
            (
                BuildTool::AmenityRestaurant,
                "amenity_restaurant_premium",
                (1024, 768),
            ),
        ] {
            let slug = build_catalog::key(tool).unwrap();
            for (path, dimensions) in [
                (format!("assets/props/prop_{sprite}.png"), size),
                (format!("v2/art/addons/{slug}.png"), (WIDTH, HEIGHT)),
                (
                    format!("assets/{}", build_catalog::thumbnail(slug)),
                    (WIDTH / 4, HEIGHT / 4),
                ),
            ] {
                let img = ::image::open(root.join(&path)).unwrap().into_rgba8();
                assert_eq!(img.dimensions(), dimensions, "{path}");
                let (w, h) = dimensions;
                for (x, y) in [(0, 0), (0, h - 1), (w - 1, 0), (w - 1, h - 1)] {
                    assert_eq!(img.get_pixel(x, y)[3], 0, "{path}");
                }
                assert_ne!(img.get_pixel(w / 2, h / 2)[3], 0, "{path}");
            }
        }
    }

    #[test]
    fn anti_theft_photo_keeps_the_real_plug_datum() {
        let pose = head();
        let cord = coiled(pose);
        let last = cord.len() - 1;
        assert_eq!(cord[last], pose.transform_point(charger::tail(1)));
        let axis = pose.rotation * charger::grip(1).rotation * Vec3::Y;
        assert!((cord[last] - cord[last - 1]).normalize().dot(axis) > 0.98);
    }
}
