//! World-anchored energy readouts. Only active EVSE badges in Select mode
//! consume input. Placement, selling, and ordinary meters remain pass-through.
use super::{
    Scene,
    management::{self, EnergyView},
    power_map::{IDLE, Readouts},
};
use bevy::{prelude::*, ui::FocusPolicy};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Transformer},
    helpers::WorldProjection,
    resources::*,
    states::{AppState, SetupStep},
};

#[derive(Component)]
pub(super) struct ChargerBadge(pub Entity);

#[derive(Component)]
pub(super) struct Meter(Entity);
#[derive(Component)]
pub(super) struct MeterText;
#[derive(Default)]
pub(super) struct Pool(Vec<Entity>);

// Reset interaction whenever a frame changes owners. A press made on one
// cabinet must never be replayed on a different one after the pool shifts.
fn set_target(commands: &mut Commands, entity: Entity, target: Option<Entity>) {
    let mut frame = commands.entity(entity);
    if let Some(charger) = target {
        frame.insert((
            ChargerBadge(charger),
            Interaction::None,
            FocusPolicy::Block,
            Pickable::default(),
        ));
    } else {
        frame
            .remove::<(ChargerBadge, Interaction)>()
            .insert((FocusPolicy::Pass, Pickable::IGNORE));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn labels(
    In(mut occupied): In<Vec<Rect>>,
    mut commands: Commands,
    mut pool: Local<Pool>,
    mut frames: Query<(
        &Meter,
        &mut Node,
        &mut BorderColor,
        &mut BackgroundColor,
        Option<&ChargerBadge>,
        Option<&Interaction>,
    )>,
    mut labels: Query<(&mut Text, &mut TextColor), With<MeterText>>,
    mode: Res<EnergyView>,
    camera_mode: Res<super::ViewMode>,
    build: Res<BuildState>,
    readouts: Res<Readouts>,
    ui: Res<UiScale>,
    scene: Res<Scene>,
    camera: WorldProjection,
    sites: Res<MultiSiteManager>,
    (transformers, chargers): (Query<&Transformer>, Query<(&Charger, &BelongsToSite)>),
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    assets: Res<AssetServer>,
) {
    let mut count = 0;
    if scene.active
        && !camera_mode.follow.enabled
        && camera_mode.detail.is_none()
        && camera_mode.photo.is_none()
        && scene.site == sites.viewed_site_id
        && setup.is_none()
        && *state.get() == AppState::Playing
        && let Some(site) = sites.active_site()
        && let Some(view) = camera.active()
        && view.site.is_some()
    {
        let clip = management::playable_rect(&view, ui.0.max(0.01));
        let mut label = |world: Vec2,
                         h: f32,
                         text: String,
                         tint: Color,
                         selected: bool,
                         target: Option<Entity>| {
            let Some(pos) = view.overlay(world.extend(0.), 0., h) else {
                return;
            };
            let width = (text.chars().count() as f32 * 7. + 16.).clamp(62., 180.);
            let Some(min) = place(pos, width, clip, &mut occupied) else {
                return;
            };
            let (border, background) = if mode.open {
                let stroke = if selected {
                    Color::srgb_u8(255, 196, 66)
                } else {
                    tint.with_alpha(0.47)
                };
                (stroke, Color::srgba(0.036, 0.078, 0.132, 0.96))
            } else {
                (Color::NONE, Color::srgba(0.045, 0.065, 0.09, 0.88))
            };
            let node = Node {
                position_type: PositionType::Absolute,
                left: px(min.x),
                top: px(min.y),
                width: px(width),
                height: px(23),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(if mode.open { 1. } else { 0. })),
                ..default()
            };
            if let Some(&entity) = pool.0.get(count) {
                if let Ok((meter, mut layout, mut stroke, mut bg, badge, interaction)) =
                    frames.get_mut(entity)
                {
                    layout.set_if_neq(node);
                    let hover = if badge.map(|b| b.0) != target {
                        set_target(&mut commands, entity, target);
                        false
                    } else {
                        target.is_some() && interaction.is_some_and(|i| *i != Interaction::None)
                    };
                    let (border, background) = if hover {
                        (Color::WHITE, Color::srgb_u8(21, 68, 76))
                    } else {
                        (border, background)
                    };
                    stroke.set_if_neq(BorderColor::all(border));
                    bg.set_if_neq(BackgroundColor(background));
                    if let Ok((mut value, mut color)) = labels.get_mut(meter.0) {
                        if value.0 != text {
                            value.0 = text;
                        }
                        color.set_if_neq(TextColor(if hover { Color::WHITE } else { tint }));
                    }
                }
            } else {
                let value = commands
                    .spawn((
                        MeterText,
                        Text::new(text),
                        TextLayout::default().with_justify(Justify::Center),
                        TextFont {
                            font: assets.load("kw://v2/art/Lato-Bold.ttf").into(),
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(tint),
                        FocusPolicy::Pass,
                        Pickable::IGNORE,
                    ))
                    .id();
                let frame = commands
                    .spawn((
                        Meter(value),
                        Node {
                            border_radius: BorderRadius::all(px(5)),
                            ..node
                        },
                        BorderColor::all(border),
                        BackgroundColor(background),
                        FocusPolicy::Pass,
                        Pickable::IGNORE,
                    ))
                    .add_child(value)
                    .id();
                if target.is_some() {
                    set_target(&mut commands, frame, target);
                }
                pool.0.push(frame);
            }
            count += 1;
        };
        if mode.open {
            // Prioritize a selected charger when the camera is zoomed out.
            for badge in readouts
                .0
                .iter()
                .filter(|r| r.selected)
                .chain(readouts.0.iter().filter(|r| !r.selected))
            {
                label(
                    badge.world,
                    badge.height,
                    badge.text.clone(),
                    badge.color,
                    badge.selected,
                    badge
                        .charger
                        .filter(|_| build.selected_tool == BuildTool::Select),
                );
            }
        } else {
            ordinary(site, &transformers, &chargers, |p, h, t, c| {
                label(site.world_offset() + p, h, t, c, false, None)
            });
        }
    }
    for entity in pool.0.drain(count..) {
        commands.entity(entity).try_despawn();
    }
}

// Keep the badge on its equipment. If its ideal position is already taken,
// stagger by one row at most, then omit the lower-priority readout.
fn place(pos: Vec2, width: f32, clip: Option<Rect>, occupied: &mut Vec<Rect>) -> Option<Vec2> {
    for dy in [0., -26., 26.] {
        let min = pos + vec2(-width * 0.5, dy - 23.);
        let max = min + vec2(width, 23.);
        if let Some(clip) = clip
            && !(clip.contains(min) && clip.contains(max))
        {
            continue;
        }
        if occupied
            .iter()
            .any(|r| r.min.cmplt(max).all() && min.cmplt(r.max).all())
        {
            continue;
        }
        occupied.push(Rect::from_corners(min - 2., max + 2.));
        return Some(min);
    }
    None
}

fn battery_label(pct: f32, kw: f32) -> String {
    if kw.abs() <= IDLE {
        format!("{pct:.0}%   Idle")
    } else if kw.abs() < 1. {
        format!("{pct:.0}%   {kw:+.1} kW")
    } else {
        format!("{pct:.0}%   {kw:+.0} kW")
    }
}

fn ordinary(
    site: &SiteState,
    transformers: &Query<&Transformer>,
    chargers: &Query<(&Charger, &BelongsToSite)>,
    mut label: impl FnMut(Vec2, f32, String, Color),
) {
    let amber = Color::srgb(1., 0.80, 0.3);
    let green = Color::srgb(0.38, 0.97, 0.77);
    let red = Color::srgb(1., 0.36, 0.26);
    let fraction = site.solar_state.current_generation_kw / site.grid.total_solar_kw.max(1.);
    for &(x, y) in &site.grid.solar_positions {
        let kw = BuildTool::SolarCanopy.capacity_info().unwrap().0 * fraction;
        label(
            SiteGrid::multi_tile_center(x, y, StructureSize::ThreeByTwo),
            3.2,
            format!("Solar  {kw:.1} kW"),
            amber,
        );
    }
    for canopy in &site.grid.photovoltaic_canopies {
        // A fault marker or repair bar already occupies this roof. Keep
        // its hit area clear, including on small screens and joined rows.
        if chargers.iter().any(|(c, owner)| {
            owner.site_id == site.id
                && (c.connectors.service || c.current_fault.is_some() && c.fault_is_detected)
                && c.grid_position
                    .is_some_and(|pad| canopy.covered_charger_positions.contains(&pad))
        }) {
            continue;
        }
        let (x, y) = canopy.footprint_anchor();
        let (w, d) = canopy.footprint_dimensions();
        let kw = canopy.installed_kw_peak * fraction;
        label(
            SiteGrid::footprint_center(x, y, w, d),
            4.55,
            format!("PV  {kw:.1} kW"),
            amber,
        );
    }
    for &(x, y) in &site.grid.battery_positions {
        let b = &site.bess_state;
        let pct = b.soc_percent();
        label(
            SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo),
            3.5,
            battery_label(pct, -b.current_power_kw),
            if pct < 20. { red } else { green },
        );
    }
    for t in transformers {
        if t.site_id != site.id {
            continue;
        }
        let (x, y) = t.grid_pos;
        label(
            SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo),
            4.3,
            if t.on_fire {
                "On fire".into()
            } else if t.destroyed {
                "Destroyed".into()
            } else {
                format!("{:.0}%   {:.0} °C", t.load_percentage(), t.current_temp_c)
            },
            if t.on_fire || t.is_critical() || t.destroyed {
                red
            } else if t.is_warning() {
                amber
            } else {
                Color::WHITE
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_distinguishes_idle_from_a_small_real_flow() {
        assert_eq!(battery_label(50., -0.), "50%   Idle");
        assert_eq!(battery_label(50., 0.2), "50%   +0.2 kW");
        assert_eq!(battery_label(50., -100.), "50%   -100 kW");
    }

    #[test]
    fn recycling_a_badge_drops_its_old_press_and_releases_input() {
        let mut world = World::new();
        let first = world.spawn_empty().id();
        let second = world.spawn_empty().id();
        let frame = world
            .spawn((ChargerBadge(first), Interaction::Pressed))
            .id();
        set_target(&mut world.commands(), frame, Some(second));
        world.flush();
        assert_eq!(world.get::<ChargerBadge>(frame).unwrap().0, second);
        assert_eq!(world.get::<Interaction>(frame), Some(&Interaction::None));
        set_target(&mut world.commands(), frame, None);
        world.flush();
        assert!(world.get::<ChargerBadge>(frame).is_none());
        assert!(world.get::<Interaction>(frame).is_none());
        assert!(!world.get::<Pickable>(frame).unwrap().should_block_lower);
    }

    #[test]
    fn energy_badges_stagger_inside_playable_area() {
        let area = Some(Rect::from_corners(Vec2::ZERO, Vec2::splat(140.)));
        let mut used = Vec::new();
        let mut badge = |x| place(vec2(x, 70.), 72., area, &mut used);
        assert!(badge(110.).is_none());
        assert_eq!(badge(70.), Some(vec2(34., 47.)));
        assert_eq!(badge(70.), Some(vec2(34., 21.)));
        assert_eq!(badge(70.), Some(vec2(34., 73.)));
        assert!(badge(70.).is_none());
    }
}
