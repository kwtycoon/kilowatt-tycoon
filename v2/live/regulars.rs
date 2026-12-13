//! The rewards and vehicle badges use the same projection as the rest of
//! the street. No independent clock, parked dummy vehicles or pick targets.
use super::{
    Orbit, Scene, ViewMode, equipment,
    handling::Handling,
    management::Bay,
    scenery::{self, Block, STEEL},
    terrain::{self, decal},
    traffic,
};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, VehicleType},
    resources::{MultiSiteManager, SiteArchetype, SiteId},
    returns::{BookedVehicle, Customer, RecoveryFocus, ReturnVisits},
    weekly::Weekly,
};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_2, PI},
};

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            focus
                .after(super::observe::track)
                .before(super::sync_camera),
            stands
                .after(terrain::draw)
                .before(TransformSystems::Propagate),
        ),
    )
    // The traffic projection creates the body in PostUpdate. Join it
    // before the next frame's visibility and suspension propagation.
    .add_systems(Update, badges);
}

fn focus(
    mut requests: MessageReader<RecoveryFocus>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    handling: Res<Handling>,
    orbit: Single<&Orbit>,
    mut mode: ResMut<ViewMode>,
) {
    let Some(&RecoveryFocus(id)) = requests.read().last() else {
        return;
    };
    let (Some(site), Ok((c, owner))) = (sites.active_site(), chargers.get(id)) else {
        return;
    };
    let Some((x, y)) = c.grid_position else {
        return;
    };
    if !scene.active || site.id != owner.site_id {
        return;
    }
    let base = equipment::mounting(&scene, site, (x, y));
    let bay = Bay::new(
        id,
        base,
        equipment::model_for(c),
        c.inspection_head(),
        equipment::lead::Suspension::at(site),
        &handling,
    );
    mode.follow.enabled = false;
    mode.detail = None;
    mode.manage = false;
    mode.drawer = false;
    mode.focus = Some(bay.focus(site.grid.canopy_covering_tile(x, y).is_some(), orbit.fit));
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct Stand(SiteId, Customer);

#[allow(clippy::too_many_arguments)]
fn stands(
    mut commands: Commands,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    visits: Res<ReturnVisits>,
    weekly: Option<Res<Weekly>>,
    existing: Query<(Entity, &Stand)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    let active = sites
        .active_site()
        .filter(|_| scene.active && !weekly.as_deref().is_some_and(Weekly::active));
    let desired = active.and_then(|s| Some(Stand(s.id, visits.regular(s.id)?)));
    let mut create = desired;
    for (entity, here) in &existing {
        if Some(*here) == desired {
            create = None;
        } else {
            commands.entity(entity).despawn();
        }
    }
    let (Some(stand), Some(site)) = (create, active) else {
        return;
    };
    let pos = position(site.archetype, site.grid.width, site.grid.height);
    commands
        .spawn((
            stand,
            Name::new(stand.1.name()),
            Transform::from_translation(pos),
            Visibility::Inherited,
            terrain::Obstacle::new(pos + Vec3::Y * 1.35, 3.68, 2.7, 1.66),
        ))
        .with_children(|p| {
            scenery::bake(shelter(stand.1), p, &mut meshes, &mut materials, &server)
        });
}

fn position(kind: SiteArchetype, width: i32, height: i32) -> Vec3 {
    // South sidewalk, entirely outside the routing grid. The street
    // furniture skips tree #18. Breakwater has its own bollard spacing.
    let x = if kind == SiteArchetype::Marina {
        3.65
    } else {
        -2. * width as f32 + 37.
    };
    vec3(x, 0.13, 2. * height as f32 + 1.94)
}

fn fascia(customer: Customer) -> &'static str {
    match customer {
        Customer::Cabs => "TAXI",
        Customer::Crew => "CREW",
        Customer::Quarry => "PIT 6",
        Customer::Patrol => "PATROL",
        Customer::Couriers => "COURIER",
        Customer::Launches => "WATER TAXI",
        Customer::Campers => "RV",
    }
}

const ENAMEL: u32 = 0x163539;
const AMBER: u32 = 0xffb737;

