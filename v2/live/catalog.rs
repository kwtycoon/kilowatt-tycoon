//! Offline product photography. On the native executable append either
//! `--catalog-assets` (dispensers) or `--catalog-addons` to `--3d --verify-3d`.
use super::charger;
use ::image::{Rgba, RgbaImage, imageops};
use bevy::{
    camera::{Exposure, Hdr, visibility::RenderLayers},
    core_pipeline::{prepass::DeferredPrepass, tonemapping::Tonemapping},
    light::EnvironmentMapLight,
    pbr::ScreenSpaceAmbientOcclusion,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
};
use std::path::Path;

mod addons;

const STUDIO: usize = 18;
const SIDE: u32 = 1024;
const ICON: u32 = 54 * 4;

#[derive(Component)]
struct StudioCamera;

#[derive(Component)]
struct Unit(usize);

#[derive(Resource)]
struct Shoot {
    target: Handle<Image>,
    sources: Vec<Handle<Image>>,
    addons: bool,
    model: usize,
    frames: u32,
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(super::hud::Photographing);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::LeaderboardService>();
    app.add_systems(Startup, (studio, isolate).chain())
        .add_systems(Update, capture);
}

fn studio(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let addons = std::env::args().any(|s| s == "--catalog-addons");
    let first = if !addons && std::env::args().any(|s| s == "--mcs-only") {
        charger::MCS
    } else {
        1
    };
    let diffuse = server.load("kw://v2/art/lighting/street-diffuse.ktx2");
    let specular = server.load("kw://v2/art/lighting/street-specular.ktx2");
    let (width, height) = if addons { (1536, 1152) } else { (SIDE, SIDE) };
    let target = images.add(Image::new_target_texture(
        width,
        height,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let aim = Vec3::Y;
    commands.spawn((
        StudioCamera,
        Camera3d::default(),
        bevy::camera::RenderTarget::from(target.clone()),
        Camera {
            order: -18,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 0.33,
            ..default()
        }),
        Transform::from_xyz(0., 2.68, 7.35).looking_at(aim, Vec3::Y),
        Exposure { ev100: 8.95 },
        AmbientLight {
            brightness: 100.,
            ..default()
        },
        EnvironmentMapLight {
            diffuse_map: diffuse.clone(),
            specular_map: specular.clone(),
            intensity: 665.,
            ..default()
        },
        Tonemapping::TonyMcMapface,
        DeferredPrepass,
        Hdr,
        Msaa::Off,
        ScreenSpaceAmbientOcclusion {
            constant_object_thickness: 0.05,
            ..default()
        },
        RenderLayers::layer(STUDIO),
    ));
    // Warm key across the enamel, cool fill for the louvres and a rim to
    // separate the black cable from the dark background in the drawer.
    for (position, tint, intensity, radius, key) in [
        (vec3(-2.2, 3.4, 3.0), 0xfff2de, 565_000., 0.74, true),
        (vec3(2.5, 1.6, 1.5), 0xcde6ff, 149_000., 0.54, false),
        (vec3(1.6, 2.7, -1.75), 0xcdeeff, 470_000., 0.42, false),
    ] {
        commands.spawn((
            SpotLight {
                color: super::lot::color(tint),
                intensity,
                radius,
                range: 8.,
                inner_angle: 0.35,
                outer_angle: 0.74,
                shadow_maps_enabled: key,
                shadow_depth_bias: 0.004,
                shadow_normal_bias: 0.6,
                ..default()
            },
            Transform::from_translation(position).looking_at(aim, Vec3::Y),
            RenderLayers::layer(STUDIO),
        ));
    }
    let mut sources = vec![diffuse, specular];
    if addons {
        addons::setup(
            &mut commands,
            &server,
            &mut images,
            &mut meshes,
            &mut materials,
        );
        for file in [
            "sign",
            "neighborhood/stone",
            "neighborhood/stone-normal",
            "neighborhood/brick",
            "neighborhood/brick-normal",
        ] {
            sources.push(server.load(format!("kw://v2/art/{file}.png")));
        }
    } else {
        let atlas = server.load("kw://v2/art/charger/atlas.png");
        for model in first..=charger::MCS {
            // Preserve the single AC lead and reveal the 100 kW ad display.
            let yaw = match model {
                2 => -0.40,
                4 => -0.60,
                5 => -0.31,
                _ => -0.51,
            };
            let center = match model {
                5 => 0.26,
                charger::MCS => 0.075,
                _ => 0.,
            };
            commands
                .spawn((
                    Unit(model),
                    Transform::from_xyz(center, 0., 0.)
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(Vec3::splat(2. / charger::size(model).height)),
                    if model == first {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .with_children(|root| {
                    charger::spawn(
                        root,
                        &mut meshes,
                        &mut materials,
                        model,
                        model,
                        charger::Status::Available,
                        atlas.clone(),
                    );
                });
        }
        sources.push(atlas);
    }
    commands.insert_resource(Shoot {
        target,
        sources,
        addons,
        model: first,
        frames: 0,
    });
}

fn isolate(mut commands: Commands, units: Query<Entity, With<Unit>>, children: Query<&Children>) {
    // RenderLayers do not propagate through ChildOf. The PV roof includes
    // its own cutaway controller and full-scale street light. Both belong
    // to the lot camera, not the scaled studio turntable.
    for unit in &units {
        for child in children.iter_descendants(unit) {
            commands
                .entity(child)
                .insert(RenderLayers::layer(STUDIO))
                .remove::<(super::terrain::Obstacle, PointLight)>();
        }
    }
}

fn capture(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut shoot: ResMut<Shoot>,
    mut camera: Single<&mut Exposure, With<StudioCamera>>,
) {
    if shoot.addons && shoot.frames == 0 {
        camera.ev100 = addons::exposure(shoot.model - 1);
    }
    if !shoot
        .sources
        .iter()
        .all(|h| server.is_loaded_with_dependencies(h.id()))
    {
        return;
    }
    // Give the deferred pipelines time to compile, then let transforms and
    // shadow maps settle for each newly visible unit before the readback.
    shoot.frames += 1;
    let settle = if shoot.model == 1 || shoot.model == charger::MCS {
        32
    } else {
        4
    };
    if shoot.frames == settle {
        commands
            .spawn(Screenshot::image(shoot.target.clone()))
            .observe(export);
    }
}

fn export(
    captured: On<ScreenshotCaptured>,
    mut shoot: ResMut<Shoot>,
    mut units: Query<(&Unit, &mut Visibility)>,
    mut exit: MessageWriter<AppExit>,
) {
    let source = captured
        .image
        .clone()
        .try_into_dynamic()
        .unwrap()
        .into_rgba8();
    let count = if shoot.addons {
        addons::save(source, shoot.model);
        addons::COUNT
    } else {
        if shoot.model == charger::MCS
            && let Some(path) = std::env::var_os("KW_MCS_RENDER")
        {
            let mut source = source.clone();
            straighten(&mut source);
            source.save(path).unwrap();
        }
        let icon = thumbnail(source);
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("v2/art/charger/unit-{}.png", shoot.model));
        icon.save(&path).unwrap();
        info!("Catalog render saved to {}", path.display());
        charger::MCS
    };
    if shoot.model == count {
        exit.write(AppExit::Success);
        return;
    }
    shoot.model += 1;
    shoot.frames = 0;
    for (unit, mut visible) in &mut units {
        *visible = if unit.0 == shoot.model {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn thumbnail(mut source: RgbaImage) -> RgbaImage {
    // Frame the actual silhouette including cable loops and the display.
    let (mut left, mut top, mut right, mut bottom) = (SIDE, SIDE, 0, 0);
    for (x, y, px) in source.enumerate_pixels_mut() {
        if px[3] == 0 {
            *px = Rgba([0; 4]);
            continue;
        }
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    assert!(
        bottom > top + SIDE / 2 && right > left + SIDE / 5,
        "Empty charger render"
    );
    assert!(
        left > 0 && top > 0 && right < SIDE - 1 && bottom < SIDE - 1,
        "Clipped charger render"
    );
    let side = (right - left + 1).max(bottom - top + 1) * 54 / 50;
    let x = (left + right + 1 - side) / 2;
    let y = (top + bottom + 1 - side) / 2;
    let crop = imageops::crop_imm(&source, x, y, side, side);
    // With MSAA off, each source sample is either opaque or empty. Filter
    // in premultiplied form and store straight alpha to avoid black fringes.
    let mut icon = imageops::resize(&*crop, ICON, ICON, imageops::FilterType::CatmullRom);
    straighten(&mut icon);
    icon
}

fn straighten(icon: &mut RgbaImage) {
    for px in icon.pixels_mut() {
        let alpha = px[3];
        if alpha != 0 && alpha != 255 {
            for c in &mut px.0[..3] {
                *c = ((u16::from(*c) * 255 / u16::from(alpha)).min(255)) as u8;
            }
        }
    }
}
