//! Keep physical cable incidents in the same F / N cycle as customers.
//! Use the actual jacket contact to frame the hands. A fixed side of the
//! cabinet avoids tracking a full camera revolution as a thief turns.
use super::*;
use crate::live::{equipment, host::Order};
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Clone, Copy)]
pub(super) struct Threat {
    pub charger: Entity,
    pub cutting: bool,
    pub working: bool,
    pub escaping: bool,
}

impl Subjects<'_, '_> {
    pub(super) fn threat(&self, id: Entity) -> Option<Threat> {
        if let Ok((thief, _)) = self.thieves.get(id) {
            return Some(Threat {
                charger: thief.target_charger,
                cutting: true,
                working: thief.phase == RobberPhase::Stealing,
                escaping: matches!(thief.phase, RobberPhase::Fleeing | RobberPhase::Gone),
            });
        }
        let (hacker, target) = self.hackers.get(id).ok()?;
        if hacker.attack_type == HackerAttackType::TransformerOverload {
            return None;
        }
        Some(Threat {
            charger: target?.0,
            cutting: hacker.attack_type == HackerAttackType::CableCut,
            working: hacker.phase == HackerPhase::Hacking,
            escaping: matches!(hacker.phase, HackerPhase::Fleeing | HackerPhase::Gone),
        })
    }

    pub(super) fn intervention(&self, id: Entity, line: &mut String) -> bool {
        let Some(threat) = self.threat(id).filter(|t| !t.escaping) else {
            return false;
        };
        if self.chargers.get(threat.charger).is_err() {
            return false;
        }
        let hint = if self.patrol.walking_to(threat.charger) {
            "Hero on the way"
        } else if self
            .hero
            .target()
            .is_some_and(|(_, unit)| unit == threat.charger)
        {
            "Hero guarding"
        } else {
            return true;
        };
        line.push_str("     /     ");
        line.push_str(hint);
        false
    }
}

#[derive(Component)]
struct SendHero;

const MINT: Color = Color::srgb_u8(116, 233, 176);
const INK: Color = Color::srgb_u8(10, 22, 36);

/// A real button only exists while a free interception is available.
/// Keyboard, touch and pointer all reach the same targeted guard order.
#[derive(SystemParam)]
pub(in crate::live) struct Cue<'w, 's> {
    commands: Commands<'w, 's>,
    actions:
        Query<'w, 's, (Entity, &'static Interaction, &'static mut BackgroundColor), With<SendHero>>,
    assets: Res<'w, AssetServer>,
    build: Res<'w, BuildState>,
    profile: Res<'w, PlayerProfile>,
    energy: Res<'w, EnergyView>,
}

impl Cue<'_, '_> {
    pub(super) fn sync(&mut self, panel: Entity, offer: bool, mode: &ViewMode) {
        let show = offer
            && self.profile.character.is_some()
            && mode.follow.enabled
            && !mode.drawer
            && !mode.locations
            && mode.photo.is_none()
            && !self.energy.open
            && self.build.selected_tool == BuildTool::Select;
        if let Ok((id, interaction, mut fill)) = self.actions.single_mut() {
            if !show {
                self.commands.entity(id).try_despawn();
                return;
            }
            let color = match interaction {
                Interaction::None => MINT,
                Interaction::Hovered => Color::srgb_u8(160, 249, 203),
                Interaction::Pressed => Color::srgb_u8(81, 197, 146),
            };
            if fill.0 != color {
                fill.0 = color;
            }
        } else if show {
            let font = self.assets.load("kw://v2/art/Lato-Bold.ttf");
            self.commands.entity(panel).with_children(|p| {
                p.spawn((
                    SendHero,
                    Button,
                    Order::Intercept,
                    Name::new("Send hero"),
                    FocusPolicy::Block,
                    BackgroundColor(MINT),
                    Node {
                        border_radius: BorderRadius::all(px(8)),
                        height: px(44),
                        flex_shrink: 0.,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(px(12), px(0)),
                        column_gap: px(9),
                        ..default()
                    },
                ))
                .with_children(|button| {
                    button
                        .spawn((
                            Pickable::IGNORE,
                            FocusPolicy::Pass,
                            BorderColor::all(INK.with_alpha(0.49)),
                            Node {
                                border_radius: BorderRadius::all(px(5)),
                                width: px(23),
                                height: px(23),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(px(1)),
                                ..default()
                            },
                        ))
                        .with_child((
                            Pickable::IGNORE,
                            FocusPolicy::Pass,
                            Text::new("H"),
                            TextFont {
                                font: font.clone().into(),
                                font_size: FontSize::Px(14.),
                                ..default()
                            },
                            TextColor(INK),
                        ));
                    button.spawn((
                        Pickable::IGNORE,
                        FocusPolicy::Pass,
                        Text::new("Send hero"),
                        TextFont {
                            font: font.into(),
                            font_size: FontSize::Px(16.),
                            ..default()
                        },
                        TextColor(INK),
                    ));
                });
            });
        }
    }
}

