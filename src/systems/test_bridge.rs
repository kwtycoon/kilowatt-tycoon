//! Read-only test bridge for browser automation.
//!
//! Exposes game state and UI element positions to JavaScript via
//! `window.__kwtycoon_bridge`, updated each frame by a Bevy system.
//!
//! **This module never mutates game state or injects input events.**
//! All test interactions still go through real browser input (touch, mouse, keyboard).

use crate::ui::input::Button;
use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use serde::Serialize;
use wasm_bindgen::JsValue;

use crate::helpers::WorldProjection;
use crate::resources::{
    BuildState, BuildTool, GameClock, GameState, MultiSiteManager, SiteGrid, SiteState,
    TutorialState,
};
use crate::states::{AppState, DayEndScrollBody, KpiToggleButton};
use crate::ui::hud::SpeedButton;
use crate::ui::sidebar::rent_panel::{CarouselButton, RentCarouselState, RentSiteButton};
use crate::ui::sidebar::{BuildToolButton, PrimaryNav, SecondaryTabButton, StartDayButton};
use crate::ui::site_tabs::SiteTab;
use crate::ui::top_nav::PrimaryNavButton;
use crate::ui::tutorial::{TutorialNextButton, TutorialSkipButton};

#[derive(Serialize, Clone, Debug)]
struct ElementRect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Serialize, Clone, Debug, Default)]
struct BridgeSnapshot {
    app_state: String,
    perspective: bool,
    #[cfg(feature = "v2")]
    #[serde(skip_serializing_if = "Option::is_none")]
    light_clusters: Option<[u32; 3]>,
    hud_hidden: bool,
    sound: bool,
    music: &'static str,
    units: &'static str,
    tutorial_step: Option<String>,
    day_number: u32,
    cash: f32,
    gross_revenue: f32,
    operating_expenses: f32,
    game_time: f32,
    speed: crate::resources::GameSpeed,
    station_open: bool,
    traffic: Option<crate::resources::TrafficLevel>,
    feedback: Option<String>,
    #[cfg(feature = "v2")]
    inspector: BTreeMap<String, String>,
    #[cfg(feature = "v2")]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ledger: BTreeMap<String, String>,
    #[cfg(feature = "v2")]
    grid_limits: Option<String>,
    #[cfg(feature = "v2")]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    readings: BTreeMap<String, String>,
    unread: usize,
    notices: Vec<String>,
    #[cfg(feature = "v2")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    activity: Vec<NoticeSnapshot>,
    drive_bys: usize,
    drivers: usize,
    active_sessions: usize,
    active_kwh: f32,
    site_kw: f32,
    weather: kwt_engine::weather::Weather,
    weather_details: Option<String>,
    solar_kw: f32,
    battery_kwh: f64,
    export_kw: f32,
    sessions_completed: i32,
    energy_kwh: f32,
    selected_build_tool: Option<String>,
    day_end_scroll_y: Option<f32>,
    num_owned_sites: usize,
    viewed_site_id: Option<u32>,
    carousel_index: usize,
    // Stable key order keeps identical frames byte-for-byte equal so we
    // can skip rebuilding the JS object when the game is idle.
    elements: BTreeMap<String, ElementRect>,
}

#[cfg(feature = "v2")]
#[derive(Serialize, Clone, Debug)]
struct NoticeSnapshot {
    sequence: u64,
    station: Option<String>,
    title: String,
    detail: String,
    unread: bool,
}

#[derive(Resource, Default)]
pub struct TestBridgeState {
    json: String,
}

fn push_to_window(json: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Ok(parsed) = js_sys::JSON::parse(json) else {
        return;
    };
    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__kwtycoon_bridge"), &parsed);
}

/// Convert a UI node's `UiGlobalTransform` + `ComputedNode` into a CSS-pixel rect.
///
/// Both `UiGlobalTransform.translation` and `ComputedNode::size()` are in
/// physical pixels. Playwright operates in CSS pixels, so we divide both by
/// the window DPR (`camera.target_scaling_factor()`).
///
/// This ensures the rect is a true CSS bounding box, which matters when
/// tests click at OFFSETS within a container (e.g. carousel buttons within
/// the rent panel). Using `inverse_scale_factor` (1 / (DPR * UiScale))
/// for size would produce Val::Px units -- correct for center clicks but
/// wrong for offset calculations on viewports with UiScale != 1.
fn to_rect(ugt: &UiGlobalTransform, cn: &ComputedNode, dpr: f32) -> ElementRect {
    let cx = ugt.translation.x / dpr;
    let cy = ugt.translation.y / dpr;
    // Layout precedes UI transforms. Include inherited scale and rotation
    // when reporting the visible bounds of each control.
    let [w, h] = (ugt.matrix2.abs() * cn.size() / dpr).to_array();
    ElementRect {
        x: cx - w / 2.0,
        y: cy - h / 2.0,
        width: w,
        height: h,
    }
}

