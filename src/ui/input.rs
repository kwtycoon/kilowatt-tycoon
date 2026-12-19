//! Input shared by the classic and 3D views.
use bevy::{
    prelude::{Component, Node},
    ui::FocusPolicy,
};

/// Both views act on press, including a touch that starts and ends in one
/// frame. Keep Bevy's focus system for those edges and for pass-through
/// labels until all controls support pointer capture and release.
#[expect(
    deprecated,
    reason = "Preserve focus and same-frame touch behavior on Bevy 0.20"
)]
pub type Interaction = bevy::ui::Interaction;

/// A game control blocks clicks on the map and on controls underneath it.
#[derive(Component, Default)]
#[require(Node, Interaction, FocusPolicy::Block)]
pub struct Button;
