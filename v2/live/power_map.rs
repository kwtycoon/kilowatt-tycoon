//! Electrical schematic for the active lot. Equipment positions come from the
//! grid. Only the metered site totals and individual EVSE outputs have arrows.
//! The common line and shared connections carry no invented circuit readings.
use super::{Scene, management::EnergyView};
use bevy::{
    asset::RenderAssetUsages, camera::visibility::NoFrustumCulling, light::NotShadowCaster,
    mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger},
    resources::{
        GameClock, GridImport, MultiSiteManager, SelectedChargerEntity, SiteGrid, StructureSize,
    },
    systems::GameSystemSet,
};

const GRID: Color = Color::srgb_u8(110, 188, 255);
const SOLAR: Color = Color::srgb_u8(255, 196, 66);
const BATTERY: Color = Color::srgb_u8(179, 156, 255);
const EV: Color = Color::srgb_u8(108, 227, 178);
const EXPORT: Color = Color::srgb_u8(92, 215, 220);
const NAVY: Color = Color::srgb_u8(13, 30, 53);
const BUS: Color = Color::srgb_u8(131, 160, 183);
pub(super) const IDLE: f32 = 0.05;

pub(super) fn install(app: &mut App) {
    app.init_resource::<Readouts>()
        .add_systems(Update, draw.after(GameSystemSet::UiUpdate));
}

#[derive(Resource, Default)]
pub(super) struct Readouts(pub Vec<Readout>);

pub(super) struct Readout {
    pub world: Vec2,
    pub height: f32,
    pub text: String,
    pub color: Color,
    pub selected: bool,
    pub charger: Option<Entity>,
}

#[derive(Default)]
struct Overlay {
    mesh: Handle<Mesh>,
    entity: Option<Entity>,
    phase: f32,
    routes: Vec<Route>,
}

impl Overlay {
    fn clear(&mut self, commands: &mut Commands) {
        if let Some(entity) = self.entity.take() {
            commands.entity(entity).try_despawn();
            self.mesh = default();
        }
        self.routes.clear();
    }
}

/// Each path starts at the equipment and ends at the common line.
/// Positive kW flows into the line, negative kW flows to the equipment.
#[derive(PartialEq)]
struct Route {
    points: [Vec2; 3],
    color: Color,
    toward_bus_kw: f32,
}

fn solar_used(meter: &GridImport) -> f32 {
    // Production curtailed by the export policy never reaches the line.
    meter
        .solar_kw
        .min((meter.gross_load_kw + meter.export_kw - meter.bess_kw).max(0.))
}

#[derive(Clone, Copy)]
struct Outlet {
    point: Vec2,
    bay_z: f32,
    power: f32,
}

fn kw(power: f32) -> String {
    if power.abs() < 10. {
        format!("{:.1} kW", power.abs())
    } else {
        format!("{:.0} kW", power.abs())
    }
}