/// World gestures use screen-space handles that deliberately ignore UI
/// picking. Publish their actual bounds without turning them into buttons.
#[derive(Component)]
pub struct DragHandle(pub &'static str);

/// Bundled UI element queries to keep the system under Bevy's 16-param limit.
#[derive(SystemParam)]
pub struct UiElementQueries<'w, 's> {
    #[cfg(feature = "v2")]
    site_lights: Query<
        'w,
        's,
        &'static bevy::light::cluster::Clusters,
        With<crate::helpers::SiteProjection>,
    >,
    weather_details: Query<
        'w,
        's,
        (
            &'static Text,
            &'static InheritedVisibility,
            &'static ComputedNode,
        ),
        With<crate::ui::TemperatureTooltip>,
    >,
    #[cfg(feature = "v2")]
    named_text: Query<
        'w,
        's,
        (
            &'static Name,
            &'static Text,
            &'static InheritedVisibility,
            &'static ComputedNode,
        ),
    >,
    named_buttons: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static Name,
            &'static InheritedVisibility,
        ),
        With<Button>,
    >,
    drag_handles: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static DragHandle,
            &'static InheritedVisibility,
        ),
    >,
    next_btns: Query<
        'w,
        's,
        (&'static UiGlobalTransform, &'static ComputedNode),
        With<crate::states::NextButton>,
    >,
    start_btns: Query<
        'w,
        's,
        (&'static UiGlobalTransform, &'static ComputedNode),
        With<crate::states::StartButton>,
    >,
    tut_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            Option<&'static TutorialNextButton>,
        ),
        Or<(With<TutorialNextButton>, With<TutorialSkipButton>)>,
    >,
    start_day:
        Query<'w, 's, (&'static UiGlobalTransform, &'static ComputedNode), With<StartDayButton>>,
    speed_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static SpeedButton,
        ),
    >,
    day_end_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            Option<&'static crate::states::DayEndContinueButton>,
            Option<&'static KpiToggleButton>,
        ),
        Or<(
            With<crate::states::DayEndContinueButton>,
            With<KpiToggleButton>,
        )>,
    >,
    build_tool_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static BuildToolButton,
        ),
    >,
    secondary_tabs: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static SecondaryTabButton,
        ),
    >,
    scroll_body: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static ScrollPosition,
        ),
        With<DayEndScrollBody>,
    >,
    nav_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static PrimaryNavButton,
        ),
    >,
    carousel_btns: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static CarouselButton,
        ),
    >,
    rent_btns:
        Query<'w, 's, (&'static UiGlobalTransform, &'static ComputedNode), With<RentSiteButton>>,
    rent_panel: Query<
        'w,
        's,
        (&'static UiGlobalTransform, &'static ComputedNode),
        With<crate::ui::sidebar::rent_panel::RentPanel>,
    >,
    site_tabs: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static SiteTab,
        ),
    >,
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<TestBridgeState>()
        .init_resource::<RentCarouselState>()
        .add_systems(Last, update_test_bridge);
}

