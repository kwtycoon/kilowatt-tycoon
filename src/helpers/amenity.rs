//! Footprint shared by the amenity mesh and the radio propagation model.
use super::SiteProjection;
use bevy::prelude::*;

pub const ROOF_HEIGHT_M: f32 = 4.255;
pub const ROOF_OVERHANG_M: Vec2 = vec2(0.396, 0.362);

pub fn wall_size_m((width, depth): (i32, i32)) -> Vec2 {
    vec2(width as f32, depth as f32) * SiteProjection::TILE_METERS - vec2(1.83, 4.04)
}