// Route a neutral trunk between the charger rows, then short radial
// connections. Where a car sits between the cabinet and the trunk, run the
// connection along the edge of its stall instead of through the vehicle.
fn branch(outlet: Outlet, bus_z: f32) -> [Vec2; 3] {
    let p = outlet.point;
    let car_between = (outlet.bay_z - p.y) * (bus_z - p.y) > 0.;
    let x = p.x + if car_between { 2. } else { 0. };
    [p, vec2(x, p.y), vec2(x, bus_z)]
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    mut overlay: Local<Overlay>,
    mut readouts: ResMut<Readouts>,
    view: Res<EnergyView>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    selected: Res<SelectedChargerEntity>,
    clock: Res<GameClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let labels = &mut readouts.0;
    labels.clear();
    let Some(site) = sites
        .active_site()
        .filter(|site| view.open && scene.active && scene.site == Some(site.id))
    else {
        overlay.clear(&mut commands);
        return;
    };
    let mut routes = Vec::new();
    let grid = &site.grid;
    let offset = site.world_offset();
    let point = |p: Vec2| scene.map(offset + p).xz();
    let mut outlets = Vec::new();
    let mut low = Vec2::splat(f32::INFINITY);
    let mut high = Vec2::splat(f32::NEG_INFINITY);
    for (entity, c, owner) in &chargers {
        if owner.site_id != site.id {
            continue;
        }
        let Some((x, y)) = c.grid_position else {
            continue;
        };
        let pad = SiteGrid::grid_to_world(x, y);
        let p = point(pad);
        low = low.min(p);
        high = high.max(p);
        if !site.supply.feeds(c) || !c.is_operational() || c.current_power_kw < IDLE {
            continue;
        }
        let bay_z = grid
            .get_tile(x, y)
            .and_then(|t| t.linked_parking_bay)
            .map_or(p.y, |(a, b)| point(SiteGrid::grid_to_world(a, b)).y);
        outlets.push(Outlet {
            point: p,
            bay_z,
            power: c.current_power_kw,
        });
        labels.push(Readout {
            world: offset + pad,
            height: if grid.canopy_covering_tile(x, y).is_some() {
                5.65
            } else {
                3.15
            },
            text: kw(c.current_power_kw),
            color: EV,
            selected: selected.0 == Some(entity),
            charger: Some(entity),
        });
    }
    if !low.is_finite() {
        low = vec2(-2., 0.);
        high = vec2(2., 0.);
    }
    let bus_z = if high.y - low.y < 4. {
        low.y + if low.y > 0. { -4. } else { 4. }
    } else {
        (low.y + high.y) * 0.5
    };
    for outlet in outlets {
        routes.push(Route {
            points: branch(outlet, bus_z),
            color: EV,
            toward_bus_kw: -outlet.power,
        });
    }

    let meter = &site.grid_import;
    let grid_power = meter.current_kw - meter.export_kw;
    let storage = meter.bess_kw;
    let mut utility: Vec<_> = grid
        .transformers
        .iter()
        .map(|t| {
            let (x, y) = t.pos;
            (
                SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo),
                4.3,
            )
        })
        .collect();
    // Level 2 can draw directly from the utility without a transformer.
    if utility.is_empty() && (!site.supply.energized() || grid_power.abs() >= IDLE) {
        utility.push((SiteGrid::grid_to_world(0, grid.height / 2), 1.4));
    }
    if !site.supply.energized() {
        let (first, height) = utility[0];
        labels.push(Readout {
            world: offset + first,
            height,
            text: "Supply off".into(),
            color: GRID,
            selected: false,
            charger: None,
        });
        utility.clear();
    }
    let mut solar: Vec<_> = grid
        .solar_positions
        .iter()
        .map(|&(x, y)| {
            (
                SiteGrid::multi_tile_center(x, y, StructureSize::ThreeByTwo),
                3.9,
            )
        })
        .collect();
    for canopy in &grid.photovoltaic_canopies {
        let (x, y) = canopy.footprint_anchor();
        let (w, h) = canopy.footprint_dimensions();
        solar.push((SiteGrid::footprint_center(x, y, w, h), 5.75));
    }
    let battery: Vec<_> = grid
        .battery_positions
        .iter()
        .map(|&(x, y)| {
            (
                SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo),
                3.65,
            )
        })
        .collect();
    for (nodes, flow, name, color, reading) in [
        (
            utility,
            grid_power,
            if grid_power < -IDLE { "Export" } else { "Grid" },
            if grid_power < -IDLE { EXPORT } else { GRID },
            grid_power,
        ),
        (solar, solar_used(meter), "Solar", SOLAR, meter.solar_kw),
        (
            battery,
            storage,
            if storage < -IDLE {
                "Charging"
            } else if storage > IDLE {
                "Discharge"
            } else {
                "Battery"
            },
            BATTERY,
            storage,
        ),
    ] {
        let Some(&(first, height)) = nodes.first() else {
            continue;
        };
        let multiple = nodes.len() > 1;
        let prefix = if multiple { "total " } else { "" };
        labels.push(Readout {
            world: offset + first,
            height,
            text: format!("{name}  {prefix}{}", kw(reading)),
            color,
            selected: false,
            charger: None,
        });
        for (p, _) in nodes {
            let start = point(p);
            let tap_x = start.x.clamp(low.x - 3.5, high.x + 3.5);
            let end = vec2(tap_x, bus_z);
            let elbow = vec2(tap_x, start.y);
            // There is one reading per group. Parallel installations use
            // passive links and a single aggregate badge, never equal shares.
            routes.push(Route {
                points: [start, elbow, end],
                color,
                toward_bus_kw: if multiple { 0. } else { flow },
            });
        }
    }
    // Use the game's pause-aware presentation clock. While paused or idle,
    // don't repeatedly upload an identical mesh, even if the player orbits.
    let phase = if routes.iter().any(|r| r.toward_bus_kw.abs() >= IDLE) {
        (clock.total_real_time * 2.9).rem_euclid(5.)
    } else {
        0.
    };
    if overlay.routes == routes && overlay.phase == phase {
        return;
    }
    overlay.phase = phase;
    overlay.routes = routes;
    let mut lines = Lines::default();
    let mut taps = Vec::new();
    for route in &overlay.routes {
        taps.push(route.points[2].x);
        lines.route(&route.points, route.color, route.toward_bus_kw, phase);
    }
    if taps.len() > 1 {
        let lo = taps.iter().copied().fold(f32::INFINITY, f32::min);
        let hi = taps.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        lines.stroke(vec2(lo, bus_z), vec2(hi, bus_z), 0.52, 0.131, NAVY, 1.);
        lines.stroke(vec2(lo, bus_z), vec2(hi, bus_z), 0.20, 0.147, BUS, 1.);
        for x in taps {
            lines.dot(vec2(x, bus_z), 0.42, 0.178, NAVY, 1.);
            lines.dot(vec2(x, bus_z), 0.235, 0.19, Color::WHITE, 1.4);
        }
    }
    if lines.positions.is_empty() {
        overlay.clear(&mut commands);
    } else if overlay.entity.is_some()
        && let Some(mut target) = meshes.get_mut(&overlay.mesh)
    {
        *target = lines.finish();
    } else {
        overlay.mesh = meshes.add(lines.finish());
        overlay.entity = Some(
            commands
                .spawn((
                    Mesh3d(overlay.mesh.clone()),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        unlit: true,
                        opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                        cull_mode: None,
                        ..default()
                    })),
                    NotShadowCaster,
                    NoFrustumCulling,
                    Pickable::IGNORE,
                ))
                .id(),
        );
    }
}

