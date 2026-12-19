//! One place to resume, learn the controls, set preferences or start again.
//! Solo pauses. A connected tab opens the same sheet over the live game.
use super::operators::{FullLength, Portrait};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    audio::{MusicVolume, SoundEnabled},
    resources::*,
    save::{CompanySaves, SaveAction, SaveStatus},
    states::{self, AppState, PauseMenuButton, PauseMenuUI},
    ui,
    weekly::Weekly,
};

pub(super) mod checkpoint;

const INK: Color = Color::srgb_u8(10, 22, 36);
const RAISED: Color = Color::srgb_u8(24, 40, 58);
const LINE: Color = Color::srgb_u8(54, 74, 93);
const PAPER: Color = Color::srgb_u8(245, 248, 245);
const BODY: Color = Color::srgb_u8(180, 201, 222);
const MINT: Color = Color::srgb_u8(116, 233, 176);
const GOLD: Color = Color::srgb_u8(255, 202, 79);
const CORAL: Color = Color::srgb_u8(255, 148, 130);

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Main,
    Controls,
    Restart,
    Leave,
}

// The selected Page is a unique Bevy resource. Each panel needs its own
// component so several pages can stay mounted while navigation changes.
#[derive(Component)]
struct Panel(Page);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Resume,
    Controls,
    Sound,
    Music,
    Units,
    Restart,
    Cancel,
    Back,
    Confirm,
    Menu,
    Leave,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Page>().add_systems(
        PostUpdate,
        style
            .before(UiSystems::Prepare)
            .run_if(any_match_filter::<With<PauseMenuUI>>),
    );
    if app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        // Keep receiving snapshots. Never register a local save handler or
        // restart the Playing state when closing this tab's preferences.
        app.add_systems(
            Update,
            (
                local_navigation.run_if(any_match_filter::<With<PauseMenuUI>>),
                spawn
                    .run_if(|mode: Res<super::ViewMode>| mode.local_menu)
                    .run_if(not(any_match_filter::<With<PauseMenuUI>>)),
            )
                .chain()
                .after(super::management::escape)
                .run_if(in_state(AppState::Playing)),
        );
        return;
    }
    checkpoint::install(app);
    app.insert_resource(states::CustomPauseUi)
        .add_systems(OnEnter(AppState::Paused), spawn)
        .add_systems(
            Update,
            navigate
                .before(states::toggle_pause)
                .before(states::pause_menu_system)
                .run_if(in_state(AppState::Paused)),
        );
}

fn local_navigation(
    mut commands: Commands,
    root: Single<Entity, With<PauseMenuUI>>,
    mut mode: ResMut<super::ViewMode>,
    mut page: ResMut<Page>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    choices: Query<(&Interaction, &Choice), Changed<Interaction>>,
) {
    let choice = if keys.clear_just_pressed(KeyCode::Escape) {
        Some(if *page == Page::Main {
            Choice::Resume
        } else {
            Choice::Back
        })
    } else {
        choices
            .iter()
            .find_map(|(state, choice)| (*state == Interaction::Pressed).then_some(*choice))
    };
    match choice {
        Some(Choice::Controls) => *page = Page::Controls,
        Some(Choice::Back) => *page = Page::Main,
        Some(Choice::Resume) => {
            mode.local_menu = false;
            commands.entity(*root).despawn();
        }
        _ => {} // Audio, music and units use the normal game handlers.
    }
}

struct Skin<'a> {
    font: Handle<Font>,
    assets: &'a AssetServer,
}

