//! Optional rehearsal of "Zero Emissions. Minor Incident." Stage vehicles
//! don't carry Driver components, alter the save, or bill the company.
//! The closing shot borrows a real purchased unit and its retractor.
use super::*;
use crate::live::{
    Orbit, Scene,
    equipment::{self, lead::Deployment},
    handling::{HandlingPose, Plan},
    host::Host,
    traffic::{
        access::Inlets,
        quarry::{self, Action},
    },
};
use kilowatt_tycoon::components::{
    BelongsToSite, Charger,
    VehicleType::{self, *},
};

mod blocking;
mod camera;
mod dialogue;
pub(in crate::live) use blocking::{CHARGE, Rig, WALK, ramp};
pub(in crate::live) use dialogue::speak;
mod set;
pub(in crate::live) use set::facilities;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
#[cfg(not(target_arch = "wasm32"))]
mod photography;

const LENGTH: f32 = 30.;

pub(in crate::live) fn enabled() -> bool {
    option("dirtworks=film") || option("verify-dirtworks-film")
}

#[derive(Resource, Default)]
pub(in crate::live) struct Take {
    pub time: f32,
    frozen: bool,
    scene: Option<Entity>,
    outlet: Option<(Entity, Plan)>,
    original: Option<Transform>,
    leave: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub frame: usize,
}

impl Take {
    pub(in crate::live) fn eyeline(&self) -> f32 {
        let (at, _) = self.mark();
        let to_camera =
            at.rotation.inverse() * (camera::lens(self.time).translation - at.translation);
        to_camera.x.atan2(to_camera.z)
    }

    pub(in crate::live) fn walk(&self) -> (f32, f32) {
        let t = self.time;
        (
            blocking::track(t),
            ramp(t, 11.23, 11.588) - ramp(t, 17.183, 17.588),
        )
    }

    pub(in crate::live) fn running(&self) -> bool {
        self.scene.is_some() && !self.leave
    }

    pub(in crate::live) fn mark(&self) -> (Transform, bool) {
        if self.time >= CHARGE
            && let Some((_, plan)) = &self.outlet
        {
            return (plan.service_stance(), false);
        }
        blocking::host(self.time)
    }

    pub(in crate::live) fn handoff(&self) -> Option<HandlingPose> {
        let (_, plan) = self.outlet.as_ref()?;
        if !self.running() || self.time < CHARGE {
            return None;
        }
        // Film the last reach, insertion and confirmation on the ordinary
        // plug path. Only the actor is replaced by the operator.
        let cursor = (plan.align - 0.478).lerp(plan.seat + 0.274, ramp(self.time, CHARGE, 28.446));
        Some(plan.sample(cursor, false))
    }

    pub(in crate::live) fn lead(&self, unit: Entity) -> Option<Deployment> {
        if self.outlet.as_ref()?.0 != unit {
            return None;
        }
        let f = self.handoff()?;
        Some(Deployment {
            plug: f.plug,
            side: f.side,
            latch: f.latch,
            actor: Some(self.mark().0.translation),
            vehicle: Some((f.body, f.bounds)),
            indicator: f.indicator(),
            engaged: f.stationed(),
            pull: f.action.effort,
            legs: None,
        })
    }
}

pub(in crate::live) fn install(app: &mut App) {
    app.init_resource::<Take>()
        .add_systems(
            PreUpdate,
            transport
                .after(bevy::input::InputSystems)
                .before(bevy::ui::UiSystems::Focus)
                .run_if(resource_exists::<Take>),
        )
        .add_systems(
            Update,
            (
                assemble,
                timeline,
                pose,
                set::move_props,
                set::animate,
                set::pat::animate,
                set::move_hands,
            )
                .chain()
                .run_if(resource_exists::<Take>)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(
            PostUpdate,
            view.after(crate::live::garage::ServiceCamera)
                .after(crate::live::sync_camera)
                .after(crate::live::lighting::update)
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate)
                .run_if(resource_exists::<Take>),
        );
    #[cfg(not(target_arch = "wasm32"))]
    photography::install(app);
    #[cfg(not(target_arch = "wasm32"))]
    if option("verify-dirtworks-film") {
        capture::install(app);
    }
}

