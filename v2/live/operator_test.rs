//! Drive the fresh-game picker and its three cameras with real input events.
//! Optional movie recording uses the ordinary main camera composite.
use super::{
    super::operators::{
        AntMouth, Antenna, Eyelids, Models, Portrait, Rotate, Studio, StudioLens, Turntable,
    },
    record::Recording,
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel},
    },
    mesh::morph::MeshMorphWeights,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::{
    resources::{CharacterKind, PlayerProfile},
    states::{AppState, SetupStep},
};
use std::time::Duration;

// After the turntable, revisit each model. Each triplet holds the pointer
// in card coordinates and the number of lines on the wheel.
const DETAILS: [(&str, [Vec3; 3]); 4] = [
    (
        "face",
        [
            vec3(0., -0.42, 7.42),
            vec3(0., -0.444, 8.25),
            vec3(0., -0.42, 7.9),
        ],
    ),
    (
        "hands",
        [
            vec3(0.09, -0.022, 5.45),
            vec3(-0.147, -0.207, 8.3),
            vec3(-0.103, -0.171, 7.95),
        ],
    ),
    (
        "grip",
        [
            vec3(-0.018, -0.003, 9.),
            vec3(0.166, 0.096, 8.55),
            vec3(0.112, -0.017, 8.8),
        ],
    ),
    (
        "shoes",
        [
            vec3(0., 0.494, 6.45),
            vec3(0., 0.494, 7.2),
            vec3(0., 0.494, 7.),
        ],
    ),
];

#[derive(Resource, Default)]
struct Reel {
    frame: usize,
    elapsed: usize,
    pending: usize,
    long: bool,
    blink: bool,
    drake_blink: bool,
}
impl Reel {
    fn turn(&self) -> std::ops::Range<usize> {
        if self.long { 72..329 } else { 32..133 }
    }
    fn reopen(&self) -> usize {
        self.turn().end + 28
    }
    fn detail_start(&self) -> usize {
        self.reopen() + 16
    }
    fn hold(&self) -> usize {
        if self.long { 54 } else { 26 }
    }
}

pub(super) fn install(app: &mut App) {
    Recording::install(app);
    let long = app.world().resource::<Recording>().active();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .insert_resource(Reel { long, ..default() })
    .add_systems(PreUpdate, advance.before(InputSystems))
    .add_systems(Last, inspect);
}

