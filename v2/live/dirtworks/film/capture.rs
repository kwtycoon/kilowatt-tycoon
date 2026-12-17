//! Fixed-step native readback. Without a pipe, capture the edit points
//! and contact frames for quick iteration on the staging.
use super::*;
use crate::live::{record::Recording,verify::save_still};
use bevy::{time::TimeUpdateStrategy,render::view::screenshot::{Screenshot,ScreenshotCaptured}};
use std::time::Duration;

const WARM:usize=24;
const FRAMES:usize=900;
const HOLD:usize=5;
const KEYS:&[(f32,&str)]=&[
    (0.25,"intro"),(3.36,"quiet"),(5.1,"reverse"),(6.34,"reverse-wide"),(6.45,"tyre"),(6.781,"before-hit"),(7.02,"approach"),(7.224,"break"),(7.61,"crunch"),(7.95,"crease"),
    (8.36,"roll"),(8.788,"frozen"),(10.05,"operator"),(11.08,"cut"),(12.61,"walk"),(14.08,"hook"),
    (15.216,"slide"),(15.577,"type"),(16.22,"monitor"),(16.71,"stairs"),(18.01,"maintenance"),(19.24,"pass"),(20.53,"grow"),
    (21.95,"wave"),(22.149,"impact"),(22.59,"desk"),(23.08,"roof"),(23.65,"papers"),(23.89,"headset"),(24.45,"coffee"),
    (25.11,"shoulder"),(25.335,"lift"),(25.57,"touch"),(25.82,"brush"),(26.12,"lower"),(26.72,"punchline"),(26.97,"hand"),
    (27.51,"socket"),(27.846,"seat"),(28.071,"click"),(28.37,"latch"),(28.58,"chair"),(29.132,"turn"),(29.85,"end")
];

#[derive(Resource,Default)]
pub(super) struct Capture {
    target:Handle<Image>,
    film:bool,
    stills:usize,
    ticks:usize,
    samples:usize
}

impl Capture {
    pub(super) fn seconds(&self,n:usize)->f32 {
        let f=n.saturating_sub(WARM);
        if self.film {
            // Scene time within a 180 degree shutter. Integrating a set
            // of real subframes lets wheels, cables and dust blur naturally.
            let i=f.min(FRAMES*self.samples-1);
            let fraction=((i%self.samples) as f32+0.5)/self.samples as f32;
            ((i/self.samples) as f32+0.5*fraction)/30.
        }
        else {KEYS[(f/HOLD).min(KEYS.len()-1)].0}
    }
}

pub(super) fn install(app:&mut App) {
    let uhd=std::env::var("KW_FILM_UHD").is_ok_and(|v|v=="1");
    let size=if uhd {UVec2::new(3840,2160)}else{UVec2::new(1920,1080)};
    let samples=std::env::var("KW_FILM_SAMPLES").ok().and_then(|s|s.parse::<usize>().ok()).unwrap_or(1);
    assert!((1..=8).contains(&samples));
    // The device scale of the desktop may change after Winit creates
    // a hidden window. Render all takes directly into a physical image.
    let film=std::env::var_os("KW_TOUR_FRAMES").is_some();
    let size=if uhd||film {size}else{UVec2::new(1600,900)};
    let target=app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(
        size.x,size.y,bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb));
    Recording::install_at(app,"KW_TOUR_FRAMES",size,Some(target.clone()));
    app.insert_resource(Capture{target,film,samples,..default()})
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1./(30.*samples as f64))))
        .add_systems(PostUpdate,record.after(super::view).before(bevy::camera::CameraUpdateSystems));
}

fn record(
    mut lens:Single<&mut Camera,With<Orbit>>,
    mut commands:Commands,take:Res<Take>,mut capture:ResMut<Capture>,
    mut movie:ResMut<Recording>,mut exit:MessageWriter<AppExit>,game:Res<GameState>,build:Res<BuildState>
) {
    if capture.ticks==0 {lens.target=capture.target.clone().into();}
    capture.ticks+=1;
    assert!(capture.ticks<1000+FRAMES*capture.samples,"Could not capture Dirtworks");
    if !take.running() || take.frame<=WARM {return;}
    let f=take.frame-WARM-1;
    assert!(!build.is_open && game.sessions_completed==0,"the rehearsal opened the site");
    if capture.film {
        if f<FRAMES*capture.samples {
            movie.frame(&mut commands);
            if f.is_multiple_of(30*capture.samples) {println!("Dirtworks take {}/{FRAMES}",f/capture.samples);}
            return;
        }
        if !movie.complete() {return;}
        assert_eq!(movie.frames(),FRAMES*capture.samples);
    } else if let Some(&(_,name))=KEYS.get(f/HOLD) {
        if f%HOLD==HOLD-1 {
            commands.spawn(Screenshot::image(capture.target.clone()))
                .observe(save_still("incident",format!("{name}.png")))
                .observe(|_:On<ScreenshotCaptured>,mut c:ResMut<Capture>| c.stills+=1);
        }
        return;
    } else if capture.stills<KEYS.len() {return;}
    let contact=take.handoff().expect("ending has a handoff");
    assert!(contact.stationed(),"Ant did not finish the connection");
    game.ledger.verify_cash(game.cash).unwrap();
    println!("Verified Dirtworks rehearsal, {} story frames, {} movie frames. Charging plug seated, company unchanged.",capture.stills,movie.frames()/capture.samples);
    exit.write(AppExit::Success);
}
