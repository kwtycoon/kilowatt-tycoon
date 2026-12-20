//! Metric coordinates and building footprints shared by radio paths and the 3D view.
use super::TILE_SIZE;
use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct SiteProjection {
    pub center: Vec2,
}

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

pub const ROOF_HEIGHT_M: f32 = 4.255;
pub const ROOF_OVERHANG_M: Vec2 = vec2(0.396, 0.362);

pub fn wall_size_m((width, depth): (i32, i32)) -> Vec2 {
    vec2(width as f32, depth as f32) * SiteProjection::TILE_METERS - vec2(1.83, 4.04)
}

/// Cooling blocks side by side in a transformer cabinet.
pub fn transformer_blocks(kva: f32) -> i32 {
    if kva >= 2500. {
        4
    } else if kva >= 1000. {
        3
    } else if kva >= 500. {
        2
    } else {
        1
    }
}

/// Width, height and depth of a transformer cabinet.
pub fn transformer_size_m(kva: f32) -> Vec3 {
    let blocks = transformer_blocks(kva) as f32;
    vec3(1.39 * blocks + 0.48, 1.91 + 0.26 * blocks, 3.39)
}