impl Skin<'_> {
    fn label<S: Into<String>>(&self, value: S, size: f32, color: Color) -> impl Bundle + use<S> {
        (
            Text::new(value),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }
    fn icon(&self, name: &str, size: f32, color: Color) -> impl Bundle + use<> {
        (
            ImageNode::new(self.assets.load(format!("kw://v2/art/icons/{name}.png")))
                .with_color(color),
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        )
    }
    fn button(
        &self,
        parent: &mut ChildSpawnerCommands,
        action: Choice,
        title: &str,
        glyph: &str,
        hint: &str,
    ) {
        let (bg, fg) = colors(action, false);
        let mut row = parent.spawn((
            Button,
            action,
            Name::new(title.to_owned()),
            Node {
                border_radius: BorderRadius::all(px(10)),
                width: percent(100),
                height: px(49),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(16)),
                column_gap: px(12),
                ..default()
            },
            BackgroundColor(bg),
        ));
        match action {
            Choice::Resume => {
                row.insert(PauseMenuButton::Resume);
            }
            Choice::Sound => {
                row.insert(ui::SoundToggleButton);
            }
            Choice::Music => {
                row.insert(ui::MusicButton);
            }
            Choice::Units => {
                row.insert(ui::UnitToggleButton);
            }
            _ => {}
        }
        row.with_children(|b| {
            let mut icon = b.spawn(self.icon(glyph, 22., fg));
            if action == Choice::Sound {
                icon.insert(ui::SoundToggleIcon {
                    on: self.assets.load("kw://v2/art/icons/sound.png"),
                    off: self.assets.load("kw://v2/art/icons/mute.png"),
                });
            }
            b.spawn(self.label(title, 18., fg));
            let mut suffix = b.spawn((
                self.label(hint, 15.5, if fg == PAPER { BODY } else { fg }),
                Node {
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
            ));
            match action {
                Choice::Sound => {
                    suffix.insert(ui::SoundToggleLabel);
                }
                Choice::Music => {
                    suffix.insert(ui::MusicLabel);
                }
                Choice::Units => {
                    suffix.insert(ui::UnitToggleLabel);
                }
                _ => {}
            }
        });
    }
}

