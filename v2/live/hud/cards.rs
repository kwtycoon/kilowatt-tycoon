//! Expand the selected tool in place. The original button remains the target
//! for clicks, keyboard selection and the scroll-into-view system.
use super::*;
use kilowatt_tycoon::resources::{
    BuildState, MultiSiteManager, ServiceStrategy, SiteId, TileContent,
};

#[derive(Component)]
pub(super) struct Card {
    tool: BuildTool,
    expanded: bool,
    narrow: bool,
}

impl Card {
    pub(super) fn new(tool: BuildTool) -> Self {
        Self {
            tool,
            expanded: false,
            narrow: false,
        }
    }
}

#[derive(Component)]
pub(super) struct Specification(pub BuildTool);

fn transformer_effect(rating: f32, installed: f32, limit: f32) -> String {
    let gain = rating.min((limit - installed).max(0.));
    if gain == 0. {
        return "Grid limit reached".into();
    }
    if gain < rating {
        return format!("+{gain:.0} kVA usable at grid limit");
    }
    format!("{:.0} kVA total after placement", installed + gain)
}

/// Compare against this lot, including changes made while time is paused.
pub(super) fn specifications(
    sites: Res<MultiSiteManager>,
    mut last: Local<Option<(SiteId, u64, f32)>>,
    mut lines: Query<(Ref<Specification>, &mut Text)>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let grid = &site.grid;
    let key = (site.id, grid.revision, site.grid_capacity_kva);
    if *last == Some(key) && !lines.iter().any(|(line, _)| line.is_added()) {
        return;
    }
    *last = Some(key);
    let mut station = ServiceStrategy::default();
    station.sync_from_grid(grid);
    let installed = grid.total_transformer_capacity();
    for (line, mut text) in &mut lines {
        let tool = line.0;
        let label = if let Some(kind) = tool.amenity_type() {
            let (w, h) = kind.size().dimensions();
            let count = station.amenity_counts[kind.index()];
            let fits = grid
                .iter_tiles()
                .any(|((x, y), _)| grid.can_place_footprint(x, y, kind.size()).is_ok());
            if fits {
                format!("{w}×{h} tiles  ·  {count} built")
            } else {
                format!("{w}×{h}  ·  No room  ·  {count} built")
            }
        } else if let Some(rating) = tool.transformer_kva() {
            transformer_effect(rating, installed, site.grid_capacity_kva)
        } else if tool == BuildTool::SecuritySystem {
            format!("2×2 tiles  ·  {} installed", grid.security_system_count())
        } else if tool == BuildTool::RfBooster {
            format!(
                "1 free tile  ·  {} installed",
                grid.count_content(TileContent::BoosterPad)
            )
        } else {
            continue;
        };
        text.set_if_neq(Text::new(label));
    }
}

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
        let narrow = mode.flat || !mode.compact;
        if !card.is_added() && card.expanded == selected && card.narrow == narrow {
            continue;
        }
        card.expanded = selected;
        card.narrow = narrow;
        let charger = card.tool.is_charger();
        let amenity = card.tool.is_amenity();
        let wide_card =
            amenity || matches!(card.tool, BuildTool::SecuritySystem | BuildTool::RfBooster);
        let show_kit = selected && charger && !mode.flat;
        let extra_height = if show_kit { kit::HEIGHT } else { 0. };
        // Give amenities a full photo and three permanent lines. All seven
        // power products still fit the standard drawer with one expanded.
        let (height, photo_w) = match (charger, wide_card, selected) {
            (true, _, true) => (82., 74.),
            (true, _, false) => (55., 51.),
            (_, true, _) => (96., if narrow { 96. } else { 112. }),
            (_, _, true) => (86., if narrow { 84. } else { 100. }),
            _ => (60., 72.),
        };
        let photo_h = if charger { photo_w } else { photo_w * 0.75 };
        let left = px(photo_w + 12.);
        let three = wide_card || selected;
        let pitch = if wide_card { 25. } else { 20. };
        let top = (height - if three { 2. * pitch } else { pitch }) * 0.5 - 10.;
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
                node.top = px((height - photo_h) * 0.5 - 1.);
                node.width = px(photo_w);
                node.height = px(photo_h);
                image.image = if selected || wide_card {
                    shot.large.clone()
                } else {
                    shot.small.clone()
                };
            } else if title {
                node.position_type = PositionType::Absolute;
                node.left = left;
                node.margin = UiRect::ZERO;
                node.top = px(top);
            } else if detail {
                node.left = left;
                node.display = if extra && !three {
                    Display::None
                } else {
                    Display::Flex
                };
                node.top = px(top + if extra { 2. * pitch } else { pitch } + 1.);
            } else if price {
                node.right = px(11.);
                node.top = px(top + 1.);
            } else if info {
                node.top = px(height - 39.);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_respects_the_remaining_grid_connection() {
        assert_eq!(
            transformer_effect(500., 100., 1000.),
            "600 kVA total after placement"
        );
        assert_eq!(
            transformer_effect(1000., 500., 750.),
            "+250 kVA usable at grid limit"
        );
        assert_eq!(transformer_effect(100., 1000., 750.), "Grid limit reached");
    }
}
