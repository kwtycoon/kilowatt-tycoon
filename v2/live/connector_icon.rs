//! Miniature plug faces for the charger drawer, inspector and repair quote.
//! The contact positions come from the same model as the inspection bench.
use super::charger;
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use kilowatt_tycoon::components::ConnectorStandard as Family;
use std::collections::HashMap;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct Plug(pub Family);

impl Plug {
    pub fn icon(self, size: f32) -> impl Bundle {
        (
            self,
            ImageNode::default(),
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        )
    }
}

// Some cards are mounted in PostUpdate. Resolve their fixed-size images
// before rendering, and keep just one texture per connector family.
pub(super) fn draw(
    mut cache: Local<HashMap<Family, Handle<Image>>>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Query<(&Plug, &mut ImageNode), Changed<Plug>>,
) {
    for (plug, mut image) in &mut icons {
        image.image = cache
            .entry(plug.0)
            .or_insert_with(|| images.add(face(plug.0)))
            .clone();
    }
}

fn triangle(p: Vec2, corner: Vec2, tip: Vec2) -> f32 {
    let p = vec2(p.x.abs(), p.y);
    let slope = corner - tip;
    let closest = tip + slope * ((p - tip).dot(slope) / slope.length_squared()).clamp(0., 1.);
    let top = vec2(p.x.min(corner.x), corner.y);
    let distance = p.distance(top).min(p.distance(closest));
    if p.y <= corner.y && slope.perp_dot(p - tip) >= 0. {
        -distance
    } else {
        distance
    }
}

const CONTACT: [u8; 4] = [255, 200, 92, 255];
const HOUSING: [u8; 4] = [239, 246, 254, 255];
const WELL: [u8; 4] = [12, 25, 39, 255];

// Distances in model metres. CCS1 has two unused AC recesses above its DC pair.
fn pixel(family: Family, p: Vec2) -> [u8; 4] {
    let (distance, pins, rim) = match family {
        Family::J1772 => (p.length() - 0.030, &charger::PINS, 0.0035),
        Family::Ccs1 => {
            // The ivory shell joins the two separate dark wells. Keep the
            // rounded outline of the actual 95 × 126 mm combined nose.
            let outer = (p + vec2(0., 0.025)).abs() - vec2(0.0065, 0.022);
            if outer.max(Vec2::ZERO).length() > 0.041 {
                return [0; 4];
            }
            let dc = vec2((p.x.abs() - 0.0225).max(0.), p.y + 0.065);
            if p.length() > 0.030 && dc.length() > 0.017 {
                return HOUSING;
            }
            (-1., &charger::PINS, 0.005)
        }
        Family::Nacs => {
            let edge = triangle(
                p,
                charger::nacs_corner(Vec2::X),
                charger::nacs_corner(Vec2::NEG_Y),
            );
            (edge - 0.013, &charger::NACS_PINS, 0.003)
        }
        Family::Mcs => {
            let edge = triangle(
                p,
                charger::mcs_corner(Vec2::X),
                charger::mcs_corner(Vec2::NEG_Y),
            );
            (edge - 0.020, &charger::MCS_PINS, 0.005)
        }
    };
    if distance > 0. {
        return [0; 4];
    }
    if distance > -rim {
        return HOUSING;
    }
    for (i, &(x, y, radius)) in pins.iter().take(family.positions()).enumerate() {
        let d = p.distance(vec2(-x, y));
        let radius = radius.max(rim * 0.85);
        if d < radius {
            return if family.terminals().contains(&i) {
                CONTACT
            } else {
                [70, 88, 108, 255]
            };
        }
    }
    WELL
}

fn face(family: Family) -> Image {
    const SIZE: u32 = 96;
    let (span, center) = match family {
        Family::J1772 => (0.066, 0.),
        Family::Ccs1 => (0.130, -0.025),
        Family::Nacs => (0.055, -0.0035),
        Family::Mcs => (0.103, -0.018),
    };
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let uv = (vec2(x as f32, y as f32) + 0.5) / SIZE as f32 - 0.5;
            data.extend(pixel(family, vec2(uv.x * span, center - uv.y * span)));
        }
    }
    Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_connector_keeps_the_two_wells_in_one_housing() {
        assert_eq!(pixel(Family::Ccs1, Vec2::ZERO), WELL);
        assert_eq!(pixel(Family::Ccs1, vec2(0.026, -0.040)), HOUSING);
        assert_eq!(pixel(Family::Ccs1, vec2(0., -0.065)), WELL);
        assert_eq!(pixel(Family::Ccs1, vec2(0.05, -0.040))[3], 0);
    }

    #[test]
    fn every_live_contact_is_visible_and_unused_slots_stay_dark() {
        for (family, pins) in [
            (Family::J1772, charger::PINS),
            (Family::Ccs1, charger::PINS),
            (Family::Nacs, charger::NACS_PINS),
            (Family::Mcs, charger::MCS_PINS),
        ] {
            for (i, &(x, y, _)) in pins.iter().take(family.positions()).enumerate() {
                assert_eq!(
                    pixel(family, vec2(-x, y)) == CONTACT,
                    family.terminals().contains(&i),
                    "{family:?} contact {i}"
                );
            }
            assert_eq!(pixel(family, Vec2::ONE)[3], 0);
        }
    }
}
