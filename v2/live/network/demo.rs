//! In-process smoke test using the actual Network. Only the native
//! --network-demo launch supplies its own host.
use bevy::prelude::*;
use kilowatt_tycoon::{
    network::{Company, Control, ControlRequest, Intent, Session},
    states::AppState,
};
use kwt_server::{Config, HZ, Layout};

struct Demo {
    network: Company,
    seconds: f32,
}

pub(super) fn install(app: &mut App, screenshot: bool) -> Result<(), String> {
    let sites = Layout::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(i, layout)| Config {
            start: 12 * 3600,
            arrivals_until: u64::MAX,
            ..Config::new(i as u32 + 1, layout)
        })
        .collect();
    let mut network = Company::new(sites)?;
    for _ in 0..720 {
        network.step();
    }
    let mut session = app.world_mut().resource_mut::<Session>();
    session.resync(
        serde_json::from_value(network.snapshot_for(|_| true)).map_err(|e| e.to_string())?,
    )?;
    session.set_control(grant(1, true))?;
    if screenshot {
        app.add_systems(Last, capture.run_if(in_state(AppState::Playing)));
    } else {
        app.insert_non_send_resource(Demo {
            network,
            seconds: 0.,
        });
        app.add_systems(PreUpdate, drive.run_if(in_state(AppState::Playing)));
    }
    Ok(())
}

fn grant(revision: u32, yours: bool) -> Control {
    Control {
        revision,
        owner: yours.then(|| "Local demo".to_owned()),
        yours,
        requested_by: None,
        waiting: false,
    }
}

fn drive(mut host: NonSendMut<Demo>, mut session: ResMut<Session>, time: Res<Time<Real>>) {
    if let Some((revision, pending)) = session.take_intents() {
        for intent in pending {
            if session.control().is_none_or(|c| c.revision != revision) {
                break;
            }
            match intent {
                Intent::Command(c) if session.can_operate() => {
                    if let Some(e) = host.network.execute(&c).reason {
                        warn!("Network command: {e}");
                    }
                }
                Intent::Game(c) if session.can_operate() => {
                    if let Some(e) = host.network.execute_game(&c).reason {
                        warn!("Company command rejected: {e}");
                    }
                }
                Intent::Control(action) => {
                    let _ =
                        session.set_control(grant(revision + 1, action == ControlRequest::Request));
                }
                _ => {}
            }
        }
    }
    let step = 1. / HZ as f32;
    host.seconds += time.delta_secs().min(0.25);
    if host.seconds < step {
        return;
    }
    while host.seconds >= step {
        host.network.step();
        host.seconds -= step;
    }
    let Some(last) = session.latest() else { return };
    let next = host
        .network
        .snapshot_since(last.event_cursor, |_| true)
        .map_err(|e| e.to_string())
        .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
    if let Err(e) = next.and_then(|frame| session.push(frame)) {
        error!("Demo snapshot: {e}");
        session.disconnect();
    }
}

fn capture(
    mut commands: Commands,
    mut ready: Local<u32>,
    poses: Res<super::super::traffic::Poses>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    if poses.body.is_empty() {
        return;
    }
    *ready += 1;
    if *ready == 25 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(crate::live::verify::save_still("", "network-view.png"))
            .observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
    }
}
