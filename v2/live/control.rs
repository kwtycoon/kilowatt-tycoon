//! A raised edge identifies a control even on screens without a hover state.
//! Keep the geometry fixed on press so a finger never moves the next target.
use super::connector_status::Severity;
use super::inspect::{GOLD, INK, MINT, PAPER, TILE, WARNING};
use bevy::prelude::*;
use kilowatt_tycoon::ui::input::Interaction;

#[derive(Component, Clone, Copy)]
pub(super) enum ButtonFace {
    Raised { fill: Color, edge: Color },
    Disabled,
}

impl ButtonFace {
    pub const STANDARD: Self = Self::new(Color::srgb_u8(21, 58, 84), Color::srgb_u8(103, 180, 224));
    pub const SERVICE: Self = Self::new(Color::srgb_u8(18, 70, 66), MINT);
    pub const SELECTED: Self = Self::new(MINT, MINT);
    pub const PRIMARY: Self = Self::new(GOLD, GOLD);
    pub const DANGER: Self = Self::new(Color::srgb_u8(127, 39, 35), WARNING);

    pub fn connector(severity: Severity) -> Self {
        match severity {
            Severity::Normal => Self::STANDARD,
            Severity::Worn => Self::new(Color::srgb_u8(90, 59, 18), GOLD),
            Severity::Urgent | Severity::Failed => Self::DANGER,
        }
    }

    pub const fn new(fill: Color, edge: Color) -> Self {
        Self::Raised { fill, edge }
    }

    pub fn border() -> UiRect {
        UiRect {
            bottom: px(3.),
            ..UiRect::all(px(1.))
        }
    }

    pub fn paint(self, interaction: Interaction) -> (BackgroundColor, BorderColor) {
        let Self::Raised { fill, edge } = self else {
            return (BackgroundColor(INK), BorderColor::all(TILE));
        };
        let (fill, edge) = match interaction {
            Interaction::Hovered => (fill.mix(&PAPER, 0.12), edge.mix(&PAPER, 0.45)),
            Interaction::Pressed => (fill.mix(&INK, 0.18), edge),
            Interaction::None => (fill, edge),
        };
        let shade = edge.mix(&INK, 0.45);
        let (top, bottom) = if interaction == Interaction::Pressed {
            (shade, edge)
        } else {
            (edge, shade)
        };
        (
            BackgroundColor(fill),
            BorderColor {
                top,
                bottom,
                ..BorderColor::all(edge)
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_have_a_visible_edge_at_rest_and_press_feedback_without_hover() {
        for face in [
            ButtonFace::STANDARD,
            ButtonFace::SERVICE,
            ButtonFace::PRIMARY,
            ButtonFace::SELECTED,
            ButtonFace::DANGER,
        ] {
            let (fill, edge) = face.paint(Interaction::None);
            let (pressed, down) = face.paint(Interaction::Pressed);
            assert_ne!(fill.0, TILE);
            assert_ne!(edge.top, edge.bottom);
            assert_ne!(pressed, fill);
            assert_eq!(edge.top, down.bottom);
            assert_eq!(edge.bottom, down.top);
        }
    }

    #[test]
    fn unavailable_controls_stay_flat_on_hover_and_touch() {
        let idle = ButtonFace::Disabled.paint(Interaction::None);
        assert_eq!(idle.1.top, idle.1.bottom);
        assert_eq!(idle, ButtonFace::Disabled.paint(Interaction::Hovered));
        assert_eq!(idle, ButtonFace::Disabled.paint(Interaction::Pressed));
    }
}
