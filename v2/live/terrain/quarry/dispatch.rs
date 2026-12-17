//! Permanent weighbridge and signal repeaters. A lamp on the gantry and
//! the matching lamp above the scale are fed by the same live charger.
use super::*;
use kilowatt_tycoon::components::{BelongsToSite, Charger, ChargerState};

const GATE: f32 = -66.774;
const HAUL: f32 = 28.;
const WIDTH: f32 = 5.711;
const ORANGE: u32 = 0xef8127;
const TEAL: u32 = 0x35615f;

#[derive(Component)]
struct Repeater((i32, i32));

#[derive(Component)]
struct Signals([Handle<StandardMaterial>; 5]);

pub(super) fn install(app: &mut App) {
    app.add_systems(PostUpdate, signal);
}

fn state(unit: Option<&Charger>) -> usize {
    match unit.map(Charger::state) {
        None => 0,
        Some(ChargerState::Available) => 1,
        Some(ChargerState::Charging) => 2,
        Some(ChargerState::Warning) => 3,
        Some(ChargerState::Disabled | ChargerState::Offline) => 4,
    }
}

fn signal(
    sites: Res<MultiSiteManager>,
    chargers: Query<(&BelongsToSite, &Charger)>,
    paints: Query<&Signals>,
    mut signals: Query<(&Repeater, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let Ok(colors) = paints.single() else {
        return;
    };
    let Some(site) = sites
        .active_site()
        .filter(|s| s.archetype == SiteArchetype::Dirtworks)
    else {
        return;
    };
    for (lamp, mut surface) in &mut signals {
        let unit = chargers
            .iter()
            .find(|(owner, c)| owner.site_id == site.id && c.grid_position == Some(lamp.0));
        let finish = &colors.0[state(unit.map(|(_, c)| c))];
        if surface.0 != *finish {
            surface.0 = finish.clone();
        }
    }
}

pub(super) struct Lenses {
    shape: Mesh3d,
    paint: MeshMaterial3d<StandardMaterial>,
}

impl Lenses {
    fn lamp(&self, parent: &mut ChildSpawnerCommands, lane: Lane, pos: Vec3, scale: Vec3) {
        parent.spawn((
            Repeater(lane.pad),
            self.shape.clone(),
            self.paint.clone(),
            Transform::from_translation(pos).with_scale(scale),
        ));
    }

    pub(super) fn over_lane(&self, root: &mut ChildSpawnerCommands, crown: &mut Block, lane: Lane) {
        for side in SIDES {
            let point = lane.base + vec3(1.416, 6.477, 1.061 * side);
            crown
                .fixtures
                .rod(point - Vec3::Z * side * 0.301, point, 0.206, INK);
            self.lamp(root, lane, point, vec3(0.16, 0.16, 0.063));
        }
    }
}

pub(super) fn build(
    yard: &mut Yard,
    b: &mut Block,
    lamps: &mut Vec<Vec3>,
    pads: &[Lane],
) -> Lenses {
    let colors = [0x353938, 0x19cf7b, 0x238bff, 0xf09919, 0xef3627].map(|hex| {
        let c = lot::color(hex);
        yard.materials.add(StandardMaterial {
            base_color: c,
            emissive: c.to_linear() * if hex == 0x353938 { 0. } else { 3.45 },
            perceptual_roughness: 0.24,
            ..default()
        })
    });
    let lens = Mesh3d(yard.meshes.add(Sphere::new(1.).mesh().uv(12, 8)));
    let base = MeshMaterial3d(colors[0].clone());
    let lenses = Lenses {
        shape: lens,
        paint: base,
    };
    yard.parent.spawn(Signals(colors));
    let west = Quat::from_rotation_y(-FRAC_PI_2);
    let mut frame = Block::default();
    let f = &mut frame.fixtures;
    // Dual channels, crossed tension straps and a bolted foot at each
    // side. The lowest crossbeam clears even the raised front canopy.
    for s in SIDES {
        let z = HAUL + s * WIDTH;
        b.stone
            .block([GATE, 0.226, z], [2.422, 0.475, 1.113], STONE);
        for x in [-0.764, 0.764] {
            f.block([GATE + x, 4.36, z], [0.284, 7.854, 0.241], TEAL);
            f.block([GATE + x, 0.537, z], [0.525, 0.139, 0.532], IRON);
            for j in 0..4 {
                f.block(
                    [GATE + x, 0.747 + j as f32 * 0.529, z],
                    [0.301, 0.223, 0.254],
                    YELLOW,
                );
            }
        }
        for j in 0..4 {
            let y = 0.564 + 1.904 * j as f32;
            for d in SIDES {
                beam(
                    f,
                    vec3(GATE - 0.76 * d, y, z),
                    vec3(GATE + 0.76 * d, y + 1.933, z),
                    0.088,
                    0.083,
                    TIN,
                );
            }
            f.block([GATE, y, z], [1.473, 0.132, 0.123], TEAL);
        }
        for dx in SIDES {
            f.post(GATE + dx * 1.574, z, 0., 1.689, 0.197, YELLOW);
            for y in [0.56, 1.236] {
                f.post(GATE + dx * 1.574, z, y, y + 0.19, 0.201, INK);
            }
        }
        f.block([GATE + s * 0.838, 7.311, HAUL], [0.204, 1.894, 12.344], INK);
        f.block(
            [GATE + s * 0.851, 8.283, HAUL],
            [0.235, 0.141, 12.447],
            ORANGE,
        );
        f.block(
            [GATE + s * 0.842, 6.294, HAUL],
            [0.214, 0.129, 12.442],
            TEAL,
        );
        f.block([GATE, 6.131, HAUL + s * 3.829], [1.752, 0.194, 0.559], IRON);
        frame.lights.block(
            [GATE, 6.019, HAUL + s * 3.829],
            [1.577, 0.052, 0.382],
            IVORY,
        );
        lamps.push(vec3(GATE, 5.87, HAUL + s * 3.829));
    }
    let slot = |i: usize| HAUL + (i as f32 - (pads.len() as f32 - 1.) * 0.5) * 1.546;
    let light = |i: usize| vec3(GATE - 0.987, 6.886, slot(i) + 0.288);
    for i in 0..pads.len() {
        let pos = light(i);
        frame.fixtures.rod(pos, pos + Vec3::X * 0.048, 0.234, TIN);
        let sign = vec3(GATE - 0.973, 6.898, slot(i) - 0.29);
        decal(
            &mut frame,
            &format!("{:02}", i + 1),
            sign,
            vec2(0.576, 0.361),
            west,
            IVORY,
        );
    }
    decal(
        &mut frame,
        "DIRTWORKS DEPOT",
        vec3(GATE - 0.983, 7.741, HAUL),
        vec2(10.776, 0.668),
        west,
        IVORY,
    );
    let east = Quat::from_rotation_y(FRAC_PI_2);
    decal(
        &mut frame,
        "PIT SIX",
        vec3(GATE + 0.968, 7.679, HAUL),
        vec2(6.821, 0.72),
        east,
        IVORY,
    );
    decal(
        &mut frame,
        "AGGREGATES",
        vec3(GATE + 0.969, 6.778, HAUL),
        vec2(5.815, 0.507),
        east,
        YELLOW,
    );
    let gate = Obstacle::new(vec3(GATE, 7.22, HAUL), 2.12, 2.21, 12.471);
    yard.parent
        .spawn((gate, Transform::IDENTITY, Visibility::Inherited))
        .with_children(|root| {
            for (i, &lane) in pads.iter().enumerate() {
                lenses.lamp(root, lane, light(i), vec3(0.069, 0.173, 0.173));
            }
            bake(frame, root, yard.meshes, yard.materials, yard.server);
        });
    bridge(b);
    guard(b);
    lenses
}

fn bridge(b: &mut Block) {
    let x = GATE - 5.;
    let f = &mut b.fixtures;
    b.stone
        .block([x, -0.088, HAUL], [15.4, 0.18, 8.29], 0xb9b1a1);
    f.block([x, 0.007, HAUL], [14.365, 0.025, 5.848], INK);
    for i in 0..10 {
        let k = x - 6.435 + i as f32 * 1.43;
        f.block([k, 0.018, HAUL], [1.411, 0.022, 5.754], 0x756f67);
        for dz in SIDES {
            f.block([k, 0.031, HAUL + 2.588 * dz], [1.393, 0.009, 0.127], YELLOW);
            for off in [-0.49, 0.49] {
                f.post(k + off, HAUL + 2.717 * dz, 0.03, 0.044, 0.042, STEEL);
            }
        }
    }
    for s in SIDES {
        let z = HAUL + s * 3.321;
        for i in 0..8 {
            let xx = x - 6.457 + i as f32 * 1.844;
            b.stone
                .block([xx, 0.187, z], [1.779, 0.394, 0.547], 0xa89c89);
            f.block(
                [xx, 0.397, z],
                [1.737, 0.051, 0.532],
                if i % 2 == 0 { YELLOW } else { INK },
            );
            f.post(xx, z, 0.412, 1.277, 0.049, YELLOW);
        }
        for y in [0.793, 1.246] {
            f.rod(vec3(x - 6.547, y, z), vec3(x + 6.547, y, z), 0.044, YELLOW);
        }
    }
}

fn guard(b: &mut Block) {
    // Twin guardrails describe the outside of the return loop. Leave
    // wide, flared openings at the through lane and the outbound ramp.
    let arc = |t: f32| vec3(53. + 16.514 * t.sin(), 0., -20. + 24. * (1. - t.cos()));
    let f = &mut b.fixtures;
    for j in 0..22 {
        let p = arc(0.689 + j as f32 * 0.083);
        let q = arc(0.689 + (j + 1) as f32 * 0.083);
        for point in [p, q] {
            b.stone.post(point.x, point.z, 0., 0.288, 0.186, STONE);
            f.post(point.x, point.z, 0.183, 1.083, 0.089, IRON);
        }
        for y in [0.526, 0.886] {
            beam(f, p.with_y(y), q.with_y(y), 0.114, 0.194, TIN);
        }
        if j % 3 == 0 {
            let c = p.with_y(1.617);
            f.post(p.x, p.z, 1.06, 1.655, 0.041, IRON);
            let yaw = (q - p).x.atan2((q - p).z);
            let turn = Quat::from_rotation_y(yaw);
            f.add(
                Cuboid::default().into(),
                c,
                vec3(0.066, 0.789, 0.712),
                turn,
                INK,
            );
            for s in SIDES {
                let tip = c + turn * vec3(-0.052, 0., -0.185);
                let outer = c + turn * vec3(-0.052, s * 0.289, 0.144);
                beam(f, tip, outer, 0.022, 0.123, YELLOW);
            }
        }
    }
}
