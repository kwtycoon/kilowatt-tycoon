//! Offscreen, metre-scale macro photography. The viewer faces the pins
//! on the vehicle, then looks back down the other end of the mating axis
//! at the unplugged head. Never mirror a mesh or swap the DC polarities.
use super::{Family, View, Workshop, access, charger, panel, pinout, springs};
use bevy::{
    camera::{Exposure, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    light::{EnvironmentMapLight, NotShadowCaster},
    mesh::morph::MeshMorphWeights,
    pbr::ScreenSpaceAmbientOcclusion,
    prelude::*,
    render::view::Hdr,
};
use kilowatt_tycoon::components::{Charger, LeadWear};
use std::f32::consts::{FRAC_PI_2, PI};

pub(super) const FOV: f32 = 0.42;
pub(super) const PERIOD: f32 = 5.4;

#[derive(Component)]
pub(in crate::live) struct Stage {
    target: AssetId<Image>,
    lead: LeadWear,
    lit: [Handle<StandardMaterial>; 3],
    bodies: [Handle<StandardMaterial>; 3],
}

#[derive(Component)]
pub(in crate::live) enum Part {
    Lens,
    Backdrop,
    Head,
    Inlet(Family),
    Button,
    Light,
    Locator(View),
    Terminal,
    Sleeve,
}

#[derive(Clone, Copy)]
struct Motion {
    distance: f32,
    section: f32,
    latch: f32,
    light: usize,
    label: &'static str,
}

fn motion(clock: f32) -> Motion {
    let ease = |from: f32, to: f32| {
        let x = ((clock - from) / (to - from)).clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    // Both cameras see exactly the same final approach. The cutaway
    // omits the long free stroke while the halves are still apart.
    let remaining = |a: f32, b: f32| 1. - ease(a, b) + ease(5.47 - b, 5.47 - a);
    let section = 0.010 * remaining(0.48, 1.08) + 0.008 * remaining(0.97, 1.99);
    let latch = ease(0.26, 0.54) - ease(1.99, 2.17) + ease(3.24, 3.47) - ease(4.98, 5.17);
    let label = match clock {
        t if t < 0.48 => "Aligned",
        t if t < 2.14 => "Inserting",
        t if t < 3.24 => "Latched",
        t if t < 3.48 => "Releasing",
        t if t < 4.99 => "Withdrawing",
        _ => "Clear",
    };
    Motion {
        distance: 0.110 * remaining(0.48, 0.96) + section,
        section,
        latch,
        light: if latch > 0.08 {
            1
        } else if section == 0. {
            2
        } else {
            0
        },
        label,
    }
}

pub(super) fn phase(w: &Workshop) -> &'static str {
    motion(w.clock).label
}

pub(super) fn signals(clock: f32) -> (bool, bool) {
    let step = motion(clock);
    (step.latch > 0.42, step.distance < 0.0001)
}

fn poses(view: View, travel: f32) -> (Transform, Transform) {
    if view == View::Pinout {
        return (pinout::face(View::Plug), pinout::face(View::Inlet));
    }
    if view == View::Section {
        // Keep the same staggered male pins and seat as the full vehicle.
        let inlet = Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2));
        let mut nose = charger::seated(inlet);
        nose.translation.x += travel;
        return (nose, inlet);
    }
    if view != View::Fit {
        return (
            Transform::from_rotation(Quat::from_rotation_y(PI)),
            Transform::default(),
        );
    }
    let face = Transform::from_xyz(-0.046, 0., 0.).with_rotation(Quat::from_rotation_y(FRAC_PI_2));
    let mut plug = charger::seated(face);
    plug.translation += face.rotation * Vec3::Z * travel;
    (plug, face)
}

fn center(view: View, i: usize) -> Vec3 {
    let (x, y, _) = charger::PINS[i];
    match view {
        View::Plug => vec3(-x, y, -0.002),
        _ => vec3(x, y, charger::pin_tip_z(i) - 0.0005),
    }
}

/// The same bevel that moves a spring controls the contact indicator.
/// The clearance wells of a DC head never register a connection.
pub(in crate::live) fn mating(w: &Workshop, lead: LeadWear) -> [bool; 7] {
    if !w.has_motion() {
        return [false; 7];
    }
    let gap = motion(w.clock).section;
    std::array::from_fn(|i| {
        charger::used_pins(w.model).contains(&i)
            && springs::deflection(charger::pin_reach(i) - gap, lead.contacts[i]) > 0.001
    })
}

