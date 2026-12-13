//! Native v2 slice. Run with cargo v2 from the repository root.
use bevy::{
    asset::AssetMetaCheck,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    window::WindowResolution,
};
use kwtycoon_sim::{Simulation, StationView, Status};
use std::{fs, path::PathBuf};

mod charger;
mod environment;
mod hud;
mod lot;
mod playtest;
mod plaza;
mod scenery;
mod surfaces;
mod traffic;
mod vehicle;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum Tool {
    Build,
    Power,
    Operations,
    Pricing,
    Reports,
    Site,
}

#[derive(Resource)]
struct Game {
    sim: Simulation,
    view: StationView,
    selected: Option<usize>,
    tool: Option<Tool>,
    speed: u32,
    message: String,
    anchor: Vec2,
    save: Option<PathBuf>,
}

impl Game {
    fn new(sim: Simulation, save: Option<PathBuf>) -> Self {
        let view = sim.station();
        let selected = view
            .bays
            .iter()
            .find(|b| b.status == Status::Fault)
            .map(|b| b.id);
        Self {
            sim,
            view,
            selected,
            tool: None,
            speed: 1,
            message: String::new(),
            anchor: Vec2::ZERO,
            save,
        }
    }

    fn select(&mut self, id: Option<usize>) {
        self.selected = id;
        self.tool = None;
        self.message.clear();
    }

    fn act(&mut self, kind: &str, id: usize, value: f64) {
        self.message = self.sim.action(kind, id as f64, value);
        if self.message.is_empty() {
            self.view = self.sim.station();
            self.persist();
        }
    }

    fn restart(&mut self) {
        *self = Self::new(Simulation::new(), self.save.take());
        self.persist();
    }

    fn persist(&mut self) {
        if let Some(path) = &self.save {
            let tmp = path.with_extension("tmp");
            if let Err(err) = fs::write(&tmp, self.sim.save()).and_then(|_| fs::rename(tmp, path)) {
                warn!("Station save failed: {err}");
                self.message = "Could not save progress".into();
            }
        }
    }
}

#[derive(Resource)]
struct Capture {
    path: PathBuf,
    frames: usize,
    moving: bool,
    orbit: bool,
    total: usize,
    completed: usize,
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let option = |flag: &str| args.windows(2).find(|a| a[0] == flag).map(|a| &a[1]);
    let capture = option("--capture");
    let save = if capture.is_some() || args.iter().any(|a| a == "--sandbox") {
        None
    } else {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/saves");
        fs::create_dir_all(&dir).expect("create v2 save directory");
        Some(dir.join("station.json"))
    };
    let mut sim = save
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| Simulation::from_save(&s))
        .unwrap_or_default();
    if capture.is_some()
        && let Some(seconds) = option("--at")
    {
        sim.tick(seconds.parse::<f64>().expect("seconds after opening"));
    }
    let mut app = App::new();
    app.register_asset_source(
        "kw",
        bevy::asset::io::AssetSourceBuilder::platform_default(env!("CARGO_MANIFEST_DIR"), None),
    );
    let resolution = if capture.is_some() {
        WindowResolution::new(1672, 941).with_scale_factor_override(1.)
    } else {
        WindowResolution::new(1440, 810)
    };
    let mut game = Game::new(sim, save);
    if args.iter().any(|a| a == "--paused") {
        game.speed = 0;
    }
    if args.iter().any(|a| a == "--overview") {
        game.select(None);
    }
    // Opening and restored sessions start at their sockets on the first tick.
    let initial = std::array::from_fn(|i| game.view.bays[i].vehicle);
    app.insert_resource(traffic::Parked(initial))
        .insert_resource(game)
        .insert_resource(ClearColor(Color::srgb_u8(22, 19, 18)))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Kilowatt Tycoon 2  |  Quick Charge Express".into(),
                        resolution,
                        visible: capture.is_none(),
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: env!("CARGO_MANIFEST_DIR").into(),
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                }),
        );
    plaza::install(&mut app);
    hud::install(&mut app);
    if let Some(path) = capture {
        if args.iter().any(|a| a == "--playtest") {
            app.add_systems(PreUpdate, playtest::drive.before(bevy::input::InputSystems));
        }
        let total =
            option("--frames").map_or(1, |n| n.parse::<usize>().expect("frame count").max(1));
        if total > 1 {
            app.add_systems(PreUpdate, advance_recording);
        }
        app.insert_resource(Capture {
            moving: total > 1,
            orbit: args.iter().any(|a| a == "--orbit"),
            total,
            completed: 0,
            path: path.into(),
            frames: 0,
        })
        .add_systems(Last, capture_frame);
    } else {
        app.add_systems(PreUpdate, tick.after(bevy::input::InputSystems))
            .add_systems(Last, save_progress);
    }
    app.run();
}

