//! Real hit testing for the 3D upgrade gallery, including both ways in,
//! the two dependency chains, a repeatable boost, and a tight cash balance.
use super::super::{
    ViewMode,
    deck::Action,
    upgrades::{Control, Gallery, Group, Listing, Sheet},
};
use super::Run;
use UpgradeId::*;
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::{
    resources::*,
    ui::{self, SecondaryNav as Tab},
};
use std::path::PathBuf;

#[derive(Resource, Default)]
struct Probe {
    frame: usize,
    release: bool,
    pending: usize,
    before: f32,
    purchases: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Probe>()
        .add_systems(PreUpdate, input.before(InputSystems))
        .add_systems(Last, assert_state);
}

#[derive(Debug)]
enum Target {
    Manage,
    Bar(Tab),
    Subtab(Tab),
    Row(UpgradeId),
    Link(Control),
}

fn target(frame: usize) -> Option<Target> {
    use Control::*;
    use Target::*;
    Some(match frame {
        3 => Link(Preview(DemandBoost)),
        93 => Bar(Tab::BuildUpgrades),
        5 | 11 | 21 | 38 | 55 => Link(Back),
        7 => Row(DemandBoost),
        9 | 103 => Link(Install(DemandBoost)),
        13 => Row(Marketing),
        16 => Link(Install(Marketing)),
        19 => Link(Preview(DemandBoost)),
        23 => Link(Expand(Group::Security)),
        25 => Row(AgenticSoc),
        27 => Link(Preview(CyberFirewall)),
        30 => Link(Install(CyberFirewall)),
        33 => Link(Preview(AgenticSoc)),
        36 => Link(Install(AgenticSoc)),
        40 => Link(Expand(Group::Maintenance)),
        42 => Row(OemOptimize),
        44 => Link(Preview(OemDetect)),
        47 => Link(Install(OemDetect)),
        50 => Link(Preview(OemOptimize)),
        53 => Link(Install(OemOptimize)),
        57 => Link(Expand(Group::Power)),
        59 => Row(SmartLoadShedding),
        61 => Link(Install(SmartLoadShedding)),
        63 => Manage,
        65 => Bar(Tab::StrategyPricing),
        67 => Link(Preview(DynamicPricing)),
        69 => Link(Install(DynamicPricing)),
        72 => Link(Page(Tab::StrategyPricing)),
        76 => Subtab(Tab::StrategyPower),
        79 => Link(Preview(AdvancedPowerManagement)),
        82 => Link(Install(AdvancedPowerManagement)),
        85 => Link(Page(Tab::StrategyPower)),
        90 | 106 => Link(Close),
        97 => Row(DemandBoost),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    run: Res<Run>,
    mut test: ResMut<Probe>,
    mut game: ResMut<GameState>,
    mut sites: ResMut<MultiSiteManager>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut keys: MessageWriter<KeyboardInput>,
    layout: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&Action>,
            Option<&ui::SecondaryTabButton>,
            Option<&Control>,
            Has<Listing>,
        ),
        With<Button>,
    >,
) {
    if !run.capture {
        return;
    }
    test.frame += 1;
    let frame = test.frame;
    assert!(frame < 150, "upgrade playtest stalled");
    let (id, mut window) = window.into_inner();
    if frame == 95 {
        // Simulate the end of the first timed promotion with only $499 left.
        sites
            .active_site_mut()
            .unwrap()
            .site_upgrades
            .tick_demand_boost(DEMAND_BOOST_DURATION_SECS);
        let rent = game.cash - 499.;
        game.spend_rent(rent);
    }
    if frame == 100 {
        game.add_ad_revenue(1.);
    }
    test.before = game.cash;
    if std::mem::take(&mut test.release) {
        mouse.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window: id,
        });
    }
    if matches!(frame, 87 | 88 | 108 | 109 | 111 | 112) {
        let escape = frame >= 111;
        keys.write(KeyboardInput {
            key_code: if escape {
                KeyCode::Escape
            } else {
                KeyCode::KeyU
            },
            logical_key: if escape {
                Key::Escape
            } else {
                Key::Character("u".into())
            },
            state: if matches!(frame, 87 | 108 | 111) {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            repeat: false,
            window: id,
            text: None,
        });
    }
    let Some(request) = target(frame) else { return };
    let mut point = None;
    for (node, pose, visible, action, tab, control, row) in &layout {
        if !visible.get() || node.size().min_element() <= 0. {
            continue;
        }
        let hit = match request {
            Target::Manage => action == Some(&Action::Manage),
            Target::Bar(tab) => action == Some(&Action::Open(tab)),
            Target::Subtab(target) => tab.is_some_and(|t| t.tab == target),
            Target::Row(id) => row && control == Some(&Control::Preview(id)),
            Target::Link(link) => !row && control == Some(&link),
        };
        if hit {
            assert!(
                point.is_none(),
                "duplicate visible target {request:?} at {frame}"
            );
            let size = node.size() / window.scale_factor();
            let center = pose.translation / window.scale_factor();
            let rect = Rect::from_center_size(center, size);
            assert!(
                rect.min.cmpge(Vec2::ZERO).all() && rect.max.cmple(window.size()).all(),
                "{request:?} off screen at {frame}, rect={rect:?}, window={:?}",
                window.size()
            );
            point = Some(center);
        }
    }
    let pos = point.unwrap_or_else(|| panic!("missing {request:?} at {frame}"));
    window
        .bypass_change_detection()
        .set_cursor_position(Some(pos));
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: id,
    });
    test.release = true;
}

