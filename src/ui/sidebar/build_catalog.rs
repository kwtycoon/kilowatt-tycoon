//! The classic sidebar and 3D drawer use the same product names, effects
//! and small photographs. The classic launch only needs assets/ui/catalog.
use super::{BuildToolButton, NavigationState, SecondaryNav};
use crate::resources::{
    BuildState, BuildTool, PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER,
    PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER, SelectedChargerEntity, TileContent,
};
use bevy::prelude::*;

fn addon(tool: BuildTool) -> Option<(&'static str, Option<TileContent>)> {
    use BuildTool::*;
    use TileContent as Tile;
    let (key, tile) = match tool {
        AmenityWifiRestrooms => ("wifi-restrooms", Tile::AmenityWifiRestrooms),
        AmenityLoungeSnacks => ("lounge", Tile::AmenityLoungeSnacks),
        AmenityRestaurant => ("restaurant", Tile::AmenityRestaurant),
        AmenityDriverRestLounge => ("driver-rest", Tile::AmenityDriverRestLounge),
        RfBooster => ("rf-booster", Tile::BoosterPad),
        SecuritySystem => ("security", Tile::SecurityPad),
        BatteryStorage => ("battery", Tile::BatteryPad),
        SolarCanopy => ("solar", Tile::SolarPad),
        PhotovoltaicCanopy => return Some(("pv-canopy", None)),
        Transformer100kVA => ("transformer-100", Tile::TransformerPad),
        Transformer500kVA => ("transformer-500", Tile::TransformerPad),
        Transformer1000kVA => ("transformer-1000", Tile::TransformerPad),
        Transformer2500kVA => ("transformer-2500", Tile::TransformerPad),
        _ => return None,
    };
    Some((key, Some(tile)))
}

pub fn key(tool: BuildTool) -> Option<&'static str> {
    addon(tool).map(|(key, _)| key)
}

pub fn tile(tool: BuildTool) -> Option<TileContent> {
    addon(tool)?.1
}

pub fn thumbnail(key: &str) -> String {
    format!("ui/catalog/{key}.png")
}

pub fn title(tool: BuildTool) -> String {
    use BuildTool::*;
    match tool {
        ChargerL2 => "Level 2  ·  11.5 kW".into(),
        AmenityWifiRestrooms => "Wi-Fi & restrooms".into(),
        AmenityLoungeSnacks => "Lounge & snacks".into(),
        AmenityDriverRestLounge => "Driver rest".into(),
        SolarCanopy => "Ground solar 25 kW".into(),
        BatteryStorage => "Battery 200 kWh".into(),
        PhotovoltaicCanopy => format!("PV canopy {PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER} kW"),
        SecuritySystem => "Security system".into(),
        RfBooster => "RF booster".into(),
        Sell => "Sell equipment".into(),
        _ => tool
            .display_name()
            .replace("kW", " kW")
            .replace("kVA", " kVA")
            .replace("+Ads", "+ Ads"),
    }
}

pub fn benefit(tool: BuildTool) -> Option<String> {
    use BuildTool::*;
    let (w, h) = tool.footprint_size().dimensions();
    let footprint = |label: &str| format!("{label}  ·  {w}×{h}");
    let benefit = match tool {
        RfBooster => "Fewer signal faults and jams".into(),
        SecuritySystem => "Deters cable theft at every bay".into(),
        BatteryStorage => footprint("100 kW charge & discharge"),
        SolarCanopy => footprint("Daytime generation"),
        PhotovoltaicCanopy => {
            let reduction = 100. * (1. - PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER);
            format!("{reduction:.0}% fewer random faults")
        }
        _ if tool.is_transformer() => footprint("Powers DC chargers"),
        _ => super::amenity_benefit(tool.amenity_type()?),
    };
    Some(benefit)
}

