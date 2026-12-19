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
    origin_ms: Option<i64>,
}

impl Demo {
    /// Map the first playable frame to the prewarmed fixture. Use the
    /// Company's deadlines so a slow frame leaves work for the next one.
    fn advance_to(&mut self, elapsed_ms: i64) -> bool {
        let origin = *self
            .origin_ms
            .get_or_insert_with(|| self.network.clock().utc.timestamp_millis() - elapsed_ms);
        let due = self.network.ticks_due(origin + elapsed_ms).min(HZ);
        for _ in 0..due {
            self.network.step();
        }
        due > 0
    }
}

pub(super) fn install(app: &mut App, screenshot: bool) -> Result<(), String> {
    let sites = Layout::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(i, layout)| Config {
            start: 12 * 3600,
            utc_start: 12 * 3600,
            arrivals_until: u64::MAX,
            ..Config::accelerated(i as u32 + 1, layout)
        })
        .collect();
    let mut network = Company::new(sites)?;
    for _ in 0..24 * HZ {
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
            origin_ms: None,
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
    if let Some(batch) = session.take_batch() {
        let revision = batch.revision;
        for (id, intent) in batch.requests.into_iter().zip(batch.intents) {
            if session.control().is_none_or(|c| c.revision != revision) {
                break;
            }
            match intent {
                Intent::Command(c) if session.can_operate() => {
                    session.outcome(id, host.network.execute(&c));
                }
                Intent::Game(c) if session.can_operate() => {
                    session.outcome(id, host.network.execute_game(&c));
                }
                Intent::Control(action) => {
                    let _ =
                        session.set_control(grant(revision + 1, action == ControlRequest::Request));
                }
                _ => {}
            }
        }
    }
    if !host.advance_to(time.elapsed().as_millis() as i64) {
        return;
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

#[test]
fn demo_uses_company_deadlines_and_recovers_slow_frames_in_batches() {
    let mut host = Demo {
        network: Company::new(vec![Config {
            arrivals_until: 0,
            ..Config::new(1, Layout::Express)
        }])
        .unwrap(),
        origin_ms: None,
    };
    for _ in 0..HZ {
        host.network.step();
    }
    assert!(!host.advance_to(5000));
    assert!(!host.advance_to(5033));
    assert!(host.advance_to(5034));
    assert_eq!(host.network.tick(), HZ + 1);
    assert!(host.advance_to(7500));
    assert_eq!(host.network.tick(), 2 * HZ + 1);
    assert!(host.advance_to(7500));
    assert!(host.advance_to(7500));
    assert!(!host.advance_to(7500));
    assert_eq!(host.network.clock().elapsed_ms, 3500);
}
