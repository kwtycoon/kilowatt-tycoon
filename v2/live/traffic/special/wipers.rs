//! Tandem sweep. Both arms share a motor phase and one static mesh. Its
//! local XY plane is the glass, with negative Z pointing out of the cab.
use super::{super::VehicleSource, *};
use kilowatt_tycoon::{
    components::{MovementPhase, VehicleMovement},
    resources::{EnvironmentState, GameClock, MultiSiteManager, WeatherType},
    systems::power::{EmergencyFiretruck, FiretruckPhase},
};

/// Central, flat span of the windscreen. The body loft and wipe plane use
/// the exact same (height, longitudinal position) sections in cab space.
pub(super) struct Screen {
    pub lower: Vec2,
    pub upper: Vec2,
    y: f32,
    pivots: [f32; 2],
    reach: f32,
}

impl Screen {
    pub(super) fn new(kind: VehicleType) -> Self {
        let (lower, upper, y, pivots, reach) = match kind {
            CamperVan => (
                vec2(1.24, -1.21),
                vec2(2.107, -0.621),
                1.206,
                [-0.613, 0.048],
                0.63,
            ),
            Pickup => (
                vec2(1.185, -1.031),
                vec2(1.489, -0.662),
                1.149,
                [-0.515, 0.041],
                0.491,
            ),
            Bus => (
                vec2(1.405, -1.833),
                vec2(2.592, -1.715),
                1.331,
                [-0.708, 0.047],
                0.756,
            ),
            Semi => (
                vec2(1.588, -1.833),
                vec2(2.552, -1.557),
                1.518,
                [-0.708, 0.047],
                0.756,
            ),
            Firetruck => (
                vec2(1.588, -1.833),
                vec2(2.330, -1.715),
                1.506,
                [-0.700, 0.047],
                0.668,
            ),
            _ => unreachable!(),
        };
        Self {
            lower,
            upper,
            y,
            pivots,
            reach,
        }
    }

    pub(super) fn front(&self, height: f32) -> f32 {
        let d = self.upper - self.lower;
        self.lower.y + (height - self.lower.x) * d.y / d.x
    }

    fn mount(&self, side: f32) -> Transform {
        let d = self.upper - self.lower;
        Transform::from_xyz(
            self.pivots[usize::from(side > 0.)],
            self.y,
            self.front(self.y),
        )
        .with_rotation(Quat::from_rotation_x(d.y.atan2(d.x)))
        .with_scale(Vec3::splat(self.reach))
    }

    /// The spindle and collar never move, so batch them with the coachwork.
    pub(super) fn boss(&self, kit: &mut Kit, side: f32) {
        let mount = self.mount(side);
        let p = |z: f32| mount.transform_point(Vec3::Z * z);
        kit.tube(cab::SEAL, p(0.052), p(-0.027), 0.037 * self.reach);
        kit.tube(INK, p(-0.027), p(-0.076), 0.025 * self.reach);
    }

    pub(super) fn spawn(
        &self,
        parent: &mut ChildSpawnerCommands,
        mesh: &Handle<Mesh>,
        material: &Handle<StandardMaterial>,
    ) {
        for side in SIDES {
            let mut mount = self.mount(side);
            let motor = Wiper {
                rake: mount.rotation,
                phase: 0.,
            };
            mount.rotation = motor.rotation();
            parent.spawn((
                motor,
                mount,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                NotShadowCaster,
            ));
        }
    }
}

// Contact rubber, stiffening rail, hooked arm and pressure bridge. One
// opaque finish lets all four models instance the same casting.
const HEEL: f32 = 0.134;
const OFFSET: f32 = 0.119;

pub(super) fn blade() -> Kit {
    let mut k = Kit::default();
    let p = |x, z: f32| vec3(x, OFFSET, -z);
    k.tube(RUBBER, p(HEEL, 0.011), p(1., 0.011), 0.009);
    k.tube(INK, p(HEEL, 0.029), p(1., 0.029), 0.012);
    k.line(
        cab::SEAL,
        &[
            vec3(0., 0., -0.056),
            vec3(0.244, 0.048, -0.065),
            p(0.563, 0.068),
        ],
        0.015,
    );
    k.line(
        INK,
        &[
            p(0.32, 0.03),
            p(0.511, 0.063),
            p(0.611, 0.063),
            p(0.81, 0.03),
        ],
        0.009,
    );
    k.block((0, 0x424950), p(0.563, 0.063), vec3(0.067, 0.041, 0.041));
    k
}