// One unlit vertex-coloured mesh. Dark sleeves keep the lines readable
// against sunlit paving, white markings and puddle reflections.
#[derive(Default)]
struct Lines {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Lines {
    fn polygon(&mut self, p: &[Vec2], level: f32, tint: Color, brightness: f32) {
        let base = self.positions.len() as u32;
        let c = tint.to_linear();
        for (i, v) in p.iter().enumerate() {
            self.positions.push([v.x, level, v.y]);
            self.colors.push([
                c.red * brightness,
                c.green * brightness,
                c.blue * brightness,
                1.,
            ]);
            if i >= 2 {
                self.indices
                    .extend([base, base + i as u32 - 1, base + i as u32]);
            }
        }
    }

    fn stroke(&mut self, a: Vec2, b: Vec2, width: f32, y: f32, tint: Color, gain: f32) {
        let d = (b - a).normalize_or_zero().perp() * width * 0.5;
        self.polygon(&[a - d, b - d, b + d, a + d], y, tint, gain);
    }

    fn dot(&mut self, p: Vec2, radius: f32, y: f32, tint: Color, gain: f32) {
        let ring: [Vec2; 16] = std::array::from_fn(|i| {
            p + Vec2::from_angle(std::f32::consts::TAU * i as f32 / 16.) * radius
        });
        self.polygon(&ring, y, tint, gain);
    }

    fn route(&mut self, path: &[Vec2], color: Color, power: f32, phase: f32) {
        let animated = power.abs() >= IDLE;
        let strength = (power.abs() / 350.).sqrt().min(1.);
        let width = if animated {
            0.23 + strength * 0.16
        } else {
            0.12
        };
        let gain = if animated { 1.8 } else { 0.45 };
        for pair in path.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let Some(direction) = (b - a).try_normalize() else {
                continue;
            };
            self.stroke(a, b, width + 0.29, 0.13, NAVY, 1.);
            self.stroke(a, b, width, 0.15, color, gain);
            self.dot(b, (width + 0.29) * 0.5, 0.132, NAVY, 1.);
            self.dot(b, width * 0.5, 0.151, color, gain);
            let length = a.distance(b);
            if !animated || length < 1.7 {
                continue;
            }
            let forward = direction * power.signum();
            let n = (length / 5.).round().max(1.) as usize;
            for i in 0..n {
                let t = (i as f32 + (phase * power.signum() / 5.).rem_euclid(1.)) / n as f32;
                let center = a + direction * (0.75 + (length - 1.5) * t);
                for (size, level, c, k) in [(1.24, 0.162, NAVY, 1.), (1., 0.172, color, 3.6)] {
                    let d = forward * (0.46 + 0.16 * strength) * size;
                    let s = d.perp();
                    self.polygon(
                        &[center + d, center - d + s, center - d * 0.3, center - d - s],
                        level,
                        c,
                        k,
                    );
                }
            }
        }
    }

    fn finish(self) -> Mesh {
        let count = self.positions.len();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charger_connection_avoids_its_vehicle_and_stays_orthogonal() {
        let outlet = Outlet {
            point: vec2(10., -8.),
            bay_z: -4.,
            power: 100.,
        };
        let [start, elbow, tap] = branch(outlet, 0.);
        assert_eq!(start, outlet.point);
        assert_eq!(elbow.y, start.y);
        assert_eq!(tap.y, 0.);
        assert_eq!(tap.x, elbow.x);
        assert_eq!(tap.x - start.x, 2.);
        assert_eq!(branch(outlet, -16.)[2], vec2(10., -16.));
    }

    #[test]
    fn battery_charging_consumes_solar_and_curtailment_has_no_arrows() {
        let mut meter = GridImport {
            solar_kw: 50.,
            gross_load_kw: 10.,
            bess_kw: -15.,
            ..default()
        };
        meter.calculate();
        assert_eq!(meter.export_kw, 25.);
        assert_eq!(solar_used(&meter), 50.);
        meter.export_kw = 0.;
        assert_eq!(solar_used(&meter), 25.);
        meter.bess_kw = 0.;
        meter.gross_load_kw = 0.;
        assert_eq!(solar_used(&meter), 0.);
        meter.gross_load_kw = 100.;
        assert_eq!(solar_used(&meter), 50.);
    }
}