pub(super) fn leaf_status(w: &Workshop, wear: f32) -> String {
    let i = w.pin.unwrap();
    let depth = charger::pin_reach(i) - motion(w.clock).section;
    let flex = springs::spread_mm(depth, i, wear);
    let pressure = springs::deflection(depth, wear);
    let state = if pressure > 0.999 {
        "In contact"
    } else if pressure > 0.001 {
        "On the bevel"
    } else {
        "Unloaded"
    };
    format!("{state}    ·    {flex:.2} mm spring travel")
}

pub(super) fn fit_status(w: &Workshop) -> String {
    let step = motion(w.clock);
    if w.view != View::Section {
        return if step.distance == 0. {
            "Fully seated".into()
        } else {
            format!("{:.1} mm to seat", step.distance * 1000.)
        };
    }
    let i = w.pin.unwrap();
    if w.bare_pin() {
        return "No socket".into();
    }
    let depth = (charger::pin_reach(i) - step.section) * 1000.;
    if !charger::used_pins(w.model).contains(&i) {
        return format!("{:.1} mm to floor", charger::WELL_DEPTH * 1000. - depth);
    }
    if depth < 0. {
        format!("{:.1} mm gap", -depth)
    } else {
        format!("{depth:.1} mm overlap")
    }
}

pub(super) fn lens(w: &Workshop) -> Transform {
    let round = w.pin_count(w.view) == 5;
    let y = if round { 0. } else { -0.021 };
    let (focus, distance) = match (w.view, w.pin) {
        (View::Pinout, _) => return pinout::eye(w.inlet),
        (View::Section, _) if w.bare_pin() => (vec3(-0.0205, 0., 0.), 0.087),
        (View::Section, _) => {
            let travel = motion(w.clock).section;
            // Frame the sleeve and pin between the two crimp ends, with
            // breathing room under the jaws for the time control.
            (
                vec3(-0.015 + travel * 0.5, -0.0009, 0.),
                0.091 + 2.0 * travel,
            )
        }
        (View::Fit, _) => (
            vec3(0.045, y - 0.015, 0.),
            if round { 0.655 } else { 0.734 },
        ),
        (side, Some(pin)) => {
            let radius = charger::PINS[pin].2;
            (center(side, pin), 0.039 + 9.5 * radius)
        }
        (View::Plug, None) => (vec3(0., y, -0.026), if round { 0.34 } else { 0.442 }),
        (View::Inlet, None) => (vec3(0., y, -0.01), if round { 0.403 } else { 0.556 }),
    };
    let rotation = Quat::from_rotation_y(w.yaw) * Quat::from_rotation_x(-w.pitch);
    let eye = focus + rotation * Vec3::Z * (distance / w.zoom);
    Transform::from_translation(eye).with_rotation(rotation)
}

/// Target a known surface in the native pointer playtest. Compute its
/// perspective projection independently of the picking calculation.
pub(in crate::live) fn pointer_for(w: &Workshop, pin: usize) -> Vec2 {
    let (x, y, _) = charger::PINS[pin];
    let (plug, inlet) = poses(w.view, 0.);
    let point = if w.view == View::Plug {
        plug.transform_point(vec3(x, y, 0.003))
    } else {
        inlet.transform_point(vec3(x, y, charger::pin_tip_z(pin)))
    };
    let aspect = panel::WIDTH as f32 / panel::HEIGHT as f32;
    let projection = Mat4::perspective_rh(FOV, aspect, 0.001, 5.);
    (projection * w.eye.to_matrix().inverse())
        .project_point3(point)
        .truncate()
        * vec2(0.5, -0.5)
}