#[derive(Default)]
pub(super) struct Shot {
    id: Option<Entity>,
    close: f32,
    held: f32,
    drop: f32,
    pub reverse: bool,
}

impl Shot {
    pub(super) fn frame(
        &mut self,
        id: Entity,
        subjects: &Subjects,
        scene: &Scene,
        sites: &MultiSiteManager,
        dt: f32,
        fit: f32,
    ) -> Option<Orbit> {
        if self.id != Some(id) {
            *self = Self {
                id: Some(id),
                ..default()
            };
        }
        let threat = subjects.threat(id).filter(|t| t.cutting)?;
        let actor = subjects.actors.exterior.get(&id)?.translation;
        let charger = subjects.chargers.get(threat.charger).ok()?;
        let site = sites.active_site()?;
        let base = equipment::mounting(scene, site, charger.grid_position?);
        let contact = subjects.actors.grinding.get(&id).copied();
        // Give the wide shot time to establish the person and the unit.
        // Pull out quickly when a dispatched guard interrupts the event.
        let active = threat.working && contact.is_some();
        self.close = if active {
            (self.close + dt * 1.23).min(1.)
        } else {
            (self.close - dt * 3.65).max(0.)
        };
        // Track the station, not the high-frequency vibration of the rim.
        let cut = base.transform_point(equipment::lead::cut_point(equipment::model_for(charger)));
        // Preserve the physical break, including the spring lifting the
        // hanger and the released end dropping.
        use kilowatt_tycoon::components::FaultType;
        let tick = dt * subjects.clock.speed.drama_multiplier().min(1.);
        let broken = matches!(
            charger.current_fault,
            Some(FaultType::CableDamage | FaultType::CableTheft)
        );
        const INSERT: f32 = 1.86;
        if active {
            self.held += tick;
            self.reverse = self.held >= INSERT;
        } else if broken && self.held > 0. && self.drop < 1.32 {
            self.drop += subjects.handling.delta / crate::live::handling::ACTION_RATE;
            self.reverse = true;
        } else {
            self.reverse = false;
        }
        // Show the last few strides and the interruption together from
        // the front aisle. Hold on the guarded bay as the thief exits.
        if !broken
            && (subjects.hero.guards(site.id, threat.charger)
                || (threat.working && subjects.patrol.walking_to(threat.charger)))
            && let Ok(host) = subjects.hosts.single()
            && host.translation.distance_squared(base.translation) < 6.1 * 6.1
        {
            self.reverse = true;
            return Some(intercept(base, host.translation, actor, fit));
        }
        if threat.escaping
            && let Some(load) = subjects.actors.loot.get(&threat.charger)
            && load.carrier == id
            && (load.elapsed > 0.43 || !self.reverse)
        {
            self.reverse = false;
            let grip = load.lead.plug.transform_point(
                crate::live::charger::grip(equipment::model_for(charger)).translation,
            );
            let away = (actor - base.translation).xz().length();
            if away < 1.43 {
                let eye = base.rotation * vec3(0.26, 0., -1.);
                return Some(Orbit {
                    focus: grip.lerp(actor + Vec3::Y * 0.87, 0.35),
                    distance: 2.06 + 0.94 * ease((load.elapsed - 0.88) / 0.59),
                    pitch: 0.081,
                    yaw: eye.x.atan2(eye.z),
                    fit,
                });
            }
            // Stay on the loaded side during the run. Leave room below
            // the boots and behind the runner for the severed end.
            let root = subjects.actors.exterior[&id];
            let left = root.rotation * Vec3::X;
            let forward = root.rotation * Vec3::Z;
            let side = left + forward * (0.82 - 1.26 * ease((away - 2.) / 8.));
            return Some(Orbit {
                focus: actor + Vec3::Y * 0.88 + left * 0.16 + forward * 0.23,
                distance: 3.52 + 0.63 * ease((away - 3.) / 7.),
                pitch: 0.186,
                yaw: side.x.atan2(side.z),
                fit,
            });
        }
        if self.reverse {
            let detail = insert(base, cut, (self.held - INSERT).max(0.), fit);
            if self.drop > 0. {
                if let Some(ends) = subjects.leads.loose_ends(threat.charger) {
                    return Some(release(base, detail, ends, self.drop));
                }
                // The severed geometry first appears after the camera
                // stage. Keep the insert for that first frame only.
                if self.drop > 0.25 {
                    self.reverse = false;
                    self.drop = 1.32;
                    return Some(compose(base, actor, cut, 0., true, fit));
                }
            }
            return Some(detail);
        }
        Some(compose(base, actor, cut, self.close, threat.escaping, fit))
    }
}