fn tick(
    time: Res<Time>,
    mut game: ResMut<Game>,
    keyboard: Res<ButtonInput<KeyCode>>,
    parked: Res<traffic::Parked>,
    library: Res<vehicle::Library>,
    assets: Res<AssetServer>,
) {
    if keyboard.just_pressed(KeyCode::Space) {
        game.speed = if game.speed > 0 { 0 } else { 1 };
    }
    if keyboard.just_pressed(KeyCode::Digit1) {
        game.speed = 1;
    }
    if keyboard.just_pressed(KeyCode::Digit2) {
        game.speed = 4;
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        game.select(None);
    }
    let speed = game.speed;
    if speed == 0 || !library.ready(&assets) {
        return;
    }
    game.sim.set_parked(parked.0);
    game.sim.tick(time.delta_secs_f64() * speed as f64);
    let next = game.sim.station();
    if next.day != game.view.day {
        game.message = format!("Day {} has begun", next.day);
    } else if game.view.sessions < 40 && next.sessions >= 40 {
        game.message = "Quick turnover complete   +$2,500".to_string();
    }
    game.view = next;
}

fn save_progress(
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut game: ResMut<Game>,
    exits: MessageReader<AppExit>,
) {
    *elapsed += time.delta_secs();
    if *elapsed >= 5. || !exits.is_empty() {
        game.persist();
        *elapsed = 0.;
    }
}

fn capture_frame(
    mut commands: Commands,
    mut shot: ResMut<Capture>,
    images: Res<plaza::Art>,
    library: Res<vehicle::Library>,
    assets: Res<AssetServer>,
) {
    if !images.ready(&assets) || !library.ready(&assets) {
        return;
    }
    shot.frames += 1;
    let Some(index) = shot.frames.checked_sub(WARM_UP) else {
        return;
    };
    if index >= shot.total {
        return;
    }
    let path = if shot.moving {
        shot.path.join(format!("{index:05}.png"))
    } else {
        shot.path.clone()
    };
    if index == 0
        && let Some(parent) = path.parent()
    {
        fs::create_dir_all(parent).expect("capture directory");
    }
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(
            |_: On<ScreenshotCaptured>,
             mut shot: ResMut<Capture>,
             mut done: MessageWriter<AppExit>| {
                shot.completed += 1;
                if shot.completed == shot.total {
                    done.write(AppExit::Success);
                }
            },
        );
}

const WARM_UP: usize = 62;
fn advance_recording(mut game: ResMut<Game>, shot: Res<Capture>, parked: Res<traffic::Parked>) {
    if shot.frames < WARM_UP {
        return;
    }
    let speed = game.speed;
    game.sim.set_parked(parked.0);
    game.sim.tick(speed as f64 / 30.);
    game.view = game.sim.station();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_in_native_game_reach_station_and_survive_reload() {
        let mut game = Game::new(Simulation::new(), None);
        assert_eq!(game.selected, Some(4));
        game.act("reboot", 4, 0.);
        assert_eq!(game.view.bays[3].status, Status::Rebooting);
        game.sim.tick(3.);
        game.act("build", 1, 1.);
        assert_eq!(game.view.bays[3].status, Status::Charging);
        assert_eq!(game.view.bays[0].model, 1);
        assert_eq!(
            game.view,
            Simulation::from_save(&game.sim.save()).unwrap().station()
        );
        game.restart();
        assert_eq!(game.view.load, 386.);
    }
}
