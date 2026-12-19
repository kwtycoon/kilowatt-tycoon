//! Viewport and framing for the overhead map. The 3D camera has its own
//! gestures. Keep this camera's position when returning from that view.
use super::{GameSystemSet, garage};
use bevy::camera;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::helpers::CameraController;
use crate::resources::{
    GRID_HEIGHT, GRID_OFFSET_X, GRID_OFFSET_Y, GRID_WIDTH, GameClock, MultiSiteManager, SiteId,
    TILE_SIZE,
};
use crate::states::{AppState, is_game_visible};

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup_camera);
    // Menus also need a valid viewport. Order this after site selection
    // without inheriting its gameplay-only run condition.
    app.add_systems(
        Update,
        update_world_camera_layout
            .after(update_ui_scale)
            .after(GameSystemSet::SiteUpdate)
            .before(GameSystemSet::Input),
    );
    app.add_systems(
        Update,
        day_night_clear_color_system
            .after(GameSystemSet::TimeUpdate)
            .run_if(is_game_visible),
    );
}

/// Marker for the camera that renders the world/grid.
#[derive(Component)]
pub struct WorldCamera;

/// Clear color for day (6:00–17:59). Matches green used elsewhere (e.g. states/mod.rs).
const DAY_CLEAR_COLOR: Color = Color::srgb(0.2, 0.6, 0.2);
/// Clear color for night (18:00–5:59). Indigo #4B0082.
const NIGHT_CLEAR_COLOR: Color = Color::srgb(75.0 / 255.0, 0.0, 130.0 / 255.0);

/// Updates the world camera clear color based on game time: day (6am–6pm) green, night purple.
fn day_night_clear_color_system(
    game_clock: Res<GameClock>,
    mut cameras: Query<&mut Camera, With<WorldCamera>>,
) {
    let h = game_clock.hour();
    let color = if (6..18).contains(&h) {
        DAY_CLEAR_COLOR
    } else {
        NIGHT_CLEAR_COLOR
    };
    for mut camera in &mut cameras {
        camera.clear_color = ClearColorConfig::Custom(color);
    }
}

/// Design resolution the UI was authored for. UiScale is computed relative to this.
pub const DESIGN_WIDTH: f32 = 1600.0;
pub const DESIGN_HEIGHT: f32 = 900.0;

/// Pure math for UI scale: shrinks proportionally on screens smaller than the design
/// resolution, capped at 1.0 so desktop users see no upscale.
pub fn compute_ui_scale(window_width: f32, window_height: f32) -> f32 {
    (window_width / DESIGN_WIDTH)
        .min(window_height / DESIGN_HEIGHT)
        .min(1.0)
}

/// Keeps `UiScale` in sync with the window size so all Bevy UI shrinks proportionally
/// on screens smaller than the 1600x900 design resolution (e.g. tablets).
/// Never upscales beyond 1.0 so desktop users see no change.
pub(crate) fn update_ui_scale(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut ui_scale: ResMut<UiScale>,
    garage: Query<(), With<garage::OnSite>>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let w = window.resolution.width();
    let h = window.resolution.height();
    // An open work area hides the desktop chrome and has its own
    // top/bottom phone layout. Preserve finger-sized controls.
    let scale = if garage.is_empty() {
        compute_ui_scale(w, h)
    } else {
        service_ui_scale(w, h)
    };
    if (ui_scale.0 - scale).abs() > 0.001 {
        ui_scale.0 = scale;
    }
}

fn service_ui_scale(width: f32, height: f32) -> f32 {
    if width < 840. && height > width {
        (width / 375.).min(height / 810.).clamp(0.74, 1.)
    } else {
        (width / 1040.).min(height / 635.).clamp(0.58, 1.)
    }
}

#[test]
fn service_card_remains_readable_in_portrait_and_landscape() {
    for (w, h) in [
        (390., 844.),
        (360., 740.),
        (375., 667.),
        (844., 390.),
        (1280., 800.),
    ] {
        let scale = service_ui_scale(w, h);
        assert!(scale >= compute_ui_scale(w, h) && scale <= 1.);
        if w < h {
            assert!(w / scale >= 360. && h / scale >= 800.);
        } else {
            assert!(w / scale >= 1000. && h / scale >= 600.);
        }
    }
}

