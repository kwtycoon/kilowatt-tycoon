use super::*;
use crate::{
    components::{BelongsToSite, FaultType},
    events::{ChargerFaultEvent, ChargingCompleteEvent, EventsPlugin, RepairCompleteEvent},
    resources::{GameClock, MultiSiteManager, SiteId},
};

#[test]
fn busy_stations_coalesce_payments_and_prioritize_alerts_without_replaying_muted_events() {
    use SfxKind::*;
    let mut app = App::new();
    app.add_plugins((EventsPlugin, AudioPlugin))
        .insert_resource(SoundEnabled(true))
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

#[test]
fn mute_stops_in_flight_sounds_but_music_volume_leaves_effects_alone() {
    let mut app = App::new();
    app.insert_resource(SoundEnabled(true))
        .insert_resource(MusicVolume::Off)
        .insert_resource(State::new(AppState::Playing))
        .add_systems(PostUpdate, stop_transients);
    let voice = app.world_mut().spawn(TransientSound).id();
    app.update();
    assert!(app.world().get_entity(voice).is_ok());
    app.world_mut().resource_mut::<SoundEnabled>().toggle();
    app.update();
    assert!(app.world().get_entity(voice).is_err());
}
