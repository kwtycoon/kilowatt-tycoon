//! Camera projection shared by the map, build tools and world-anchored UI.
//! The simulation always uses the 2D map's world units, including each site's offset.
use crate::{resources::TILE_SIZE, systems::WorldCamera};
use bevy::{
    ecs::system::SystemParam,
    math::bounding::{Aabb3d, RayCast3d},
    prelude::*,
};

/// Attach to the perspective camera and keep the active site's world center current.
/// The original map camera needs no extra components.
#[derive(Component, Clone, Copy, Debug)]
pub struct SiteProjection {
    pub center: Vec2,
}

/// A unit rectangle transformed into a world-space fault indicator.
#[derive(Component, Clone, Copy)]
pub struct ChargerHitTarget(pub Entity);

impl SiteProjection {
    pub const TILE_METERS: f32 = 4.;
    const SCALE: f32 = Self::TILE_METERS / TILE_SIZE;

    pub fn scene(&self, world: Vec2, height: f32) -> Vec3 {
        let relative = (world - self.center) * Self::SCALE;
        vec3(relative.x, height, -relative.y)
    }

    pub fn world(&self, scene: Vec3) -> Vec2 {
        self.center + vec2(scene.x, -scene.z) / Self::SCALE
    }
}

#[derive(SystemParam)]
pub struct WorldProjection<'w, 's> {
    cameras: Query<
        'w,
        's,
        (
            &'static Camera,
            &'static GlobalTransform,
            Option<&'static SiteProjection>,
        ),
        Or<(With<WorldCamera>, With<SiteProjection>)>,
    >,
    ui_scale: Option<Res<'w, UiScale>>,
}

pub struct WorldView<'a> {
    pub camera: &'a Camera,
    transform: &'a GlobalTransform,
    pub site: Option<&'a SiteProjection>,
    ui_scale: f32,
}

impl WorldProjection<'_, '_> {
    pub fn active(&self) -> Option<WorldView<'_>> {
        let (camera, transform, site) = self
            .cameras
            .iter()
            .filter(|(c, _, _)| c.is_active)
            .max_by_key(|(_, _, site)| site.is_some())?;
        Some(WorldView {
            camera,
            transform,
            site,
            ui_scale: self.ui_scale.as_ref().map_or(1., |s| s.0.max(0.01)),
        })
    }
}

