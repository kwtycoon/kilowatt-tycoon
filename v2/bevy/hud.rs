//! Screen-space UI. Only the simulation owns prices, power and station state.
use super::{Game, Tool};
use bevy::prelude::*;
use kwtycoon_sim::{ALLOWANCE, CAPACITY, MODELS, PEAK_RATE, REPAIR_COST, REWARD, Status, TARGET};

const GOLD: Color = Color::srgb(1., 0.78, 0.11);
const INK: Color = Color::srgb(0.08, 0.08, 0.09);
const PANEL: Color = Color::srgba(0.115, 0.115, 0.12, 0.984);
const SOFT: Color = Color::srgba(1., 1., 1., 0.085);
const DIM: Color = Color::srgb(0.79, 0.80, 0.83);
const RED: Color = Color::srgb(1., 0.35, 0.31);
const CLEAR: Color = Color::NONE;

pub(super) fn install(app: &mut App) {
    app.init_resource::<Confirm>().add_systems(
        Update,
        (click, hover, draw.after(super::plaza::markers)).chain(),
    );
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Action {
    None,
    Close,
    Speed(u32),
    Toggle(Tool),
    Select(usize),
    Install { id: usize, from: usize, to: usize },
    Repair(usize, Option<u32>),
    Run(&'static str, usize, f64),
    Restart,
}

#[derive(Resource, Default)]
struct Confirm(bool);

fn click(
    mut game: ResMut<Game>,
    mut confirm: ResMut<Confirm>,
    buttons: Query<(&Interaction, &Action), Changed<Interaction>>,
) {
    for (interaction, action) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if *action != Action::Restart {
            confirm.0 = false;
        }
        match *action {
            Action::None => {}
            Action::Close if game.tool.is_some() => game.tool = None,
            Action::Close => game.select(None),
            Action::Speed(speed) => game.speed = speed,
            Action::Toggle(t) => game.tool = (game.tool != Some(t)).then_some(t),
            Action::Select(id) => {
                game.tool = None;
                game.select(Some(id));
            }
            // A tick can change a bay between layout and input. Bind paid actions to
            // the offer the player saw, even when a new driver is assigned there.
            Action::Install { id, from, to } => {
                let bay = &game.view.bays[id - 1];
                if game.selected == Some(id)
                    && bay.model == from
                    && bay.vehicle.is_none()
                    && matches!(bay.status, Status::Empty | Status::Available)
                {
                    game.act(if from == 0 { "build" } else { "upgrade" }, id, to as f64);
                } else {
                    game.message = "Bay changed. No purchase made.".into();
                }
            }
            Action::Repair(id, vehicle) => {
                let bay = &game.view.bays[id - 1];
                if game.selected == Some(id)
                    && bay.status == Status::Fault
                    && bay.cable
                    && bay.vehicle == vehicle
                {
                    game.act("repair", id, 0.);
                } else {
                    game.message = "Bay changed. No technician dispatched.".into();
                }
            }
            Action::Run(kind, id, value) => game.act(kind, id, value),
            Action::Restart if confirm.0 => {
                confirm.0 = false;
                game.restart();
            }
            Action::Restart => confirm.0 = true,
        }
    }
}

// Positions use the same art-space scale as the 1672 x 941 reference.
#[derive(PartialEq)]
struct Tile {
    rect: [f32; 4],
    caption: String,
    font: f32,
    foreground: Color,
    background: Color,
    action: Action,
    angle: f32,
    image: Option<(&'static str, f32, Color)>,
    stacked: bool,
    align_left: bool,
}

#[derive(Default)]
struct Layout(Vec<Tile>);

impl Layout {
    fn put(
        &mut self,
        rect: [f32; 4],
        label: impl Into<String>,
        font: f32,
        foreground: Color,
        background: Color,
        action: Action,
    ) -> &mut Tile {
        self.0.push(Tile {
            rect,
            caption: label.into(),
            font,
            foreground,
            background,
            action,
            angle: 0.,
            image: None,
            stacked: false,
            align_left: false,
        });
        self.0.last_mut().expect("tile just added")
    }
    fn plate(&mut self, rect: [f32; 4], color: Color) -> &mut Tile {
        self.put(rect, "", 1., CLEAR, color, Action::None)
    }
    fn label(&mut self, rect: [f32; 4], label: impl Into<String>, font: f32, color: Color) {
        self.put(rect, label, font, color, CLEAR, Action::None);
    }
    fn link(&mut self, from: Vec2, to: Vec2) {
        let elbow = vec2(to.x + (from.x - to.x) * 0.23, to.y);
        self.plate(
            [
                to.x.min(elbow.x),
                to.y - 1.,
                (to.x - elbow.x).abs() + 1.,
                2.,
            ],
            GOLD,
        );
        let to = elbow;
        let d = to - from;
        let mid = (from + to) * 0.5;
        self.plate([mid.x - d.length() * 0.5, mid.y - 1., d.length(), 2.], GOLD)
            .angle = bevy::math::ops::atan2(d.y, d.x);
        self.plate([from.x - 6., from.y - 6., 12., 12.], GOLD);
    }
}

fn dollars(n: f64) -> String {
    let mut amount = format!("{:.0}", n.abs());
    for i in (1..amount.len()).rev().skip(2).step_by(3) {
        amount.insert(i, ',');
    }
    format!("{}${amount}", if n < 0. { "-" } else { "" })
}

fn chrome(ui: &mut Layout, g: &Game, w: f32, h: f32) {
    let s = &g.view;
    let site = Action::Toggle(Tool::Site);
    ui.plate([16., 12., 388., 50.], PANEL);
    ui.put(
        [20., 14., 324., 46.],
        "Quick Charge Express",
        23.,
        Color::WHITE,
        CLEAR,
        site,
    )
    .image = Some(("assets/ui/apple-touch-icon.png", 46., Color::WHITE));
    ui.put([344., 14., 56., 46.], "", 1., CLEAR, CLEAR, site)
        .image = Some(("v2/art/icons/down.png", 32., Color::WHITE));
    let x = (w - 600.) / 2.;
    ui.plate([x, 12., 600., 50.], PANEL);
    ui.put(
        [x + 4., 14., 209., 46.],
        dollars(s.cash),
        23.,
        Color::WHITE,
        CLEAR,
        Action::Toggle(Tool::Reports),
    )
    .image = Some(("v2/art/icons/wallet.png", 37., Color::WHITE));
    ui.plate([x + 215., 22., 1., 30.], DIM);
    let power = Action::Toggle(Tool::Power);
    ui.put(
        [x + 217., 14., 260., 32.],
        format!("{:.0} / {CAPACITY} kVA", s.load),
        20.,
        Color::WHITE,
        CLEAR,
        power,
    )
    .image = Some(("v2/art/icons/zap.png", 33., GOLD));
    ui.plate([x + 275., 47., 185., 7.], SOFT).action = power;
    ui.plate(
        [x + 275., 47., 185. * s.load as f32 / CAPACITY as f32, 7.],
        GOLD,
    )
    .action = power;
    ui.plate([x + 482., 22., 1., 30.], DIM);
    ui.put(
        [x + 486., 14., 110., 46.],
        format!("{:.1}", s.rating),
        23.,
        Color::WHITE,
        CLEAR,
        site,
    )
    .image = Some(("v2/art/icons/star.png", 38., GOLD));

    ui.plate([w - 392., 12., 376., 50.], PANEL);
    ui.label(
        [w - 388., 15., 196., 44.],
        format!("Day {}  {:02}:{:02}", s.day, s.minute / 60, s.minute % 60),
        20.,
        Color::WHITE,
    );
    ui.plate([w - 193., 22., 1., 30.], DIM);
    for (i, (speed, path)) in [
        (0, "v2/art/icons/pause.png"),
        (1, "v2/art/icons/play.png"),
        (4, "v2/art/icons/fast.png"),
    ]
    .into_iter()
    .enumerate()
    {
        let active = g.speed == speed;
        ui.put(
            [w - 182. + 52. * i as f32, 18., 48., 38.],
            "",
            1.,
            CLEAR,
            if active { GOLD } else { CLEAR },
            Action::Speed(speed),
        )
        .image = Some((path, 30., if active { INK } else { Color::WHITE }));
    }
    let x = (w - 690.) / 2.;
    ui.plate([x, h - 105., 690., 89.], PANEL);
    let active = g.tool.unwrap_or(Tool::Operations);
    for (i, (tool, label, image)) in [
        (Tool::Build, "Build", "v2/art/icons/hammer.png"),
        (Tool::Power, "Power", "v2/art/icons/zap.png"),
        (Tool::Operations, "Operations", "v2/art/icons/wrench.png"),
        (Tool::Pricing, "Pricing", "v2/art/icons/coins.png"),
        (Tool::Reports, "Reports", "v2/art/icons/reports.png"),
    ]
    .into_iter()
    .enumerate()
    {
        let left = x + 138. * i as f32;
        if i > 0 {
            ui.plate([left, h - 84., 1., 46.], SOFT);
        }
        let tint = if active == tool { GOLD } else { Color::WHITE };
        let tile = ui.put(
            [left + 3., h - 100., 132., 78.],
            label,
            19.,
            tint,
            CLEAR,
            Action::Toggle(tool),
        );
        tile.image = Some((image, 40., tint));
        tile.stacked = true;
    }
    if !g.message.is_empty() {
        ui.put(
            [w * 0.5 - 310., 75., 620., 42.],
            &g.message,
            16.,
            Color::WHITE,
            PANEL,
            Action::None,
        );
    }
}

fn condition(b: &kwtycoon_sim::BayView) -> String {
    match b.status {
        Status::Empty => "Vacant".into(),
        Status::Available => "Available".into(),
        Status::Arriving => "Driver arriving".into(),
        Status::Charging => format!("{:.1} kW", b.power),
        Status::Fault if b.cable => "Damaged cable".into(),
        Status::Fault => "Communication error".into(),
        Status::Rebooting => "Rebooting".into(),
        Status::Repairing => "Repair in progress".into(),
    }
}

/// Use the open area above the nearest row when a side card would hide
/// adjacent cabinets. Return the common geometry used for input tests.
pub(super) fn card_position(anchor: Vec2, size: Vec2, height: f32) -> (Vec2, Vec2) {
    let width = 318.;
    if anchor.x > size.x - 515. && anchor.y > height + 215. {
        let x = (anchor.x - 38.).min(size.x - width - 16.);
        let y = anchor.y - height - 128.;
        return (vec2(x, y), vec2(x + width * 0.44, y + height));
    }
    let right = anchor.x + 184. + width < size.x - 12.;
    let x = if right {
        anchor.x + 184.
    } else {
        anchor.x - 184. - width
    };
    let y = (anchor.y - height * 0.32).clamp(80., size.y - height - 115.);
    (
        vec2(x, y),
        vec2(if right { x } else { x + width }, y + height * 0.5),
    )
}

fn panel(ui: &mut Layout, g: &Game, size: Vec2, anchor: Vec2, confirm: bool) {
    let s = &g.view;
    let mut rows: Vec<(String, Action)> = vec![];
    let mut primary = false;
    let title = match g.tool {
        Some(t @ (Tool::Build | Tool::Operations)) => {
            for b in &s.bays {
                let detail = match (t, b.status) {
                    (Tool::Build, Status::Empty) => "Install charger".into(),
                    (Tool::Build, Status::Available) if b.model + 1 < MODELS.len() => {
                        "Upgrade".into()
                    }
                    _ => condition(b),
                };
                rows.push((format!("Bay {:02}    {detail}", b.id), Action::Select(b.id)));
            }
            if t == Tool::Build {
                "Build & upgrade".into()
            } else {
                format!("Operations  /  {} waiting", s.queue)
            }
        }
        Some(Tool::Power) => {
            rows.push((
                format!("{:.0} kW in use   /   {} kW limit", s.load, s.limit),
                Action::None,
            ));
            rows.push((
                format!("Peak {:.0} kW    ${PEAK_RATE}/kW above {ALLOWANCE}", s.peak),
                Action::None,
            ));
            for step in [-10., 10.] {
                let next = (f64::from(s.limit) + step).clamp(100., f64::from(CAPACITY));
                rows.push((
                    format!("Set limit to {next} kW"),
                    if next == f64::from(s.limit) {
                        Action::None
                    } else {
                        Action::Run("limit", 0, next)
                    },
                ));
            }
            "Power".into()
        }
        Some(Tool::Pricing) => {
            rows.push((
                format!("New sessions   ${:.2} / kWh", s.price),
                Action::None,
            ));
            rows.push(("Lower rates attract more drivers.".into(), Action::None));
            for step in [-0.01, 0.01] {
                let next = ((s.price + step) * 100.).round().clamp(20., 90.) / 100.;
                rows.push((
                    format!("Set price to ${next:.2} / kWh"),
                    if next == s.price {
                        Action::None
                    } else {
                        Action::Run("price", 0, next)
                    },
                ));
            }
            "Pricing".into()
        }
        Some(Tool::Reports) => {
            for label in [
                format!("{} sessions    {} drivers lost", s.sessions, s.lost),
                format!("{:.1} kWh sold", s.energy),
                format!("Peak load  {:.0} kW", s.peak),
                format!("Operating profit  {}", dollars(s.profit)),
            ] {
                rows.push((label, Action::None));
            }
            format!("Day {} reports", s.day)
        }
        Some(Tool::Site) => {
            rows.push((
                format!("Quick turnover   {} / {TARGET}", s.sessions),
                Action::None,
            ));
            rows.push((
                format!("Serve {TARGET} drivers for {}.", dollars(REWARD as f64)),
                Action::None,
            ));
            rows.push((
                "Right drag to orbit   •   Wheel to zoom".into(),
                Action::None,
            ));
            rows.push((
                "WASD to pan   •   F to focus   •   0 to reset".into(),
                Action::None,
            ));
            rows.push((
                (if confirm {
                    "Confirm restart"
                } else {
                    "Restart site"
                })
                .into(),
                Action::Restart,
            ));
            "Quick Charge Express".into()
        }
        None => {
            let Some(b) = s.bays.iter().find(|b| Some(b.id) == g.selected) else {
                return;
            };
            let id = b.id;
            if b.status != Status::Empty {
                rows.push((condition(b), Action::None));
            }
            match b.status {
                Status::Available | Status::Empty => {
                    for (to, model) in MODELS.iter().enumerate().skip(b.model + 1) {
                        let price = dollars((model.cost - MODELS[b.model].cost) as f64);
                        let name = if to == 1 {
                            format!("{} {} kW", model.name, f64::from(model.power) / 10.)
                        } else {
                            format!("{} kW", model.name)
                        };
                        rows.push((
                            format!("{name}  {price}"),
                            Action::Install {
                                id,
                                from: b.model,
                                to,
                            },
                        ));
                    }
                }
                Status::Fault => {
                    primary = true;
                    rows.push(if b.cable {
                        (
                            format!("Repair   ${REPAIR_COST}"),
                            Action::Repair(id, b.vehicle),
                        )
                    } else {
                        ("Soft reboot".into(), Action::Run("reboot", id, 0.))
                    });
                }
                Status::Arriving => {}
                _ => rows.push((
                    format!("{:.0}%   {} min left", b.progress * 100., b.remaining),
                    Action::None,
                )),
            }
            if b.model == 0 {
                format!("Build in bay {id:02}")
            } else {
                format!("Charger {id:02}")
            }
        }
    };
    let width = if g.tool.is_some() { 430. } else { 318. };
    let height = 66. + rows.len() as f32 * 52.;
    let (x, y) = match g.tool {
        Some(Tool::Site) => (16., 78.),
        Some(_) => ((size.x - width) / 2., size.y - height - 122.),
        None => {
            let (corner, point) = card_position(anchor, size, height);
            let Vec2 { x, y } = corner;
            let direction = (point - anchor).normalize_or_zero();
            ui.link(anchor + direction * 18., point);
            (x, y)
        }
    };
    ui.plate([x, y, width, height], PANEL);
    ui.put(
        [x + 20., y + 4., width - 68., 45.],
        title,
        25.,
        Color::WHITE,
        CLEAR,
        Action::None,
    )
    .align_left = true;
    ui.put(
        [x + width - 48., y + 4., 42., 40.],
        "X",
        18.,
        Color::WHITE,
        CLEAR,
        Action::Close,
    );
    ui.plate([x + 18., y + 49., width - 36., 1.], SOFT);
    for (i, (label, action)) in rows.into_iter().enumerate() {
        let (fg, bg) = match action {
            Action::None if primary => {
                ui.plate([x + 23., y + 67., 18., 18.], RED);
                ui.put(
                    [x + 54., y + 53., width - 64., 45.],
                    label,
                    21.,
                    Color::WHITE,
                    CLEAR,
                    Action::None,
                )
                .align_left = true;
                continue;
            }
            Action::None => (DIM, CLEAR),
            _ if primary => (INK, GOLD),
            _ => (Color::WHITE, SOFT),
        };
        ui.put(
            [x + 16., y + 56. + i as f32 * 52., width - 32., 45.],
            label,
            if primary { 21. } else { 18. },
            fg,
            bg,
            action,
        );
    }
}

#[derive(Component)]
struct BaseColor(Color);

fn hover(
    mut buttons: Query<
        (&Action, &Interaction, &BaseColor, &mut BackgroundColor),
        Changed<Interaction>,
    >,
) {
    for (action, interaction, base, mut color) in &mut buttons {
        if *action != Action::None {
            color.0 = match interaction {
                Interaction::None => base.0,
                _ if base.0 == GOLD => Color::srgb(1., 0.88, 0.31),
                Interaction::Hovered => Color::srgba(1., 1., 1., 0.17),
                Interaction::Pressed => Color::srgba(1., 1., 1., 0.28),
            };
        }
    }
}

impl Tile {
    fn spawn(&self, commands: &mut Commands, assets: &AssetServer, scale: f32, z: i32) -> Entity {
        let [x, y, w, h] = self.rect.map(|n| px(n * scale));
        let panel = self.background == PANEL;
        let radius = if panel { 14. } else { 8. };
        let mut root = commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: x,
                top: y,
                width: w,
                height: h,
                justify_content: if self.align_left {
                    JustifyContent::Start
                } else {
                    JustifyContent::Center
                },
                flex_direction: if self.stacked {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                column_gap: px(12. * scale),
                align_items: AlignItems::Center,
                border: UiRect::all(px(if panel { 1. } else { 0. })),
                ..default()
            },
            UiTransform::from_rotation(Rot2::radians(self.angle)),
            GlobalZIndex(z),
            BorderColor::all(Color::srgba(1., 1., 1., 0.45)),
            BorderRadius::all(px(scale * radius)),
            BackgroundColor(self.background),
            BaseColor(self.background),
            self.action,
            Button,
        ));
        if let Some((path, size, tint)) = self.image {
            root.with_child((
                ImageNode::new(assets.load(path)).with_color(tint),
                Node {
                    width: px(size * scale),
                    height: px(size * scale),
                    ..default()
                },
            ));
        }
        if !self.caption.is_empty() {
            root.with_child((
                Text::new(&self.caption),
                TextFont {
                    font: assets.load("v2/art/Lato-Bold.ttf"),
                    font_size: self.font * scale,
                    ..default()
                },
                TextColor(self.foreground),
            ));
        }
        root.id()
    }
}