pub fn ui_layout_constants() -> (f32, f32, f32, f32) {
    // These match the HUD layout (logical pixels):
    // - Top bar: 42px (`src/ui/hud.rs`)
    // - Top nav: 50px (`src/ui/top_nav.rs`)
    // - Site tabs: fixed height (`src/ui/site_tabs.rs`)
    // - Sidebar: 340px wide (`src/ui/sidebar/mod.rs`)
    const TOP_BAR_HEIGHT: f32 = 42.0;
    const TOP_NAV_HEIGHT: f32 = 50.0;
    const SITE_TABS_HEIGHT: f32 = 52.0;
    const SIDEBAR_WIDTH: f32 = 340.0;
    (
        TOP_BAR_HEIGHT,
        TOP_NAV_HEIGHT,
        SITE_TABS_HEIGHT,
        SIDEBAR_WIDTH,
    )
}

pub fn compute_fit_scale(
    grid_width: f32,
    grid_height: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> f32 {
    // With our CameraController:
    // - Larger `Transform.scale` == zoom out (see more world)
    // - Smaller `Transform.scale` == zoom in
    //
    // Approximate visible world size:
    //   visible_world_width  ≈ viewport_width  * scale
    //   visible_world_height ≈ viewport_height * scale
    //
    // To fit the full grid, we need scale large enough:
    //   scale >= grid_width  / viewport_width
    //   scale >= grid_height / viewport_height
    let scale_for_width = if viewport_width > 0.0 {
        grid_width / viewport_width
    } else {
        1.0
    };
    let scale_for_height = if viewport_height > 0.0 {
        grid_height / viewport_height
    } else {
        1.0
    };
    scale_for_width.max(scale_for_height).max(0.01)
}

fn world_viewport(target: UVec2, inset: Vec2) -> camera::Viewport {
    // Round the UI edge once. Rounding both halves of a split at e.g.
    // 212.5 px would ask WebGL to draw a pixel past the canvas edge.
    let target = target.max(UVec2::ONE);
    let origin = inset.round().as_uvec2().min(target - UVec2::ONE);
    camera::Viewport {
        physical_position: origin,
        physical_size: target - origin,
        ..default()
    }
}

pub(crate) fn update_world_camera_layout(
    windows: Query<&Window, With<PrimaryWindow>>,
    app_state: Res<State<AppState>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &mut CameraController), With<WorldCamera>>,
    multi_site: Res<MultiSiteManager>,
    ui_scale: Res<UiScale>,
    mut previous: Local<Option<(bool, Option<SiteId>)>>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };

    let state = *app_state.get();
    let is_gameplay_view = state.is_game_visible();

    // UI chrome only exists during gameplay-visible states.
    // Multiply by UiScale so the camera viewport matches the scaled-down UI on small screens.
    let scale = ui_scale.0;
    let (top_bar_h, top_nav_h, site_tabs_h, sidebar_w) = if is_gameplay_view {
        let (a, b, c, d) = ui_layout_constants();
        (a * scale, b * scale, c * scale, d * scale)
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };
    let header_h = top_bar_h + top_nav_h + site_tabs_h;

    let sf = window.scale_factor();
    let viewport = world_viewport(window.physical_size(), vec2(sidebar_w, header_h) * sf);
    let logical_size = viewport.physical_size.as_vec2() / sf;

    // Grid dimensions in world space (use active site's dimensions, fallback to default)
    let site = multi_site.active_site();
    let (gw, gh) = site
        .map(|s| (s.grid.width, s.grid.height))
        .unwrap_or((GRID_WIDTH, GRID_HEIGHT));
    let grid_w = (gw as f32) * TILE_SIZE;
    let grid_h = (gh as f32) * TILE_SIZE;

    // Gameplay: zoom out just enough to fully fit the grid in the viewport.
    // Menu/Loading: keep a neutral scale and no viewport cropping.
    let fit_scale = if is_gameplay_view {
        compute_fit_scale(grid_w, grid_h, logical_size.x, logical_size.y)
    } else {
        1.0
    };

    // Allow zooming in (smaller scale), but never zoom out beyond "fit" in gameplay.
    let (min_zoom, max_zoom) = if is_gameplay_view {
        ((fit_scale * 0.25).max(0.05).min(fit_scale), fit_scale)
    } else {
        // Defaults from CameraController::default()
        (0.5, 2.0)
    };

    // The site manager also changes for each payment and meter reading.
    // Reframe on entry to the map or a change of property. The pause menu
    // and day report keep the same view.
    let view = (is_gameplay_view, site.map(|s| s.id));
    let should_reset = *previous != Some(view);

    for (mut camera, mut transform, mut controller) in &mut cameras {
        // Apply viewport cropping only during gameplay states.
        camera.viewport = is_gameplay_view.then(|| viewport.clone());

        controller.min_zoom = min_zoom;
        controller.max_zoom = max_zoom;

        if should_reset {
            if is_gameplay_view {
                let offset = site.map_or(Vec2::ZERO, |s| s.world_offset());
                transform.translation.x = offset.x + GRID_OFFSET_X + grid_w * 0.5;
                transform.translation.y = offset.y + GRID_OFFSET_Y + grid_h * 0.5;
                controller.current_scale = fit_scale;
                transform.scale = Vec3::splat(controller.current_scale);
            } else {
                // Center on the menu background's intended anchor (see `main_menu.rs` / loading splash).
                // These backgrounds spawn around x=450, y=300 in world pixels.
                transform.translation.x = 450.0;
                transform.translation.y = 300.0;

                controller.current_scale = 1.0;
                transform.scale = Vec3::splat(controller.current_scale);
            }
            *previous = Some(view);
            continue;
        }

        // Keep an existing view inside the new limits on resize.
        let scale = controller.current_scale.clamp(min_zoom, max_zoom);
        if controller.current_scale != scale {
            controller.current_scale = scale;
            transform.scale = Vec3::splat(controller.current_scale);
        }
    }
}

