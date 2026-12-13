//! Doc's handheld samples the station's RF conditions at the moving wrist.
use super::*;
use crate::live::{Scene, scenery::Batch};
use bevy::light::NotShadowCaster;
use kilowatt_tycoon::resources::{MultiSiteManager, RfEnvironment, RfReading};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Readout {
    tenths_dbm: i16,
    bars: u8,
}

impl From<RfReading> for Readout {
    fn from(link: RfReading) -> Self {
        Self {
            tenths_dbm: (10. * link.signal_dbm).round() as i16,
            bars: link.bars(),
        }
    }
}

// The operator picker has no site. Use a fixed, quiet reference link.
fn preview() -> Readout {
    RfEnvironment::default().sample(vec3(24., 1.3, 0.)).into()
}

pub(super) struct Lcd {
    mesh: Handle<Mesh>,
    backlight: Handle<StandardMaterial>,
}

#[derive(Component)]
pub(super) struct Meter;

impl Lcd {
    pub(super) fn new(world: &mut World) -> Self {
        Self {
            mesh: world.resource_mut::<Assets<Mesh>>().add(display(preview())),
            backlight: world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    unlit: true,
                    ..default()
                }),
        }
    }

    pub(super) fn mount(&self, parts: &mut ChildSpawnerCommands, layers: &RenderLayers) {
        // meter() in tools/operators/doc.py, converted from Blender Z-up
        // into WristR space. The glass covers the GLB's raised 00.00 V.
        let rotation = Quat::from_euler(EulerRot::YZX, -0.096, 0.13, 0.155);
        let origin = vec3(-0.018, 0.055, 0.079);
        parts.spawn((
            Meter,
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.backlight.clone()),
            Transform::from_translation(origin + rotation * vec3(0., 0.052, 0.0421))
                .with_rotation(rotation)
                .with_scale(Vec3::splat(0.001)),
            layers.clone(),
            NotShadowCaster,
            Pickable::IGNORE,
        ));
    }
}

#[derive(Default)]
pub(super) struct Sample {
    source: Option<Entity>,
    next: f32,
    reading: Option<Readout>,
}

pub(super) fn refresh(
    time: Res<Time<Real>>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    meters: Query<(Entity, &GlobalTransform, &RenderLayers, &Mesh3d), With<Meter>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut last: Local<Sample>,
) {
    // The pause card shares the mesh with the wrist in the field.
    let field = RenderLayers::default();
    let Some((id, pose, layers, mesh)) = meters
        .iter()
        .max_by_key(|(_, _, layers, _)| layers.intersects(&field))
    else {
        return;
    };
    let now = time.elapsed_secs();
    if last.source == Some(id) && now < last.next {
        return;
    }
    let site = sites
        .active_site()
        .filter(|s| scene.site == Some(s.id) && layers.intersects(&field));
    let reading = site.map_or_else(preview, |site| {
        site.rf_environment.sample(pose.translation()).into()
    });
    if last.source != Some(id) || last.reading != Some(reading) {
        *meshes.get_mut(&mesh.0).unwrap() = display(reading);
    }
    *last = Sample {
        source: Some(id),
        next: now + 0.35,
        reading: Some(reading),
    };
}