#[allow(clippy::too_many_arguments)]
fn assert_state(
    mut commands: Commands,
    mut test: ResMut<Probe>,
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    gallery: Query<(), With<Gallery>>,
    sheet: Query<(&ComputedNode, &UiGlobalTransform), With<Sheet>>,
    alerts: Query<(&ComputedNode, &UiGlobalTransform), With<ui::ToastNotification>>,
    rows: Query<(&ComputedNode, &UiGlobalTransform), With<Listing>>,
    offers: Query<(&Control, Option<&ui::UpgradeButton>)>,
    mut exit: MessageWriter<AppExit>,
) {
    let frame = test.frame;
    if frame == 0 {
        return;
    }
    let site = sites.active_site().unwrap();
    let up = &site.site_upgrades;
    let open = !gallery.is_empty();
    assert_eq!(
        open,
        mode.drawer && nav.secondary == Tab::BuildUpgrades,
        "drawer {frame}"
    );
    let mut expected = test.before;
    if let Some(Target::Link(Control::Install(id))) = target(frame) {
        expected -= SiteUpgrades::get_cost(id);
        test.purchases += 1;
        assert!(
            up.is_purchased(id) || (id == DemandBoost && up.is_demand_boost_active()),
            "purchase of {id:?} at {frame}"
        );
    }
    assert!(
        (game.cash - expected).abs() < 0.05,
        "purchase or preview at {frame} spent unexpected cash"
    );
    assert!(game.ledger.is_balanced() && game.ledger.verify_cash(game.cash).is_ok());
    let buy: Vec<_> = offers
        .iter()
        .filter_map(|(c, b)| {
            b.map(|b| {
                assert_eq!(c, &Control::Install(b.upgrade_id));
                b.upgrade_id
            })
        })
        .collect();
    if open {
        let (surface, position) = sheet.single().expect("one station upgrade sheet");
        let right = position.translation.x + surface.size().x / 2.;
        for (alert, pos) in &alerts {
            if alert.size().x > 0. {
                assert!(
                    pos.translation.x - alert.size().x / 2. > right,
                    "notification covers upgrade sheet at {frame}"
                );
            }
        }
        assert!(rows.iter().count() <= 3);
        if !rows.is_empty() {
            assert!(buy.is_empty());
        }
        let mut bounds: Vec<_> = rows
            .iter()
            .map(|(n, t)| Rect::from_center_size(t.translation, n.size()))
            .collect();
        bounds.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        assert!(
            bounds.windows(2).all(|w| w[1].min.y > w[0].max.y),
            "overlapping offers at {frame}"
        );
        assert!(buy.len() <= 1);
    }
    match frame {
        4 | 8 | 101 => assert_eq!(buy, [DemandBoost]),
        10 | 26 | 37 | 43 | 98 | 104 => assert!(open && buy.is_empty(), "disabled action {frame}"),
        20 => assert!((up.demand_multiplier() - 2.2).abs() < 0.01),
        28 => assert_eq!(buy, [CyberFirewall]),
        45 => assert_eq!(buy, [OemDetect]),
        68 => assert_eq!(buy, [DynamicPricing]),
        73 => assert_eq!(nav.secondary, Tab::StrategyPricing),
        86 => assert_eq!(nav.secondary, Tab::StrategyPower),
        88 | 109 => assert!(open),
        91 | 107 | 113 => assert!(!open),
        115.. if test.pending == 0 => {
            assert_eq!(test.purchases, 10);
            println!(
                "Verified nine station upgrades, real toolbar and pricing entry points, prerequisites, repeat promotion, cash gating and ledger."
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
    let name = match frame {
        2 => "toolbar",
        6 => "overview",
        8 => "demand",
        20 => "active",
        24 => "groups",
        26 => "prerequisite",
        37 => "security",
        52 => "maintenance",
        60 => "load",
        64 => "manage",
        66 => "pricing-link",
        68 => "pricing",
        78 => "power-link",
        81 => "power",
        98 => "shortfall",
        _ => return,
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/upgrades");
    std::fs::create_dir_all(&dir).unwrap();
    test.pending += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(dir.join(format!("{name}.png"))))
        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Probe>| test.pending -= 1);
}
