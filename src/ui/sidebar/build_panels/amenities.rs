//! Use the same compounding and operating cost rules as the running station.
use super::*;
use crate::resources::{AmenityType, ServiceStrategy, SiteId};

#[derive(Component)]
pub(crate) struct AmenityEstimate {
    preview: bool,
}

pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Node {
                border_radius: BorderRadius::all(px(7)),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(10), px(8)),
                row_gap: px(4),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.24)),
            Pickable::IGNORE,
        ))
        .with_children(|container| {
            for (preview, name) in [(false, "This station"), (true, "With one more")] {
                container
                    .spawn((
                        Node {
                            justify_content: JustifyContent::SpaceBetween,
                            display: if preview {
                                Display::None
                            } else {
                                Display::Flex
                            },
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|line| {
                        let font = TextFont {
                            font_size: FontSize::Px(12.),
                            ..default()
                        };
                        line.spawn((
                            Text::new(name),
                            font.clone(),
                            TextColor(colors::TEXT_SECONDARY),
                            Pickable::IGNORE,
                        ));
                        line.spawn((
                            Text::default(),
                            AmenityEstimate { preview },
                            font,
                            TextColor(if preview {
                                Color::srgb(0.4, 0.9, 0.7)
                            } else {
                                colors::TEXT_PRIMARY
                            }),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
}

fn effect(strategy: &ServiceStrategy) -> String {
    let reduction = 100. * (1. - strategy.patience_multiplier());
    let cost = strategy.amenity_cost_per_hour();
    if reduction == 0. {
        return "Normal patience loss  ·  $0/hr".into();
    }
    if reduction >= 99.5 {
        return format!(">99% less patience loss  ·  ${cost:.0}/hr");
    }
    format!("Patience loss −{reduction:.0}%  ·  ${cost:.0}/hr")
}

pub fn amenity_benefit(kind: AmenityType) -> String {
    let mut strategy = ServiceStrategy::default();
    strategy.amenity_counts[kind.index()] = 1;
    effect(&strategy)
}

pub(crate) fn update_amenity_estimate(
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    mut last: Local<Option<(SiteId, u64, Option<AmenityType>)>>,
    mut estimates: Query<(Ref<AmenityEstimate>, &ChildOf, &mut Text)>,
    mut rows: Query<&mut Node>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let amenity = build.selected_tool.amenity_type();
    let key = (site.id, site.grid.revision, amenity);
    if *last == Some(key) && !estimates.iter().any(|(row, ..)| row.is_added()) {
        return;
    }
    *last = Some(key);
    // A placement or sale may have just occurred, even while paused.
    let mut current = ServiceStrategy::default();
    current.sync_from_grid(&site.grid);
    let baseline = effect(&current);
    let projected = amenity.map(|kind| {
        current.amenity_counts[kind.index()] += 1;
        effect(&current)
    });
    for (label, row, mut text) in &mut estimates {
        if !label.preview {
            text.0.clone_from(&baseline);
            continue;
        }
        if let Ok(mut node) = rows.get_mut(row.parent()) {
            node.display = if projected.is_some() {
                Display::Flex
            } else {
                Display::None
            };
        }
        if let Some(value) = &projected {
            text.0.clone_from(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_buildings_compound_patience_and_add_hourly_cost() {
        let mut current = ServiceStrategy::default();
        assert_eq!(effect(&current), "Normal patience loss  ·  $0/hr");
        current.amenity_counts[AmenityType::WifiRestrooms.index()] = 2;
        assert_eq!(effect(&current), "Patience loss −28%  ·  $10/hr");
        current.amenity_counts[AmenityType::DriverRestLounge.index()] += 1;
        assert_eq!(effect(&current), "Patience loss −57%  ·  $20/hr");
        current.amenity_counts[AmenityType::Restaurant.index()] = 8;
        assert_eq!(effect(&current), ">99% less patience loss  ·  $300/hr");
        assert_eq!(
            amenity_benefit(AmenityType::Restaurant),
            "Patience loss −50%  ·  $35/hr"
        );
        assert_eq!(
            amenity_benefit(AmenityType::LoungeSnacks),
            "Patience loss −30%  ·  $15/hr"
        );
    }
}