fn colors(action: Choice, over: bool) -> (Color, Color) {
    match action {
        Choice::Resume | Choice::Cancel => (
            if over {
                Color::srgb_u8(162, 247, 207)
            } else {
                MINT
            },
            INK,
        ),
        Choice::Confirm | Choice::Leave => (
            if over {
                Color::srgb_u8(255, 181, 158)
            } else {
                CORAL
            },
            INK,
        ),
        Choice::Restart => (
            if over {
                Color::srgb_u8(75, 43, 47)
            } else {
                Color::srgb_u8(46, 34, 43)
            },
            CORAL,
        ),
        _ => (
            if over {
                Color::srgb_u8(40, 63, 86)
            } else {
                RAISED
            },
            PAPER,
        ),
    }
}
fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        ..default()
    }
}
fn spread() -> Node {
    Node {
        width: percent(100),
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    mut page: ResMut<Page>,
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    profile: Res<PlayerProfile>,
    sound: Res<SoundEnabled>,
    music: Res<MusicVolume>,
    units: Res<UnitSystem>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    weekly: Res<Weekly>,
    build: Res<BuildState>,
    assets: Res<AssetServer>,
) {
    *page = Page::Main;
    let connected = session.is_some();
    let skin = Skin {
        font: assets.load("kw://v2/art/Lato-Bold.ttf"),
        assets: &assets,
    };
    let kind = profile.character.unwrap_or(CharacterKind::Raccoon);
    let site = sites
        .active_site()
        .map(|s| super::locations::station_label(&sites, s))
        .unwrap_or_else(|| "Station".to_owned());
    commands.spawn((
        PauseMenuUI,Interaction::None, FocusPolicy::Block, GlobalZIndex(1500),
        Node {position_type:PositionType::Absolute,width:percent(100),height:percent(100),
            align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()},
        BackgroundColor(Color::srgba(0.012,0.027,0.047,0.69))
    )).with_children(|root|{
        root.spawn((
            Node {border_radius: BorderRadius::all(px(22)), padding:UiRect::all(px(26)),column_gap:px(30),border:UiRect::all(px(1)),..default()},
            BorderColor::all(LINE),BackgroundColor(INK)
        )).with_children(|sheet|{
            // The profile view remains mounted as the right-hand pages change.
            sheet.spawn((Node {border_radius: BorderRadius::all(px(15)), width:px(410),..column(0.)},BackgroundColor(RAISED)))
                .with_children(|card|{
                    card.spawn((
                        ImageNode::default(),Portrait(kind),FullLength,Interaction::None,
                        bevy::ui::RelativeCursorPosition::default(),
                        Node{border_radius: BorderRadius::top(px(15)), width:px(410),height:px(410),..default()},
                    )).with_children(|stage|{
                        stage.spawn((
                            super::operators::Hint,
                            Node{border_radius: BorderRadius::all(px(8)), position_type:PositionType::Absolute,left:px(14),bottom:px(14),
                                padding:UiRect::axes(px(10),px(6)),..column(2.)},
                             BackgroundColor(INK.with_alpha(0.81)), Pickable::IGNORE,
                        )).with_children(|hint|{
                            hint.spawn(skin.label("Drag to turn",14.,PAPER));
                            hint.spawn(skin.label("Scroll to zoom",14.,BODY));
                        });
                    });
                    card.spawn(Node{padding:UiRect::all(px(18)),..column(6.)}).with_children(|identity|{
                        identity.spawn(spread()).with_children(|r|{
                            r.spawn(skin.label(kind.display_name(),21.,PAPER));
                            r.spawn(skin.label("OPERATOR",13.,MINT));
                        });
                        identity.spawn(skin.label(match kind{
                            CharacterKind::Ant=>"30% less charger downtime",
                            CharacterKind::Mallard=>"20% more walk-in customers",
                            CharacterKind::Raccoon=>"15% lower demand charges",
                        },16.,BODY));
                    });
                });
            for page in [Page::Main,Page::Controls,Page::Restart,Page::Leave] {
                if connected && matches!(page, Page::Restart | Page::Leave) {
                    continue;
                }
                sheet.spawn((
                    Panel(page),Node{display:if page==Page::Main{Display::Flex}else{Display::None},
                    width:px(440),justify_content:JustifyContent::SpaceBetween,..column(12.)}
                )).with_children(|panel|match page {
                    Page::Main=>{
                        panel.spawn(column(8.)).with_children(|top|{
                            if connected {
                                top.spawn(skin.label("SHARED NETWORK",15.,GOLD));
                                top.spawn(skin.label("Game menu",34.,PAPER));
                                top.spawn(skin.label(site.clone(),17.,BODY));
                            } else {
                                top.spawn(skin.label(format!("DAY {}    /    {}",clock.day,clock.time_of_day_12h()),15.,GOLD));
                                top.spawn(skin.label("Game paused",34.,PAPER));
                                top.spawn(spread()).with_children(|r|{
                                    r.spawn(skin.label(site.clone(),17.,BODY));
                                    r.spawn(skin.label(super::deck::money(game.cash),17.,MINT));
                                });
                            }
                        });
                        panel.spawn(column(9.)).with_children(|buttons|{
                            skin.button(buttons,Choice::Resume,if connected {"Back to station"} else {"Resume"},"play","Esc");
                            buttons.spawn(spread()).with_children(|row|{
                                row.spawn(Node{width:px(215),..default()}).with_children(|p|{
                                    skin.button(p,Choice::Controls,"Controls","help","›");
                                });
                                row.spawn(Node{width:px(215),..default()}).with_children(|p|{
                                    skin.button(p,Choice::Units,"Units","tune",units.label());
                                });
                            });
                            buttons.spawn(spread()).with_children(|row|{
                                for (choice,title,icon,hint) in [
                                    (Choice::Sound,"Audio","sound",sound.label()),
                                    (Choice::Music,"Music","music",music.label()),
                                ] {
                                    row.spawn(Node{width:px(215),..default()}).with_children(|p|{
                                        skin.button(p,choice,title,icon,hint);
                                    });
                                }
                            });
                        });
                        if connected {
                            panel.spawn(skin.label("The network keeps running while this menu is open.",17.,BODY));
                        } else if weekly.active() {
                            panel.spawn(skin.label(weekly.progress(),18.,GOLD));
                            skin.button(panel,Choice::Menu,"Leave challenge","prev","›");
                        } else {
                            panel.spawn(column(9.)).with_children(|p|{
                                checkpoint::mount(p);
                                skin.button(p,Choice::Menu,"Company menu","prev","›");
                                skin.button(p,Choice::Restart,"Start a new game","left","›");
                            });
                        }
                    }
                    Page::Controls=> {
                        panel.spawn(skin.label("Controls",31.,PAPER));
                        panel.spawn(column(6.)).with_children(|list|{
                            for (command,keys) in [
                                ("Pan map","Drag  /  WASD  /  arrows"),("Orbit map","Right or middle drag  /  Q  E"),
                                ("Zoom","Scroll  /  pinch"),("Fit station","Home"),
                                ("Charging row  /  neighborhood","V  /  C"),
                                ("Follow  /  next visitor","F  /  N"),("Hero order  /  hero view","H  /  O"),("Walk  /  run in hero view","WASD  /  hold right-click"),("Focus selected charger","Z"),
                                ("Previous  /  next charger","[  /  ]"),("Inspect connector  /  cable  /  meter","I  /  K  /  M"),("Energy  /  station upgrades","P  /  U"),
                                if connected { ("Network time","Real time") } else { ("Pause or resume time","Space") },("Photo mode  /  mute sound","F8  /  F9"),
                                if connected { ("Network control","Top right") } else { ("Switch 2D and 3D","F6") },("Cancel tool  /  back","Esc"),
                            ]{
                                list.spawn(spread()).with_children(|line|{
                                    line.spawn(skin.label(command,16.,BODY));
                                    line.spawn(skin.label(keys,16.,PAPER));
                                });
                            }
                        });
                        skin.button(panel,Choice::Back,"Back","prev","Esc");
                    }
                    Page::Restart=>{
                        panel.spawn(column(18.)).with_children(|top|{
                            top.spawn(skin.icon("warning",38.,CORAL));
                            top.spawn(skin.label("Start a new game?",32.,PAPER));
                            top.spawn(skin.label(format!("This ends {}’s current run on day {}. Your first new save will replace the old company, including its stations, contracts and cash.",profile.name,clock.day),19.,BODY));
                            top.spawn(skin.label("Your achievements and preferences will carry over.",17.,MINT));
                        });
                        panel.spawn(column(10.)).with_children(|actions|{
                            // The original Restart button is near the bottom edge.
                            // A double-click there must land on the safe choice.
                            skin.button(actions,Choice::Confirm,"End run and start over","left","");
                            skin.button(actions,Choice::Cancel,"Keep this game","prev","Esc");
                        });
                    }
                    Page::Leave=>{
                        panel.spawn(column(18.)).with_children(|top|{
                            top.spawn(skin.icon("warning",38.,GOLD));
                            top.spawn(skin.label(if weekly.active() { "Leave this challenge?" } else { "Return to the menu?" },32.,PAPER));
                            if weekly.active() {
                                top.spawn(skin.label("This attempt will end. Your company and your previous best scores will stay safe.",19.,BODY));
                            } else {
                                top.spawn((LeaveNote,skin.label("",19.,BODY)));
                            }
                        });
                        panel.spawn(column(10.)).with_children(|actions|{
                            // A second click on the previous page's button
                            // must never end a shift or a weekly attempt.
                            if weekly.active() {
                                skin.button(actions,Choice::Leave,"End attempt","left","");
                                skin.button(actions,Choice::Cancel,"Keep playing","prev","Esc");
                            } else {
                                skin.button(actions,Choice::Cancel,"Keep playing","prev","Esc");
                                let title = if build.is_open { "Leave shift" } else { "Leave without saving" };
                                skin.button(actions,Choice::Leave,title,"left","");
                            }
                        });
                    }
                });
            }
        });
    });
}

#[derive(Component)]
struct LeaveNote;

#[allow(clippy::too_many_arguments)]
fn navigate(
    mut page: ResMut<Page>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    choices: Query<(&Interaction, &Choice), Changed<Interaction>>,
    mut next: ResMut<NextState<AppState>>,
    saves: Res<CompanySaves>,
    weekly: Res<Weekly>,
    build: Res<BuildState>,
    mut requests: MessageWriter<SaveAction>,
) {
    let back = keys.clear_just_pressed(KeyCode::Escape);
    if *page != Page::Main {
        keys.clear_just_pressed(KeyCode::KeyR);
    }
    if back {
        if *page == Page::Main {
            next.set(AppState::Playing);
        } else {
            *page = Page::Main;
        }
        return;
    }
    for (state, action) in &choices {
        if *state != Interaction::Pressed {
            continue;
        }
        match action {
            Choice::Restart => *page = Page::Restart,
            Choice::Confirm if *page == Page::Restart => {
                requests.write(SaveAction::New);
            }
            Choice::Menu
                if build.is_open
                    || weekly.active()
                    || matches!(saves.status, SaveStatus::Failed(_) | SaveStatus::Disabled) =>
            {
                *page = Page::Leave;
            }
            Choice::Menu => {
                requests.write(SaveAction::Menu);
            }
            Choice::Leave if *page == Page::Leave => {
                let discard = !weekly.active()
                    && matches!(saves.status, SaveStatus::Failed(_) | SaveStatus::Disabled);
                requests.write(if discard {
                    SaveAction::Discard
                } else {
                    SaveAction::Menu
                });
            }
            Choice::Controls => *page = Page::Controls,
            Choice::Cancel | Choice::Back => *page = Page::Main,
            _ => {}
        }
    }
}

fn style(
    page: Res<Page>,
    mut pages: Query<(&Panel, &mut Node)>,
    mut choices: Query<(&Choice, &Interaction, &mut BackgroundColor)>,
    mut leave: Query<&mut Text, With<LeaveNote>>,
    saves: Option<Res<CompanySaves>>,
) {
    for (Panel(p), mut node) in &mut pages {
        node.display = if *p == *page {
            Display::Flex
        } else {
            Display::None
        };
    }
    for (action, interaction, mut bg) in &mut choices {
        bg.set_if_neq(BackgroundColor(
            colors(*action, *interaction != Interaction::None).0,
        ));
    }
    if *page == Page::Leave
        && let Some(saves) = saves
    {
        for mut text in &mut leave {
            let message = match &saves.summary {
                Some(save) => format!(
                    "You’ll return to the start of day {} at {}. Changes since that save will be lost.",
                    save.day, save.site
                ),
                None => {
                    "There is no saved checkpoint. If you leave now, this run will be lost.".into()
                }
            };
            text.set_if_neq(Text::new(message));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn connected_controls_and_back_switch_the_visible_panel() {
        let mut app = App::new();
        super::super::register_assets(&mut app);
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .init_resource::<kilowatt_tycoon::network::Session>()
            .init_resource::<super::super::ViewMode>()
            .init_resource::<Page>()
            .init_resource::<PlayerProfile>()
            .init_resource::<SoundEnabled>()
            .init_resource::<MusicVolume>()
            .init_resource::<UnitSystem>()
            .init_resource::<GameClock>()
            .init_resource::<MultiSiteManager>()
            .init_resource::<GameState>()
            .init_resource::<Weekly>()
            .init_resource::<BuildState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Startup, spawn)
            .add_systems(Update, local_navigation)
            .add_systems(PostUpdate, style);
        app.update();
        let mut buttons = app.world_mut().query::<(Entity, &Choice)>();
        let mut button = |choice| {
            buttons
                .iter(app.world())
                .find(|(_, c)| **c == choice)
                .unwrap()
                .0
        };
        let controls = button(Choice::Controls);
        let back = button(Choice::Back);
        let visible = |world: &World, mut id: Entity| {
            while let Some(parent) = world.get::<ChildOf>(id) {
                id = parent.parent();
                if world
                    .get::<Node>(id)
                    .is_some_and(|node| node.display == Display::None)
                {
                    return false;
                }
            }
            true
        };
        for (from, to) in [(controls, back), (back, controls)] {
            assert!(visible(app.world(), from));
            assert!(!visible(app.world(), to));
            *app.world_mut().get_mut::<Interaction>(from).unwrap() = Interaction::Pressed;
            app.update();
            assert!(!visible(app.world(), from));
            assert!(visible(app.world(), to));
        }
    }

    #[test]
    fn returning_mid_shift_allows_cancellation_before_leaving() {
        let mut app = App::new();
        app.init_resource::<Page>()
            .init_resource::<CompanySaves>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<NextState<AppState>>()
            .init_resource::<Weekly>()
            .init_resource::<BuildState>()
            .add_message::<SaveAction>()
            .add_systems(Update, navigate);
        app.world_mut().resource_mut::<BuildState>().is_open = true;
        app.world_mut().spawn((Choice::Menu, Interaction::Pressed));
        app.update();
        assert!(*app.world().resource::<Page>() == Page::Leave);
        assert!(app.world().resource::<Messages<SaveAction>>().is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(*app.world().resource::<Page>() == Page::Main);
        assert!(app.world().resource::<Messages<SaveAction>>().is_empty());
        app.world_mut().spawn((Choice::Menu, Interaction::Pressed));
        app.update();
        app.world_mut().spawn((Choice::Leave, Interaction::Pressed));
        app.update();
        assert!(matches!(
            app.world_mut()
                .resource_mut::<Messages<SaveAction>>()
                .drain()
                .next(),
            Some(SaveAction::Menu)
        ));
    }
}
