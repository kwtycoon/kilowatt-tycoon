//! Drag labels live in the same camera projection as the cart and bay.
//! Keep these out of Bevy's button handling: only a drop commits a trip.
use super::*;
use kilowatt_tycoon::resources::{CartStop, Spare};

#[derive(Component)]
pub(in crate::live::garage) enum Pin {
    Handle,
    Bay,
    Trail(usize),
}

pub(super) fn pins(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    for i in 1..12 {
        p.spawn((
            Pin::Trail(i),
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                border_radius: BorderRadius::MAX,
                position_type: PositionType::Absolute,
                width: px(7.),
                height: px(7.),
                ..default()
            },
            BackgroundColor(GOLD),
            shadow(),
        ));
    }
    for (pin, label, fill, color) in [
        (Pin::Bay, format!("Bay {:02}", s.number), INK, MINT),
        (Pin::Handle, "Drag cart".to_owned(), GOLD, INK),
    ] {
        p.spawn((
            pin,
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                border_radius: BorderRadius::all(px(9.)),
                position_type: PositionType::Absolute,
                width: px(102.),
                height: px(35.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(2.)),
                ..default()
            },
            BackgroundColor(fill),
            BorderColor::all(color),
            shadow(),
        ))
        .with_child(ui.label(label, 16., color));
    }
}

pub(in crate::live::garage) fn update(
    garage: Res<Garage>,
    scale: Res<UiScale>,
    window: Single<&Window>,
    mut pins: Query<(&Pin, &mut Node, &mut Visibility, &mut BackgroundColor)>,
) {
    let Some(s) = garage.active.as_ref().filter(|s| s.placing()) else {
        return;
    };
    let find = |point| {
        s.targets
            .iter()
            .find(|t| t.point == point)
            .map(|t| t.pos / scale.0)
    };
    let (Some(start), Some(end)) = (find(Point::Cart), find(Point::Cabinet)) else {
        for (_, _, mut show, _) in &mut pins {
            *show = Visibility::Hidden;
        }
        return;
    };
    let drag = s
        .drag
        .filter(|d| d.dragged && d.target.is_some_and(|t| t.point == Point::Cart));
    let hand = drag.map_or(start, |d| d.position / scale.0);
    let hit = (end - hand).abs().cmple(vec2(65., 58.)).all();
    let area = canvas(&window, scale.0, s);
    let min = area.min / scale.0 + vec2(55., 22.);
    let max = (area.max / scale.0 - vec2(55., 22.)).max(min);
    for (pin, mut n, mut show, mut bg) in &mut pins {
        let p = match pin {
            Pin::Handle => {
                let p = if drag.is_some() {
                    hand
                } else {
                    start + Vec2::Y * 33.
                };
                p.clamp(min, max) - vec2(51., 17.5)
            }
            Pin::Bay => {
                bg.0 = if hit { Color::srgb_u8(15, 96, 89) } else { INK };
                (end - Vec2::Y * 33.).clamp(min, max) - vec2(51., 17.5)
            }
            Pin::Trail(i) => {
                bg.0 = if hit { MINT } else { GOLD };
                hand.lerp(end, *i as f32 / 12.) - Vec2::splat(3.5)
            }
        };
        n.left = px(p.x);
        n.top = px(p.y);
        *show = Visibility::Inherited;
    }
}

pub(super) fn manifest(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let stock = s.delivery.stock;
    let at = match stock.stop {
        CartStop::Locker => "At locker",
        CartStop::Entrance => "At entrance",
        CartStop::Bay(_) if s.docked() => "At bay",
        CartStop::Bay(_) => "At previous bay",
        CartStop::Parked { .. } => "On site",
    };
    if s.briefing {
        let summary = if s.short_cable() {
            "Cable empty"
        } else if stock.full() {
            "Full"
        } else {
            "Check stock"
        };
        ui.metric(
            p,
            "Parts cart",
            format!("{at}  ·  {summary}"),
            if s.short_cable() { WARNING } else { MINT },
        );
        return;
    }
    if s.delivery.run.is_none() {
        ui.metric(p, "Parts cart", at.into(), MINT);
    }
    for pair in Spare::ALL.chunks(2) {
        p.spawn(row(22.)).with_children(|r| {
            for &part in pair {
                let ready = stock.has(part);
                let color = if ready { MINT } else { GOLD };
                r.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        padding: UiRect::vertical(px(5.)),
                        border: UiRect::bottom(px(1.)),
                        ..spaced()
                    },
                    BorderColor::all(LINE),
                    Pickable::IGNORE,
                ))
                .with_children(|bin| {
                    bin.spawn(ui.label(part.name(), 14., DIM));
                    bin.spawn(ui.label(if ready { "1" } else { "0" }, 16., color));
                });
            }
        });
    }
    if s.placing() {
        p.spawn(ui.label(
            "Restock at the locker. Pay only for parts you fit.",
            14.,
            DIM,
        ));
    }
}