// Retain unchanged UI nodes and their interaction state across simulation ticks.
#[derive(Default)]
struct Cache {
    scale: f32,
    tiles: Vec<(Entity, Tile)>,
}

fn draw(
    mut commands: Commands,
    window: Single<&Window>,
    game: Res<Game>,
    confirm: Res<Confirm>,
    assets: Res<AssetServer>,
    mut cache: Local<Cache>,
) {
    let scale = (window.width() / 1672.).min(window.height() / 941.);
    if scale <= 0. {
        return;
    }
    let size = Vec2::new(window.width(), window.height()) / scale;
    let mut ui = Layout::default();
    chrome(&mut ui, &game, size.x, size.y);
    panel(&mut ui, &game, size, game.anchor / scale, confirm.0);
    let resized = scale != cache.scale;
    cache.scale = scale;
    let count = ui.0.len();
    for (i, tile) in ui.0.into_iter().enumerate() {
        if let Some((entity, previous)) = cache.tiles.get(i) {
            if !resized && *previous == tile {
                continue;
            }
            commands.entity(*entity).despawn();
        }
        let id = tile.spawn(&mut commands, &assets, scale, 10 + i as i32);
        if i < cache.tiles.len() {
            cache.tiles[i] = (id, tile)
        } else {
            cache.tiles.push((id, tile))
        }
    }
    for (id, _) in cache.tiles.drain(count..) {
        commands.entity(id).despawn();
    }
}