impl WorldView<'_> {
    // The perspective pass covers the entire window for post-processing.
    // Its sub-view carries the smaller area reserved for world interaction.
    pub fn playable_rect(&self) -> Option<Rect> {
        let viewport = self.camera.logical_viewport_rect()?;
        let Some(sub) = self.camera.sub_camera_view.as_ref() else {
            return Some(viewport);
        };
        let scale = self.camera.target_scaling_factor()?;
        let min = viewport.min - sub.offset / scale;
        Some(Rect::from_corners(
            min,
            min + sub.full_size.as_vec2() / scale,
        ))
    }

    /// Screen-space pick ray restricted to the active world viewport.
    pub fn ray(&self, cursor: Vec2) -> Option<Ray3d> {
        if !self.playable_rect()?.contains(cursor) {
            return None;
        }
        self.camera.viewport_to_world(self.transform, cursor).ok()
    }

    pub fn world_at(&self, cursor: Vec2) -> Option<Vec2> {
        let Some(site) = self.site else {
            return self
                .camera
                .viewport_to_world_2d(self.transform, cursor)
                .ok();
        };
        let ray = self.ray(cursor)?;
        let distance = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))?;
        Some(site.world(ray.get_point(distance)))
    }

    /// Perspective clicks high on a cabinet can project several tiles behind its base.
    /// Select the first physical cabinet along the ray, not the ground behind it.
    pub fn charger_at<T>(&self, cursor: Vec2, pads: impl Iterator<Item = (T, Vec2)>) -> Option<T> {
        let site = self.site?;
        let ray = RayCast3d::from_ray(self.ray(cursor)?, f32::INFINITY);
        pads.filter_map(|(id, world)| {
            let bounds = Aabb3d::new(site.scene(world, 1.05), vec3(0.63, 1.05, 0.57));
            ray.aabb_intersection_at(&bounds)
                .map(|distance| (id, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
    }

    /// Intersect the rendered fault markers directly. Their scale depends on
    /// distance and their height can change when a canopy covers the bay.
    pub fn indicator_at<'a>(
        &self,
        cursor: Vec2,
        indicators: impl Iterator<Item = (&'a ChargerHitTarget, &'a GlobalTransform)>,
    ) -> Option<Entity> {
        let ray = self.ray(cursor)?;
        indicators
            .filter_map(|(marker, transform)| {
                let distance = ray.intersect_plane(
                    transform.translation(),
                    InfinitePlane3d::new(*transform.back()),
                )?;
                let local = transform
                    .affine()
                    .inverse()
                    .transform_point3(ray.get_point(distance));
                (local.truncate().abs().max_element() <= 0.5).then_some((marker.0, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    }

    /// Logical window coordinates, e.g. for platform input and automation.
    pub fn screen(&self, world: Vec3, height: f32) -> Option<Vec2> {
        let p = self
            .site
            .map_or(world, |site| site.scene(world.truncate(), height));
        self.camera.world_to_viewport(self.transform, p).ok()
    }

    /// 2D labels use the sprite's vertical offset. In perspective, raise the label
    /// above the object rather than shifting it north across the parking lot.
    pub fn overlay(&self, world: Vec3, offset: f32, height: f32) -> Option<Vec2> {
        if self.site.is_some() {
            let anchor = self.screen(world, height)?;
            self.playable_rect()?
                .contains(anchor)
                .then_some(anchor / self.ui_scale)
        } else {
            self.screen(world + Vec3::Y * offset, 0.)
        }
    }

    pub fn charger_menu(&self, world: Vec2, radius: f32) -> Option<Vec2> {
        let point = self.overlay(world.extend(0.), 0., 1.05)?;
        if self.site.is_none() {
            return Some(point);
        }
        let rect = self.playable_rect()?;
        let center = rect.center() / self.ui_scale;
        let margins = (rect.size() * 0.5 / self.ui_scale - Vec2::splat(radius)).max(Vec2::ZERO);
        Some(point.clamp(center - margins, center + margins))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_keeps_site_offset_and_flips_map_north() {
        let center = vec2(16_384., -2048.);
        let site = SiteProjection { center };
        let tile = center + vec2(3., -2.) * TILE_SIZE;
        let scene = site.scene(tile, 1.05);
        assert_eq!(scene, vec3(12., 1.05, 8.));
        assert_eq!(site.world(scene), tile);
    }

    #[test]
    fn perspective_pick_round_trips_in_a_scaled_offset_viewport() {
        use bevy::camera::{RenderTargetInfo, Viewport};
        let mut camera = Camera {
            viewport: Some(Viewport {
                physical_position: UVec2::new(100, 160),
                physical_size: UVec2::new(1600, 900),
                ..default()
            }),
            ..default()
        };
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::new(2400, 1400),
            scale_factor: 2.,
        });
        camera.computed.clip_from_view = Mat4::perspective_infinite_reverse_rh(0.63, 16. / 9., 0.1);
        let transform = GlobalTransform::from(
            Transform::from_xyz(-9., 18., 19.).looking_at(Vec3::ZERO, Vec3::Y),
        );
        let site = SiteProjection {
            center: vec2(2300., 640.),
        };
        let view = WorldView {
            camera: &camera,
            transform: &transform,
            site: Some(&site),
            ui_scale: 0.75,
        };
        let target = site.center + vec2(TILE_SIZE, 0.);
        let pixel = view.screen(target.extend(0.), 0.).unwrap();
        assert!(view.world_at(pixel).unwrap().abs_diff_eq(target, 0.01));
        assert!(view.world_at(vec2(1., 1.)).is_none());
        let high = view.screen(target.extend(0.), 1.9).unwrap();
        assert_eq!(
            view.charger_at(high, [(1, site.center), (2, target)].into_iter()),
            Some(2)
        );
        assert_eq!(view.overlay(target.extend(90.), 0., 1.9), Some(high / 0.75));
    }

    #[test]
    fn full_window_pass_excludes_the_hud_on_retina_displays() {
        use bevy::camera::{RenderTargetInfo, SubCameraView};
        let mut camera = Camera {
            sub_camera_view: Some(SubCameraView {
                full_size: UVec2::new(1800, 1200),
                offset: vec2(-600., -200.),
                size: UVec2::new(2400, 1400),
            }),
            ..default()
        };
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::new(2400, 1400),
            scale_factor: 2.,
        });
        let view = WorldView {
            camera: &camera,
            transform: &GlobalTransform::IDENTITY,
            site: Some(&SiteProjection { center: Vec2::ZERO }),
            ui_scale: 1.,
        };
        assert_eq!(
            view.playable_rect(),
            Some(Rect::new(300., 100., 1200., 700.))
        );
        assert!(view.ray(vec2(200., 150.)).is_none());
        assert!(view.ray(vec2(500., 70.)).is_none());
    }

    #[test]
    fn flat_view_uses_the_original_2d_camera_and_sprite_offsets() {
        use bevy::camera::RenderTargetInfo;
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::new(1600, 900),
            scale_factor: 1.,
        });
        camera.computed.clip_from_view =
            Mat4::orthographic_rh(-800., 800., -450., 450., 1000., -1000.);
        let transform = GlobalTransform::from_translation(vec3(2000., 500., 0.));
        let view = WorldView {
            camera: &camera,
            transform: &transform,
            site: None,
            ui_scale: 0.75,
        };
        let p = vec3(2032., 488., 5.);
        let label = camera
            .world_to_viewport(&transform, p + Vec3::Y * 60.)
            .unwrap();
        assert_eq!(view.overlay(p, 60., 2.4), Some(label));
        assert_eq!(
            view.world_at(label),
            camera.viewport_to_world_2d(&transform, label).ok()
        );
    }
}
