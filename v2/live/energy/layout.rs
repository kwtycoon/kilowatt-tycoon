//! Preserve the usual right dock on desktop. On a narrow portrait screen
//! use a lower sheet, leaving the live view and the day controls accessible.
//! Size the actual glyphs and hit boxes, avoiding a magnified low-DPI texture.
use super::{EnergyPanel, EnergyView};
use bevy::prelude::*;

pub(super) const WIDTH: f32 = 366.;
pub(super) const HEIGHT: f32 = 650.;
pub(super) const TOP: f32 = 170.;
pub(super) const RIGHT: f32 = 16.;

struct Frame {
    density: f32,
    top: f32,
    right: f32,
}

fn frame(size: Vec2, ui: f32) -> Frame {
    if size.x >= size.y || size.x >= 1000. || ui <= 0. || ui >= 1. {
        return Frame {
            density: 1.,
            top: TOP,
            right: RIGHT,
        };
    }
    let multiple = ((size.x - 24.) / WIDTH)
        .min(0.8 * size.y / HEIGHT)
        .clamp(ui, 1.);
    let density = multiple / ui;
    let top = size.y / ui - HEIGHT * density - (32. / ui).max(96.);
    let right = if size.x < 520. {
        (size.x / ui - WIDTH * density) * 0.5
    } else {
        RIGHT / ui
    };
    Frame {
        density,
        top,
        right,
    }
}

fn resize(node: &mut Node, ratio: f32) {
    for value in [
        &mut node.width,
        &mut node.height,
        &mut node.left,
        &mut node.right,
        &mut node.top,
    ] {
        if let Val::Px(value) = value {
            *value *= ratio;
        }
    }
}

/// Meters and graph bars are reprojected from their live measurements.
pub(super) fn scaled(mut node: Node, density: f32) -> Node {
    if density != 1. {
        resize(&mut node, density);
    }
    node
}

#[allow(clippy::type_complexity)]
pub(super) fn fit(
    energy: Res<EnergyView>,
    window: Single<&Window>,
    ui: Res<UiScale>,
    mut root: Single<(Entity, &mut EnergyPanel, &mut Node, &mut BorderRadius)>,
    children: Query<&Children>,
    mut parts: Query<
        (&mut Node, Option<&mut TextFont>, Option<&mut BorderRadius>),
        Without<EnergyPanel>,
    >,
) {
    if !energy.open {
        return;
    }
    let (entity, panel, node, radius) = &mut *root;
    let Frame {
        density,
        top,
        right,
    } = frame(window.size(), ui.0);
    if node.top != px(top) || node.right != px(right) {
        node.top = px(top);
        node.right = px(right);
    }
    if panel.density == density {
        return;
    }
    let ratio = density / panel.density;
    panel.density = density;
    node.width = px(WIDTH * density);
    node.height = px(HEIGHT * density);
    node.border = UiRect::all(px(density));
    **radius = BorderRadius::all(px(13. * density));
    for id in children.iter_descendants(*entity) {
        let Ok((mut child, font, corners)) = parts.get_mut(id) else {
            continue;
        };
        resize(&mut child, ratio);
        if let Some(mut font) = font {
            font.font_size *= ratio;
        }
        if let Some(mut corners) = corners
            && let Val::Px(r) = corners.top_left
        {
            *corners = BorderRadius::all(px(r * ratio));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_dock_stays_between_the_two_toolbars() {
        for (w, h) in [
            (1600., 900.),
            (1280., 720.),
            (320., 568.),
            (390., 844.),
            (768., 1024.),
        ] {
            let ui = kilowatt_tycoon::systems::compute_ui_scale(w, h);
            let f = frame(vec2(w, h), ui);
            assert!(f.top >= 80.);
            assert!(f.right >= 0.);
            assert!((f.top + HEIGHT * f.density + 80.) * ui <= h + 0.01);
            assert!((f.right + WIDTH * f.density) * ui <= w);
            if h > w {
                assert!(f.density * ui >= 0.69);
            } else {
                assert_eq!((f.density, f.top, f.right), (1., TOP, RIGHT));
            }
        }
    }
}
