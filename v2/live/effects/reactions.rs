//! Reactions belong to the rendered chassis and cabinet, even if the
//! logical driver has already crossed into the next navigation cell.
use super::{Layer, MarkerAreas, Scene};
use crate::live::{Orbit, ViewMode, equipment, traffic, welcome::assistance::LotPin};
use bevy::{ecs::system::SystemParam, prelude::*};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, DriverMood, DriverState, VehicleType},
    resources::{GameClock, SelectedChargerEntity, SiteGrid, SiteState, marina},
};
use kwt_engine::rf::LinkState;
use std::f32::consts::FRAC_PI_2;

mod trail;
use trail::Trails;

// Ground contact in local metres, independent of the model's authoring
// scale. The same footprint supplies the glow and the end of the trail.
#[derive(Clone, Copy)]
struct Footprint {
    center: Vec3,
    rotation: Quat,
    size: Vec2,
}

impl Footprint {
    fn at(pose: &Transform, (front, rear, width): (f32, f32, f32), level: f32) -> Self {
        // Do not pitch a decal into the water as the hull rides a wave.
        let back = pose.back();
        let rotation = Quat::from_rotation_y(back.x.atan2(back.z));
        let center = pose.translation + rotation * Vec3::Z * ((front + rear) * 0.5);
        Self {
            center: center.with_y(level + 0.045),
            rotation,
            size: vec2(width, rear - front),
        }
    }

    fn body(kind: VehicleType, pose: &Transform, waves: marina::Waves) -> (Self, f32) {
        // The tap picker measures coachwork, including the roof but not
        // the mirrors. Leave room for a rider on the open vehicles.
        let (center, half) = crate::live::observe::body(kind);
        let top = (center.y + half.y).max(1.45);
        let mut front = center.z - half.z;
        let mut rear = center.z + half.z;
        let mut width = half.x * 2.;
        let mut level = 0.;
        if kind.is_quarry() {
            // Don't illuminate an excavator's raised bucket, a loader's
            // reach or a dozer's blade. Use the wheels or track idlers.
            let [a, b] = traffic::quarry::hubs(kind);
            front = a.z - a.y;
            rear = b.z + b.y;
            width = width.min(2. * (a.x + 0.45));
        } else if kind == VehicleType::Semi {
            rear = traffic::TRACTOR_END;
        } else if kind == VehicleType::Speedboat {
            // Follow the lake rather than the quay. Clear wave crests so
            // they cannot slice through the hull's pool or its wake.
            level = marina::DATUM + marina::HEIGHT.element_sum() * waves.strength;
        }
        (Self::at(pose, (front, rear, width), level), top)
    }

    fn glow(self, layer: &mut Layer, image: &Handle<Image>, color: Color) {
        // Leave room for the feathered edges of pool.png.
        layer.decal(
            self.center,
            self.rotation * Quat::from_rotation_x(-FRAC_PI_2),
            self.size / vec2(0.60, 0.74),
            image,
            color.with_alpha(0.43),
        );
    }
}

struct Art {
    happy: Handle<Image>,
    impatient: Handle<Image>,
    angry: Handle<Image>,
    fault: Handle<Image>,
    alarm: Handle<Image>,
    pool: Handle<Image>,
    wrench: Handle<Image>,
    clock: Handle<Image>,
    unknown: Handle<Image>,
}

impl Art {
    fn load(server: &AssetServer) -> Self {
        Self {
            happy: server.load("kw://v2/art/reactions/happy.png"),
            impatient: server.load("kw://v2/art/reactions/impatient.png"),
            angry: server.load("kw://v2/art/reactions/angry.png"),
            fault: server.load("kw://v2/art/reactions/fault.png"),
            alarm: server.load("kw://v2/art/reactions/alarm.png"),
            pool: server.load("kw://v2/art/reactions/pool.png"),
            wrench: server.load("kw://v2/art/icons/wrench.png"),
            clock: server.load("kw://v2/art/icons/clock.png"),
            unknown: server.load("kw://v2/art/icons/help.png"),
        }
    }

