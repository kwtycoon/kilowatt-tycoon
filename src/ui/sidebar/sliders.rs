//! Shared station settings. Dragging affects the preview only. Release sends
//! one absolute position through the same station rules as the step buttons.
use super::{colors, panel::*, strategy_panels::*};
use crate::{
    helpers::GamePointer,
    resources::{GameClock, ImageAssets, MultiSiteManager, PricingMode, SiteId},
    ui::{
        ControlFeedback,
        input::{Button, Interaction},
    },
};
use StrategyControl as C;
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands, prelude::*, ui::UiGlobalTransform, window::PrimaryWindow,
};

const MINT: Color = Color::srgb(0.34, 0.91, 0.71);
const GOLD: Color = Color::srgb(1., 0.76, 0.25);
const STRIP: Color = Color::srgb(0.04, 0.085, 0.135);

fn label(value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

pub(super) fn pricing(panel: &mut ChildSpawnerCommands, images: &ImageAssets) {
    panel
        .spawn((
            SliderContainer(C::PricingMode),
            Node {
                width: percent(100),
                padding: UiRect::all(px(3)),
                column_gap: px(2),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(STRIP),
        ))
        .with_children(|row| {
            for (index, mode) in C::PRICING_MODES.into_iter().enumerate() {
                let title = match mode {
                    PricingMode::TouLinked => "Time of use",
                    PricingMode::CostPlus => "Cost-plus",
                    _ => mode.display_name(),
                };
                row.spawn((
                    PriceTab(index as u8),
                    Button,
                    Name::new(format!("Select {}", mode.display_name())),
                    Node {
                        height: px(34),
                        flex_grow: 1.,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(px(6)),
                        border: UiRect::bottom(px(2)),
                        ..default()
                    },
                    BackgroundColor(STRIP),
                    BorderColor::all(STRIP),
                ))
                .with_child(label(title, 12., colors::TEXT_PRIMARY));
            }
        });
    panel
        .spawn((
            EffectivePriceRow,
            Node {
                width: percent(100),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((PriceDetail::Basis, label("", 12., colors::TEXT_SECONDARY)));
            row.spawn((
                EffectivePriceLabel,
                Name::new("Reading/Current price"),
                label("", 15., MINT),
            ));
        });
    for (control, name) in [
        (C::EnergyPrice, "Price per kWh"),
        (C::TouOffPeakPrice, "Off-peak per kWh"),
        (C::TouOnPeakPrice, "On-peak per kWh"),
        (C::CostPlusMarkup, "Markup"),
        (C::CostPlusFloor, "Minimum per kWh"),
        (C::CostPlusCeiling, "Maximum per kWh"),
        (C::SurgeBasePrice, "Base price per kWh"),
        (C::SurgeMultiplier, "Max multiplier"),
        (C::SurgeThreshold, "Surge starts at"),
    ] {
        spawn_slider_control(panel, name, "", control, images, None);
    }
    panel
        .spawn((
            Node {
                width: percent(100),
                align_items: AlignItems::Center,
                column_gap: px(7),
                padding: UiRect::axes(px(11), px(9)),
                border_radius: BorderRadius::all(px(7)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.19, 0.26)),
        ))
        .with_children(|row| {
            row.spawn((
                ImageNode::new(images.icon_power.clone()).with_color(GOLD),
                Node {
                    width: px(16),
                    height: px(16),
                    ..default()
                },
            ));
            row.spawn((
                label("30 kWh at this rate", 12., colors::TEXT_PRIMARY),
                Node {
                    flex_grow: 1.,
                    ..default()
                },
            ));
            row.spawn((
                PriceDetail::Example,
                Name::new("Reading/30 kWh"),
                label("", 16., colors::TEXT_PRIMARY),
            ));
        });
    spawn_separator(panel);
    spawn_slider_control(panel, "Idle fee per minute", "", C::IdleFee, images, None);
    panel.spawn((
        PriceDetail::Idle,
        Name::new("Reading/Idle example"),
        label("", 11., colors::TEXT_SECONDARY),
    ));
    spawn_slider_control(panel, "Video ad rate", "", C::VideoAdPrice, images, None);
    panel.spawn((
        PriceDetail::Advertisers,
        Name::new("Reading/Ad interest"),
        label("", 11., colors::TEXT_SECONDARY),
    ));
}

#[derive(Resource, Default)]
pub(super) struct SliderDrag(Option<Drag>);

struct Drag {
    entity: Entity,
    control: C,
    site: SiteId,
    touch: bool,
    step: u8,
    #[cfg(feature = "v2")]
    grant: Option<crate::ui::station_input::Target>,
}

enum Edit {
    Nudge(bool),
    Set(u8),
}

pub(super) fn handle_strategy_panel_buttons(
    mut feedback: ResMut<ControlFeedback>,
    #[cfg(feature = "v2")] mut station: crate::ui::StationInput,
    mut sites: ResMut<MultiSiteManager>,
    mut drag: ResMut<SliderDrag>,
    pointer: Res<GamePointer>,
    scroll: Res<crate::states::TouchScrollState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Query<(&Interaction, &C, Has<MinusButton>), Changed<Interaction>>,
    tabs: Query<(&Interaction, &PriceTab), Changed<Interaction>>,
    tracks: Query<(
        Entity,
        &Interaction,
        &SliderHandle,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
) {
    let Some(site) = sites.active_site() else {
        drag.0 = None;
        return;
    };
    let mut edit = buttons
        .iter()
        .find(|(i, ..)| **i == Interaction::Pressed)
        .map(|(_, control, minus)| (*control, Edit::Nudge(minus)));
    for (interaction, tab) in &tabs {
        if *interaction == Interaction::Pressed
            && C::PRICING_MODES[tab.0 as usize] != site.service_strategy.pricing.mode
        {
            edit = Some((C::PricingMode, Edit::Set(tab.0)));
        }
    }
    #[cfg(feature = "v2")]
    let grant = station.gesture_target();
    if pointer.just_pressed || edit.is_some() {
        drag.0 = None;
        if edit.is_none()
            && let Some((entity, _, handle, ..)) =
                tracks.iter().find(|(_, i, ..)| **i == Interaction::Pressed)
        {
            let control = handle.0;
            #[cfg(feature = "v2")]
            if station.shared() && grant.is_none() {
                let reason = crate::ui::station_restriction(station.session())
                    .unwrap_or("Station or control changed. Try again.");
                feedback.report(site.id, control.label(), Err(reason));
                return;
            }
            if let Err(reason) = control.allowed(site) {
                feedback.report(site.id, control.label(), Err(reason));
                return;
            }
            drag.0 = Some(Drag {
                entity,
                control,
                site: site.id,
                touch: pointer.is_touch,
                step: 0,
                #[cfg(feature = "v2")]
                grant,
            });
        }
    }
    if let Some(mut held) = drag.0.take() {
        let control = held.control;
        #[cfg(feature = "v2")]
        if grant != held.grant {
            return;
        }
        let (Ok((_, _, _, node, transform, visible)), Some(pos)) =
            (tracks.get(held.entity), pointer.screen_position)
        else {
            return;
        };
        if scroll.scrolling
            || !visible.get()
            || node.is_empty()
            || held.site != site.id
            || held.touch != pointer.is_touch
            || control.allowed(site).is_err()
        {
            return;
        }
        let dpr = windows.single().map_or(1., Window::scale_factor);
        let width = node.size().x - 2. * RAIL_INSET / node.inverse_scale_factor();
        if width <= 0. {
            return;
        }
        let fraction = 0.5 + (pos.x * dpr - transform.translation.x) / width;
        held.step = control.slider_step(site, fraction);
        if pointer.just_released {
            if (control.fill_percent(site) - control.step_percent(site, held.step)).abs() > 0.001 {
                edit = Some((control, Edit::Set(held.step)));
            }
        } else if pointer.pressed {
            drag.0 = Some(held);
        }
    }
    let Some((control, edit)) = edit else { return };
    #[cfg(feature = "v2")]
    if station.shared() {
        use crate::network::Action;
        let action = match edit {
            Edit::Nudge(decrease) => {
                if let Err(reason) = control.check(site, decrease) {
                    feedback.report(site.id, control.label(), Err(reason));
                    return;
                }
                Action::Strategy { control, decrease }
            }
            Edit::Set(step) => Action::SetStrategy { control, step },
        };
        let _ = station.act(site.id, action);
        return;
    }
    let site = sites.active_site_mut().unwrap();
    let result = match edit {
        Edit::Nudge(decrease) => control.adjust(site, decrease),
        Edit::Set(step) => control.set_step(site, step),
    };
    feedback.report(site.id, control.label(), result);
}

pub(super) fn update_controls(
    #[cfg(feature = "v2")] session: Option<Res<crate::network::Session>>,
    mut thumbs: Query<(&SliderThumb, &mut BorderColor), Without<Button>>,
    sites: Res<MultiSiteManager>,
    drag: Res<SliderDrag>,
    mut containers: Query<(&SliderContainer, &mut Node)>,
    mut current: Query<&mut Node, (With<EffectivePriceRow>, Without<SliderContainer>)>,
    mut fills: Query<
        (&SliderFill, &mut Node, &mut BackgroundColor),
        (
            Without<SliderContainer>,
            Without<EffectivePriceRow>,
            Without<Button>,
        ),
    >,
    mut tabs: Query<
        (
            &PriceTab,
            &Interaction,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let mode = site.service_strategy.pricing.mode;
    for (container, mut node) in &mut containers {
        let display = if container.0.visible(site) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for mut row in &mut current {
        let display = if mode == PricingMode::Flat {
            Display::None
        } else {
            Display::Flex
        };
        if row.display != display {
            row.display = display;
        }
    }
    for (tab, interaction, mut bg, mut edge) in &mut tabs {
        let active = C::PRICING_MODES[tab.0 as usize] == mode;
        bg.set_if_neq(BackgroundColor(if active {
            Color::srgb(0.08, 0.40, 0.36)
        } else if *interaction == Interaction::Hovered {
            Color::srgb(0.14, 0.22, 0.30)
        } else {
            STRIP
        }));
        edge.set_if_neq(BorderColor::all(if active { MINT } else { Color::NONE }));
    }
    #[cfg(feature = "v2")]
    let restricted = crate::ui::station_restriction(session.as_deref()).is_some();
    #[cfg(not(feature = "v2"))]
    let restricted = false;
    let rail_color = |control: C| {
        if restricted || control.allowed(site).is_err() {
            colors::TEXT_DISABLED
        } else {
            GOLD
        }
    };
    for (thumb, mut border) in &mut thumbs {
        border.set_if_neq(BorderColor::all(rail_color(thumb.0)));
    }
    for (fill, mut node, mut bg) in &mut fills {
        let control = fill.0;
        let pct = drag
            .0
            .as_ref()
            .filter(|d| d.control == control)
            .map_or_else(
                || control.fill_percent(site),
                |d| control.step_percent(site, d.step),
            );
        if node.width != percent(pct) {
            node.width = percent(pct);
        }
        bg.set_if_neq(BackgroundColor(rail_color(control)));
    }
}

pub(super) fn update_readings(
    sites: Res<MultiSiteManager>,
    drag: Res<SliderDrag>,
    clock: Res<GameClock>,
    mut values: Query<(&SliderValue, &mut Text, &mut TextColor)>,
    mut detail: Query<(&PriceDetail, &mut Text), Without<SliderValue>>,
    mut current: Query<
        &mut Text,
        (
            With<EffectivePriceLabel>,
            Without<SliderValue>,
            Without<PriceDetail>,
        ),
    >,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let preview = drag
        .0
        .as_ref()
        .and_then(|d| d.control.preview_step(site, d.step).ok());
    let (s, b) = preview
        .as_ref()
        .map_or((&site.service_strategy, &site.bess_state), |(s, b)| (s, b));
    let p = &s.pricing;
    for (setting, mut text, mut color) in &mut values {
        let c = setting.0;
        if !c.visible(site) {
            continue;
        }
        let value = match c {
            C::EnergyPrice => format!("${:.2}", p.flat.price_kwh),
            C::TouOffPeakPrice => format!("${:.2}", p.tou.off_peak_price),
            C::TouOnPeakPrice => format!("${:.2}", p.tou.on_peak_price),
            C::CostPlusMarkup => format!("{:.0}%", p.cost_plus.markup_pct),
            C::CostPlusFloor => format!("${:.2}", p.cost_plus.floor),
            C::CostPlusCeiling => format!("${:.2}", p.cost_plus.ceiling),
            C::SurgeBasePrice => format!("${:.2}", p.surge.base_price),
            C::SurgeMultiplier => format!("{:.1}x", p.surge.multiplier),
            C::SurgeThreshold => format!("{:.0}%", p.surge.threshold * 100.),
            C::IdleFee => format!("${:.2}", s.idle_fee_min),
            C::VideoAdPrice => format!("${:.2}/hr", s.ad_space_price_per_hour),
            C::PowerDensity => format!("{:.0}%", s.target_power_density * 100.),
            C::Maintenance => format!("${:.0}", s.maintenance_investment),
            C::SolarExportPolicy => s.solar_export_policy.display_name().into(),
            C::BessMode => b.mode.display_name().into(),
            C::PeakShaveThreshold => format!("{:.0}%", b.peak_shave_threshold * 100.),
            C::WarrantyTier => s.warranty_tier.display_name().into(),
            C::PricingMode => continue,
        };
        let tint = if c.allowed(site).is_err() {
            colors::TEXT_DISABLED
        } else if drag.0.as_ref().is_some_and(|d| d.control == c) {
            GOLD
        } else {
            MINT
        };
        color.set_if_neq(TextColor(tint));
        text.set_if_neq(Text::new(value));
    }
    let time = clock.game_time;
    let energy = &site.site_energy_config;
    let multiplier = site.grid_events.current_import_multiplier();
    let rate = p.price_at(energy, time, multiplier, site.charger_utilization);
    for mut text in &mut current {
        text.set_if_neq(Text::new(format!("${rate:.2}/kWh")));
    }
    for (label, mut text) in &mut detail {
        let value = match label {
            PriceDetail::Basis => match p.mode {
                PricingMode::Flat => continue,
                PricingMode::TouLinked => {
                    format!("{} now", energy.current_tou_period(time).display_name())
                }
                PricingMode::CostPlus => format!(
                    "Grid cost ${:.2}/kWh",
                    energy.current_rate(time) * multiplier
                ),
                PricingMode::DemandResponsive => {
                    format!("{:.1}% in use", site.charger_utilization * 100.)
                }
            },
            PriceDetail::Example => format!("${:.2}", rate * 30.),
            PriceDetail::Idle if s.idle_fee_min == 0. => "No fee after charging".to_owned(),
            PriceDetail::Idle => format!(
                "${:.2} for 5 minutes plugged in after charging",
                5. * s.idle_fee_min
            ),
            PriceDetail::Advertisers => format!(
                "{:.0}% chance of finding an advertiser",
                100. * s.advertiser_interest_probability()
            ),
        };
        text.set_if_neq(Text::new(value));
    }
}
