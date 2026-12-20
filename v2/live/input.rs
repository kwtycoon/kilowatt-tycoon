//! World-space feedback for the existing construction tools. The original
//! BuildInput systems own all validation, placement, spending and refunds.
use super::{Scene, charger, equipment};
use bevy::{light::NotShadowCaster, prelude::*};
pub(super) use kilowatt_tycoon::helpers::SiteProjection;
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    helpers::{GamePointer, WorldProjection},
    resources::{
        BuildState, BuildTool, GameState, MultiSiteManager, SiteGrid, TileContent, TutorialState,
    },
    states::{AppState, SetupStep},
    systems::{
        BlockingModal,
        build_input::{build_target, determine_sell_target},
        garage::Kit,
        validate_placement_with_kit, world_input_enabled,
    },
    ui::PlacementGuide,
};

mod structures;

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, prepare).add_systems(
        PostUpdate,
        (preview, structures::isolate)
            .chain()
            // The real roof builder also creates an inspection cutaway.
            // Place and isolate any sample after terrain has evaluated
            // the installed obstacles, so it cannot hide a preview roof.
            .after(super::terrain::draw)
            .before(TransformSystems::Propagate),
    );
}

#[derive(Resource)]
struct Decals {
    plane: Handle<Mesh>,
    valid: Handle<StandardMaterial>,
    invalid: Handle<StandardMaterial>,
    sell: Handle<StandardMaterial>,
    guide: Handle<StandardMaterial>,
    chosen: Handle<StandardMaterial>,
    area: Handle<StandardMaterial>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut tint = |r, g, b, a| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(r, g, b, a),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })
    };
    commands.insert_resource(Decals {
        plane: meshes.add(Plane3d::default().mesh().size(1., 1.)),
        valid: tint(0.12, 1., 0.50, 0.66),
        invalid: tint(1., 0.10, 0.05, 0.65),
        sell: tint(1., 0.65, 0.02, 0.72),
        guide: tint(0.27, 1., 0.68, 0.74),
        chosen: tint(0.08, 0.94, 0.57, 0.235),
        area: tint(0.25, 1., 0.64, 0.34),
    });
}

#[derive(PartialEq)]
struct Footprint {
    center: Vec3,
    size: Vec2,
    material: Handle<StandardMaterial>,
}

struct Hover {
    area: Footprint,
    pad: (i32, i32),
    structure: Option<(DisplayStructure, Transform)>,
}

fn footprint(
    view: &kilowatt_tycoon::helpers::WorldView,
    pointer: Vec2,
    site: &kilowatt_tycoon::resources::SiteState,
    tool: BuildTool,
    game: &GameState,
    decals: &Decals,
    kit: Kit,
) -> Option<Hover> {
    let projection = view.site?;
    let grid = &site.grid;
    let offset = site.world_offset();
    let position = build_target(view, pointer, tool, site)?;
    let (x, y) = SiteGrid::world_to_grid(position - offset);
    if !grid.is_valid(x, y) {
        return None;
    }
    let mut structure = None;
    let (center, (w, h), material) = if tool == BuildTool::Sell {
        let content = grid.get_content(x, y);
        if content == TileContent::ChargerPad && grid.canopy_covering_tile(x, y).is_none() {
            grid.get_tile(x, y)?.charger_type?;
            (SiteGrid::grid_to_world(x, y), (1, 1), &decals.sell)
        } else {
            let (allowed, size, (cx, cy)) = determine_sell_target(grid, x, y, content);
            (
                vec2(cx, cy),
                size,
                if allowed? {
                    &decals.sell
                } else {
                    &decals.invalid
                },
            )
        }
    } else {
        let target = structures::layout(tool, grid, game, x, y, kit);
        structure = target.model.map(|(model, rotation)| {
            let center = projection.scene(target.center + offset, 0.);
            (
                model,
                Transform::from_translation(center).with_rotation(rotation),
            )
        });
        (
            target.center,
            target.dimensions,
            if target.valid {
                &decals.valid
            } else {
                &decals.invalid
            },
        )
    };
    Some(Hover {
        area: Footprint {
            center: projection.scene(center + offset, 0.18),
            size: vec2(w as f32, h as f32) * SiteProjection::TILE_METERS - Vec2::splat(0.14),
            material: material.clone(),
        },
        pad: (x, y),
        structure,
    })
}

