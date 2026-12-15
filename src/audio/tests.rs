use super::*;
use crate::{
    components::{BelongsToSite, FaultType},
    events::{ChargerFaultEvent, ChargingCompleteEvent, EventsPlugin, RepairCompleteEvent},
    resources::{MultiSiteManager, SiteId},
};
use std::time::Duration;

#[test]
fn score_starts_on_the_selected_track_and_holds_through_pause() {
    let mut world = World::new();
    world.insert_resource(State::new(AppState::Playing));
    world.init_resource::<SoundEnabled>();
    world.init_resource::<BuildState>();
    world.init_resource::<GameClock>();
    world.init_resource::<Time<Real>>();
    world
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_secs(1));
    let system = world.register_system(score);
    assert_eq!(world.run_system(system).unwrap(), None);
    world.resource_mut::<BuildState>().start_day();
    world.resource_mut::<GameClock>().set_speed(GameSpeed::Fast);
    assert_eq!(world.run_system(system).unwrap(), Some([0., 1.]));
    world
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::Normal);
    world
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_millis(225));
    let [a, b] = world.run_system(system).unwrap().unwrap();
    assert!((a - b).abs() < 1e-5 && (a * a + b * b - 1.).abs() < 1e-5);
    world.resource_mut::<GameClock>().pause();
    assert_eq!(world.run_system(system).unwrap(), Some([0.; 2]));
    world.resource_mut::<GameClock>().resume();
    assert_eq!(world.run_system(system).unwrap(), Some([1., 0.]));
    world
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::Service);
    world
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_secs(1));
    let [quiet, fast] = world.run_system(system).unwrap().unwrap();
    assert!((0.3..0.4).contains(&quiet) && fast == 0.);
    world.resource_mut::<SoundEnabled>().toggle();
    assert_eq!(world.run_system(system).unwrap(), Some([0.; 2]));
    world.insert_resource(State::new(AppState::DayEnd));
    assert_eq!(world.run_system(system).unwrap(), None);
}

#[test]
fn busy_stations_coalesce_payments_and_prioritize_alerts_without_replaying_muted_events() {
    use SfxKind::*;
    let mut app = App::new();
    app.add_plugins((EventsPlugin, AudioPlugin))
        .init_resource::<Time<Real>>()
        .init_resource::<GameClock>()
        .init_resource::<MultiSiteManager>()
        .insert_resource(State::new(AppState::Playing));
    let world = app.world_mut();
    let system = world.register_system(effects::select);
    let station = SiteId(1);
    let charger = world.spawn(BelongsToSite::new(station)).id();
    let payment = ChargingCompleteEvent {
        driver_entity: Entity::PLACEHOLDER,
        charger_entity: charger,
        energy_delivered: 12.,
        revenue: 4.,
    };
    let mut fault = ChargerFaultEvent {
        charger_entity: charger,
        charger_id: "A".into(),
        fault_type: FaultType::CableDamage,
        auto_remediated: true,
    };
    world.write_message(payment.clone()); // Off screen
    world.write_message(fault.clone());
    assert_eq!(world.run_system(system).unwrap(), None);
    world.resource_mut::<MultiSiteManager>().viewed_site_id = Some(station);
    for _ in 0..8 {
        world.write_message(payment.clone());
    }
    assert_eq!(world.run_system(system).unwrap(), Some(Payment));
    world.write_message(payment.clone());
    assert_eq!(world.run_system(system).unwrap(), None);
    fault.auto_remediated = false;
    world.write_message(fault.clone());
    assert_eq!(world.run_system(system).unwrap(), Some(Fault));
    world.write_message(PlaySfx(AlarmTheft));
    world.write_message(payment);
    assert_eq!(world.run_system(system).unwrap(), Some(AlarmTheft));
    world.resource_mut::<SoundEnabled>().toggle();
    world.write_message(fault);
    world.write_message(PlaySfx(AlarmTheft));
    assert_eq!(world.run_system(system).unwrap(), None);
    world.resource_mut::<SoundEnabled>().toggle();
    assert_eq!(world.run_system(system).unwrap(), None);
    world.resource_mut::<GameClock>().pause();
    world.write_message(PlaySfx(Place));
    assert_eq!(world.run_system(system).unwrap(), Some(Place));
    world.resource_mut::<GameClock>().resume();
    world.write_message(RepairCompleteEvent {
        charger_entity: charger,
        charger_id: "A".into(),
        repair_cost: 15.,
    });
    assert_eq!(world.run_system(system).unwrap(), Some(Repair));
}

#[test]
fn station_cues_have_headroom_and_clean_edges() {
    use SfxKind::*;
    for cue in [Place, Payment, Repair, Fault, AlarmTheft] {
        let clip = effects::samples(cue);
        let peak = clip.iter().fold(0_f32, |p, v| p.max(v.abs()));
        assert!((0.1..0.4).contains(&peak), "{cue:?} {peak}");
        assert_eq!(clip[0], 0.);
        assert_eq!(clip.last(), Some(&0.));
        assert!(clip.iter().all(|x| x.is_finite()));
        assert!((clip.iter().sum::<f32>() / clip.len() as f32).abs() < 0.001);
        let audio = AudioSource {
            bytes: pcm::wav(&clip).into(),
        };
        assert_eq!(audio.decoder().count(), clip.len());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn both_arrangements_decode_as_stereo_vorbis() {
    use bevy::audio::Source;
    for (path, duration) in TRACKS.into_iter().zip([40, 48]) {
        let bytes = std::fs::read(format!("assets/{path}")).unwrap();
        let audio = AudioSource {
            bytes: bytes.into(),
        };
        let decoder = audio.decoder();
        assert_eq!(decoder.channels(), 2);
        let frames = duration * decoder.sample_rate() as usize;
        assert!((decoder.count() / 2).abs_diff(frames) < 1024);
    }
}