/// Set up the 2D camera with controller for pan/zoom
pub fn setup_camera(mut commands: Commands) {
    // World camera: renders ONLY into the non-UI viewport.
    // The viewport, position, and fit zoom are computed/updated by `update_world_camera_layout`.
    // Both WebGL cameras share a single-sample target, just as in 3D.
    // Avoid resolving two multisampled buffers on high-DPI displays.
    commands.spawn((
        Camera2d,
        #[cfg(target_arch = "wasm32")]
        Msaa::Off,
        Camera {
            order: 0,
            ..default()
        },
        Tonemapping::None,
        WorldCamera,
        // World renders on layer 0 (default). This prevents the UI camera from also rendering the world.
        RenderLayers::layer(0),
        Transform::default(),
        CameraController {
            // Placeholder; first `update_world_camera_layout` will set these correctly.
            current_scale: 1.0,
            ..default()
        },
    ));

    // UI camera: renders UI across the full window, on top of the world.
    commands.spawn((
        Camera2d,
        #[cfg(target_arch = "wasm32")]
        Msaa::Off,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        Tonemapping::None,
        // UI camera should not render world sprites; it exists to render bevy_ui on top.
        RenderLayers::layer(1),
        IsDefaultUiCamera,
    ));
}

#[test]
fn world_viewport_fits_fractional_ui_scales_and_small_canvases() {
    let canvas = UVec2::new(1000, 610);
    let view = world_viewport(canvas, vec2(212.5, 90.5));
    assert_eq!(view.physical_position, UVec2::new(213, 91));
    assert_eq!(view.physical_position + view.physical_size, canvas);
    let tiny = world_viewport(UVec2::new(48, 1), vec2(150.0, 56.0));
    assert_eq!(tiny.physical_position, UVec2::new(47, 0));
    assert_eq!(tiny.physical_size, UVec2::ONE);
}