    fn reaction(&self, mood: DriverMood) -> Option<(&Handle<Image>, Color)> {
        match mood {
            DriverMood::Neutral => None,
            DriverMood::Happy => Some((&self.happy, Color::srgb_u8(28, 251, 164))),
            DriverMood::Impatient => Some((&self.impatient, Color::srgb_u8(255, 184, 32))),
            DriverMood::Angry => Some((&self.angry, Color::srgb_u8(255, 61, 64))),
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Reactions<'w, 's> {
    art: Local<'s, Option<Art>>,
    server: Res<'w, AssetServer>,
    poses: Res<'w, traffic::Poses>,
    drivers: Query<'w, 's, (&'static Driver, &'static BelongsToSite)>,
    units: Query<
        'w,
        's,
        (
            Entity,
            &'static Charger,
            &'static BelongsToSite,
            Option<&'static InheritedVisibility>,
        ),
    >,
    pins: Query<'w, 's, &'static LotPin>,
    repairs: equipment::Repairs<'w>,
    selected: Res<'w, SelectedChargerEntity>,
    pub(super) camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Orbit>>,
    time: Res<'w, Time>,
    clock: Res<'w, GameClock>,
    trails: Local<'s, Trails>,
    areas: ResMut<'w, MarkerAreas>,
    ui: Res<'w, UiScale>,
}

// The camera can render into a sub-viewport with a different physical
// pixel ratio. Size the faces in logical pixels, using view depth rather
// than radial distance so badges at the edge stay the same size.
fn badge_width(depth: f32, focal: f32, height: f32) -> f32 {
    let pixels = (height * 0.052).clamp(34., 58.);
    let px = (focal / depth.max(0.1)).clamp(pixels * 0.9, pixels * 1.18);
    px * depth.max(0.1) / focal
}

fn reported_fault(unit: &Charger) -> bool {
    unit.current_fault.is_some() && (unit.fault_is_detected || unit.fault_discovered)
}

/// Conditions that are not faults get a calm marker instead of the alarm.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Calm {
    /// A remote restart, with its progress from 0 to 1.
    Restarting(f32),
    /// No network link. Shown only while no fault is reported.
    NoConnection,
}

fn calm(unit: &Charger) -> Option<Calm> {
    if let Some(r) = &unit.restart {
        Some(Calm::Restarting(r.progress()))
    } else if unit.link == LinkState::Offline && !reported_fault(unit) {
        Some(Calm::NoConnection)
    } else {
        None
    }
}

const CALM: Color = Color::srgb_u8(121, 196, 243);

impl Reactions<'_, '_> {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.trails.clear(commands);
        self.areas.0.clear();
    }

    pub(super) fn draw(
        &mut self,
        scene: &Scene,
        site: &SiteState,
        mode: &ViewMode,
        layer: &mut Layer,
    ) {
        let (camera, view) = *self.camera;
        let height = camera.logical_viewport_size().map_or(0., |size| size.y);
        let focal = 0.5 * height * camera.clip_from_view().y_axis.y;
        if focal <= 0. {
            self.clear(layer.commands);
            return;
        }
        let art = self.art.get_or_insert_with(|| Art::load(&self.server));
        let eye = view.translation();
        let up = *view.up();
        let front = *view.back();
        let width = |p: Vec3| badge_width((eye - p).dot(front), focal, height);
        self.areas.0.clear();
        let mut reserve = |id: Entity, center: Vec3, size: f32| {
            if let Ok(screen) = camera.world_to_viewport(view, center) {
                let depth = (eye - center).dot(front);
                let ui = self.ui.0.max(0.01);
                let side = size * focal / depth.max(0.1) / ui;
                self.areas.0.insert(
                    id,
                    Rect::from_center_size(screen / ui, Vec2::splat(side + 8.)),
                );
            }
        };
        let roof = |p: Vec3, h: f32| {
            let projection = crate::live::input::SiteProjection {
                center: scene.center,
            };
            let cell = SiteGrid::world_to_grid(projection.world(p) - site.world_offset());
            p.with_y(
                if site.grid.canopy_covering_tile(cell.0, cell.1).is_some() {
                    5.5
                } else {
                    h
                },
            )
        };
        let hide_bar = |anchor| {
            mode.follow.enabled || (self.selected.0.is_some() && eye.distance(anchor) < 17.)
        };
        let at = self.time.elapsed_secs();
        let horizontal = Quat::from_rotation_x(-FRAC_PI_2);
        self.trails.begin();
        for (&id, pose) in &self.poses.body {
            let Ok((driver, owner)) = self.drivers.get(id) else {
                continue;
            };
            if owner.site_id != site.id {
                continue;
            }
            let kind = driver.vehicle_type;
            let (body, cab) = Footprint::body(kind, pose, self.clock.lake.now);
            // Clear the roofline of long vehicles even when looking
            // lengthwise down a tall bus or the bed of a loaded hauler.
            let lift = (body.size.y - 4.).max(0.) * 0.5 * up.dot(body.rotation * Vec3::Z).abs();
            let anchor = roof(body.center, cab + 0.24) + up * lift;
            let charging = driver.state == DriverState::Charging && !hide_bar(anchor);
            let size = width(anchor);
            if charging {
                layer.progress(None, anchor, size, driver.charge_progress());
            }
            let Some((face, color)) = art.reaction(driver.mood) else {
                continue;
            };
            body.glow(layer, &art.pool, color);
            let end = if let Some(trailer) = self.poses.trailers.get(&id) {
                // The trailer swings about the kingpin, separately from the tractor.
                let (_, rear, _) = traffic::bounds(kind);
                let bed = Footprint::at(trailer, (traffic::TRAILER_FRONT, rear, body.size.x), 0.);
                bed.glow(layer, &art.pool, color);
                bed
            } else {
                body
            };
            self.trails.track(id, at, body, end, driver, color);
            let gap = if charging { 0.12 } else { 0. };
            let center = anchor + up * (0.5 + gap) * size;
            layer.icon(None, center, size, face);
            reserve(id, center, size);
        }
        self.trails.finish(at, layer);
        for (id, c, owner, visible) in &self.units {
            let calm = calm(c);
            if owner.site_id != site.id
                || !(reported_fault(c) || calm.is_some())
                || visible.is_some_and(|v| !v.get())
            {
                continue;
            }
            let Some(pad) = c.grid_position else { continue };
            let p = equipment::mounting(scene, site, pad).translation;
            let anchor = roof(p, 2.36);
            let size = width(anchor);
            let has_pin = self.pins.iter().any(|pin| pin.unit == id);
            if let Some(fill) = self.repairs.progress(id, c, site) {
                if !has_pin && !hide_bar(anchor) && eye.distance(anchor) >= 6.5 {
                    let center = anchor + up * 0.54 * size;
                    for (offset, color) in [
                        (-up * 0.034 * size, Color::srgb_u8(10, 21, 34)),
                        (front * 0.018, Color::srgb_u8(255, 202, 100)),
                    ] {
                        layer.billboard(
                            Some(id),
                            center + offset,
                            Vec2::splat(0.86 * size),
                            Some(&art.wrench),
                            color,
                        );
                    }
                    layer.progress(Some(id), anchor, size, fill);
                    reserve(id, center, size);
                }
                continue;
            }
            if let Some(calm) = calm {
                if !has_pin {
                    let center = anchor + up * 0.55 * size;
                    let image = match calm {
                        Calm::Restarting(fill) => {
                            layer.progress(Some(id), anchor, size, fill);
                            &art.clock
                        }
                        Calm::NoConnection => &art.unknown,
                    };
                    layer.billboard(Some(id), center, Vec2::splat(0.8 * size), Some(image), CALM);
                    reserve(id, center, size);
                }
                continue;
            }
            if !mode.follow.enabled && eye.distance(anchor) >= 7. {
                let swell = 1. + 0.054 * (at * 3.4).sin();
                layer.decal(
                    p + Vec3::Y * 0.022,
                    horizontal,
                    Vec2::splat(4.95 * swell),
                    &art.alarm,
                    Color::WHITE.with_alpha(0.85),
                );
            }
            if !has_pin {
                let center = anchor + up * 0.55 * size;
                layer.icon(Some(id), center, size, &art.fault);
                reserve(id, center, size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::components::FaultType;

    #[test]
    fn markers_remain_readable_at_both_camera_limits() {
        for height in [390., 720., 1080., 2160.] {
            let focal = height * 1.6;
            for depth in [4., 38., 155.] {
                let pixels = badge_width(depth, focal, height) * focal / depth;
                assert!((30. ..=69.).contains(&pixels));
            }
        }
    }

    #[test]
    fn faults_need_evidence_and_vanish_on_repair() {
        let mut unit = Charger {
            current_fault: Some(FaultType::GroundFault),
            fault_discovered: false,
            fault_is_detected: false,
            ..default()
        };
        assert!(!reported_fault(&unit));
        unit.fault_is_detected = true;
        assert!(reported_fault(&unit));
        unit.fault_is_detected = false;
        unit.fault_discovered = true;
        assert!(reported_fault(&unit));
        unit.current_fault = None;
        assert!(!reported_fault(&unit));
    }

    #[test]
    fn restarts_and_lost_links_are_calm_not_alarms() {
        let mut unit = Charger::default();
        assert_eq!(calm(&unit), None);
        unit.link = LinkState::Offline;
        assert_eq!(calm(&unit), Some(Calm::NoConnection));
        // A reported fault keeps its alarm while the link is down.
        unit.current_fault = Some(FaultType::PaymentError);
        unit.fault_discovered = true;
        assert_eq!(calm(&unit), None);
        unit.link = LinkState::Online;
        unit.restart = Some(kwt_engine::faults::Restart {
            action: kwt_engine::charger::RemoteAction::SoftReboot,
            remaining_secs: 0.5,
            total_secs: 2.,
            clears: true,
            automatic: false,
        });
        assert_eq!(calm(&unit), Some(Calm::Restarting(0.75)));
    }

    #[test]
    fn tracks_clear_the_bucket_and_badges_clear_each_roof() {
        use VehicleType::*;
        let pose = Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2));
        for kind in [
            Snowmobile,
            Semi,
            Bus,
            CamperVan,
            HaulTruck,
            WheelLoader,
            Excavator,
            Bulldozer,
        ] {
            let (foot, top) = Footprint::body(kind, &pose, default());
            let (center, half) = crate::live::observe::body(kind);
            assert!(top >= center.y + half.y, "{kind:?}");
            assert!(foot.size.x <= 2. * half.x && foot.size.y <= 2. * half.z + 0.001);
            if kind.is_quarry() {
                let [front, rear] = traffic::quarry::hubs(kind);
                assert!((foot.center.x - (front.z + rear.z) * 0.5).abs() < 0.001);
                assert!(foot.size.y < half.z * 2.);
            }
        }
    }
}
