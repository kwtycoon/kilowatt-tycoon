//! Expand the actual selected tool in place, inside the existing scroll
//! area. The original button remains the target, including for keyboard
//! selection and the scroll-into-view system.
use super::*;
use kilowatt_tycoon::resources::BuildState;

#[derive(Component)]
pub(super) struct Card {
    tool: BuildTool,
    expanded: bool,
}

impl Card {
    pub(super) fn new(tool: BuildTool) -> Self {
        Self {
            tool,
            expanded: false,
        }
    }
}

#[derive(Component)]
pub(super) struct Specification;

#[allow(clippy::type_complexity)]
pub(super) fn expand(
    build: Res<BuildState>,
    mode: Res<crate::live::ViewMode>,
    mut rows: Query<(&mut Card, &mut Node, &Children)>,
    mut parts: Query<
        (
            &mut Node,
            Option<(&Product, &mut ImageNode)>,
            Has<ui::BuildToolButtonText>,
            Has<Detail>,
            Has<Price>,
            Has<ui::AmenityInfoButton>,
            Has<Specification>,
            Has<kit::Options>,
        ),
        Without<Card>,
    >,
) {
    for (mut card, mut row, children) in &mut rows {
        let selected = build.selected_tool == card.tool;
        let show_kit = selected && card.tool.is_charger() && !mode.flat;
        let extra_height = if show_kit { kit::HEIGHT } else { 0. };
        if !card.is_added()
            && card.expanded == selected
            && !(card.tool.is_charger() && selected && row.padding.bottom != px(extra_height))
        {
            continue;
        }
        card.expanded = selected;
        let charger = card.tool.is_charger();
        let amenity = card.tool.is_amenity();
        // Keep the product's original aspect ratio. The legacy 340 px
        // sidebar and the 380 px compact drawer use these same sizes.
        let (height, photo_w, photo_h) = if selected {
            if charger {
                (82., 74., 74.)
            } else {
                (82., 92., 69.)
            }
        } else if charger {
            (62., 54., 54.)
        } else if amenity {
            (62., 64., 48.)
        } else {
            (46., 56., 42.)
        };
        let left = px(photo_w + if selected { 8. } else { 12. });
        row.height = px(height + extra_height);
        row.padding.bottom = px(extra_height);
        row.padding.left = left;
        for child in children.iter() {
            let Ok((mut node, product, title, detail, price, info, extra, options)) =
                parts.get_mut(child)
            else {
                continue;
            };
            if options {
                node.display = if show_kit {
                    Display::Flex
                } else {
                    Display::None
                };
            } else if let Some((shot, mut image)) = product {
                if charger {
                    node.top = px((height - photo_h) * 0.5);
                }
                node.width = px(photo_w);
                node.height = px(photo_h);
                image.image = if selected {
                    shot.large.clone()
                } else {
                    shot.small.clone()
                };
            } else if title {
                node.margin.bottom = px(if selected { 40. } else { 18. });
            } else if detail {
                node.left = left;
                node.display = if extra && !selected {
                    Display::None
                } else {
                    Display::Flex
                };
                node.top = px(if extra {
                    51.
                } else if selected {
                    31.
                } else {
                    height * 0.5
                });
            } else if price {
                // Reserve the second line for operating cost and the
                // third for the info button on a selected amenity.
                node.right = px(if amenity && !selected { 40. } else { 12. });
                node.top = if selected || amenity {
                    px(11.)
                } else {
                    Val::Auto
                };
            } else if info {
                node.top = if selected { px(43.) } else { Val::Auto };
            }
        }
    }
}
