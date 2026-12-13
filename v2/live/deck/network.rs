//! Network ownership occupies the solo clock controls in the game's deck.
//! Keep the painted revision with the button, so a late click on "Give to
//! …" cannot grant a different person control.
use super::*;
use kilowatt_tycoon::network::{ControlRequest, Session};
use kilowatt_tycoon::ui::input::Interaction;

#[derive(Component, Clone, Copy)]
enum Field {
    Owner,
    Control,
    Release,
}

#[derive(Component, Default)]
struct Binding {
    generation: u64,
    revision: Option<u32>,
    request: Option<ControlRequest>,
}

pub(in crate::live) fn install(app: &mut App) {
    app.add_systems(Update, press.run_if(in_state(AppState::Playing)))
        .add_systems(
            PostUpdate,
            readings.after(super::layout).before(UiSystems::Prepare),
        );
}

pub(super) fn ownership(row: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    for (field, name) in [
        (Field::Owner, "Network owner"),
        (Field::Control, "Network control"),
        (Field::Release, "Release control"),
    ] {
        row.spawn((button(field), Name::new(name), Binding::default()))
            .with_child(label(font, "", 16., PAPER));
    }
}

fn press(
    mut session: ResMut<Session>,
    buttons: Query<(&Interaction, &Binding), Changed<Interaction>>,
) {
    for (interaction, binding) in &buttons {
        if *interaction == Interaction::Pressed
            && session.generation() == binding.generation
            && session.control().map(|c| c.revision) == binding.revision
            && let Some(request) = binding.request
        {
            let _ = session.request(request);
        }
    }
}

fn short(name: &str) -> String {
    if name.chars().count() > 14 {
        format!("{}…", name.chars().take(13).collect::<String>())
    } else {
        name.into()
    }
}

#[allow(clippy::type_complexity)]
fn readings(
    session: Res<Session>,
    mut buttons: Query<(
        &Field,
        &mut Binding,
        &mut Node,
        &Interaction,
        &mut BackgroundColor,
        &Children,
    )>,
    mut texts: Query<(&mut Text, &mut TextColor)>,
) {
    use ControlRequest::{Handoff, Request};
    use Field::*;
    let control = session.control();
    for (field, mut binding, mut node, interaction, mut bg, children) in &mut buttons {
        let (caption, color, request) = match (field, control) {
            (Owner, None) if session.latest().is_some() && !session.connected() => {
                ("Disconnected".into(), WARN, None)
            }
            (Owner, None) => ("Connecting…".into(), GOLD, None),
            (Owner, Some(c)) if c.yours => ("In control".into(), MINT, None),
            (Owner, Some(c)) => (
                c.owner
                    .as_deref()
                    .map_or_else(|| "Unclaimed".into(), |n| format!("{} controls", short(n))),
                GOLD,
                None,
            ),
            (Release, Some(c)) if c.yours => {
                ("Release".into(), PAPER, Some(ControlRequest::Release))
            }
            (Control, Some(c)) if c.yours && c.requested_by.is_some() => (
                format!(
                    "Give to {}",
                    short(c.requested_by.as_deref().unwrap_or_default())
                ),
                GOLD,
                Some(Handoff),
            ),
            (Control, Some(c)) if !c.yours && c.waiting => ("Requested".into(), PAPER, None),
            (Control, Some(c)) if !c.yours => (
                if c.owner.is_some() {
                    "Request"
                } else {
                    "Take control"
                }
                .into(),
                MINT,
                Some(Request),
            ),
            _ => {
                node.display = Display::None;
                binding.request = None;
                continue;
            }
        };
        node.display = Display::Flex;
        node.padding = UiRect::horizontal(px(8));
        binding.generation = session.generation();
        binding.revision = control.map(|c| c.revision);
        binding.request = request;
        bg.0 = match (request, interaction) {
            (None, _) => Color::NONE,
            (_, Interaction::Hovered) => Color::srgb_u8(58, 94, 128),
            (_, Interaction::Pressed) => Color::srgb_u8(32, 106, 98),
            _ => Color::srgb_u8(36, 57, 82),
        };
        if let Ok((mut text, mut tint)) = texts.get_mut(children[0]) {
            if text.0 != caption {
                text.0 = caption;
            }
            if tint.0 != color {
                tint.0 = color;
            }
        }
    }
}
