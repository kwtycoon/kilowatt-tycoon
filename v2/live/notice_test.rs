//! Deterministic version of the two simultaneous unlocks and $500 demand
//! charge. Use the real HUD, input route, render assets and modal controls.
use super::Run;
use bevy::{
    input::{ButtonState, InputSystems, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::ui::input::Button;
use kilowatt_tycoon::{
    events::{AchievementUnlockedEvent, DemandBurdenEvent},
    resources::{AchievementKind::*, AchievementState, GameState, MultiSiteManager},
    ui::{self, RecordsPage},
};

#[derive(Resource, Default)]
struct Probe {
    frame: usize,
    down: bool,
    pending: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Probe>()
        .add_systems(
            PreUpdate,
            input.before(InputSystems).run_if(super::capturing),
        )
        .add_systems(Last, check.run_if(super::capturing));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    run: Res<Run>,
    mut probe: ResMut<Probe>,
    mut commands: Commands,
    mut awards: ResMut<AchievementState>,
    mut game: ResMut<GameState>,
    mut sites: ResMut<MultiSiteManager>,
    mut unlocks: MessageWriter<AchievementUnlockedEvent>,
    mut warnings: MessageWriter<DemandBurdenEvent>,
    mut history: Single<&mut ui::NoticeHistory>,
    notices: Query<Entity, With<ui::ToastNotification>>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut click: MessageWriter<MouseButtonInput>,
    buttons: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            Option<&Name>,
            Has<ui::AchievementCloseButton>,
            Entity,
        ),
        With<Button>,
    >,
    parents: Query<&ChildOf>,
    sheets: Query<(), With<ui::AchievementModalUI>>,
) {
    if !run.capture {
        return;
    }
    probe.frame += 1;
    let frame = probe.frame;
    if frame == 1 {
        for entity in &notices {
            commands.entity(entity).try_despawn();
        }
        **history = default();
    }
    if frame == 3 {
        let site = sites.active_site_mut().unwrap();
        site.site_upgrades.has_advanced_power_management = true;
        site.service_strategy.target_power_density = 1.;
        warnings.write(DemandBurdenEvent {
            site_id: site.id,
            demand_charge: 500.,
            peak_kw: 1000.,
        });
        for kind in [PlugAndPlay, LemonadeStand] {
            awards.unlock(kind);
            unlocks.write(AchievementUnlockedEvent { kind });
        }
    }
    if frame == 28 {
        game.total_energy_delivered_kwh = 451.7;
    }
    let (id, mut window) = window.into_inner();
    if std::mem::take(&mut probe.down) {
        click.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window: id,
        });
    }
    let (target, in_sheet) = match frame {
        15 => ("View Plug & Play", false),
        25 => ("1.21 Gigawatts!", true),
        32 | 61 => ("Close", true),
        39 => ("Set charging power to 80%", false),
        49 => ("Notifications", false),
        54 => ("Lemonade Stand", true),
        _ => return,
    };
    let point = buttons
        .iter()
        .find_map(|(node, pose, name, close, entity)| {
            let hit = if target == "Close" {
                close
            } else {
                name.is_some_and(|s| s.as_str() == target)
            };
            (hit && !node.is_empty()
                && in_sheet == parents.iter_ancestors(entity).any(|p| sheets.contains(p)))
            .then_some(pose.translation / window.scale_factor())
        })
        .unwrap_or_else(|| panic!("missing notification button {target} at {frame}"));
    window
        .bypass_change_detection()
        .set_cursor_position(Some(point));
    click.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: id,
    });
    probe.down = true;
}

#[allow(clippy::too_many_arguments)]
fn check(
    mut probe: ResMut<Probe>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    state: Res<ui::AchievementModalState>,
    sites: Res<MultiSiteManager>,
    history: Single<&ui::NoticeHistory>,
    visible: Query<(&ComputedNode, &Name), With<ui::ToastNotification>>,
    labels: Query<&Text>,
) {
    let showing = |name: &str| {
        visible
            .iter()
            .any(|(node, title)| !node.is_empty() && title.as_str() == name)
    };
    let frame = probe.frame;
    assert!(frame < 120, "notification test did not finish");
    let still = match frame {
        13 => {
            assert!(showing("$500/day at 1,000 kW") && showing("Plug & Play"));
            assert!(!showing("Lemonade Stand"));
            assert_eq!(history.unread(), 3);
            "unlock"
        }
        23 => {
            assert!(state.is_open && state.page == RecordsPage::Badge(PlugAndPlay));
            assert!(!showing("Plug & Play"));
            "collection"
        }
        29 => {
            assert_eq!(state.page, RecordsPage::Badge(OnePointTwentyOneGigawatts));
            assert!(labels.iter().any(|text| text.as_str() == "451 / 1,000 kWh"));
            "goal"
        }
        37 => {
            assert!(!state.is_open && showing("Lemonade Stand") && !showing("Plug & Play"));
            "second"
        }
        46 => {
            assert_eq!(
                sites
                    .active_site()
                    .unwrap()
                    .service_strategy
                    .target_power_density,
                0.8
            );
            "confirmation"
        }
        52 => {
            assert!(state.is_open && state.page == RecordsPage::Notifications);
            assert_eq!(history.unread(), 0);
            "history"
        }
        59 => {
            assert_eq!(state.page, RecordsPage::Badge(LemonadeStand));
            "earned"
        }
        66.. if probe.pending == 0 => {
            assert!(!state.is_open);
            println!(
                "Verified queued achievements, demand action, progress, bell, history and close."
            );
            exit.write(AppExit::Success);
            return;
        }
        _ => return,
    };
    probe.pending += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still("notices", format!("{still}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut probe: ResMut<Probe>| probe.pending -= 1);
}