fn ease(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn intercept(base: Transform, hero: Vec3, actor: Vec3, fit: f32) -> Orbit {
    let local = |p: Vec3| base.rotation.inverse() * (p - base.translation);
    let guard = local(hero);
    let runner = local(actor);
    // Include the cabinet even if both people approach from the same side.
    // Limit the pan once the runner has left the pad.
    let left = guard.x.min(-1.04);
    let right = guard.x.max(runner.x.clamp(1.04, 2.32));
    let span = right - left - 2.08;
    let center = vec3(0.5 * (left + right), 0.90, 0.32 + (guard.z - 0.635) * 0.5);
    let eye = base.rotation * vec3(0.72, 0.80 + (guard.z - 0.635).abs(), 3.68 + span);
    Orbit {
        focus: base.transform_point(center),
        distance: eye.length(),
        pitch: (eye.y / eye.length()).asin(),
        yaw: eye.x.atan2(eye.z),
        fit,
    }
}

fn compose(
    base: Transform,
    actor: Vec3,
    cut: Vec3,
    weight: f32,
    escaping: bool,
    fit: f32,
) -> Orbit {
    let local = base.rotation.inverse() * (actor - base.translation);
    let establish = ease((local.xz().length() - 1.22) / 3.15);
    // Look over the cabinet if an arriving actor crosses its far side.
    let behind = ease(0.51 + local.z) * ease(1.17 - local.x.abs());
    let wide = actor + Vec3::Y * 0.97;
    let mid = wide.lerp(
        cut + Vec3::Y * 0.10,
        if escaping {
            0.05
        } else {
            0.36 * (1. - establish)
        },
    );
    // Bias toward the motor, fingers and sparks without losing the slice
    // of cabinet that identifies the attacked dispenser.
    let close = ease(weight);
    let tight = cut + base.rotation * vec3(0.205, 0.159, 0.035);
    // The forward handle and the supporting palm mask the wheel from
    // the usual holster view. Approach between the post and the back
    // of the cabinet, looking past the returning leg of the cable.
    let look = base.rotation * Quat::from_rotation_y(3.17 - 0.068 * close) * Vec3::Z;
    Orbit {
        focus: mid.lerp(tight, close),
        distance: (2.51 + 2.86 * establish + 1.42 * behind).lerp(1.70, close),
        pitch: (0.218 + 0.17 * establish + 0.54 * behind).lerp(0.237, close),
        yaw: look.x.atan2(look.z),
        fit,
    }
}

// This reverse angle looks down the free side of the cable. Stop just
// short of the wheel, then widen with the falling end so both cuts read.
fn insert(base: Transform, cut: Vec3, elapsed: f32, fit: f32) -> Orbit {
    let push = ease(elapsed / 2.45);
    let distance = 1.03 - 0.485 * push;
    let center = vec3(0.135 - 0.071 * push, 0.012, 0.012);
    let angle = (-(center.x - 0.009) / distance).asin();
    let look = base.rotation * Quat::from_rotation_y(angle) * Vec3::Z;
    Orbit {
        focus: cut + base.rotation * center,
        pitch: -0.28 - 0.13 * (push * std::f32::consts::PI).sin() + 0.112 * push,
        yaw: look.x.atan2(look.z),
        distance,
        fit,
    }
}

// A released loop springs up and toward the lens before it falls. Anchor
// to both cut faces, with extra room under the faster end for the camera's
// settling time. A tethered and an untethered lead trace different arcs.
fn release(base: Transform, detail: Orbit, [stub, loose]: [Vec3; 2], drop: f32) -> Orbit {
    let span = loose - stub;
    let open = ease(drop / 0.20);
    let center = stub.lerp(loose, 0.594) + vec3(0.044, -0.075, 0.065);
    // Lead the acceleration just before ground contact. At 2x the
    // displayed position trails the physics by two normal-speed frames.
    let pullback = 1.29
        + 1.48 * span.length()
        + 0.70 * span.y.abs()
        + 0.48 * ease(drop / 0.36) * (1. - ease((drop - 0.46) / 0.33));
    let front = base.rotation * Vec3::Z;
    let yaw = front.x.atan2(front.z);
    // Express the insert yaw relative to the row to avoid wrapping at pi.
    let delta = detail.yaw - yaw;
    let start = delta.sin().atan2(delta.cos());
    Orbit {
        focus: detail.focus.lerp(base.transform_point(center), open),
        distance: detail.distance.lerp(pullback, open),
        pitch: detail.pitch.lerp(0.141, open),
        // Slide right during the pullback so the falling tip reads
        // against the apron, clear of the guard post and lamp behind it.
        yaw: yaw + start.lerp(0.208, open),
        ..detail
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{bay, charger};

    #[test]
    fn follow_keeps_the_approaching_guard_and_the_thief_in_view() {
        let half_fov = (crate::live::navigation::FOV * 0.5).tan();
        for quarter in 0..4 {
            let base = Transform::from_xyz(-16., 0.055, 7.).with_rotation(Quat::from_rotation_y(
                quarter as f32 * std::f32::consts::FRAC_PI_2,
            ));
            let thief = base.transform_point(vec3(1.04, 0., 0.46));
            for x in [-6., -4., -2., -1.04, 2., 4., 6.] {
                let hero = base.transform_point(vec3(x, 0., 0.635));
                let view = intercept(base, hero, thief, 80.);
                let cam = Transform::from_translation(view.eye()).looking_at(view.focus, Vec3::Y);
                for feet in [hero, thief, base.translation] {
                    for y in [0., 1.8] {
                        let p = cam.rotation.inverse() * (feet + Vec3::Y * y - cam.translation);
                        assert!(p.y.abs() < -p.z * half_fov);
                        assert!(p.x.abs() + 0.35 < -p.z * half_fov * 16. / 9.);
                    }
                }
            }
        }
    }

    #[test]
    fn contact_clears_the_housing_and_guard_from_all_four_mounting_angles() {
        for model in 1..=5 {
            let sz = charger::size(model);
            for quarter in 0..4 {
                let base = Transform::from_xyz(-16., 0.055, 7.).with_rotation(
                    Quat::from_rotation_y(quarter as f32 * std::f32::consts::FRAC_PI_2),
                );
                let tip = equipment::lead::cut_point(model);
                let looped = charger::retracted(model, 1.);
                let actor = base.transform_point((tip + vec3(0.594, 0., 0.254)).with_y(0.));
                let cut = base.transform_point(tip);
                for i in 0..=64 {
                    let frame = if i <= 32 {
                        compose(base, actor, cut, i as f32 / 32., false, 80.)
                    } else {
                        insert(base, cut, (i - 32) as f32 / 16., 80.)
                    };
                    let eye = frame.eye();
                    let ray = Ray3d::new(eye, Dir3::new(cut - eye).unwrap());
                    // An unobstructed view of the cabinet can still hide
                    // the contact behind the other half of its own cable.
                    for &station in &looped[looped.len() / 2..] {
                        let v = base.transform_point(station) - eye;
                        let d = v.dot(*ray.direction).clamp(0., eye.distance(cut));
                        assert!((v - *ray.direction * d).length() > charger::radius(model) + 0.03);
                    }
                    for (center, half) in [
                        (
                            Vec3::Y * sz.height * 0.5,
                            vec3(sz.width, sz.height, sz.depth) * 0.5,
                        ),
                        (vec3(bay::POST.x, 0.54, bay::POST.y), vec3(0.1, 0.54, 0.1)),
                    ] {
                        assert!(
                            depth(ray, &base, (center, half)).is_none_or(|d| d > eye.distance(cut))
                        );
                    }
                    let cam = Transform::from_translation(eye).looking_at(frame.focus, Vec3::Y);
                    let p = cam.rotation.inverse() * (cut - eye);
                    assert!(p.x.abs().max(p.y.abs()) < -p.z * 0.26);
                }
            }
        }
    }

    #[test]
    fn both_cut_faces_stay_in_frame_during_the_whip_and_drop() {
        let base = Transform::from_xyz(-4., 0.055, 9.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        for model in 1..=5 {
            let tip = equipment::lead::cut_point(model);
            let detail = insert(base, base.transform_point(tip), 2., 80.);
            for speed in [1., 2.] {
                let dt = 1. / 30.;
                let mut view = detail;
                let mut previous = [tip; 2];
                let mut drop = 0.;
                for ends in equipment::lead::Leads::test_release(model, dt * speed) {
                    drop += dt * speed;
                    if drop > 1.32 {
                        break;
                    }
                    // As in production, camera easing uses the last
                    // presented frame while physics advances one tick.
                    view.approach(release(base, detail, previous, drop), dt);
                    let cam =
                        Transform::from_translation(view.eye()).looking_at(view.focus, Vec3::Y);
                    let camera_space =
                        |q| cam.rotation.inverse() * (base.transform_point(q) - view.eye());
                    for p in ends.map(camera_space) {
                        assert!(
                            p.x.abs().max(p.y.abs()) < -p.z * 0.245,
                            "unit {model} at {speed}x, t={drop}, view space {p:?}"
                        );
                    }
                    if (0.4..1.1).contains(&drop) {
                        // Allow space for the post radius and an adjacent lamp.
                        let tip = camera_space(ends[1]);
                        let post = camera_space(vec3(bay::POST.x, ends[1].y, bay::POST.y));
                        assert!(
                            post.x / -post.z - tip.x / -tip.z > 0.075,
                            "unit {model} at {speed}x, falling tip overlaps post at t={drop}"
                        );
                    }
                    previous = ends;
                }
            }
        }
    }
}