/// The perspective renderer provides its own expandable cards and handles
/// shortcuts in both cameras. The standalone classic game has a fixed sidebar.
pub fn install_classic(app: &mut App) {
    use crate::systems::{
        GameSystemSet, build_keyboard_shortcuts, build_placement_system, world_input_enabled,
    };
    app.add_systems(
        PostUpdate,
        (pictures, labels).before(bevy::ui::UiSystems::Prepare),
    )
    .add_systems(
        Update,
        shortcuts
            .in_set(GameSystemSet::BuildInput)
            .after(build_keyboard_shortcuts)
            .before(build_placement_system)
            .run_if(world_input_enabled),
    );
}

// Bevy's built-in monospace subset lacks the multiplication, minus and
// separator glyphs used for footprints and effects.
fn labels(
    assets: Res<AssetServer>,
    mut face: Local<Option<Handle<Font>>>,
    parents: Query<&ChildOf>,
    sidebar: Query<(), With<crate::ui::SidebarRoot>>,
    mut labels: Query<(Entity, &mut TextFont), Added<TextFont>>,
) {
    let face =
        face.get_or_insert_with(|| assets.load("logokit/Fonts/Unbounded-VariableFont_wght.ttf"));
    for (entity, mut font) in &mut labels {
        if parents.iter_ancestors(entity).any(|p| sidebar.contains(p)) {
            font.font = face.clone();
            font.font_size = (font.font_size * 0.91).max(11.);
        }
    }
}

fn pictures(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut added: Query<(Entity, &BuildToolButton, &mut Node), Added<BuildToolButton>>,
) {
    for (button, choice, mut row) in &mut added {
        let Some(key) = key(choice.tool) else {
            continue;
        };
        row.height = px(if choice.tool.is_amenity() { 66 } else { 56 });
        row.flex_shrink = 0.;
        row.justify_content = JustifyContent::Start;
        row.padding = UiRect::horizontal(px(6));
        row.column_gap = px(6);
        let photo = commands
            .spawn((
                ImageNode::new(assets.load(thumbnail(key))),
                Node {
                    width: px(64),
                    height: px(48),
                    flex_shrink: 0.,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .id();
        commands.entity(button).insert_children(0, &[photo]);
    }
}

fn shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    mut build: ResMut<BuildState>,
    mut nav: ResMut<NavigationState>,
    mut selected: ResMut<SelectedChargerEntity>,
) {
    if keys.just_pressed(KeyCode::KeyU) {
        build.cancel_placement();
        selected.0 = None;
        nav.set_secondary(SecondaryNav::Upgrades);
    } else if build.is_changed()
        && let Some(tab) = SecondaryNav::for_tool(build.selected_tool)
        && tab != nav.secondary
    {
        nav.set_secondary(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::ImageAssets;
    use crate::systems::build_keyboard_shortcuts;
    use std::path::Path;

    #[test]
    fn classic_catalog_shows_a_small_picture_for_each_addon_and_follows_shortcuts() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .init_resource::<NavigationState>()
            .init_resource::<BuildState>()
            .init_resource::<SelectedChargerEntity>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, build_keyboard_shortcuts);
        install_classic(&mut app);
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn_empty().with_children(|parent| {
                super::super::spawn_build_panels(parent, &ImageAssets::test());
            });
        });
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit7);
        app.update();
        assert_eq!(
            app.world().resource::<NavigationState>().secondary,
            SecondaryNav::BuildInfra
        );
        let world = app.world_mut();
        let mut photos = std::collections::HashSet::new();
        for (button, children) in world.query::<(&BuildToolButton, &Children)>().iter(world) {
            if button.tool.is_charger() || button.tool == BuildTool::Sell {
                continue;
            }
            let path = thumbnail(key(button.tool).unwrap());
            let picture = world.get::<ImageNode>(children[0]).unwrap();
            assert_eq!(picture.image.path().unwrap().path(), Path::new(&path));
            assert!(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets")
                    .join(&path)
                    .is_file()
            );
            assert!(photos.insert(path));
        }
        assert_eq!(photos.len(), 13);
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyU);
        app.update();
        assert_eq!(
            app.world().resource::<NavigationState>().secondary,
            SecondaryNav::Upgrades
        );
        assert_eq!(
            app.world().resource::<BuildState>().selected_tool,
            BuildTool::Select
        );
    }
}
