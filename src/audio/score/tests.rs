use super::*;
use crate::resources::SiteId;
use SiteArchetype::*;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;

#[test]
fn only_the_viewed_station_drives_the_score() {
    use crate::resources::SiteState;
    let mut world = World::new();
    world.insert_resource(State::new(AppState::Loading));
    world.init_resource::<SoundEnabled>();
    world.init_resource::<MusicVolume>();
    world.init_resource::<BuildState>();
    world.init_resource::<GameClock>();
    world.init_resource::<MultiSiteManager>();
    let system = world.register_system(select);
    let read = |w: &mut World| w.run_system(system).unwrap().unwrap();
    assert_eq!(read(&mut world), Program::loading(0.));
    world.resource_mut::<SoundEnabled>().toggle();
    assert_eq!(read(&mut world), Program::loading(1.));
    world.insert_resource(State::new(AppState::Playing));
    assert_eq!(read(&mut world).path, MENU);
    for (index, site) in SiteArchetype::all_variants().iter().copied().enumerate() {
        let id = SiteId(index as u32 + 1);
        let mut sites = world.resource_mut::<MultiSiteManager>();
        sites.owned_sites.insert(
            id,
            SiteState::new(id, site, "Test".into(), 100., 1., 1, (1, 1)),
        );
        sites.viewed_site_id = Some(id);
        for (i, speed) in [GameSpeed::Normal, GameSpeed::Fast].into_iter().enumerate() {
            world.resource_mut::<GameClock>().set_speed(speed);
            let program = read(&mut world);
            assert_eq!(program.path, station(site)[i]);
            assert_eq!(program.gain, 1.);
        }
    }
    world.init_resource::<SetupStep>();
    assert_eq!(read(&mut world).path, MENU);
    world.remove_resource::<SetupStep>();
    world
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::Service);
    assert_eq!(read(&mut world).path, REPAIR);
    world.resource_mut::<GameClock>().pause();
    assert_eq!(read(&mut world).gain, 0.);
    world.resource_mut::<GameClock>().resume();
    world.resource_mut::<BuildState>().start_day();
    world
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::Normal);
    world.resource_mut::<MusicVolume>().cycle();
    assert_eq!(read(&mut world).gain, 0.4);
    world.resource_mut::<MusicVolume>().cycle();
    assert_eq!(read(&mut world).gain, 0.);
    assert!(world.resource::<SoundEnabled>().0);
    world.resource_mut::<MusicVolume>().cycle();
    world.insert_resource(State::new(AppState::Paused));
    assert_eq!(read(&mut world).gain, 0.);
    world.insert_resource(State::new(AppState::DayEnd));
    assert_eq!(world.run_system(system).unwrap(), None);
}

#[test]
fn crossfades_wait_for_downloads_and_keep_only_current_station_playheads() {
    let mut mix = Mix::default();
    let program = |site, speed| Program::choose(AppState::Playing, Some(site), false, speed, 1.);
    let fast = program(Marina, GameSpeed::Fast);
    let normal = program(Marina, GameSpeed::Normal);
    let [a, b] = station(Marina);
    let update = |mix: &mut Mix, p, ready, dt| mix.step(p, ready, dt, |_, _| {});
    update(&mut mix, fast, true, 1.);
    assert_eq!(mix.levels, HashMap::from([(b, 1.)]));
    update(&mut mix, normal, false, 4.);
    assert_eq!(mix.levels[&b], 1.);
    update(&mut mix, normal, true, 0.575);
    assert_eq!(mix.levels[&a], mix.levels[&b]);
    for i in 0..37 {
        update(&mut mix, if i % 2 == 0 { fast } else { normal }, true, 0.13);
        assert!((mix.levels.values().map(|gain| gain * gain).sum::<f32>() - 1.).abs() < 1e-5);
    }
    update(&mut mix, program(Marina, GameSpeed::Service), true, 2.);
    assert_eq!(
        mix.levels,
        HashMap::from([(a, 0.), (b, 0.), (REPAIR, 0.56)])
    );
    update(&mut mix, normal, true, 2.);
    assert_eq!(mix.levels, HashMap::from([(a, 1.), (b, 0.)]));
    let mut muted = normal.unwrap();
    muted.gain = 0.;
    update(&mut mix, Some(muted), false, 0.);
    assert_eq!(mix.levels[&a], 0.);
    update(&mut mix, program(FleetDepot, GameSpeed::Normal), true, 2.);
    assert_eq!(mix.levels.len(), 1);
    update(&mut mix, None, true, 0.);
    assert!(mix.levels.is_empty());
}

#[test]
fn muted_session_and_cancelled_download_cannot_start_a_track() {
    let mut mix = Mix::default();
    mix.step(Some(Program::loading(0.)), true, 1., |_, _| panic!());
    assert!(mix.levels.is_empty());
    mix.step(Some(Program::loading(1.)), false, 1., |_, _| panic!());
    let mut releases = Vec::new();
    mix.step(None, false, 0., |path, gain| releases.push((path, gain)));
    assert_eq!(releases, [(LOADING, None)]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn every_screen_and_speed_has_its_own_stereo_vorbis_performance() {
    use bevy::audio::Source;
    let mut names = HashSet::new();
    let mut recordings = HashSet::new();
    for path in [LOADING, MENU, REPAIR].into_iter().chain(
        SiteArchetype::all_variants()
            .iter()
            .copied()
            .flat_map(station),
    ) {
        assert!(names.insert(path), "duplicate mapping {path}");
        let bytes = std::fs::read(format!("assets/{path}")).unwrap();
        assert!(recordings.insert(crc32fast::hash(&bytes)));
        let audio = AudioSource {
            bytes: bytes.into(),
        };
        let decoder = audio.decoder();
        assert_eq!(decoder.channels().get(), 2);
        assert_eq!(decoder.sample_rate().get(), 44_100);
        // A final padded block is audible every time the station loops.
        let end = audio.bytes.windows(4).rposition(|w| w == b"OggS").unwrap();
        let frames = u64::from_le_bytes(audio.bytes[end + 6..end + 14].try_into().unwrap());
        assert_eq!(decoder.count() as u64 / 2, frames, "{path}");
    }
    assert_eq!(names.len(), 3 + SiteArchetype::all_variants().len() * 2);
}