/// Project in the same coordinates as RelativeCursorPosition, even when
/// the window, desktop pixel ratio or application UI scale changes.
pub(super) fn pick(w: &Workshop, cursor: Vec2) -> Option<usize> {
    let camera = w.eye;
    if w.view.animated() || (camera.rotation * Vec3::Z).z < 0.41 {
        return None;
    }
    let aspect = panel::WIDTH as f32 / panel::HEIGHT as f32;
    let p = cursor * vec2(aspect, -1.);
    (0..w.pin_count(w.view))
        .filter_map(|i| {
            let delta = camera.rotation.inverse() * (center(w.view, i) - camera.translation);
            let height = -2. * delta.z * (FOV * 0.5).tan();
            let miss = (delta.truncate() / height).distance(p);
            let radius = charger::PINS[i].2 * 1.6 / height;
            (miss < radius.max(0.022)).then_some((miss, i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync(
    mut commands: Commands,
    active: Query<&Workshop>,
    mut old: Query<(Entity, &mut Stage)>,
    chargers: Query<&Charger>,
    inlets: Res<access::Inlets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    let desired = active.single().ok().and_then(|w| {
        let c = chargers.get(w.unit).ok()?;
        Some((w, w.lead(c)))
    });
    for (entity, mut stage) in &mut old {
        if let Some((w, lead)) = desired
            && stage.target == w.image.id()
            && stage.lead.finishes() == lead.finishes()
        {
            if stage.lead != lead {
                stage.lead = lead;
            }
            return;
        }
        commands.entity(entity).despawn();
    }
    let Some((w, lead)) = desired else { return };
    let finish = lead.finishes();
    let layer = RenderLayers::layer(access::INSPECTION_LAYER);
    let lights = charger::lamps().map(|m| materials.add(m));
    let bodies = charger::finishes().map(|m| materials.add(m));
    let main = charger::worn_plug(w.model, finish.0, finish.1);
    commands
        .spawn((
            Stage {
                target: w.image.id(),
                lead,
                lit: lights.clone(),
                bodies: bodies.clone(),
            },
            Name::new("Connector inspection studio"),
            Transform::default(),
            Visibility::Inherited,
        ))
        .with_children(|stage| {
            stage.spawn((
                // The bench is tiny. Direct draws keep the static inlet visible
                // on Metal when the camera cuts to the two front faces.
                (Camera3d::default(), bevy::render::view::NoIndirectDrawing),
                Camera {
                    order: -12,
                    target: w.image.clone().into(),
                    clear_color: ClearColorConfig::Custom(Color::srgb_u8(38, 57, 78)),
                    ..default()
                },
                Projection::Perspective(PerspectiveProjection {
                    fov: FOV,
                    near: 0.001,
                    far: 6.,
                    ..default()
                }),
                Part::Lens,
                w.eye,
                Exposure { ev100: 9.43 },
                AmbientLight {
                    color: Color::srgb_u8(223, 233, 255),
                    brightness: 105.,
                    ..default()
                },
                EnvironmentMapLight {
                    diffuse_map: assets.load("kw://v2/art/lighting/street-diffuse.ktx2"),
                    specular_map: assets.load("kw://v2/art/lighting/street-specular.ktx2"),
                    intensity: 980.,
                    ..default()
                },
                Tonemapping::TonyMcMapface,
                bevy::core_pipeline::prepass::DeferredPrepass,
                Hdr,
                Msaa::Off,
                bevy::anti_alias::fxaa::Fxaa::default(),
                ScreenSpaceAmbientOcclusion {
                    constant_object_thickness: 0.005,
                    ..default()
                },
                layer.clone(),
            ));
            // A smooth radial falloff follows the orbit. The unlit sweep does
            // not compete with the warm key and cool rim reflected in the pins.
            let mut card = Plane3d::default()
                .mesh()
                .size(1.4, 1.4)
                .subdivisions(40)
                .build();
            let colors: Vec<_> = card
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
                .iter()
                .map(|&[x, _, z]| {
                    let fade = (-10. * (x.powi(2) + (z + 0.062).powi(2))).exp();
                    [
                        0.017 + 0.155 * fade,
                        0.034 + 0.237 * fade,
                        0.065 + 0.302 * fade,
                        1.,
                    ]
                })
                .collect();
            card.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
            stage.spawn((
                Part::Backdrop,
                Mesh3d(meshes.add(card)),
                MeshMaterial3d(materials.add(StandardMaterial {
                    unlit: true,
                    ..default()
                })),
                NotShadowCaster,
                layer.clone(),
            ));
            for (j, (pos, color, strength, radius)) in [
                (vec3(-0.24, 0.27, 0.31), 0xffeddb, 9900., 0.085),
                (vec3(0.24, 0.04, 0.28), 0xd1e6ff, 3150., 0.067),
                (vec3(0.08, 0.25, -0.24), 0xaee6ff, 7250., 0.035),
                (vec3(-0.11, -0.22, 0.10), 0xb5d0ff, 740., 0.047),
            ]
            .into_iter()
            .enumerate()
            {
                stage.spawn((
                    SpotLight {
                        color: crate::live::lot::color(color),
                        intensity: strength,
                        range: 1.3,
                        radius,
                        inner_angle: 0.42,
                        outer_angle: 0.88,
                        shadows_enabled: j == 0,
                        shadow_map_near_z: 0.02,
                        shadow_depth_bias: 0.001,
                        shadow_normal_bias: 0.45,
                        ..default()
                    },
                    Transform::from_translation(pos).looking_at(Vec3::Y * -0.023, Vec3::Y),
                    layer.clone(),
                ));
            }
            stage
                .spawn((Part::Head, Transform::default(), Visibility::Inherited))
                .with_children(|root| {
                    root.spawn((
                        Mesh3d(meshes.add(charger::sample_cord(w.model))),
                        MeshMaterial3d(bodies[0].clone()),
                        layer.clone(),
                    ));
                    for (mesh, mat) in main.into_iter().zip(&bodies) {
                        root.spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(mat.clone()),
                            layer.clone(),
                        ));
                    }
                    root.spawn((
                        Part::Button,
                        Mesh3d(meshes.add(charger::rocker(w.model))),
                        MeshMaterial3d(bodies[1].clone()),
                        layer.clone(),
                    ));
                    root.spawn((
                        Part::Light,
                        Mesh3d(meshes.add(charger::lamp(w.model))),
                        MeshMaterial3d(lights[0].clone()),
                        layer.clone(),
                    ));
                });
            for &inlet in w.inlets() {
                stage
                    .spawn((Part::Inlet(inlet), Transform::default(), Visibility::Hidden))
                    .with_children(|root| {
                        let lamp = access::sample_inlet(root, inlet == Family::J1772, &inlets);
                        root.commands().entity(lamp).insert(Part::Light);
                    });
            }
            let locator = Mesh3d(
                meshes.add(
                    Torus::new(0.985, 1.015)
                        .mesh()
                        .angle_range(0.28..=(2. * PI - 0.28))
                        .major_resolution(96)
                        .minor_resolution(8),
                ),
            );
            let gold = MeshMaterial3d(materials.add(StandardMaterial {
                base_color: crate::live::inspect::GOLD,
                unlit: true,
                emissive: LinearRgba::rgb(1.8, 0.84, 0.075),
                ..default()
            }));
            for end in [View::Plug, View::Inlet] {
                stage.spawn((
                    Part::Locator(end),
                    locator.clone(),
                    gold.clone(),
                    NotShadowCaster,
                    layer.clone(),
                ));
            }
        });
}

#[derive(Component)]
pub(super) struct Section(usize);

/// Isolate one mating pair from the full hardware. The cut opens towards
/// local -X, which faces the camera after rotation onto the bench axis.
pub(super) fn sections(
    mut commands: Commands,
    current: Query<(Entity, &Section)>,
    stage: Query<(Entity, &Stage)>,
    active: Query<&Workshop>,
    inlets: Res<access::Inlets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let (Ok(w), Ok((studio, stage))) = (active.single(), stage.single()) else {
        return;
    };
    if w.view != View::Section {
        return;
    }
    let index = w.pin.unwrap();
    for (e, old) in &current {
        if old.0 == index {
            return;
        }
        commands.entity(e).despawn();
    }
    let layer = RenderLayers::layer(access::INSPECTION_LAYER);
    commands.entity(studio).with_children(|root| {
        root.spawn((Section(index), Transform::default(), Visibility::Inherited))
            .with_children(|sample| {
                sample
                    .spawn((Part::Terminal, Transform::default(), Visibility::Inherited))
                    .with_children(|pin| access::sample_pin(pin, index, &inlets));
                if w.bare_pin() {
                    return;
                }
                sample
                    .spawn((Part::Sleeve, Transform::default(), Visibility::Inherited))
                    .with_children(|socket| {
                        let grade = stage.lead.finishes().0[index];
                        let section = charger::sample_contact(w.model, index, grade);
                        for (i, (mut mesh, mat)) in
                            section.into_iter().zip(&stage.bodies).enumerate()
                        {
                            let rig = (i == 2).then(|| springs::rig(&mut mesh, &mut images, index));
                            let mut child = socket.spawn((
                                Mesh3d(meshes.add(mesh)),
                                MeshMaterial3d(mat.clone()),
                                layer.clone(),
                            ));
                            if let Some(rig) = rig {
                                child.insert(rig);
                            }
                        }
                    });
            });
    });
}

#[allow(clippy::type_complexity)]
pub(super) fn pose(
    active: Query<&Workshop>,
    stage: Query<&Stage>,
    mut sleeves: Query<&mut MeshMorphWeights, With<springs::Sleeve>>,
    mut parts: Query<(
        &Part,
        &mut Transform,
        &mut Visibility,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
    )>,
) {
    let (Ok(w), Ok(stage)) = (active.single(), stage.single()) else {
        return;
    };
    let step = motion(w.clock);
    if w.view == View::Section && charger::used_pins(w.model).contains(&w.pin.unwrap()) {
        springs::update(
            charger::pin_reach(w.pin.unwrap()) - step.section,
            stage.lead.contacts[w.pin.unwrap()],
            &mut sleeves,
        );
    }
    let travel = if w.view == View::Section {
        step.section
    } else {
        step.distance
    };
    let (head, face) = poses(w.view, travel);
    let lens = w.eye;
    for (part, mut t, mut visible, mat) in &mut parts {
        let show = match part {
            Part::Lens => {
                t.set_if_neq(lens);
                true
            }
            Part::Backdrop => {
                t.set_if_neq(
                    lens * Transform::from_xyz(0., 0., -2.15)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                );
                true
            }
            Part::Head => {
                t.set_if_neq(head);
                matches!(w.view, View::Plug | View::Fit | View::Pinout)
            }
            Part::Inlet(inlet) => {
                t.set_if_neq(face);
                w.inlet == *inlet && matches!(w.view, View::Inlet | View::Fit | View::Pinout)
            }
            Part::Button => {
                t.set_if_neq(charger::latch(w.model, step.latch));
                true
            }
            Part::Light => {
                if let Some(mut m) = mat
                    && m.0 != stage.lit[step.light]
                {
                    m.0 = stage.lit[step.light].clone();
                }
                true
            }
            Part::Terminal => {
                t.set_if_neq(face);
                w.view == View::Section
            }
            Part::Sleeve => {
                t.set_if_neq(head);
                w.view == View::Section
            }
            Part::Locator(end) => {
                if let Some(i) = w
                    .hot
                    .or(w.pin)
                    .filter(|&i| i < w.pin_count(*end))
                    .filter(|_| w.view == *end || w.view == View::Pinout)
                {
                    let radius = charger::PINS[i].2 * if *end == View::Plug { 1.49 } else { 1.21 };
                    let p = center(*end, i)
                        + Vec3::Z * if *end == View::Plug { 0.0025 } else { 0.00095 };
                    // Leave the engraved polarity or pin designation in
                    // the open sector. Plug and inlet face opposite ways.
                    let gap = if i >= 5 {
                        if p.x > 0. { PI } else { 0. }
                    } else if i == 3 || i == 4 {
                        -FRAC_PI_2
                    } else {
                        FRAC_PI_2
                    };
                    let turn = Quat::from_rotation_z(gap) * Quat::from_rotation_x(FRAC_PI_2);
                    let mut locus = Transform::from_translation(p)
                        .with_scale(Vec3::splat(radius))
                        .with_rotation(turn);
                    if w.view == View::Pinout {
                        locus.translation += pinout::face(*end).translation;
                    }
                    t.set_if_neq(locus);
                    true
                } else {
                    false
                }
            }
        };
        visible.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::GameSpeed;

    #[test]
    fn earth_makes_first_and_breaks_last_even_with_uneven_wear() {
        // Independently age each of the five functional sleeves. In the
        // worst case the earth is worn out and the pilot is factory new.
        for model in [1, 3] {
            let mut w = Workshop::new(Entity::PLACEHOLDER, 0, model, GameSpeed::Normal, default());
            w.reset_view(View::Fit, None);
            let live = charger::used_pins(model);
            for mask in 0u8..32 {
                let mut lead = LeadWear::default();
                for (bit, i) in live.clone().enumerate() {
                    lead.contacts[i] = ((mask >> bit) & 1) as f32;
                }
                let mut previous = [false; 7];
                let mut saw = [[false; 6]; 2];
                for tick in 0..=540 {
                    w.clock = tick as f32 / 100.;
                    let state = mating(&w, lead);
                    let returning = usize::from(w.clock >= 3.24);
                    let count = state.iter().filter(|&&on| on).count();
                    saw[returning][count] = true;
                    assert!(count == 0 || state[2], "PE must always mate first");
                    assert!(!state[3] || count == 5, "CP must always mate last");
                    for (i, &on) in state.iter().enumerate() {
                        assert!(!on || live.contains(&i));
                        if previous[i] != on {
                            assert_eq!(on, returning == 0, "contact {i} bounced");
                        }
                    }
                    if count > 0 {
                        let step = motion(w.clock);
                        assert_eq!(step.section, step.distance);
                    }
                    previous = state;
                }
                for seen in saw {
                    for count in [0, 1, 4, 5] {
                        assert!(seen[count], "missing stage {count}, mask {mask}");
                    }
                }
            }
        }
    }

    #[test]
    fn cutaway_follows_unmatched_pins_without_substituting_an_active_contact() {
        let mut dc = Workshop::new(Entity::PLACEHOLDER, 0, 3, GameSpeed::Normal, default());
        for i in [0, 1] {
            dc.reset_view(View::Section, Some(i));
            dc.clock = 2.7;
            assert_eq!(dc.pin, Some(i));
            assert!(dc.has_motion());
            assert_eq!(fit_status(&dc), "3.1 mm to floor");
            assert!(!mating(&dc, LeadWear::default())[i]);
        }
        let mut ac = Workshop::new(Entity::PLACEHOLDER, 0, 1, GameSpeed::Normal, default());
        ac.select_inlet(Family::Ccs1);
        for i in [5, 6] {
            ac.reset_view(View::Section, Some(i));
            assert_eq!(ac.pin, Some(i));
            assert!(!ac.has_motion());
            assert_eq!(fit_status(&ac), "No socket");
            ac.select_pin(2);
            assert!(ac.has_motion());
            assert_eq!(ac.pin, Some(2));
        }
    }

    #[test]
    fn selecting_a_contact_keeps_a_paused_fit_at_the_same_depth() {
        let mut w = Workshop::new(Entity::PLACEHOLDER, 0, 3, GameSpeed::Normal, default());
        w.reset_view(View::Fit, None);
        w.playing = false;
        w.clock = 1.45;
        let initial = mating(&w, LeadWear::default());
        assert!(initial[2] && !initial[3]);
        for i in [2, 3, 6] {
            w.select_pin(i);
            assert_eq!((w.view, w.pin), (View::Section, Some(i)));
            assert!(!w.playing);
            assert_eq!(w.clock, 1.45);
            assert_eq!(mating(&w, LeadWear::default()), initial);
            w.reset_view(View::Fit, None);
            assert_eq!(w.clock, 1.45);
        }
    }

    #[test]
    fn selecting_an_actual_projected_pin_finds_its_same_socket_and_polarity() {
        for model in 1..=5 {
            let mut w = Workshop::new(Entity::PLACEHOLDER, 0, model, GameSpeed::Normal, default());
            for view in [View::Plug, View::Inlet] {
                for yaw in [-0.43, 0., 0.42] {
                    w.reset_view(view, None);
                    w.yaw = yaw;
                    w.eye = lens(&w);
                    for i in 0..w.pin_count(view) {
                        let screen = pointer_for(&w, i);
                        assert!(screen.abs().max_element() < 0.5);
                        assert_eq!(pick(&w, screen), Some(i));
                        w.select_pin(i);
                        assert_eq!(w.pin, Some(i));
                        w.select_pin(i);
                        assert!(w.pin.is_none());
                    }
                }
            }
            w.reset_view(View::Section, Some(0));
            assert_eq!(w.pin, Some(0));
            assert_eq!(pick(&w, Vec2::ZERO), None);
            w.reset_view(View::Plug, None);
            w.yaw = PI;
            w.eye = lens(&w);
            assert_eq!(pick(&w, Vec2::ZERO), None);
        }
    }

    #[test]
    fn halves_approach_on_one_axis_and_share_every_seated_center() {
        let (head, inlet) = poses(View::Fit, motion(2.54).distance);
        assert_eq!(head, charger::seated(inlet));
        assert_eq!(motion(2.54).latch, 0.);
        assert_eq!(motion(2.54).light, 2);
        assert_eq!(motion(3.48).latch, 1.);
        for (i, (x, y, _)) in charger::PINS.into_iter().enumerate() {
            let a = head.transform_point(vec3(x, y, charger::pin_reach(i)));
            let b = inlet.transform_point(vec3(x, y, charger::pin_tip_z(i)));
            assert!(a.distance(b) < 1e-6);
        }
        let (open, _) = poses(View::Fit, motion(0.).distance);
        assert_eq!(motion(0.).distance, motion(PERIOD).distance);
        assert!(
            ((open.translation - head.translation).dot(head.rotation * Vec3::Z) - 0.128).abs()
                < 1e-6
        );
    }
}
