//! Placement advice shared by the sidebar and the 3D ground preview.
//! Leave the build buttons selectable even if a site has no legal footprint.
use super::Tab;
use crate::helpers::{GamePointer, WorldProjection};
use crate::resources::{
    BuildState, BuildTool, GameState, MultiSiteManager, SiteArchetype, SiteId, SiteState,
    StructureSize,
};
use crate::systems::{build_input::validate_placement_with_kit, garage::Kit};
use crate::ui::input::Interaction;
use bevy::prelude::*;

#[derive(Component)]
pub(crate) struct PlacementHint {
    tab: Tab,
    connected: bool,
}

pub(super) fn spawn(panel: &mut ChildSpawnerCommands, tab: Tab, connected: bool) {
    panel.spawn((
        PlacementHint { tab, connected },
        Text::default(),
        TextFont {
            font_size: FontSize::Px(12.),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            width: percent(100),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

#[derive(Resource, Default)]
pub struct PlacementGuide {
    wiring: crate::systems::garage::Wiring,
    key: Option<(SiteId, u64, BuildTool, bool)>,
    anchors: Vec<(i32, i32)>,
}

impl PlacementGuide {
    /// Legal click targets in row order, so adjacent tiles can share one decal.
    pub fn anchors(&self, site: &SiteState, tool: BuildTool) -> &[(i32, i32)] {
        if self.key == Some((site.id, site.grid.revision, tool, true)) {
            &self.anchors
        } else {
            &[]
        }
    }

    // Kit finish and cash changes that leave affordability unchanged do not
    // change any anchors. Recompute only on a change that can move a marker.
    fn refresh(&mut self, site: &SiteState, tool: BuildTool, game: &GameState, kit: Kit) -> bool {
        let affordable = game.can_afford_build(kit.price(tool));
        let key = (site.id, site.grid.revision, tool, affordable);
        if self.key == Some(key) && self.wiring == kit.wiring {
            return false;
        }
        self.wiring = kit.wiring;
        self.key = Some(key);
        self.anchors.clear();
        if affordable && tool.equipment().is_some() {
            self.anchors
                .extend(site.grid.iter_tiles().filter_map(|((x, y), _)| {
                    validate_placement_with_kit(&tool, &site.grid, game, x, y, kit)
                        .then_some((x, y))
                }));
            self.anchors.sort_unstable_by_key(|&(x, y)| (y, x));
        }
        true
    }
}

/// The default panel hint distinguishes no space, one last space and several.
fn count_up_to_two(site: &SiteState, size: StructureSize) -> usize {
    site.grid
        .iter_tiles()
        .filter(|((x, y), _)| site.grid.can_place_footprint(*x, *y, size).is_ok())
        .take(2)
        .count()
}

fn advice(site: &SiteState, panel: Tab, tool: BuildTool, guide: &PlacementGuide) -> (String, bool) {
    let grid = &site.grid;
    let has_power = grid.has_transformer();
    let selected = Tab::for_tool(tool) == Some(panel);
    let tool = if selected { tool } else { BuildTool::Select };
    if tool == BuildTool::Sell && selected {
        return (
            "Sell equipment for half its base price. Destroyed units have no resale value.".into(),
            false,
        );
    }
    if selected && guide.key.is_some_and(|(_, _, _, affordable)| !affordable) {
        return ("Insufficient funds for this tool.".into(), true);
    }
    if panel == Tab::BuildChargers {
        let resort = site.archetype == SiteArchetype::Frostpeak;
        let nacs = selected && guide.wiring == crate::systems::garage::Wiring::Nacs;
        let free = grid
            .get_parking_bays()
            .len()
            .saturating_sub(grid.get_charger_bays().len());
        if free == 0 {
            return (
                "No free charger pads. Sell a charger to reuse its bay.".into(),
                true,
            );
        }
        if resort && tool == BuildTool::ChargerMCS1000 {
            return (
                "No MCS trucks visit Frostpeak. Choose Level 2 or CCS1 to serve both routes."
                    .into(),
                true,
            );
        }
        if nacs && guide.anchors.is_empty() {
            if resort {
                return (
                    "No free car bays. Sleds need a standard Level 2 or CCS1 plug.".into(),
                    true,
                );
            }
            return ("NACS needs a compatible passenger bay.".into(), true);
        }
        if tool == BuildTool::ChargerMCS1000
            && guide.anchors.is_empty()
            && site.archetype == SiteArchetype::Marina
        {
            return (
                "MCS needs a road or quarry bay for semis or quarry machines.".into(),
                true,
            );
        }
        if selected && guide.anchors.is_empty() {
            return ("No free pads fit this charger.".into(), true);
        }
        if !has_power && tool.is_dcfc() {
            return match count_up_to_two(site, StructureSize::TwoByTwo) {
                0 => (
                    "No 2 × 2 space for a transformer. Free space or use Level 2.".into(),
                    true,
                ),
                1 => (
                    "DC needs a transformer. Reserve the only free 2 × 2 spot for it.".into(),
                    true,
                ),
                _ if resort => (
                    if nacs {
                        "NACS serves cars only. Add a transformer before opening."
                    } else {
                        "Use CCS1 for both cars and sleds. Add a transformer before opening."
                    }
                    .into(),
                    false,
                ),
                _ => (
                    "Choose a marked pad. Add a transformer before opening.".into(),
                    false,
                ),
            };
        }
        if resort {
            if nacs {
                return (
                    format!(
                        "Car pads  {}   ·   Choose CCS1 or standard Level 2 for sleds.",
                        guide.anchors.len()
                    ),
                    false,
                );
            }
            let tip = if tool.is_dcfc() {
                "A 50 kW CCS1 charger covers a sled’s 40 kW limit."
            } else {
                "Cars use the road. Sleds take Level 2 or CCS1 in the blue lanes."
            };
            return (format!("Free pads  {free}   ·   {tip}"), false);
        }
        let help = match site.archetype {
            _ if tool == BuildTool::ChargerMCS1000 => "MCS serves semis and quarry machines.",
            SiteArchetype::ScooterHub => "Scooters and motorcycles use Level 2.",
            SiteArchetype::FleetDepot => "Buses and semis need DC fast charging.",
            _ => "Choose a charger and click a marked pad.",
        };
        return (format!("Free pads  {free}   ·   {help}"), false);
    }
    if !selected && panel == Tab::BuildSecurity {
        let security = count_up_to_two(site, StructureSize::TwoByTwo) > 0;
        let radio = grid.has_booster_space();
        return match (security, radio) {
            (true, true) => (
                "RF boosters add backup internet on one free tile. Security needs 2 × 2.".into(),
                false,
            ),
            (false, true) => (
                "Only an RF booster fits. Security needs a free 2 × 2 area.".into(),
                false,
            ),
            (true, false) => ("Only security fits. Leave charger pads free.".into(), false),
            (false, false) => ("No room for security or RF equipment here.".into(), true),
        };
    }
    if !selected && panel == Tab::BuildAmenities {
        return if count_up_to_two(site, StructureSize::ThreeByThree) == 0 {
            (
                "No room for amenities. The smallest needs a free 3 × 3 area.".into(),
                true,
            )
        } else {
            (
                "Amenities slow patience loss while drivers wait.".into(),
                false,
            )
        };
    }
    if tool == BuildTool::PhotovoltaicCanopy {
        return if guide.anchors.is_empty() {
            (
                "No space for a PV canopy. It needs an uncovered charger.".into(),
                true,
            )
        } else {
            (
                "Select an uncovered charger or its bay to install a PV canopy.".into(),
                false,
            )
        };
    }
    if tool == BuildTool::RfBooster {
        return if guide.anchors.is_empty() {
            (
                "Free one ground or pavement tile away from charger pads.".into(),
                true,
            )
        } else {
            (
                "Any highlighted tile adds backup internet. Build near a charger to boost its Wi-Fi."
                    .into(),
                false,
            )
        };
    }
    let size = if selected {
        tool.footprint_size()
    } else {
        StructureSize::TwoByTwo
    };
    let (w, h) = size.dimensions();
    let count = if selected {
        guide.anchors.len()
    } else {
        count_up_to_two(site, size)
    };
    match count {
        0 if panel == Tab::BuildInfra && size == StructureSize::TwoByTwo && !has_power => (
            "No 2 × 2 space. Free a spot for a transformer to enable DC.".into(),
            true,
        ),
        0 if tool == BuildTool::SolarCanopy => (
            "No room for a 3 × 2 ground array. Try a PV canopy over a charger.".into(),
            true,
        ),
        0 => (
            format!("No room here. This equipment needs a free {w} × {h} area."),
            true,
        ),
        1 if panel == Tab::BuildInfra
            && size == StructureSize::TwoByTwo
            && !has_power
            && !tool.is_transformer() =>
        {
            (
                "One 2 × 2 spot remains. Reserve it for a transformer if you want DC charging."
                    .into(),
                true,
            )
        }
        1 => (
            format!("Only one free {w} × {h} area fits this equipment."),
            false,
        ),
        _ if selected => (
            format!("Place on a free {w} × {h} area. Check the green preview before clicking."),
            false,
        ),
        _ => (
            "Transformers power DC chargers. Solar and storage reduce grid use.".into(),
            false,
        ),
    }
}

fn booster_effect(site: &SiteState, position: (i32, i32)) -> String {
    let radio = &site.rf_environment;
    let now = radio.coverage();
    let next = radio.preview_booster(position);
    let before = now.weakest.sinr_db();
    let after = next.weakest.sinr_db();
    if now.total == 0 {
        return format!("Lot centre SINR   {before:.1} → {after:.1} dB");
    }
    format!(
        "Weakest SINR   {before:.1} → {after:.1} dB\nChargers above 20 dB   {} → {} of {}",
        now.above_target, next.above_target, now.total
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_placement_guide(
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    game: Res<GameState>,
    kit: Option<Res<Kit>>,
    pointer: Option<Res<GamePointer>>,
    projection: WorldProjection,
    ui: Query<&Interaction>,
    mut guide: ResMut<PlacementGuide>,
    mut hints: Query<(Ref<PlacementHint>, &mut Text, &mut TextColor)>,
) {
    let Some(site) = sites.active_site() else {
        guide.key = None;
        guide.anchors.clear();
        return;
    };
    let tool = build.selected_tool;
    let changed = guide.refresh(
        site,
        tool,
        &game,
        kit.as_deref().copied().unwrap_or_default(),
    );
    // The anchors already account for both the installed cost and the grid.
    // Preview the same ground tile the purchase handler will receive.
    let preview = if tool == BuildTool::RfBooster
        && !guide.anchors.is_empty()
        && let Some(cursor) = pointer.and_then(|p| p.screen_position)
        && ui.iter().all(|i| *i == Interaction::None)
        && let Some(camera) = projection.active()
        && let Some(world) = crate::systems::build_target(&camera, cursor, tool, site)
    {
        let position = crate::resources::SiteGrid::world_to_grid(world - site.world_offset());
        guide.anchors.contains(&position).then_some(position)
    } else {
        None
    };
    for (hint, mut text, mut color) in &mut hints {
        let radio = tool == BuildTool::RfBooster && hint.tab == Tab::BuildSecurity;
        if !changed && !hint.is_added() && !radio {
            continue;
        }
        let (message, warning) = match preview {
            Some(position) if radio => (booster_effect(site, position), false),
            _ if hint.connected && hint.tab == Tab::BuildSecurity && !radio => {
                if !site.grid.has_booster_space() {
                    (
                        "No free tile for an RF booster. Security is solo only.".into(),
                        true,
                    )
                } else {
                    (
                        "RF boosters add backup internet on one free tile. Security is solo only."
                            .into(),
                        false,
                    )
                }
            }
            _ => advice(site, hint.tab, tool, &guide),
        };
        text.set_if_neq(Text::new(message));
        color.0 = if warning {
            Color::srgb(0.9, 0.7, 0.4)
        } else {
            Color::srgb(0.69, 0.81, 0.88)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::tiled_loader::{build_site_grid_from_map, extract_template_from_map},
        resources::ChargerPadType,
    };
    use bevy_ecs_tiled::tiled;

    fn authored_site(file: &str, kind: SiteArchetype) -> SiteState {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps");
        let map = tiled::Loader::new().load_tmx_map(root.join(file)).unwrap();
        let template = extract_template_from_map(&map).unwrap();
        let layout = template.initial_layout.unwrap();
        let mut site = SiteState::new(
            SiteId(1),
            kind,
            template.name,
            template.grid_capacity_kva,
            template.popularity,
            template.challenge_level,
            (map.width as i32, map.height as i32),
        );
        site.grid =
            build_site_grid_from_map(&map, layout.entry_pos.unwrap(), layout.exit_pos.unwrap());
        site
    }

    #[test]
    fn placement_guide_matches_the_authored_lots() {
        use SiteArchetype::*;
        let game = GameState::default();
        let mut guide = PlacementGuide::default();
        for (file, kind, pads, transformer_sites, ground_solar) in [
            ("01_first_street.tmx", ParkingLot, 8, 73, true),
            ("02_quick_charge_express.tmx", GasStation, 2, 1, false),
            ("03_central_fleet_plaza.tmx", FleetDepot, 24, 261, true),
            ("04_scooter_alley.tmx", ScooterHub, 36, 36, true),
            ("05_breakwater_marina.tmx", Marina, 12, 47, true),
            ("06_dirtworks_depot.tmx", Dirtworks, 6, 79, true),
            ("07_frostpeak_resort.tmx", Frostpeak, 10, 92, true),
            ("08_canal_street.tmx", Curbside, 4, 16, true),
        ] {
            let mut site = authored_site(file, kind);
            let tool = if kind == Dirtworks {
                BuildTool::ChargerDCFC350
            } else {
                BuildTool::ChargerL2
            };
            guide.refresh(&site, tool, &game, Kit::default());
            assert_eq!(guide.anchors.len(), pads, "{file}");
            guide.refresh(&site, BuildTool::Transformer500kVA, &game, Kit::default());
            assert_eq!(guide.anchors.len(), transformer_sites, "{file}");
            for (tool, panel, possible) in [
                (BuildTool::SolarCanopy, Tab::BuildInfra, ground_solar),
                (
                    BuildTool::AmenityWifiRestrooms,
                    Tab::BuildAmenities,
                    ground_solar,
                ),
                (BuildTool::RfBooster, Tab::BuildSecurity, true),
            ] {
                guide.refresh(&site, tool, &game, Kit::default());
                assert_eq!(!guide.anchors.is_empty(), possible, "{file} {tool:?}");
                assert_eq!(
                    advice(&site, panel, tool, &guide).1,
                    !possible,
                    "{file} {tool:?}"
                );
            }
            assert!(site.grid.has_booster_space(), "{file}");
            let (x, y) = guide.anchors(&site, BuildTool::RfBooster)[0];
            let ground = site.grid.get_content(x, y);
            site.grid
                .install(x, y, kwt_engine::grid::Equipment::Booster)
                .unwrap();
            guide.refresh(&site, BuildTool::RfBooster, &game, Kit::default());
            assert!(!guide.anchors.contains(&(x, y)), "{file}");
            site.grid.sell(x, y).unwrap();
            assert_eq!(site.grid.get_content(x, y), ground, "{file}");
            assert!(site.grid.can_place_booster(x, y), "{file}");
        }
    }

    #[test]
    fn frostpeak_advice_and_click_targets_follow_the_selected_connector() {
        use crate::systems::garage::Wiring;
        let game = GameState {
            cash: 1_000_000.,
            ..default()
        };
        let mut site = authored_site("07_frostpeak_resort.tmx", SiteArchetype::Frostpeak);
        let mut guide = PlacementGuide::default();
        for (tool, wiring, pads, hint, warning) in [
            (
                BuildTool::ChargerL2,
                Wiring::Original,
                10,
                "blue lanes",
                false,
            ),
            (BuildTool::ChargerL2, Wiring::Nacs, 6, "Car pads  6", false),
            (
                BuildTool::ChargerDCFC150,
                Wiring::Nacs,
                6,
                "cars only",
                false,
            ),
            (
                BuildTool::ChargerDCFC150,
                Wiring::Mixed,
                10,
                "transformer",
                false,
            ),
            (
                BuildTool::ChargerMCS1000,
                Wiring::Original,
                6,
                "No MCS trucks",
                true,
            ),
        ] {
            guide.refresh(
                &site,
                tool,
                &game,
                Kit {
                    wiring,
                    ..default()
                },
            );
            assert_eq!(guide.anchors(&site, tool).len(), pads);
            let (message, alert) = advice(&site, Tab::BuildChargers, tool, &guide);
            assert!(message.contains(hint), "{message}");
            assert_eq!(alert, warning);
        }
        site.grid.place_transformer(1, 7, 500.).unwrap();
        let tool = BuildTool::ChargerDCFC50;
        guide.refresh(&site, tool, &game, Kit::default());
        let (message, warning) = advice(&site, Tab::BuildChargers, tool, &guide);
        assert!(!warning && message.contains("40 kW"), "{message}");
    }

    #[test]
    fn an_affordable_tool_with_no_space_still_selects_and_explains_why() {
        use super::super::{BuildToolButton, handle_build_tool_buttons};
        let mut app = App::new();
        let site = authored_site("02_quick_charge_express.tmx", SiteArchetype::GasStation);
        let mut sites = MultiSiteManager::default();
        let id = site.id;
        sites.owned_sites.insert(site.id, site);
        sites.switch_to_site(id).unwrap();
        app.insert_resource(sites)
            .init_resource::<BuildState>()
            .init_resource::<GameState>()
            .init_resource::<PlacementGuide>()
            .add_systems(
                Update,
                (handle_build_tool_buttons, update_placement_guide).chain(),
            );
        let tool = BuildTool::SolarCanopy;
        app.world_mut()
            .spawn((BuildToolButton { tool }, Interaction::Pressed));
        let hint = app
            .world_mut()
            .spawn((
                PlacementHint {
                    tab: Tab::BuildInfra,
                    connected: false,
                },
                Text::default(),
                TextColor::default(),
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<BuildState>().selected_tool, tool);
        assert!(app.world().get::<Text>(hint).unwrap().0.contains("No room"));
    }

    #[test]
    fn guide_tracks_the_installed_price_and_reuses_unchanged_markers() {
        let site = authored_site("02_quick_charge_express.tmx", SiteArchetype::GasStation);
        let mut guide = PlacementGuide::default();
        let mut game = GameState::default();
        let tool = BuildTool::ChargerDCFC150;
        let swivel = Kit {
            swivel: true,
            ..default()
        };
        game.reset_with_cash((swivel.price(tool) - 1) as f32);
        assert!(guide.refresh(&site, tool, &game, Kit::default()));
        assert_eq!(guide.anchors(&site, tool).len(), 2);
        assert!(guide.refresh(&site, tool, &game, swivel));
        assert!(guide.anchors(&site, tool).is_empty());
        assert!(
            advice(&site, Tab::BuildChargers, tool, &guide)
                .0
                .contains("Insufficient funds")
        );
        assert!(!guide.refresh(&site, tool, &game, swivel));
        game.add_charging_revenue(1.);
        assert!(guide.refresh(&site, tool, &game, swivel));
        assert_eq!(guide.anchors(&site, tool).len(), 2);
        assert!(!guide.refresh(
            &site,
            tool,
            &game,
            Kit {
                finish: 2,
                ..swivel
            }
        ));
    }

    #[test]
    fn reserve_the_single_transformer_space_and_refresh_after_a_sale() {
        let mut site = authored_site("02_quick_charge_express.tmx", SiteArchetype::GasStation);
        let mut guide = PlacementGuide::default();
        let game = GameState::default();
        let tool = BuildTool::BatteryStorage;
        guide.refresh(&site, tool, &game, Kit::default());
        assert_eq!(guide.anchors(&site, tool), &[(14, 1)]);
        assert!(
            advice(&site, Tab::BuildInfra, tool, &guide)
                .0
                .contains("Reserve")
        );
        site.grid.place_battery(14, 1).unwrap();
        assert!(
            guide.anchors(&site, tool).is_empty(),
            "stale guides should disappear"
        );
        let transformer = BuildTool::Transformer500kVA;
        guide.refresh(&site, transformer, &game, Kit::default());
        assert!(guide.anchors.is_empty());
        assert!(
            advice(&site, Tab::BuildInfra, transformer, &guide)
                .0
                .contains("No 2 × 2")
        );
        site.grid.sell(14, 1).unwrap();
        guide.refresh(&site, transformer, &game, Kit::default());
        assert_eq!(guide.anchors(&site, transformer), &[(14, 1)]);
        site.grid
            .place_charger(2, 2, ChargerPadType::DCFC150)
            .unwrap();
        guide.refresh(&site, BuildTool::PhotovoltaicCanopy, &game, Kit::default());
        assert!(
            guide.anchors.contains(&(2, 2)),
            "charger canopy fits even where ground solar cannot"
        );
    }
}
