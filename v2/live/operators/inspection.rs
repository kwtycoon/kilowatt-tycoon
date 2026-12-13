//! Move the actual studio camera toward the point under the cursor. The
//! projected interval of the whole figure is about 2.05 m tall at 1x.
use super::{FullLength, Portrait, Preview, index};
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    ui::RelativeCursorPosition,
};

const HEIGHT: f32 = 2.05;
const AIM: Vec2 = vec2(0., 0.92);

#[derive(Component)]
pub(in super::super) struct Hint;

#[derive(Clone, Copy)]
pub(super) struct Detail {
    scale: f32,
    aim: Vec2,
    pub(super) drag: Option<f32>,
}

impl Default for Detail {
    fn default() -> Self {
        Self {
            scale: 1.,
            aim: AIM,
            drag: None,
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct Inspection(pub(super) [Detail; 3]);

impl Detail {
    pub(super) fn active(self) -> bool {
        self.scale > 1.
    }

    fn limit(&mut self) {
        if !self.active() {
            self.aim = AIM;
            return;
        }
        // Keep a little floor beneath the tread and the antennae in reach.
        let half = HEIGHT * 0.5 / self.scale;
        self.aim = self
            .aim
            .clamp(vec2(-0.4, half - 0.096), vec2(0.4, 1.99 - half));
    }

    fn zoom(&mut self, delta: f32, point: Vec2) {
        let before = self.scale;
        self.scale = (before * delta.exp()).clamp(1., 4.8);
        // The cursor is measured relative to the centre of the image in
        // card heights. Zooming out fully always recovers the original frame.
        self.aim += point * HEIGHT * (before.recip() - self.scale.recip());
        self.limit();
    }

    pub(super) fn frame(self) -> Transform {
        // Looking slightly down at the laces keeps the sole contacts and
        // floor shadows visible. The toe is in front of the ankle pivot.
        let height = ((0.62 - self.aim.y) / 0.46).clamp(0., 1.);
        let foot = height * height * (3. - 2. * height) * (self.scale - 1.).clamp(0., 1.);
        let focus = self.aim.extend(0.11 * foot) - Vec3::Y * 0.055 * foot;
        let eye = focus + Quat::from_rotation_x(-0.25 * foot) * vec3(0., 0.34, 5.55) / self.scale;
        Transform::from_translation(eye).looking_at(focus, Vec3::Y)
    }
}

pub(super) fn inspect(
    view: Res<Preview>,
    mut inspection: ResMut<Inspection>,
    wheel: Res<AccumulatedMouseScroll>,
    motion: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    cards: Query<(
        &Portrait,
        Has<FullLength>,
        &RelativeCursorPosition,
        &ComputedNode,
    )>,
    mut labels: Query<&mut Visibility, With<Hint>>,
) {
    let mut visible = [false; 3];
    for (card, full, cursor, node) in &cards {
        if !(full || view.showing(card.0)) || node.size().y < 1. {
            continue;
        }
        let i = index(card.0);
        visible[i] = true;
        let lens = &mut inspection.0[i];
        lens.drag = None;
        if cursor.cursor_over()
            && let Some(pos) = cursor.normalized
        {
            if buttons.just_pressed(MouseButton::Right) {
                *lens = default();
            }
            if wheel.delta.y != 0. {
                let strength = match wheel.unit {
                    MouseScrollUnit::Line => 0.18,
                    MouseScrollUnit::Pixel => 0.004,
                };
                lens.zoom(
                    wheel.delta.y * strength,
                    vec2(pos.x * node.size().x / node.size().y, -pos.y),
                );
            }
            if buttons.pressed(MouseButton::Left) {
                lens.drag = Some(motion.delta.x * 0.013 / lens.scale.sqrt());
                if lens.active() {
                    let height = node.size().y * node.inverse_scale_factor();
                    lens.aim.y += motion.delta.y * HEIGHT / (height * lens.scale);
                    lens.limit();
                }
            }
        }
        if full {
            for mut label in &mut labels {
                label.set_if_neq(if lens.active() {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
    }
    for (detail, mounted) in inspection.0.iter_mut().zip(visible) {
        if !mounted {
            *detail = default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_is_anchored_and_reset_recovers_both_feet() {
        let mut lens = Detail::default();
        let cursor = vec2(0.102, -0.38);
        let target = AIM + cursor * HEIGHT;
        for _ in 0..12 {
            lens.zoom(0.18, cursor);
            assert!((lens.aim + cursor * HEIGHT / lens.scale).distance(target) < 0.001);
        }
        assert_eq!(lens.scale, 4.8);
        lens.zoom(-4., Vec2::ZERO);
        assert_eq!(lens.frame(), Detail::default().frame());
        assert!(!lens.active());
    }

    #[test]
    fn reaches_shoes_and_antennae_without_leaving_the_model() {
        let mut lens = Detail::default();
        lens.zoom(3., vec2(-0.5, -0.5));
        assert!(lens.aim.x >= -0.4 && lens.aim.y < 0.16);
        lens.aim.y += 3.;
        lens.limit();
        assert!(lens.aim.y > 1.72 && lens.aim.y < 1.8);
    }
}