#[derive(Default)]
struct Preview {
    entities: Vec<Entity>,
    footprints: Vec<Footprint>,
    sample: Option<Sample>,
    structure: Option<structures::Sample>,
}

type PreviewAssets<'w> = (
    Res<'w, Scene>,
    Res<'w, AssetServer>,
    ResMut<'w, Assets<Mesh>>,
    ResMut<'w, Assets<StandardMaterial>>,
);

#[allow(clippy::too_many_arguments)]
fn preview(
    mut commands: Commands,
    mut previous: Local<Preview>,
    decals: Res<Decals>,
    guide: Res<PlacementGuide>,
    projection: WorldProjection,
    pointer: Res<GamePointer>,
    ui: Query<&Interaction>,
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    (game, kit): (Res<GameState>, Res<Kit>),
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    tutorial: Option<Res<TutorialState>>,
    dialogs: Query<(), BlockingModal>,
    (scene, server, mut meshes, mut materials): PreviewAssets,
) {
    let tool = build.selected_tool;
    let mut footprints = Vec::new();
    let mut placement = None;
    let mut structure = None;
    if scene.active
        && *state.get() == AppState::Playing
        && world_input_enabled(setup, tutorial, dialogs)
        && tool != BuildTool::Select
        && let Some(view) = projection.active()
        && let Some(map) = view.site
        && let Some(site) = sites.active_site()
        && scene.site == Some(site.id)
    {
        // Highlight legal click targets. Merge runs of adjacent anchor
        // cells to avoid hundreds of separate meshes on the fleet site.
        let mut anchors = guide.anchors(site, tool);
        // Ground guides go under the poured aprons of the moving sample.
        // Chargers and overhead roofs need markers above the existing pads.
        let guide_height = if tool.is_charger() || tool == BuildTool::PhotovoltaicCanopy {
            0.125
        } else {
            0.067
        };
        if tool.is_charger() || tool == BuildTool::PhotovoltaicCanopy || anchors.len() <= 8 {
            for &(x, y) in anchors {
                if tool == BuildTool::PhotovoltaicCanopy
                    && site.grid.get_content(x, y) == TileContent::ChargerPad
                {
                    continue;
                }
                let p = map.scene(
                    SiteGrid::grid_to_world(x, y) + site.world_offset(),
                    guide_height,
                );
                for size in [vec2(1.9, 0.38), vec2(0.38, 1.9)] {
                    footprints.push(Footprint {
                        center: p,
                        size,
                        material: decals.guide.clone(),
                    });
                }
            }
        } else {
            while let Some(&(x, y)) = anchors.first() {
                let mut width = 1;
                while anchors.get(width) == Some(&(x + width as i32, y)) {
                    width += 1;
                }
                let center =
                    SiteGrid::footprint_center(x, y, width as i32, 1) + site.world_offset();
                footprints.push(Footprint {
                    center: map.scene(center, guide_height),
                    size: vec2(width as f32, 1.) * SiteProjection::TILE_METERS - Vec2::splat(0.17),
                    material: decals.area.clone(),
                });
                anchors = &anchors[width..];
            }
        }
        if ui.iter().all(|i| *i == Interaction::None)
            && let Some(cursor) = pointer.screen_position
            && let Some(Hover {
                area,
                pad,
                structure: proposal,
            }) = footprint(&view, cursor, site, tool, &game, &decals, *kit)
        {
            if let Some(proposal) = proposal {
                structure = Some(proposal);
                structures::outline(&mut footprints, area);
            } else if let Some((model, _)) = equipment::catalog(tool)
                && area.material == decals.valid
                && let Some(shape) = equipment::BayFootprint::new(site, pad)
            {
                let pose = equipment::mounting(&scene, site, pad);
                // Hovering can coincide with a press. On WebGL, show the
                // footprint immediately without linking the full cabinet's
                // programs before the purchase input has even been read.
                if !cfg!(target_arch = "wasm32") {
                    let pad_type = kit.wiring.configure(tool.charger_model().unwrap());
                    let preview = ChargerPreview {
                        model,
                        shape,
                        leads: pad_type.lead_set(),
                        finish: kit.finish,
                        swivel: kit.swivel,
                    };
                    placement = Some((preview, pose));
                }
                // Do not wash out the two tyre tracks, printed instructions
                // or slot number with the solid fill used for utility pads.
                let depth = shape.head + shape.mouth;
                let center = shape.placement_center();
                footprints.push(Footprint {
                    center: pose.transform_point(center).with_y(center.y),
                    size: vec2(2. * super::bay::HALF_WIDTH, depth),
                    material: decals.chosen.clone(),
                });
            } else if !tool.is_charger()
                || site.grid.get_tile(pad.0, pad.1).is_none_or(|tile| {
                    tile.linked_charger_pad.is_none() && tile.charger_type.is_none()
                })
            {
                footprints.push(area);
            }
        }
    }
    previous.sample = Sample::update(
        previous.sample.take(),
        placement,
        &mut commands,
        &server,
        &mut meshes,
        &mut materials,
    );
    previous.structure = structures::Sample::update(
        previous.structure.take(),
        tool,
        structure,
        &mut commands,
        |model, parent| model.spawn(parent, &mut meshes, &mut materials, &server),
    );
    // The hover preview is last. Moving between cells should leave every
    // stationary guide in place, including the 36 pairs of Scooter Alley marks.
    let unchanged = previous
        .footprints
        .iter()
        .zip(&footprints)
        .take_while(|(before, after)| before == after)
        .count();
    for id in previous.entities.drain(unchanged..) {
        commands.entity(id).try_despawn();
    }
    for area in &footprints[unchanged..] {
        let id = commands
            .spawn((
                Name::new("Construction footprint"),
                Mesh3d(decals.plane.clone()),
                MeshMaterial3d(area.material.clone()),
                Transform::from_translation(area.center).with_scale(vec3(
                    area.size.x,
                    1.,
                    area.size.y,
                )),
                NotShadowCaster,
            ))
            .id();
        previous.entities.push(id);
    }
    previous.footprints = footprints;
}