fn advance(
    mut reel: ResMut<Reel>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut wheel: MessageWriter<MouseWheel>,
    cards: Query<(&Portrait, &ComputedNode, &UiGlobalTransform)>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    button: Query<(&ComputedNode, &UiGlobalTransform), With<Rotate>>,
    models: Models,
) {
    reel.elapsed += 1;
    assert!(reel.elapsed < 900, "operator stage stalled");
    let Ok((node, pose)) = button.single() else {
        return;
    };
    if node.size().x < 1.
        || !CharacterKind::all()
            .into_iter()
            .all(|kind| models.ready(kind))
    {
        return;
    }
    reel.frame += 1;
    if let Some(f) = reel.frame.checked_sub(reel.detail_start()) {
        let step = f % reel.hold();
        if let Some((_, positions)) = DETAILS.get(f / reel.hold())
            && step < 6
        {
            let i = step % 3;
            let kind = CharacterKind::all()[i];
            let (_, node, pose) = cards.iter().find(|(p, ..)| p.0 == kind).unwrap();
            let (id, mut win) = window.into_inner();
            let pos =
                (pose.translation + positions[i].truncate() * node.size()) / win.scale_factor();
            win.bypass_change_detection().set_cursor_position(Some(pos));
            wheel.write(MouseWheel {
                phase: bevy::input::touch::TouchPhase::Moved,
                window: id,
                unit: MouseScrollUnit::Line,
                x: 0.,
                y: if step < 3 { -12. } else { positions[i].z },
            });
        }
        return;
    }
    let turn = reel.turn();
    for start in [turn.start, turn.end, reel.reopen()] {
        if (start..=start + 1).contains(&reel.frame) {
            let (id, mut win) = window.into_inner();
            let pos = pose.translation / win.scale_factor();
            win.bypass_change_detection().set_cursor_position(Some(pos));
            mouse.write(MouseButtonInput {
                window: id,
                button: MouseButton::Left,
                state: if reel.frame == start {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
            });
            break;
        }
    }
}

type Expression<'w, 's> = (
    Query<'w, 's, &'static MeshMorphWeights, With<AntMouth>>,
    Query<'w, 's, (&'static Antenna, &'static Transform)>,
);

#[allow(clippy::too_many_arguments)]
fn inspect(
    mut commands: Commands,
    mut reel: ResMut<Reel>,
    mut frames: ResMut<Recording>,
    profile: Res<PlayerProfile>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    stages: Query<&Studio>,
    lenses: Query<&Transform, With<StudioLens>>,
    lids: Query<(&Eyelids, &MeshMorphWeights)>,
    expression: Expression,
    tables: Query<&Transform, With<Turntable>>,
    cards: Query<(&Portrait, &ImageNode, &ComputedNode)>,
    models: Models,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    mut exit: MessageWriter<AppExit>,
) {
    let f = reel.frame;
    if f < 20 {
        return;
    }
    if f == 20 {
        for kind in CharacterKind::all() {
            let mut textured = 0;
            for handle in models.surfaces(kind) {
                let mat = materials.get(&handle).expect("missing 3D surface");
                if mat.base_color_texture.is_none() {
                    continue;
                }
                textured += 1;
                for map in [
                    &mat.base_color_texture,
                    &mat.metallic_roughness_texture,
                    &mat.normal_map_texture,
                ] {
                    let h = map.as_ref().expect("incomplete material");
                    let texture = images.get(h).expect("missing surface texture");
                    let levels = texture.texture_descriptor.mip_level_count;
                    assert_eq!(
                        levels,
                        texture.width().ilog2() + 1,
                        "{kind:?} material filtering"
                    );
                    assert!(levels >= 9);
                }
            }
            assert!(textured >= 8, "flat surfaces on {kind:?}");
            println!(
                "{kind:?} has {textured} complete materials with filtered colour, normal and roughness maps"
            );
        }
    }
    assert_eq!(*state.get(), AppState::Playing);
    assert_eq!(setup.as_deref(), Some(&SetupStep::CharacterSelection));
    assert_eq!(
        profile.character,
        Some(CharacterKind::Raccoon),
        "turning a model must not change the chosen operator"
    );
    assert_eq!(stages.iter().count(), 3);
    assert_eq!(cards.iter().count(), 3);
    assert_eq!(lenses.iter().count(), 3);
    assert_eq!(tables.iter().count(), 3);
    // The shell, recess and paired mandibles need the same neutral speech
    // weights even during a blink. Both feelers turn at their own socket.
    let (mouth, antennae) = &expression;
    assert!(mouth.iter().count() >= 3);
    assert!(
        mouth
            .iter()
            .all(|w| crate::live::models::weights(w) == [0., 0.])
    );
    assert_eq!(antennae.iter().count(), 2);
    for side in [-1., 1.] {
        let (_, pose) = antennae.iter().find(|(a, _)| a.side == side).unwrap();
        assert!((pose.translation.x - side * 0.062).abs() < 0.0001);
        assert!(pose.rotation.angle_between(Quat::IDENTITY) < 0.3);
    }
    let closure = |kind| {
        let mut surfaces = lids
            .iter()
            .filter(|(l, _)| l.kind == kind)
            .map(|(_, w)| crate::live::models::weights(w));
        let eyes = surfaces.next().expect("missing eyelid geometry");
        assert_eq!(eyes.len(), 2);
        assert_eq!(surfaces.next(), Some(eyes), "lash and lid motion diverged");
        assert!(surfaces.all(|m| m == eyes));
        eyes[1]
    };
    let ant = closure(CharacterKind::Ant);
    let mallard = closure(CharacterKind::Mallard);
    if !reel.drake_blink && mallard >= 0.999 && ant == 0. {
        let (_, image, _) = cards
            .iter()
            .find(|(p, ..)| p.0 == CharacterKind::Mallard)
            .unwrap();
        reel.drake_blink = true;
        reel.pending += 1;
        commands
            .spawn(Screenshot::image(image.image.clone()))
            .observe(super::save_still("details", "mallard-blink.png"))
            .observe(|_: On<ScreenshotCaptured>, mut reel: ResMut<Reel>| reel.pending -= 1);
    }
    // Check the actual cameras and figures. A working button label alone
    // would not catch static models, a clipped full-body view, or a stuck spin.
    let turn = reel.turn();
    if f < turn.start || (turn.end + 23..reel.reopen()).contains(&f) {
        for lens in &lenses {
            assert!(lens.translation.z < 4., "portrait lens still pulled back");
        }
        for figure in &tables {
            assert!(figure.rotation.angle_between(Quat::IDENTITY) < 0.55);
        }
    } else if (turn.start + 17..turn.end).contains(&f) {
        for lens in &lenses {
            assert!(lens.translation.z > 5.4, "portrait lens did not pull back");
        }
        if f == turn.start + 77 {
            for figure in &tables {
                assert!(
                    figure.rotation.angle_between(Quat::IDENTITY) > 1.,
                    "figure did not rotate on the turntable"
                );
            }
        }
    }
    for (portrait, image, layout) in &cards {
        assert!(models.ready(portrait.0));
        assert!(layout.size().min_element() > 0.);
        assert_ne!(image.image, Handle::default());
    }
    if !reel.blink
        && ant >= 0.999
        && (reel.detail_start() + 10..reel.detail_start() + reel.hold()).contains(&f)
    {
        let (_, image, _) = cards
            .iter()
            .find(|(p, ..)| p.0 == CharacterKind::Ant)
            .unwrap();
        reel.blink = true;
        reel.pending += 1;
        commands
            .spawn(Screenshot::image(image.image.clone()))
            .observe(super::save_still("details", "ant-blink.png"))
            .observe(|_: On<ScreenshotCaptured>, mut reel: ResMut<Reel>| reel.pending -= 1);
    }
    if let Some(elapsed) = f.checked_sub(reel.detail_start())
        && elapsed % reel.hold() == reel.hold() - 1
        && let Some(&(name, _)) = DETAILS.get(elapsed / reel.hold())
    {
        for camera in &lenses {
            assert!(camera.translation.z < 2.42, "failed to zoom {name}");
        }
        for (portrait, image, _) in &cards {
            let id = match portrait.0 {
                CharacterKind::Ant => "ant",
                CharacterKind::Mallard => "mallard",
                CharacterKind::Raccoon => "doc",
            };
            reel.pending += 1;
            commands
                .spawn(Screenshot::image(image.image.clone()))
                .observe(super::save_still("details", format!("{id}-{name}.png")))
                .observe(|_: On<ScreenshotCaptured>, mut reel: ResMut<Reel>| reel.pending -= 1);
        }
    }
    let close = reel.detail_start() + DETAILS.len() * reel.hold();
    let recording = if f < close {
        frames.frame_entity(&mut commands)
    } else {
        None
    };
    let shot = match (reel.long, f) {
        (true, 54) | (false, 27) => Some("operators"),
        (true, 90) | (false, 50) => Some("operators-full"),
        (true, 149) | (false, 109) => Some("operators-side"),
        (true, 208) => Some("operators-back"),
        _ => None,
    };
    // Regenerate the first-paint cards from the actual portrait cameras.
    // The web build can show them before the articulated meshes arrive.
    if shot == Some("operators") {
        for (portrait, image, _) in &cards {
            let id = match portrait.0 {
                CharacterKind::Ant => "ant",
                CharacterKind::Mallard => "mallard",
                CharacterKind::Raccoon => "doc",
            };
            reel.pending += 1;
            commands
                .spawn(Screenshot::image(image.image.clone()))
                .observe(super::save_still("details", format!("{id}-portrait.jpg")))
                .observe(|_: On<ScreenshotCaptured>, mut reel: ResMut<Reel>| reel.pending -= 1);
        }
    }
    if let Some(name) = shot {
        reel.pending += 1;
        let target = recording.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
        commands
            .entity(target)
            .observe(super::save_still("", format!("{name}.png")))
            .observe(|_: On<ScreenshotCaptured>, mut reel: ResMut<Reel>| reel.pending -= 1);
    }
    if f >= close && frames.complete() && reel.pending == 0 {
        assert!(reel.blink, "missing full eyelid closure in Ant's portrait");
        assert!(reel.drake_blink, "no independent drake blink");
        if reel.long {
            assert_eq!(frames.frames(), close - 20);
        }
        println!(
            "Verified all three articulated operator models, portrait cameras, turntable and twelve detail views."
        );
        exit.write(AppExit::Success);
    }
}