/// Bevy system that collects game state and element positions each frame,
/// then writes the result to `window.__kwtycoon_bridge` as a JS object.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_test_bridge(
    app_state: Res<State<AppState>>,
    (feedback, history): (
        Option<Res<crate::ui::ControlFeedback>>,
        Query<&crate::ui::NoticeHistory>,
    ),
    (sound, music, units): (
        Res<crate::audio::SoundEnabled>,
        Res<crate::audio::MusicVolume>,
        Res<crate::resources::UnitSystem>,
    ),
    tutorial: Res<TutorialState>,
    (game_clock, environment): (Res<GameClock>, Res<crate::resources::EnvironmentState>),
    game_state: Res<GameState>,
    build_state: Res<BuildState>,
    guide: Res<crate::ui::PlacementGuide>,
    multi_site: Res<MultiSiteManager>,
    carousel: Res<RentCarouselState>,
    mut bridge: ResMut<TestBridgeState>,
    ui: UiElementQueries,
    hud: Query<&Camera, With<IsDefaultUiCamera>>,
    world_camera: WorldProjection,
    drivers: Query<&crate::components::Driver>,
    drive_bys: Query<(), With<super::AmbientVehicle>>,
) {
    let view = world_camera.active();
    let dpr = view
        .as_ref()
        .and_then(|view| view.camera.target_scaling_factor())
        .unwrap_or(1.0);
    let (active_sessions, active_kwh) = drivers
        .iter()
        .filter(|d| d.state == crate::components::DriverState::Charging)
        .fold((0, 0.), |(n, kwh), d| (n + 1, kwh + d.charge_received_kwh));
    let history = history.single().ok();
    // Inspect the text in the rendered panels. A host snapshot can be newer
    // than the visit, balance or grid limit currently painted for the player.
    #[cfg(feature = "v2")]
    let (inspector, ledger, grid_limits, readings) = {
        let mut readings = BTreeMap::new();
        let mut inspector = BTreeMap::new();
        let mut ledger = BTreeMap::new();
        let mut grid_limits = None;
        for (name, text, visible, node) in &ui.named_text {
            if !visible.get() || node.is_empty() {
                continue;
            }
            if let Some(key) = name.strip_prefix("Inspector/") {
                inspector.insert(key.to_owned(), text.0.clone());
            } else if let Some(key) = name.strip_prefix("Ledger/") {
                ledger.insert(key.to_owned(), text.0.clone());
            } else if let Some(key) = name.strip_prefix("Reading/") {
                readings.insert(key.to_owned(), text.0.clone());
            } else if name.as_str() == "Grid import limits" {
                grid_limits = Some(text.0.clone());
            }
        }
        (inspector, ledger, grid_limits, readings)
    };
    let mut snapshot = BridgeSnapshot {
        feedback: feedback.and_then(|f| f.text()),
        #[cfg(feature = "v2")]
        inspector,
        #[cfg(feature = "v2")]
        ledger,
        #[cfg(feature = "v2")]
        grid_limits,
        #[cfg(feature = "v2")]
        readings,
        unread: history.map_or(0, |h| h.unread()),
        #[cfg(feature = "v2")]
        activity: history.map_or_else(Vec::new, |history| {
            history
                .recent()
                .iter()
                .filter_map(|notice| {
                    Some(NoticeSnapshot {
                        sequence: notice.sequence?,
                        station: notice.station.clone(),
                        title: notice.title.clone(),
                        detail: notice.detail.clone(),
                        unread: notice.unread,
                    })
                })
                .take(12)
                .collect()
        }),
        notices: history.map_or_else(Vec::new, |h| {
            h.recent().iter().take(8).map(|n| n.title.clone()).collect()
        }),
        app_state: format!("{:?}", *app_state.get()),
        perspective: view.as_ref().is_some_and(|view| view.site.is_some()),
        #[cfg(feature = "v2")]
        light_clusters: ui
            .site_lights
            .single()
            .ok()
            .map(|c| c.dimensions.to_array()),
        // The browser's protocol tab must leave the service controls clear.
        hud_hidden: game_clock.in_service() || hud.iter().any(|camera| !camera.is_active),
        sound: sound.0,
        music: music.label(),
        units: units.label(),
        tutorial_step: tutorial.current_step.map(|s| format!("{s:?}")),
        day_number: game_clock.day,
        cash: game_state.cash,
        gross_revenue: game_state.ledger.gross_revenue_f32(),
        operating_expenses: game_state.ledger.total_opex_f32(),
        game_time: game_clock.game_time,
        speed: game_clock.speed,
        station_open: build_state.is_open,
        traffic: multi_site
            .active_site()
            .map(|site| site.demand_state.traffic),
        drive_bys: drive_bys.iter().len(),
        drivers: drivers.iter().len(),
        active_sessions,
        active_kwh,
        site_kw: multi_site
            .active_site()
            .map_or(0., |site| site.grid_import.vehicle_kw),
        weather: environment.weather,
        weather_details: ui
            .weather_details
            .iter()
            .find(|(_, visible, node)| visible.get() && !node.is_empty())
            .map(|(text, _, _)| text.0.clone()),
        solar_kw: multi_site
            .active_site()
            .map_or(0., |site| site.solar_state.current_generation_kw),
        battery_kwh: multi_site
            .active_site()
            .map_or(0., |site| site.bess_state.stored_kwh()),
        export_kw: multi_site
            .active_site()
            .map_or(0., |site| site.grid_import.export_kw),
        sessions_completed: game_state.sessions_completed,
        energy_kwh: game_state.total_energy_delivered_kwh,
        selected_build_tool: if build_state.selected_tool != BuildTool::Select {
            Some(format!("{:?}", build_state.selected_tool))
        } else {
            None
        },
        day_end_scroll_y: None,
        num_owned_sites: multi_site.owned_sites.len(),
        viewed_site_id: multi_site.viewed_site_id.map(|id| id.0),
        carousel_index: carousel.current_index,
        elements: BTreeMap::new(),
    };

    // The two renderers can have separate buttons for the same action.
    // Never let a collapsed copy replace the visible control's bounds.
    for (ugt, cn, name, visible) in &ui.named_buttons {
        if visible.get() && !cn.is_empty() {
            snapshot
                .elements
                .insert(format!("Button_{name}"), to_rect(ugt, cn, dpr));
        }
    }
    for (ugt, cn, handle, visible) in &ui.drag_handles {
        if visible.get() && !cn.is_empty() {
            snapshot
                .elements
                .insert(handle.0.into(), to_rect(ugt, cn, dpr));
        }
    }

    // Character setup buttons
    for (ugt, cn) in &ui.next_btns {
        snapshot
            .elements
            .insert("NextButton".into(), to_rect(ugt, cn, dpr));
    }
    for (ugt, cn) in &ui.start_btns {
        snapshot
            .elements
            .insert("StartButton".into(), to_rect(ugt, cn, dpr));
    }

    // Tutorial buttons (combined query, discriminated by marker presence)
    for (ugt, cn, is_next) in &ui.tut_btns {
        if cn.is_empty() {
            continue;
        }
        let name = if is_next.is_some() {
            "TutorialNextButton"
        } else {
            "TutorialSkipButton"
        };
        snapshot.elements.insert(name.into(), to_rect(ugt, cn, dpr));
    }

    // HUD buttons
    for (ugt, cn) in &ui.start_day {
        if cn.is_empty() {
            continue;
        }
        snapshot
            .elements
            .insert("StartDayButton".into(), to_rect(ugt, cn, dpr));
    }
    for (ugt, cn, speed) in &ui.speed_btns {
        if cn.is_empty() {
            continue;
        }
        let name = match speed.0 {
            crate::resources::GameSpeed::Normal => "SpeedButton_Normal",
            crate::resources::GameSpeed::Fast => "SpeedButton_Fast",
            crate::resources::GameSpeed::Paused => "SpeedButton_Paused",
            crate::resources::GameSpeed::Service => "SpeedButton_Service",
            crate::resources::GameSpeed::RealTime => "SpeedButton_RealTime",
        };
        snapshot.elements.insert(name.into(), to_rect(ugt, cn, dpr));
    }
    for (ugt, cn, is_continue, is_kpi_toggle) in &ui.day_end_btns {
        if is_continue.is_some() {
            snapshot
                .elements
                .insert("DayEndContinueButton".into(), to_rect(ugt, cn, dpr));
        }
        if is_kpi_toggle.is_some() {
            snapshot
                .elements
                .insert("KpiToggleButton".into(), to_rect(ugt, cn, dpr));
        }
    }

    // Build tool buttons
    for (ugt, cn, tool) in &ui.build_tool_btns {
        let name = format!("BuildTool_{:?}", tool.tool);
        snapshot.elements.insert(name, to_rect(ugt, cn, dpr));
    }

    // Secondary navigation tabs for the current section
    for (ugt, cn, tab) in &ui.secondary_tabs {
        let name = format!("SubTab_{}", tab.tab.display_name());
        snapshot.elements.insert(name, to_rect(ugt, cn, dpr));
    }

    // Day-end scroll body
    for (ugt, cn, scroll_pos) in &ui.scroll_body {
        snapshot
            .elements
            .insert("DayEndScrollBody".into(), to_rect(ugt, cn, dpr));
        snapshot.day_end_scroll_y = Some(scroll_pos.y);
    }

    // Primary navigation buttons
    for (ugt, cn, nav_btn) in &ui.nav_btns {
        let name = match nav_btn.nav {
            PrimaryNav::Rent => "NavButton_Rent",
            PrimaryNav::Build => "NavButton_Build",
            PrimaryNav::Upgrades => "NavButton_Upgrades",
            PrimaryNav::Strategy => "NavButton_Strategy",
            PrimaryNav::Stats => "NavButton_Stats",
        };
        snapshot.elements.insert(name.into(), to_rect(ugt, cn, dpr));
    }

    // Rent panel carousel buttons
    for (ugt, cn, carousel) in &ui.carousel_btns {
        let name = match carousel {
            CarouselButton::Previous => "CarouselButton_Previous",
            CarouselButton::Next => "CarouselButton_Next",
        };
        snapshot.elements.insert(name.into(), to_rect(ugt, cn, dpr));
    }

    // Rent panel container (for debugging layout)
    for (ugt, cn) in &ui.rent_panel {
        snapshot
            .elements
            .insert("RentPanel".into(), to_rect(ugt, cn, dpr));
    }

    // Rent site button
    for (ugt, cn) in &ui.rent_btns {
        snapshot
            .elements
            .insert("RentSiteButton".into(), to_rect(ugt, cn, dpr));
    }

    // Site switcher tabs (sorted by SiteId for stable indexing)
    {
        let mut tabs: Vec<_> = ui.site_tabs.iter().collect();
        tabs.sort_by_key(|(_, _, tab)| tab.site_id);
        for (i, (ugt, cn, tab)) in tabs.iter().enumerate() {
            snapshot
                .elements
                .insert(format!("SiteTab_{i}"), to_rect(ugt, cn, dpr));
            // Multiple sites can use the same template and display name.
            if !cn.is_empty() {
                snapshot.elements.insert(
                    format!("VisitSite_{}", tab.site_id.0),
                    to_rect(ugt, cn, dpr),
                );
            }
        }
    }

    // Grid placement hints: expose valid charger/transformer positions as
    // screen-space rects in CSS pixels so Playwright can click them.
    // `world_to_viewport` already returns logical (CSS) window coordinates.
    if let Some(camera) = view {
        if let Some(site) = multi_site.active_site() {
            add_placement_hints(
                &mut snapshot.elements,
                site,
                &guide,
                build_state.selected_tool,
                &camera,
            );
        }
    }

    if let Ok(json) = serde_json::to_string(&snapshot) {
        if json != bridge.json {
            push_to_window(&json);
            bridge.json = json;
        }
    }
}