#[derive(Component)]
pub(in super::super) struct Wiper {
    rake: Quat,
    phase: f32,
}

impl Wiper {
    fn rotation(&self) -> Quat {
        // A crank slows at each limit and reverses without a velocity jump.
        let stroke = 0.5 - 0.5 * (TAU * self.phase).cos();
        self.rake * Quat::from_rotation_z((3. + 81. * stroke).to_radians())
    }

    fn advance(&mut self, dt: f32, hz: f32) -> bool {
        if dt <= 0. {
            return false;
        }
        let before = self.phase;
        self.phase = if hz > 0. {
            (before + dt * hz).fract()
        } else {
            // Both halves of the stroke have the same cosine. Fold onto the
            // return stroke before parking, even if rain stops on an upstroke.
            (before.min(1. - before) - dt).max(0.)
        };
        self.phase != before
    }
}

fn frequency(weather: WeatherType, temp_f: f32) -> f32 {
    match weather {
        WeatherType::Cold | WeatherType::Rainy if temp_f <= 32. => 0.55,
        WeatherType::Rainy => 0.91,
        _ => 0.,
    }
}

#[allow(clippy::too_many_arguments)]
pub(in super::super) fn sweep_wipers(
    clock: Res<GameClock>,
    environment: Res<EnvironmentState>,
    sites: Res<MultiSiteManager>,
    mut last_time: Local<f32>,
    sources: Query<&VehicleSource>,
    vehicles: Query<&VehicleMovement>,
    engines: Query<&EmergencyFiretruck>,
    mut blades: Query<(&ChildOf, &mut Wiper, &mut Transform)>,
) {
    // Use the same elapsed time as precipitation, including photo pauses.
    let dt = clock.total_real_time - *last_time;
    *last_time = clock.total_real_time;
    if dt <= 0. || clock.is_paused() {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let hz = frequency(
        environment.weather.current_weather,
        environment.temperature_for_site(site.archetype),
    );
    for (parent, mut motor, mut transform) in &mut blades {
        if hz == 0. && motor.phase == 0. {
            continue;
        }
        let Ok(source) = sources.get(parent.parent()) else {
            continue;
        };
        let driving = vehicles.get(source.0).map_or_else(
            |_| {
                engines
                    .get(source.0)
                    .is_ok_and(|engine| engine.phase != FiretruckPhase::Spraying)
            },
            |movement| {
                !matches!(
                    movement.phase,
                    MovementPhase::Parked | MovementPhase::Exited
                )
            },
        );
        if !driving && motor.phase == 0. {
            continue;
        }
        // A little motor variation per vehicle avoids synchronized convoys.
        let speed = if driving {
            hz * (0.94 + (source.0.index_u32() % 13) as f32 * 0.01)
        } else {
            0.
        };
        if motor.advance(dt, speed) {
            transform.rotation = motor.rotation();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_strip_follows_each_screen_between_pillars_and_below_visor() {
        let blade = blade();
        // Half-width of the central flat glass and clearance for roof trim.
        for (kind, half_width, visor) in [
            (Pickup, 0.601, 0.),
            (Bus, 0.817, 0.12),
            (Semi, 0.817, 0.12),
            (Firetruck, 0.817, 0.12),
        ] {
            let screen = Screen::new(kind);
            for side in SIDES {
                let mut pose = screen.mount(side);
                let normal = pose.rotation * Vec3::NEG_Z;
                let mut motor = Wiper {
                    rake: pose.rotation,
                    phase: 0.,
                };
                let mut travel = 0.;
                for sample in 0..=120 {
                    motor.phase = sample as f32 / 120.;
                    pose.rotation = motor.rotation();
                    let mut contact = [false; 2];
                    for vertex in blade.vertices() {
                        let p = pose.transform_point(vertex);
                        assert!(
                            p.x.abs() < half_width && p.y < screen.upper.x - visor,
                            "{kind:?} crossed trim at {p:?}"
                        );
                        let glass = vec3(p.x, p.y, screen.front(p.y));
                        let gap = (p - glass).dot(normal);
                        assert!(gap > 0., "{kind:?} clipped glass at {p:?}");
                        // Inspect the actual nearest vertices of the rubber
                        // tube. The straight edge between them is coplanar.
                        if (vertex.z + 0.002).abs() < 1e-5 {
                            assert!(p.y >= screen.lower.x, "{kind:?} below glass at {p:?}");
                            assert!((gap - 0.002 * screen.reach).abs() < 1e-5);
                            contact[usize::from(vertex.x > 0.5)] = true;
                        }
                    }
                    assert_eq!(contact, [true, true]);
                    let tip = pose.transform_point(vec3(1., OFFSET, -0.002));
                    if sample == 0 {
                        travel = tip.y;
                    } else if sample == 60 {
                        assert!(tip.y - travel > 0.23);
                    }
                }
            }
        }
    }

    #[test]
    fn dry_weather_parks_from_either_half_stroke_and_pause_freezes_motion() {
        let rain = frequency(WeatherType::Rainy, 70.);
        let snow = frequency(WeatherType::Cold, 23.);
        let dry = frequency(WeatherType::Sunny, 80.);
        assert!(rain > snow && snow > 0.);
        assert_eq!(snow, frequency(WeatherType::Rainy, 32.));
        assert_eq!(dry, 0.);
        assert_eq!(frequency(WeatherType::Cold, 34.), dry);

        for start in [0.18, 0.5, 0.76] {
            let mut motor = Wiper {
                rake: Quat::IDENTITY,
                phase: 0.,
            };
            assert!(motor.advance(start / rain, rain));
            let mut height = (motor.rotation() * Vec3::X).y;
            assert!(!motor.advance(0., dry));
            assert!(!motor.advance(0., rain));
            for _ in 0..32 {
                motor.advance(1. / 60., dry);
                let next = (motor.rotation() * Vec3::X).y;
                assert!((0.0..0.08).contains(&(height - next)));
                height = next;
            }
            assert_eq!(motor.phase, 0.);
            assert!(!motor.advance(1., dry));
        }
    }

    #[test]
    fn tandem_arms_stop_at_a_bay_even_if_the_rain_continues() {
        use kilowatt_tycoon::resources::{SiteArchetype, SiteId, SiteState};

        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<MultiSiteManager>()
            .init_resource::<EnvironmentState>()
            .add_systems(Update, sweep_wipers);
        let world = app.world_mut();
        let site = SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "Rain".into(),
            1000.,
            1.,
            1,
            (16, 13),
        );
        let mut sites = world.resource_mut::<MultiSiteManager>();
        sites.viewed_site_id = Some(site.id);
        sites.owned_sites.insert(site.id, site);
        world
            .resource_mut::<EnvironmentState>()
            .weather
            .current_weather = WeatherType::Rainy;
        let truck = world.spawn(VehicleMovement::default()).id();
        let root = world
            .commands()
            .spawn(VehicleSource(truck))
            .with_children(|p| Screen::new(Semi).spawn(p, &default(), &default()))
            .id();
        world.flush();
        let tick = |app: &mut App| {
            app.world_mut().resource_mut::<GameClock>().total_real_time += 0.25;
            app.update();
            let world = app.world();
            let pair = world.get::<Children>(root).unwrap();
            let phase = |e| world.get::<Wiper>(e).unwrap().phase;
            assert_eq!(phase(pair[0]), phase(pair[1]));
            phase(pair[0])
        };
        let moving = tick(&mut app);
        assert!(moving > 0.);
        app.world_mut().resource_mut::<GameClock>().pause();
        assert_eq!(tick(&mut app), moving);
        app.world_mut().resource_mut::<GameClock>().resume();
        app.world_mut()
            .get_mut::<VehicleMovement>(truck)
            .unwrap()
            .phase = MovementPhase::Parked;
        tick(&mut app);
        assert_eq!(tick(&mut app), 0.);
        assert_eq!(tick(&mut app), 0.);
    }
}