// A full-size sample of the selected product. This entity has no Charger,
// hit target or power input and cannot attract a driver. Reuse its meshes
// across the row, including the direction change between two facing stalls.
#[derive(Component)]
#[cfg_attr(
    target_arch = "wasm32",
    allow(
        dead_code,
        reason = "Native onboarding checks the model on the preview."
    )
)]
pub(super) struct DisplayUnit(pub usize);

#[derive(Component, Clone, Copy)]
pub(super) struct DisplayStructure(pub BuildTool);

#[derive(PartialEq, Clone, Copy)]
struct ChargerPreview {
    model: usize,
    shape: equipment::BayFootprint,
    leads: kilowatt_tycoon::components::LeadSet,
    finish: u8,
    swivel: bool,
}

struct Sample {
    root: Entity,
    preview: ChargerPreview,
    pose: Option<Transform>,
}

impl Sample {
    fn update(
        mut previous: Option<Self>,
        placement: Option<(ChargerPreview, Transform)>,
        commands: &mut Commands,
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Option<Self> {
        let Some((preview, pose)) = placement else {
            let mut sample = previous?;
            if sample.pose.take().is_some() {
                commands.entity(sample.root).insert(Visibility::Hidden);
            }
            return Some(sample);
        };
        if let Some(mut sample) = previous.take() {
            if sample.preview == preview {
                if sample.pose != Some(pose) {
                    commands
                        .entity(sample.root)
                        .insert((pose, Visibility::Inherited));
                    sample.pose = Some(pose);
                }
                return Some(sample);
            }
            commands.entity(sample.root).try_despawn();
        }
        let root = commands
            .spawn((
                Name::new("Charger placement preview"),
                DisplayUnit(preview.model),
                pose,
                Visibility::Inherited,
            ))
            .with_children(|parent| {
                charger::spawn_configured(
                    parent,
                    meshes,
                    materials,
                    preview.model,
                    0,
                    charger::Status::Available,
                    server.load("kw://v2/art/charger/atlas.png"),
                    (preview.leads, preview.finish, preview.swivel),
                );
                parent.spawn((
                    Mesh3d(meshes.add(preview.shape.mesh(0x47ffbb))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        unlit: true,
                        ..default()
                    })),
                    Transform::from_xyz(0., -super::bay::DECK, 0.),
                    NotShadowCaster,
                ));
            })
            .id();
        Some(Self {
            root,
            preview,
            pose: Some(pose),
        })
    }
}