/// Project the same targets the player can select. Camera tests also use
/// free pads as stationary landmarks while no tool is selected.
fn add_placement_hints(
    elements: &mut BTreeMap<String, ElementRect>,
    site: &SiteState,
    guide: &crate::ui::PlacementGuide,
    tool: BuildTool,
    camera: &crate::helpers::WorldView,
) {
    let offset = site.world_offset();
    let mut project = |name: String, x: i32, y: i32, height: f32| {
        let world = SiteGrid::grid_to_world(x, y) + offset;
        if let Some(css) = camera.screen(world.extend(0.), height) {
            elements.insert(
                name,
                ElementRect {
                    x: css.x - 10.,
                    y: css.y - 10.,
                    width: 20.,
                    height: 20.,
                },
            );
        }
    };
    let grid = &site.grid;
    let mut i = 0;
    for ((x, y), tile) in grid.iter_tiles() {
        if tile.charger_type.is_some() {
            project(format!("Cabinet_{x}_{y}"), x, y, 1.);
        } else if tile.content.is_parking()
            && let Ok((x, y)) = grid.free_charger_pad(x, y)
        {
            project(format!("PlacementHint_Charger_{i}"), x, y, 0.);
            i += 1;
        }
    }
    // Target legal cells by coordinate so the same lot can be built using
    // mouse and touch independently of iteration order and camera position.
    for (i, &(x, y)) in guide.anchors(site, tool).iter().enumerate() {
        project(format!("BuildTarget_{x}_{y}"), x, y, 0.);
        if tool.is_transformer() {
            project(format!("PlacementHint_Transformer_{i}"), x, y, 0.);
        }
    }
    if tool == BuildTool::Sell {
        for (i, unit) in grid.transformers.iter().enumerate() {
            let (x, y) = unit.pos;
            if grid.sale_target(x, y).is_some() {
                project(format!("SaleHint_Transformer_{i}"), x, y, 0.);
            }
        }
    }
}
