//! Illumination belongs to the permanent service islands. Neither the pole
//! nor its footing occupies a road, build tile or marked parking space.
use super::*;
use crate::live::lighting::AreaLight;

#[derive(Clone, Copy)]
struct Mast {
    pad: (i32, i32),
    facing: f32,
    side: f32,
    aim: f32,
}

fn plan(grid: &SiteGrid) -> Vec<Mast> {
    let mut pads = grid
        .get_parking_bays()
        .into_iter()
        .filter_map(|(x, y)| {
            if matches!(
                grid.get_content(x, y),
                BoatSlip | CamperBay | QuarryBay | SledBay
            ) {
                return None;
            }
            let (dx, dy) = grid.get_content(x, y).charger_offset()?;
            let (i, j) = (x + dx, y + dy);
            (grid.get_content(i, j) == ChargerPad).then_some((j, (j - y).signum(), i))
        })
        .collect::<Vec<_>>();
    pads.sort_unstable();
    let mut output = Vec::new();
    // Spread the lights along each unbroken row. Keep them in the same
    // places as the lot fills. Purchased roofs have their own downlights.
    for row in pads.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1 && (a.2 - b.2).abs() <= 3) {
        let count = row.len().div_ceil(3);
        for n in 0..count {
            let start = n * row.len() / count;
            let end = (n + 1) * row.len() / count;
            let span = &row[start..end];
            let center = (span[0].2 + span[span.len() - 1].2) as f32 * 0.5;
            let Some(&(j, sign, i)) = span
                .iter()
                .filter(|&&(j, _, i)| grid.canopy_covering_tile(i, j).is_none())
                .min_by_key(|&&(_, _, i)| (2. * (i as f32 - center)).abs() as i32)
            else {
                continue;
            };
            output.push(Mast {
                pad: (i, j),
                facing: sign as f32,
                side: if (i as f32) <= center { 1. } else { -1. },
                aim: (center - i as f32) * 4.,
            });
        }
    }
    output
}

fn fixture(b: &mut Block, height: f32, facing: f32) {
    const ENAMEL: u32 = 0x454b4d;
    const EDGE: u32 = 0x979b98;
    let post = &mut b.fixtures;
    for (bottom, top, radius, color) in [
        (0.052, 0.096, 0.209, ENAMEL),
        (0.096, 0.166, 0.155, EDGE),
        (0.166, 1.064, 0.124, ENAMEL),
        (1.064, 1.218, 0.126, EDGE),
        (1.218, height - 0.38, 0.081, ENAMEL),
        (height - 0.38, height - 0.31, 0.092, EDGE),
        (height - 0.31, height + 0.10, 0.081, ENAMEL),
    ] {
        post.post(0., 0., bottom, top, radius, color);
    }
    for dx in [-0.117, 0.117] {
        for dz in [-0.117, 0.117] {
            post.post(dx, dz, 0.095, 0.119, 0.022, EDGE);
        }
    }
    post.block([0., 0.53, -0.119 * facing], [0.136, 0.39, 0.026], 0x656e70);
    post.block([0., height, 0.47 * facing], [0.129, 0.138, 1.04], ENAMEL);
    post.block([0., height, 1.19 * facing], [0.75, 0.155, 0.61], ENAMEL);
    post.block(
        [0., height - 0.06, 1.20 * facing],
        [0.782, 0.036, 0.625],
        EDGE,
    );
    for x in -4..=4 {
        post.block(
            [x as f32 * 0.075, height + 0.091, 1.19 * facing],
            [0.019, 0.052, 0.48],
            ENAMEL,
        );
    }
    for dx in [-0.164, 0.164] {
        b.lights.block(
            [dx, height - 0.088, 1.21 * facing],
            [0.30, 0.029, 0.504],
            0xfff2d7,
        );
    }
}

pub(super) fn build(
    grid: &SiteGrid,
    kind: SiteArchetype,
    center: impl Fn(i32, i32) -> Vec3,
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    // The resort downlights are fixed to the timber frames.
    if kind == SiteArchetype::Frostpeak {
        return;
    }
    let height = match kind {
        SiteArchetype::FleetDepot => 9.4,
        SiteArchetype::ScooterHub => 6.75,
        _ => 7.65,
    };
    for Mast {
        pad: (i, j),
        side,
        facing,
        aim,
    } in plan(grid)
    {
        let base = center(i, j) + vec3(1.21 * side, 0., -0.57 * facing);
        let housing = base + vec3(0., height * 0.5, 0.50 * facing);
        let mut pole = Block::default();
        fixture(&mut pole, height, facing);
        parent
            .spawn((
                Transform::from_translation(base),
                Visibility::Inherited,
                Obstacle::post(housing, 0.80, height + 0.23, 1.86),
            ))
            .with_children(|p| bake(pole, p, meshes, mats, server));
        // Keep the pool of light on the road even if a close-up camera
        // temporarily cuts away the post.
        let head = base + vec3(0., height - 0.16, 1.21 * facing);
        let target = center(i, j) + vec3(aim, 0., height * 0.63 * facing);
        parent.spawn((
            AreaLight(112_000. * height * height),
            SpotLight {
                color: lot::color(0xffebca),
                intensity: 0.,
                range: height * 3.3,
                radius: 0.5,
                inner_angle: 0.61,
                outer_angle: 1.09,
                ..default()
            },
            Transform::from_translation(head).looking_at(target, Vec3::Y),
        ));
    }
}