// Printed, double-sided light box. The same colours and type appear on
// the kerb shelter and on each participating vehicle.
fn sign(b: &mut Block, customer: Customer, center: Vec3, size: Vec3) {
    b.windows.block(center.to_array(), size.to_array(), AMBER);
    for d in [-1., 1.] {
        let face = center + Vec3::Z * d * (size.z * 0.5 + 0.002);
        let rot = if d > 0. {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_y(PI)
        };
        decal(
            b,
            fascia(customer),
            face,
            size.xy() * vec2(0.67, 0.72),
            rot,
            ENAMEL,
        );
        for side in [-1., 1.] {
            let step = (size.x * 0.039).min(size.y * 0.32);
            for row in [-0.5, 0.5] {
                for col in [-1., 1.] {
                    let x = side * (size.x * 0.42 + (col + row) * step);
                    b.paint.block(
                        [face.x + x, face.y + row * step, face.z],
                        [step, step, 0.002],
                        ENAMEL,
                    );
                }
            }
        }
    }
}

fn shelter(customer: Customer) -> Block {
    let mut b = Block::default();
    for side in [-1., 1.] {
        let x = 1.54 * side;
        for z in [-0.6, 0.56] {
            b.fixtures.block([x, 0.039, z], [0.21, 0.078, 0.22], STEEL);
            b.fixtures.block([x, 1.16, z], [0.087, 2.3, 0.09], ENAMEL);
            b.fixtures.block([x, 1.22, z], [0.09, 0.067, 0.093], AMBER);
        }
        b.glass
            .block([x, 1.22, -0.03], [0.015, 1.96, 1.08], 0xc9eae7);
        b.fixtures
            .block([x, 1.22, -0.03], [0.027, 0.024, 1.14], 0xb0c5bb);
        b.fixtures
            .block([x, 0.22, -0.03], [0.08, 0.052, 1.16], ENAMEL);
        b.fixtures
            .block([side * 0.82, 0.22, -0.15], [0.07, 0.44, 0.22], STEEL);
        b.fixtures
            .block([side * 0.82, 0.42, -0.15], [0.07, 0.07, 0.55], ENAMEL);
    }
    b.glass
        .block([0., 1.22, -0.6], [3.02, 1.96, 0.016], 0xafd4d1);
    b.fixtures
        .block([0., 1.22, -0.6], [0.054, 2., 0.07], ENAMEL);
    for y in [0.23, 1.22, 2.21] {
        b.fixtures
            .block([0., y, -0.6], [3.08, 0.046, 0.049], ENAMEL);
    }
    for i in 0..5 {
        b.walls.block(
            [0., 0.48, -0.37 + i as f32 * 0.111],
            [2.36, 0.051, 0.098],
            0xb76c3c,
        );
    }
    b.fixtures
        .block([0., 2.235, 0.], [3.64, 0.095, 1.63], ENAMEL);
    b.lights
        .block([0., 2.178, 0.4], [2.65, 0.025, 0.047], 0xffe8ba);
    sign(
        &mut b,
        customer,
        vec3(0., 2.425, 0.),
        vec3(3.56, 0.31, 1.58),
    );
    b.fixtures
        .block([0., 2.608, 0.], [3.68, 0.074, 1.66], ENAMEL);
    decal(
        &mut b,
        fascia(customer),
        vec3(0., 2.648, 0.),
        vec2(3.28, 1.07),
        Quat::from_rotation_x(-FRAC_PI_2),
        AMBER,
    );
    b.paint
        .block([0., 0.004, 1.83], [3.64, 0.007, 0.128], AMBER);
    b
}

type Parts = Vec<(Handle<Mesh>, Handle<StandardMaterial>)>;
type Badges = HashMap<(Customer, bool), Parts>;

fn badges(
    mut commands: Commands,
    bodies: Query<(Entity, &traffic::VehicleSource), Added<traffic::VehicleSource>>,
    booked: Query<&BookedVehicle>,
    mut cache: Local<Badges>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (body, source) in &bodies {
        let Ok(visit) = booked.get(source.0) else {
            continue;
        };
        let customer = visit.customer;
        let tall = customer == Customer::Cabs
            && traffic::passenger(VehicleType::Sedan, source.0) == Some(4);
        let parts = cache.entry((customer, tall)).or_insert_with(|| {
            let b = badge(customer, tall);
            [
                (b.paint, LinearRgba::BLACK),
                (b.windows, LinearRgba::rgb(1.22, 0.54, 0.048)),
            ]
            .into_iter()
            .filter_map(|(batch, emissive)| {
                Some((
                    meshes.add(batch.0?),
                    materials.add(StandardMaterial {
                        perceptual_roughness: 0.41,
                        metallic: 0.12,
                        emissive,
                        ..default()
                    }),
                ))
            })
            .collect()
        });
        for (mesh, material) in parts.iter() {
            commands.spawn((
                Name::new(customer.name()),
                ChildOf(body),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
            ));
        }
    }
}