// Millimetres on the 76 × 38 mm glass. Keep the segments, annunciator
// and backlight in one draw, with the same warning bands as Operations.
fn display(reading: Readout) -> Mesh {
    // Three digit glass. Drop the decimal for links below -99.9 dBm.
    let tenths = reading.tenths_dbm.unsigned_abs().min(9990);
    let decimal = tenths < 1000;
    let digits = if decimal { tenths } else { (tenths + 5) / 10 };
    const INK: u32 = 0x132933;
    const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let (light, dim) = match reading.bars {
        0 | 1 => (0xff947b, 0xd57c6a),
        2 => (0xffda82, 0xd7b96e),
        _ => (0x9ce4ce, 0x80c4b3),
    };
    let mut lcd = Batch::default();
    lcd.block([0.; 3], [75., 37., 1.4], light);
    let mut mark = |x, y, w, h, color| {
        lcd.add(
            Rectangle::new(w, h).into(),
            vec3(x, y, 0.85),
            Vec3::ONE,
            Quat::IDENTITY,
            color,
        );
    };
    if reading.tenths_dbm < 0 {
        mark(-32.8, 0., 6., 2.3, INK);
    }
    for (x, digit) in [
        (-23., digits / 100),
        (if decimal { -9.5 } else { -8.25 }, digits / 10 % 10),
        (6.5, digits % 10),
    ] {
        let mask = DIGITS[digit as usize];
        // Clockwise from the top, then the middle crossbar.
        for (bit, (dx, y)) in [
            (0., 12.),
            (4.5, 6.),
            (4.5, -6.),
            (0., -12.),
            (-4.5, -6.),
            (-4.5, 6.),
            (0., 0.),
        ]
        .into_iter()
        .enumerate()
        {
            let (w, h) = if dx == 0. { (7.6, 2.3) } else { (2.1, 10.) };
            mark(
                x + dx,
                y,
                w,
                h,
                if mask & (1 << bit) != 0 { INK } else { dim },
            );
        }
    }
    if decimal {
        mark(-1.5, -11.8, 2.8, 2.8, INK);
    }

    // dBm. Keep the case legible beside the digits even at portrait size.
    mark(19., 8., 1.5, 10., INK);
    mark(14.8, 6.3, 1.5, 6.6, INK);
    for y in [9., 3.7] {
        mark(17., y, 4.5, 1.4, INK);
    }
    mark(22., 8., 1.5, 10., INK);
    for y in [12.3, 8., 3.7] {
        mark(24., y, 4.5, 1.4, INK);
    }
    for y in [10.2, 5.8] {
        mark(26.3, y, 1.5, 3.4, INK);
    }
    for x in [29.2, 32.2, 35.2] {
        mark(x, 6.1, 1.4, 6.2, INK);
    }
    mark(32.2, 9., 6.6, 1.4, INK);

    for i in 0..4 {
        let h = 3. * (i + 1) as f32;
        mark(
            16.5 + 5.5 * i as f32,
            -13. + h / 2.,
            3.6,
            h,
            if i < reading.bars { INK } else { dim },
        );
    }
    lcd.0.unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::{
        components::{BelongsToSite, Charger},
        resources::{
            EnvironmentState, GameClock, SiteArchetype, SiteGrid, SiteId, SiteState, TileContent,
        },
        systems::rf_environment_system,
    };

    #[test]
    fn wrist_displays_power_and_quality_independently_on_an_offset_site() {
        let mut site = SiteState::new(
            SiteId(3),
            SiteArchetype::ParkingLot,
            String::new(),
            500.,
            1.,
            1,
            (16, 12),
        );
        site.grid = SiteGrid::new(16, 12);
        site.grid.entry_pos = (0, 6);
        let scene = Scene {
            active: true,
            site: Some(site.id),
            center: site.world_offset() + SiteGrid::footprint_center(0, 0, 16, 12),
        };
        let point = |x| {
            let mut p = scene.map(site.world_offset() + SiteGrid::grid_to_world(x, 6));
            p.y = 1.3;
            GlobalTransform::from_translation(p)
        };
        let bay = point(12);
        let gate = point(0);
        let owner = BelongsToSite::new(site.id);
        let mut sites = MultiSiteManager::default();
        sites.viewed_site_id = Some(site.id);
        sites.owned_sites.insert(site.id, site);
        let mut meshes = Assets::<Mesh>::default();
        let mesh = Mesh3d(meshes.add(display(preview())));
        let mut app = App::new();
        app.insert_resource(scene)
            .insert_resource(sites)
            .insert_resource(meshes)
            .init_resource::<Time<Real>>()
            .init_resource::<EnvironmentState>()
            .init_resource::<GameClock>()
            .add_systems(Update, rf_environment_system)
            .add_systems(PostUpdate, refresh);
        let unit = app
            .world_mut()
            .spawn((
                Charger {
                    grid_position: Some((12, 6)),
                    is_charging: true,
                    rated_power_kw: 150.,
                    ..default()
                },
                owner,
            ))
            .id();
        let wrist = app
            .world_mut()
            .spawn((Meter, mesh.clone(), RenderLayers::default(), bay))
            .id();
        app.world_mut()
            .spawn((Meter, mesh.clone(), RenderLayers::layer(10)));
        let expect = |app: &App, tenths_dbm, bars| {
            let assets = app.world().resource::<Assets<Mesh>>();
            assert_eq!(
                assets
                    .get(&mesh.0)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_COLOR),
                display(Readout { tenths_dbm, bars }).attribute(Mesh::ATTRIBUTE_COLOR)
            );
        };
        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_millis(400));
            app.update();
        };
        app.update();
        expect(&app, -617, 3);
        // A busy converter disturbs the charging lead, not the radio band.
        app.world_mut()
            .get_mut::<Charger>(unit)
            .unwrap()
            .current_power_kw = 150.;
        tick(&mut app);
        expect(&app, -617, 3);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .get_site_mut(SiteId(3))
            .unwrap()
            .grid
            .set_tile_content(11, 6, TileContent::BoosterPad);
        app.update();
        expect(&app, -617, 3); // hold between samples
        tick(&mut app);
        expect(&app, -388, 4);
        app.world_mut().entity_mut(wrist).insert(gate);
        tick(&mut app);
        expect(&app, -394, 4);
    }
}