fn transport(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut take: ResMut<Take>,
    mut commands: Commands,
    mut ui: Query<&mut Camera, With<IsDefaultUiCamera>>,
    mut actor: Query<&mut Transform, With<Host>>,
    mut optics: Query<&mut Projection, With<Orbit>>,
) {
    if !take.running() {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        take.leave = true;
        if let Ok(mut lens) = optics.single_mut()
            && let Projection::Perspective(ref mut p) = *lens
        {
            p.fov = crate::live::navigation::FOV;
        }
        if let Some(scene) = take.scene.take() {
            commands.entity(scene).try_despawn();
        }
        if let Some(before) = take.original
            && let Ok(mut host) = actor.single_mut()
        {
            *host = before;
        }
        if let Ok(mut hud) = ui.single_mut() {
            hud.is_active = true;
        }
        commands.remove_resource::<Take>();
    }
    if keys.just_pressed(KeyCode::Space) {
        take.frozen = !take.frozen;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        take.time = 0.;
        take.frozen = false;
    }
    for (key, delta) in [(KeyCode::ArrowLeft, -1.), (KeyCode::ArrowRight, 1.)] {
        if keys.just_pressed(key) {
            take.frozen = true;
            let stride = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                1.
            } else {
                1. / 30.
            };
            take.time = (take.time + stride * delta).rem_euclid(LENGTH);
        }
    }
    // Do not open the company, pick something behind the set, or issue
    // a hero order when using transport controls.
    let pressed = keys.get_pressed().copied().collect::<Vec<_>>();
    for key in pressed {
        if !matches!(key, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            keys.reset(key);
        }
    }
    keys.clear();
    mouse.reset_all();
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    mut commands: Commands,
    mut take: ResMut<Take>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    hero: Query<&Transform, With<Host>>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    stock: Res<quarry::Library>,
    parts: Res<Inlets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    if take.scene.is_some() || !scene.active || !stock.ready() {
        return;
    }
    let Ok(host) = hero.single() else {
        return;
    };
    let Some(site) = sites.active_site() else {
        return;
    };
    let pad = (20, 10);
    let Some((id, c, _)) = chargers
        .iter()
        .find(|(_, c, owner)| owner.site_id == site.id && c.grid_position == Some(pad))
    else {
        return;
    };
    let model = equipment::model_for(c);
    debug_assert_eq!(
        model,
        crate::live::charger::MCS,
        "the closing shot needs the matching truck inlet"
    );
    let base = equipment::mounting(&scene, site, pad);
    let plan = Plan::new(Rig::Plug.pose(0.).0, HaulTruck, None, model, base, Some(0));
    take.original = Some(*host);
    take.outlet = Some((id, plan));
    let stage = commands
        .spawn((
            Name::new("Dirtworks rehearsal"),
            Transform::IDENTITY,
            Visibility::Inherited,
        ))
        .with_children(|root| {
            for mark in [Rig::Pass, Rig::Scoop, Rig::Push, Rig::Loader, Rig::Plug] {
                let kind = mark.kind();
                let (at, rig) = mark.pose(0.);
                let mut machine = root.spawn((mark, at, rig, Visibility::Hidden));
                if !matches!(mark, Rig::Plug | Rig::Loader) {
                    machine.insert(crate::live::people::PlantDriver(kind));
                }
                machine.with_children(|rig| stock.spawn(rig, &parts, kind, false));
            }
            set::build(root, &mut meshes, &mut materials, &server);
        })
        .id();
    take.scene = Some(stage);
}

fn timeline(
    time: Res<Time>,
    mut take: ResMut<Take>,
    #[cfg(not(target_arch = "wasm32"))] capture: Option<Res<capture::Capture>>,
) {
    if !take.running() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(capture) = capture {
        take.time = capture.seconds(take.frame);
        take.frame += 1;
        return;
    }
    if !take.frozen {
        take.time = (take.time + time.delta_secs().min(0.12)).rem_euclid(LENGTH);
    }
}

fn pose(
    take: Res<Take>,
    mut vehicles: Query<(&Rig, &mut Action, &mut Transform, &mut Visibility)>,
) {
    for (&mark, mut rig, mut body, mut show) in &mut vehicles {
        let (at, action) = mark.pose(take.time);
        body.set_if_neq(at);
        rig.set_if_neq(action);
        show.set_if_neq(if mark.visible(take.time) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[allow(clippy::type_complexity)]
fn view(
    take: Res<Take>,
    mut lens: Single<
        (
            &mut Transform,
            &mut Camera,
            Option<&mut bevy::post_process::dof::DepthOfField>,
            &mut Projection,
        ),
        With<Orbit>,
    >,
    mut ui: Single<&mut Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
) {
    if !take.running() {
        return;
    }
    ui.is_active = false;
    lens.1.sub_camera_view = None;
    *lens.0 = camera::lens(take.time);
    if let Projection::Perspective(ref mut p) = *lens.3 {
        p.fov = crate::live::navigation::FOV + camera::widen(take.time);
    }
    let (distance, aperture) = camera::focus(take.time);
    if let Some(focus) = lens.2.as_mut() {
        focus.aperture_f_stops = aperture;
        focus.focal_distance = distance;
    }
}