fn badge(customer: Customer, tall: bool) -> Block {
    let mut b = Block::default();
    // Dimensions in the local frame of each body, before traffic applies
    // suspension, water heave or the uniform passenger car scale.
    let (center, size) = match customer {
        Customer::Cabs | Customer::Crew | Customer::Quarry | Customer::Campers => {
            let (roof, z) = match customer {
                Customer::Cabs => (if tall { 1.372 } else { 1.338 }, 0.3),
                Customer::Crew => (1.65, 0.059),
                Customer::Quarry => (3.54, 3.197),
                _ => (2.625, 0.13),
            };
            let cx = if customer == Customer::Quarry {
                -0.274
            } else {
                0.
            };
            for x in [cx - 0.21, cx + 0.21] {
                b.paint.post(x, z, roof - 0.022, roof + 0.036, 0.055, STEEL);
            }
            b.paint
                .block([cx, roof + 0.042, z], [0.698, 0.027, 0.209], ENAMEL);
            b.paint
                .block([cx, roof + 0.235, z], [0.657, 0.013, 0.189], ENAMEL);
            // Let the amber lens read from the overhead station view too.
            b.windows
                .block([cx, roof + 0.249, z], [0.619, 0.016, 0.159], AMBER);
            (vec3(cx, roof + 0.142, z), vec3(0.646, 0.176, 0.18))
        }
        Customer::Couriers | Customer::Patrol => {
            b.paint.block([0., 0.854, 0.72], [0.37, 0.078, 0.35], STEEL);
            b.paint
                .block([0., 0.984, 0.72], [0.431, 0.212, 0.342], ENAMEL);
            b.paint.block([0., 1.222, 0.72], [0.46, 0.046, 0.37], STEEL);
            (vec3(0., 1.142, 0.72), vec3(0.435, 0.12, 0.346))
        }
        Customer::Launches => {
            // Bolt to the narrow transom return, behind the sun cushion
            // and on the opposite side from the working mooring lines.
            b.paint
                .block([-0.42, 0.332, 4.013], [0.106, 0.044, 0.048], ENAMEL);
            b.paint.post(-0.42, 4.014, 0.332, 0.978, 0.021, STEEL);
            (vec3(-0.42, 1.053, 4.014), vec3(0.778, 0.156, 0.078))
        }
    };
    sign(&mut b, customer, center, size);
    b
}

#[cfg(test)]
mod tests {
    use super::super::people;
    use super::*;

    #[test]
    fn earned_stops_fit_the_kerb_clear_of_both_people_and_vehicles() {
        use SiteArchetype::*;
        for (kind, width, height, customer) in [
            (ParkingLot, 16, 13, Customer::Cabs),
            (GasStation, 16, 13, Customer::Cabs),
            (FleetDepot, 30, 21, Customer::Crew),
            (ScooterHub, 30, 21, Customer::Couriers),
            (Marina, 24, 22, Customer::Launches),
            (Marina, 24, 22, Customer::Campers),
        ] {
            let at = position(kind, width, height);
            let b = shelter(customer);
            let w = width as f32 * 2.;
            let d = height as f32 * 2.;
            let paths = [false, true].map(|south| people::clearance(w, d, south));
            for batch in [b.paint, b.glass, b.walls, b.lights, b.windows, b.fixtures] {
                let mesh = batch.0.unwrap();
                for &vertex in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    let p = Vec3::from_array(vertex) + at;
                    assert!(
                        p.is_finite() && p.x.abs() < w && p.z > d && p.z < d + 4.,
                        "{kind:?} at {p:?}"
                    );
                    assert!(paths.iter().all(|(min, max)| p.z < min.z || p.z > max.z));
                }
            }
            // Covers lettering and mesh merging on every body style.
            for tall in [false, true] {
                let parts = badge(customer, tall);
                assert!(parts.paint.0.is_some() && parts.windows.0.is_some());
            }
        }
    }
}
