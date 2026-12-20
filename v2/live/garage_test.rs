//! A real First Street job, via the public service UI. No tutorial, sound,
//! network, or company save. The deterministic incident choice is native only.
use super::{PLAN, Run, drive};
use crate::live::{
    charger::garage::Part,
    garage::{
        self, ButtonAction, Garage, QuotePage,
        flow::{Choice, ServiceFlow},
    },
    record::Recording,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
    ui::{CalculatedClip, UiGlobalTransform},
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{
        Charger, ChargerTier, FaultType, LeadWear, PatienceLevel, SeveredCable, VehicleType,
    },
    helpers::GamePointer,
    resources::*,
    states::AppState,
    systems::{
        AmbientTrafficTimer,
        garage::{Action, BayStatus, Incident, Location, Status, Test},
    },
};
use std::time::Duration;

#[derive(Copy, Clone)]
struct Stroke {
    point: Vec2,
    offset: Vec2,
    at: u32,
    frames: u32,
    reverse: bool,
    step: u32,
}

// The second cable job deliberately takes an empty cart to a different
// charger before going back for the missing part.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CartRun {
    First,
    Empty,
    ToLocker,
    Back,
}

#[derive(Resource, Default)]
struct Trial {
    cart: Option<CartRun>,
    operator: Option<Entity>,
    departure: Option<(f32, &'static str, f32)>,
    unit: Option<Entity>,
    ticks: usize,
    wait: usize,
    last: u32,
    spare: LeadWear,
    stage: u8,
    live: bool,
    fatal: bool,
    ac: bool,
    canopy: bool,
    enabled: bool,
    touch: bool,
    rework: bool,
    failed: bool,
    paused: Option<(u32, f32)>,
    pause_done: bool,
    pressed: Option<Stroke>,
    fit: bool,
    clear: bool,
    defer: bool,
    watched: Option<Entity>,
    receipt_frames: usize,
    watch_frames: usize,
    reserved: bool,
    rack: bool,
    dc: Option<u16>,
    view: u8,
    initial_rep: i32,
    initial_failed: i32,
    reversed: bool,
    twin_step: u8,
    hand_frame: u32,
    first_power: usize,
    picked: u32,
    snaps: usize,
    files: usize,
    captured: Vec<String>,
    elapsed: f32,
    ledger: usize,
}

pub(super) fn install(app: &mut App) {
    let args: Vec<_> = std::env::args().collect();
    let flag = |v: &str| args.iter().any(|a| a == v);
    // Size the portrait surface before the first frame. Resizing a live
    // surface in Update leaves one frame with mismatched depth textures.
    if !flag("--verify-garage-touch") && std::env::var_os("KW_TOUR_FRAMES").is_none() {
        let cart = flag("--verify-garage-cart");
        app.add_systems(Startup, move |mut window: Single<&mut Window>| {
            let (w, h) = if cart { (1280, 720) } else { (2240, 1260) };
            window.resolution.set_physical_resolution(w, h);
        });
    }
    if flag("--verify-garage-touch") {
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set(390., 844.);
        });
    }
    let unit = flag("--verify-garage-rack")
        .then(garage::shift::practice_unit)
        .flatten();
    let canopy = flag("--verify-garage-canopy");
    let ac = flag("--verify-garage-ac");
    let mut run = app.world_mut().resource_mut::<Run>();
    run.cabinet = unit;
    run.canopy = canopy.then_some(if ac { (4, 5) } else { (10, 9) });
    app.insert_resource(Trial {
        cart: flag("--verify-garage-cart").then_some(CartRun::First),
        dc: unit
            .and_then(|tool| tool.charger_model())
            .map(|pad| pad.power_kw() as u16),
        live: flag("--verify-garage-live") || flag("--verify-garage-fatal"),
        fatal: flag("--verify-garage-fatal"),
        ac,
        canopy,
        touch: flag("--verify-garage-touch"),
        rework: flag("--verify-garage-rework"),
        fit: flag("--verify-garage-fit"),
        clear: flag("--verify-garage-clear") || flag("--verify-garage-flow"),
        defer: flag("--verify-garage-flow"),
        rack: flag("--verify-garage-rack"),
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        if std::env::var_os("KW_TOUR_FRAMES").is_some() {
            1. / 30.
        } else {
            1. / 12.
        },
    )))
    .add_systems(
        Update,
        press
            .after(drive)
            .before(garage::control)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, observe);
}

type ButtonBounds = (
    &'static ButtonAction,
    &'static ComputedNode,
    &'static UiGlobalTransform,
    Option<&'static CalculatedClip>,
);

type Operators<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Transform, &'static InheritedVisibility),
    With<crate::live::host::Host>,
>;

type StationButton = (
    &'static Choice,
    &'static mut Interaction,
    &'static InheritedVisibility,
    &'static ComputedNode,
    Has<crate::live::welcome::assistance::LotPin>,
);

#[allow(clippy::too_many_arguments)]
fn press(
    mut t: ResMut<Trial>,
    mut garage: ResMut<Garage>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    mut ui: Query<(&ButtonAction, &mut Interaction)>,
    bounds: Query<ButtonBounds>,
    mut prompts: Query<StationButton, Without<ButtonAction>>,
    flow: Res<ServiceFlow>,
    mode: Res<crate::live::ViewMode>,
    tags: Query<(&ButtonAction, &InheritedVisibility, &ComputedNode), With<garage::Callout>>,
    window: Single<&Window>,
    clock: Res<GameClock>,
) {
    let Some(unit) = t.unit else {
        return;
    };
    let mut click = |choice, on_lot| {
        if let Some((_, mut i, _, _, _)) = prompts.iter_mut().find(|(a, _, visible, node, pin)| {
            **a == choice && *pin == on_lot && visible.get() && !node.is_empty()
        }) {
            *i = Interaction::Pressed;
            true
        } else {
            false
        }
    };
    if t.stage == 1 && t.rack && std::env::var_os("KW_TOUR_FRAMES").is_none() {
        t.wait += 1;
        if t.captured.iter().any(|s| s == "alert") && click(Choice::Open(unit), true) {
            assert!(clock.is_paused());
            t.wait = 0;
            t.stage = 2;
        }
        return;
    }
    if t.stage == 6 {
        if flow
            .notice
            .as_ref()
            .is_some_and(|n| n.title == "Ready for service")
            && click(Choice::Open(unit), false)
        {
            t.stage = 7;
        }
        return;
    }
    if t.stage == 7 {
        let s = garage
            .active
            .as_ref()
            .expect("reservation reopened the same work order");
        assert!(s.briefing && s.unit() == unit && s.occupancy == BayStatus::Free);
        keys.press(KeyCode::Escape);
        t.stage = 8;
        return;
    }
    if t.stage == 8 {
        if click(Choice::Release(unit), false) {
            t.stage = 10;
        }
        return;
    }
    if t.stage == 4 && t.ac && !t.enabled {
        if t.captured.iter().any(|s| s == "disabled") && click(Choice::Enable(unit), false) {
            t.enabled = true;
        }
        return;
    }
    if t.stage == 4
        && t.watched.is_none()
        && t.captured.iter().any(|s| s == "visitor")
        && let Some(Choice::Watch(id, visitor)) = flow.notice.as_ref().and_then(|n| n.primary)
        && click(Choice::Watch(id, visitor), false)
    {
        assert_eq!(id, unit);
        t.watched = Some(visitor);
        return;
    }
    if t.stage == 4
        && flow
            .notice
            .as_ref()
            .is_some_and(|n| n.title == "First visit complete")
    {
        if mode.follow.enabled {
            keys.press(KeyCode::KeyF);
        } else if t.receipt_frames > 10 && t.snaps == t.files && click(Choice::Dismiss(unit), false)
        {
            t.stage = 9;
        }
        return;
    }
    if t.stage == 1 {
        if t.canopy && t.wait < 6 {
            t.wait += 1;
            return;
        }
        if t.touch {
            assert!(window.width() < window.height());
        }
        keys.press(if t.live { KeyCode::KeyH } else { KeyCode::KeyJ });
        t.stage = 2;
        return;
    }
    for k in [
        KeyCode::KeyJ,
        KeyCode::KeyH,
        KeyCode::KeyC,
        KeyCode::KeyU,
        KeyCode::KeyG,
        KeyCode::Enter,
        KeyCode::KeyP,
    ] {
        keys.release(k);
    }
    let Some(s) = garage.active.as_mut() else {
        return;
    };
    s.test_roll = Some(if t.fatal { 0.0 } else { 0.8 });
    let w = s.work();
    if t.live {
        assert_ne!(w.walking, Some(Location::Panel));
        assert_ne!(w.location, Location::Panel);
    }
    if t.clear {
        t.wait += 1;
        match s.occupancy {
            BayStatus::Occupied(visitor, _) => {
                assert!(s.primary().is_none() && s.briefing);
                // Enter must never dismiss a paying customer.
                if t.wait == 3 {
                    keys.press(KeyCode::Enter);
                } else if t.wait == 24 {
                    let action = if t.defer {
                        ButtonAction::AfterVisit
                    } else {
                        ButtonAction::SendAway(visitor)
                    };
                    let (_, mut button) = ui.iter_mut().find(|(b, _)| **b == action).unwrap();
                    *button = Interaction::Pressed;
                    if t.defer {
                        t.stage = 6;
                    }
                }
            }
            BayStatus::Clearing => assert!(s.primary().is_none() && s.briefing),
            BayStatus::Free => {
                assert_eq!(w.interrupted, 1);
                if s.briefing
                    || matches!(
                        s.primary(),
                        Some(ButtonAction::BringCart | ButtonAction::Do(Action::Suspend))
                    )
                {
                    keys.press(KeyCode::Enter);
                }
            }
        }
        return;
    }
    let movie = std::env::var_os("KW_TOUR_FRAMES").is_some();
    if t.ticks.is_multiple_of(480) {
        eprintln!(
            "At {:.1} seconds · {:?} · {:?} · {}",
            w.elapsed,
            s.primary(),
            s.working_part(),
            w.facts
        );
    }
    if let Some(mut pull) = t.pressed.take() {
        assert_eq!(w.ticket_step, pull.step, "a drag committed before release");
        pull.at += 1;
        let end = pull.at >= pull.frames;
        let mut u = pull.at as f32 / pull.frames as f32;
        if pull.reverse {
            if pull.at == pull.frames / 2 + 1 {
                assert!(s.scrubbing() && w.parts == 0.);
            }
            u = 1. - (2. * u - 1.).abs();
        }
        let pos = pull.point + pull.offset * u;
        *pointer = GamePointer {
            screen_position: Some(pos),
            pressed: !end,
            just_released: end,
            is_touch: t.touch,
            ..default()
        };
        t.pressed = (!end).then_some(pull);
        return;
    }
    if let Some((a, value, ready)) = s.working_part() {
        if t.ac {
            s.tool_input(&mut keys);
            return;
        }
        *pointer = GamePointer {
            is_touch: t.touch,
            ..default()
        };
        if !ready {
            return;
        }
        t.hand_frame += 1;
        let frame = t.hand_frame;
        let point = window.size()
            * vec2(
                if t.touch { 0.5 } else { 0.39 },
                if t.touch { 0.25 } else { 0.5 },
            );
        if a == Action::Retainer {
            let slip = t.fit && w.adjustments == 1;
            let turning = slip || value < 0.68;
            *pointer = GamePointer {
                screen_position: Some(point),
                just_pressed: frame == 1,
                pressed: turning,
                just_released: !turning,
                is_touch: t.touch,
            };
        } else {
            let target = if t.fit && a == Action::Fit && w.adjustments == 0 {
                0.35
            } else {
                0.
            };
            let n = if movie { 26 } else { 10 };
            let start = if value > 0. { 0.65 } else { -0.65 };
            let u = (frame - 1) as f32 / n as f32;
            let p = point
                + Vec2::X
                    * ((target - start)
                        * (window.width() * 0.29).clamp(88., 208.)
                        * u.clamp(0., 1.));
            if frame <= n + 2 {
                *pointer = GamePointer {
                    screen_position: Some(p),
                    just_pressed: frame == 1,
                    pressed: frame <= n + 1,
                    just_released: frame == n + 2,
                    is_touch: t.touch,
                };
            }
            if frame == n * 2 {
                assert!(
                    (value - target).abs() < 0.09,
                    "alignment {value}, expected {target}"
                );
                let (_, mut i) = ui
                    .iter_mut()
                    .find(|(a, _)| **a == ButtonAction::Apply)
                    .unwrap();
                *i = Interaction::Pressed;
            }
        }
        return;
    }
    t.hand_frame = 0;
    if t.rework && !t.pause_done && w.door && w.shield_out && w.remaining <= 0. {
        if let Some((steps, at)) = t.paused {
            assert!(clock.is_paused());
            assert_eq!(w.elapsed, at);
            t.paused = Some((steps + 1, at));
            if steps >= 8 {
                keys.press(KeyCode::KeyP);
                t.pause_done = true;
            }
        } else {
            keys.press(KeyCode::KeyP);
            t.paused = Some((0, w.elapsed));
        }
        return;
    }
    if matches!(w.test, Test::Failed(_)) {
        t.failed = true;
    }
    if t.last != w.ticket_step || w.remaining > 0. || s.travelling() {
        t.last = w.ticket_step;
        t.wait = 0;
        return;
    }
    t.wait += 1;
    if t.touch && t.wait == 5 && (s.briefing || s.primary() == Some(ButtonAction::BringCart)) {
        let mut hints = bounds
            .iter()
            .filter(|(a, ..)| **a == ButtonAction::Guidance);
        if s.briefing && s.quote_page != QuotePage::Service {
            assert!(hints.next().is_none(), "hints on a parts page");
        } else {
            let (_, node, pose, clip) = hints.next().expect("hints beside the repair actions");
            assert!(hints.next().is_none(), "duplicate hints button");
            let rect = Rect::from_center_size(pose.translation, node.size());
            let screen = Rect::from_corners(Vec2::ZERO, window.physical_size().as_vec2());
            assert!(super::fully_visible(rect, screen, clip), "hints clipped");
            assert!(
                rect.center().y > screen.center().y,
                "hints still in the toolbar"
            );
            if !s.briefing {
                let step = bounds
                    .iter()
                    .filter(|(a, ..)| **a == ButtonAction::BringCart)
                    .map(|(_, node, pose, _)| Rect::from_center_size(pose.translation, node.size()))
                    .find(|r| r.min.y >= rect.max.y)
                    .expect("cart action below the hints row");
                assert!(
                    step.min.y - rect.max.y < rect.height() * 0.5,
                    "wrapped repair clock pushed hints away from the cart action"
                );
            }
        }
    }
    if t.touch && !s.briefing && s.primary() == Some(ButtonAction::BringCart) {
        match t.wait {
            8 => {
                assert!(!s.guided);
                let (_, mut button) = ui
                    .iter_mut()
                    .find(|(a, _)| **a == ButtonAction::Guidance)
                    .unwrap();
                *button = Interaction::Pressed;
                return;
            }
            12 => {
                assert!(s.guided);
                keys.press(KeyCode::KeyG);
                return;
            }
            14 => assert!(!s.guided),
            _ => {}
        }
    }
    if t.canopy
        && s.briefing
        && s.quote_page == QuotePage::Service
        && w.finish == 0
        && (10..=15).contains(&t.wait)
    {
        // The cut A lead starts just right of centre. Orbit toward that
        // side to reach the column within the camera's yaw limits.
        let from = vec2(window.width() * 0.42, window.height() * 0.28);
        let turn = if (11..=13).contains(&t.wait) {
            -192.
        } else {
            0.
        };
        *pointer = GamePointer {
            screen_position: Some(from + Vec2::X * turn),
            just_pressed: t.wait == 10,
            pressed: t.wait < 15,
            just_released: t.wait == 15,
            ..default()
        };
        return;
    }
    let step = if movie { 30 } else { 10 };
    let at_display = s.primary() == Some(ButtonAction::Do(Action::Suspend));
    let dwell = if !movie && t.cart == Some(CartRun::Back) && at_display {
        // Take the shortcut on the first frame back from restocking.
        // The final step to the display must not be an input lockout.
        assert!(s.stepping());
        1
    } else if s.briefing
        || matches!(
            s.primary(),
            Some(ButtonAction::BringCart | ButtonAction::Restock)
        )
        || w.complete()
        || w.status == Status::Warning
        || t.cart.is_some() && at_display
    {
        2 * step
    } else if w.door || w.directory {
        step
    } else {
        step / 2
    };
    if t.wait < dwell {
        return;
    }
    let mut action = s.primary().unwrap();
    if t.cart == Some(CartRun::Empty) && !s.briefing {
        assert_eq!(
            action,
            ButtonAction::Restock,
            "the second ticket needs a cable"
        );
        assert_eq!(w.parts, 0.);
        if s.docked() {
            t.cart = Some(CartRun::ToLocker);
        } else {
            action = ButtonAction::BringCart;
        }
    } else if t.cart == Some(CartRun::ToLocker) {
        assert_eq!(action, ButtonAction::BringCart);
        t.cart = Some(CartRun::Back);
    }
    if t.live && w.last == Some(Action::Door) && !w.door && w.serviced() {
        assert!(w.powered() && !w.off && w.skipped_check() && !w.verified);
        assert_eq!(action, ButtonAction::Do(Action::Startup));
        let panel = ButtonAction::Do(Action::Go(Location::Panel));
        assert!(s.marker(panel).is_none());
        assert!(!ui.iter().any(|(button, _)| *button == panel));
    }
    let keyboard = t.ac && !t.live;
    if s.briefing {
        action = match (s.quote_page, w.finish == 0, w.stock[0]) {
            (QuotePage::Service, false, true) => ButtonAction::Hero,
            (QuotePage::Service, _, _) => ButtonAction::PartsAndCosts,
            (QuotePage::Parts, false, true) => ButtonAction::BackToQuote,
            (QuotePage::Parts, _, _) => ButtonAction::CustomizeCable,
            (QuotePage::Customize, true, _) => ButtonAction::Do(Action::Finish(1)),
            (QuotePage::Customize, _, false) => ButtonAction::Do(Action::Upgrade),
            (QuotePage::Customize, _, true) => ButtonAction::BackToQuote,
        };
    } else if t.dc.is_some() && w.door && t.view < 18 {
        action = match t.view {
            0 => ButtonAction::Inspect(Part::Controller),
            1 | 9 | 11 => ButtonAction::Return,
            2 => ButtonAction::Inspect(Part::Fan),
            5 if t.dc == Some(100) && !w.power.filter_replaced => {
                ButtonAction::Do(Action::ReplaceFilter)
            }
            3 | 5 => ButtonAction::Do(Action::Filter),
            4 if !w.power.filter_cleaned => ButtonAction::Do(Action::KnockFilter(0)),
            4 if t.dc == Some(50) => {
                let f = w.power.rack.filter;
                if let Some(i) = f.dirtiest() {
                    ButtonAction::Do(Action::KnockFilter(i))
                } else {
                    assert_eq!(f.zones, [0.12; 3]);
                    assert_eq!(w.parts, 0.);
                    t.view = 5;
                    ButtonAction::Do(Action::Filter)
                }
            }
            4 => {
                let f = w.power.rack.filter;
                assert!(f.zones[0] < 0.5 && f.zones[1] == 0.85 && f.zones[2] == 0.81);
                assert!(!w.power.filter_replaced && w.parts == 0.);
                ButtonAction::Do(Action::CleanFilter)
            }
            6 => ButtonAction::Inspect(Part::Rear),
            7 | 16 => ButtonAction::Do(Action::RearDoor),
            8 => ButtonAction::Inspect(Part::Inlet),
            10 => ButtonAction::Inspect(Part::Output),
            12 | 15 => ButtonAction::Do(Action::BranchGuard),
            13 | 14 => {
                assert!(w.power.guard_up && w.power.rear_open);
                assert_eq!(w.power.rack.modules[0].online(), t.view == 13);
                ButtonAction::Do(Action::ModuleSwitch(0))
            }
            _ => ButtonAction::Inspect(Part::Rack),
        };
        if (t.view != 3 || t.reversed)
            && !matches!(
                action,
                ButtonAction::Do(Action::KnockFilter(_) | Action::ReplaceFilter)
            )
        {
            t.view += 1;
        }
    } else if t.rack
        && w.power.drawer == Some(1)
        && w.power.rack.modules[1].online()
        && !w.power.purchased[1]
    {
        assert!(w.power.rack.modules[1].worn());
        action = ButtonAction::Do(Action::ReplaceModule(1));
    } else if t.live && w.status == Status::Warning {
        action = ButtonAction::Do(Action::ContinueLive);
    } else if t.live
        && !w.skipped_check()
        && action == ButtonAction::Do(Action::Go(Location::Panel))
    {
        // Only override the initial route. Follow the game's own handback.
        action = ButtonAction::Do(Action::Door);
    } else if t.fit && !t.failed && w.slots[0].proud {
        let slot = w.slots[0];
        // Ignore the visible amber witness and commission the bad fit.
        action = ButtonAction::Do(if w.location == Location::Panel {
            if !w.directory {
                Action::Directory
            } else if w.tag {
                Action::Tag
            } else if w.lock {
                Action::Lock
            } else if w.off {
                Action::Switch
            } else {
                Action::Go(Location::Bay)
            }
        } else if !w.door {
            if w.off {
                Action::Go(Location::Panel)
            } else {
                Action::Startup
            }
        } else if !w.shield_out {
            Action::Door
        } else if slot.free {
            Action::Guide
        } else if slot.loose {
            Action::Retainer
        } else {
            Action::Shield
        });
    } else if t.rework && !t.failed && w.slots[0].purchased && w.door && w.slots[0].free {
        action = ButtonAction::Do(if !w.shield_out {
            Action::Door
        } else if w.slots[0].loose {
            Action::Retainer
        } else {
            Action::Shield
        });
    } else if t.fit
        && t.failed
        && w.shield_out
        && !w.slots[0].proud
        && t.twin_step < 4
        && (t.twin_step > 0 || action == ButtonAction::Do(Action::Shield))
    {
        // Loosen the spare, then switch back to the repaired head. The
        // player should see B marked on the cabinet before refitting the cover.
        action = ButtonAction::Do(match t.twin_step {
            0 => Action::Select(1),
            1 => Action::Retainer,
            2 => Action::Select(0),
            _ => {
                assert_eq!(s.primary(), Some(ButtonAction::Do(Action::Select(1))));
                assert!(w.slots[1].loose && !w.slots[0].loose);
                Action::Select(1)
            }
        });
        t.twin_step += 1;
    } else if w.complete() {
        if t.fatal {
            return;
        }
        if t.rework {
            assert!(t.failed && t.pause_done && w.parts == 435.);
        }
        if t.fit {
            assert!(t.failed && t.reversed && w.adjustments == 2 && w.parts == 435.);
            assert_eq!(t.twin_step, 4);
        }
        if !t.ac {
            assert!(t.picked >= 4, "expected taps on physical parts");
        }
        assert_eq!(w.status, Status::HandedBack);
        if t.touch {
            // A programmatic click can still hit an off-screen button.
            // Require a full-size target outside the scrolling invoice.
            let mut returns = bounds.iter().filter(|(a, ..)| **a == ButtonAction::Exit);
            let (_, node, pose, clip) = returns.next().expect("return button on the receipt");
            assert!(returns.next().is_none(), "duplicate return button");
            let rect = Rect::from_center_size(pose.translation, node.size());
            let screen = Rect::from_corners(Vec2::ZERO, window.physical_size().as_vec2());
            assert!(node.size().y / window.scale_factor() >= 44.);
            assert!(
                super::fully_visible(rect, screen, clip),
                "receipt clipped the exit"
            );
        }
        assert_eq!(w.test, Test::Loaded);
        assert_eq!(w.exposures > 0, t.live);
        assert!(!w.tech);
        assert!(w.parts >= 85.);
        if t.rack {
            if t.dc.is_some() {
                assert!(w.power.filter_cleaned && !w.power.filter_out && t.reversed);
                assert!(w.power.rack.filter.loading() < 0.14);
                assert_eq!(t.view, 18);
                assert!(!w.power.rear_open && !w.power.guard_up);
            }
            assert_eq!(
                w.parts,
                w.quote.net
                    + kilowatt_tycoon::systems::garage::GUIDE_PRICE
                    + w.power.spec.module_price()
                    + if t.dc == Some(100) {
                        w.power.spec.filter_price()
                    } else {
                        0.
                    }
            );
            let load = w.pulse.expect("service on an open site uses dispatch");
            assert!(load.input_kwh > load.delivered_kwh && load.delivered_kwh > 0.);
            assert!(load.peak_kw > 0.99 * load.target_kw);
            assert!(load.slot_kw[1] > 0.);
        }
        assert!(!w.barriers && !w.off && !w.door && !w.shield_out);
        t.elapsed = w.elapsed;
        t.stage = 3;
    }
    eprintln!("Garage {:6.2}s  {:?}  {}", w.elapsed, action, w.facts);
    if action == ButtonAction::Do(Action::Seat)
        || (t.twin_step == 4 && action == ButtonAction::Do(Action::Select(1)))
    {
        assert!(
            tags.iter()
                .any(|(a, visible, node)| *a == action && visible.get() && !node.is_empty()),
            "missing part label for {action:?}"
        );
    }
    t.wait = 0;
    if keyboard {
        keys.press(match action {
            ButtonAction::PartsAndCosts
            | ButtonAction::CustomizeCable
            | ButtonAction::Do(Action::Finish(_)) => KeyCode::KeyC,
            ButtonAction::Do(Action::Upgrade) => KeyCode::KeyU,
            _ => {
                assert_eq!(Some(action), s.primary());
                KeyCode::Enter
            }
        });
        return;
    }
    if let Some(mut pos) = s.marker(action) {
        let offset = match action {
            ButtonAction::BringCart => {
                let (start, line) = s.slide_stroke(action).expect("cart and bay in view");
                pos = start;
                line
            }
            ButtonAction::Do(
                Action::Filter
                | Action::CleanFilter
                | Action::Drawer(_)
                | Action::BranchGuard
                | Action::ModuleSwitch(_),
            ) if t.dc.is_some()
                && (!matches!(action, ButtonAction::Do(Action::ModuleSwitch(_)))
                    || w.power.guard_up) =>
            {
                let (start, delta) = s.slide_stroke(action).expect("touchable slide");
                pos = start;
                delta
            }
            ButtonAction::Do(Action::Remove) if w.verified => {
                vec2(0., if t.touch { 44. } else { 100. })
            }
            ButtonAction::Do(Action::Shield | Action::Door | Action::Directory) if !t.live => {
                vec2(0., -45.)
            }
            ButtonAction::Do(Action::Fit) => vec2(-65., 0.),
            _ => Vec2::ZERO,
        };
        t.picked += 1;
        *pointer = GamePointer {
            screen_position: Some(pos),
            just_pressed: true,
            pressed: true,
            is_touch: t.touch,
            ..default()
        };
        let reverse = !t.reversed
            && ((t.fit && action == ButtonAction::Do(Action::Remove))
                || (t.dc.is_some() && action == ButtonAction::Do(Action::Filter)));
        t.reversed |= reverse;
        let frames = if offset == Vec2::ZERO {
            1
        } else if reverse {
            14
        } else if movie {
            12
        } else {
            5
        };
        t.pressed = Some(Stroke {
            point: pos,
            offset,
            at: 0,
            frames,
            reverse,
            step: w.ticket_step,
        });
    } else {
        let Some((_, mut i)) = ui.iter_mut().find(|(b, _)| **b == action) else {
            panic!("missing button {action:?}");
        };
        *i = Interaction::Pressed;
    }
}

fn snap(t: &mut Trial, commands: &mut Commands, video: Option<Entity>, name: &str) {
    if t.captured.iter().any(|v| v == name) {
        return;
    }
    t.captured.push(name.to_string());
    let group = if t.canopy { "garage-canopy" } else { "garage" };
    let dc;
    let prefix = if let Some(kw) = t.dc {
        if !matches!(
            name,
            "alert"
                | "interior"
                | "controller"
                | "cooling"
                | "dust"
                | "sweep"
                | "clean"
                | "rack"
                | "tripped"
                | "lift"
                | "cassette"
                | "receipt"
                | "test"
                | "protection"
                | "inlet"
                | "guard"
                | "knock"
                | "tapped"
                | "new-filter"
                | "profile"
                | "output"
                | "standby"
                | "hatch"
        ) {
            return;
        }
        let suffix = if t.touch { "touch-" } else { "" };
        dc = format!("dc-{kw}-{suffix}");
        dc.as_str()
    } else if t.defer {
        "flow-"
    } else if t.rack {
        "rack-"
    } else if t.clear {
        "clear-"
    } else if t.fit {
        "fit-"
    } else if t.ac {
        "ac-"
    } else if t.touch {
        "touch-"
    } else if t.rework {
        "rework-"
    } else if t.fatal {
        "fatal-"
    } else if t.live {
        "live-"
    } else {
        ""
    };
    let id = video.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
    commands
        .entity(id)
        .observe(super::save_still(group, format!("{prefix}{name}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut t: ResMut<Trial>| t.files += 1);
    t.snaps += 1;
}

#[allow(clippy::too_many_arguments)]
fn observe(
    mut commands: Commands,
    run: Res<Run>,
    mut t: ResMut<Trial>,
    (garage, flow, operators): (Res<Garage>, Res<ServiceFlow>, Operators),
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut sites: ResMut<MultiSiteManager>,
    mut build: ResMut<BuildState>,
    mut clock: ResMut<GameClock>,
    mut game: ResMut<GameState>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut units: Query<(Entity, &mut Charger)>,
    mut ambient: ResMut<AmbientTrafficTimer>,
    mut exit: MessageWriter<AppExit>,
    (mut record, mut strategy): (ResMut<Recording>, ResMut<TimeUpdateStrategy>),
    (drivers, mode, orbit): (
        Query<(Entity, &kilowatt_tycoon::components::Driver)>,
        Res<crate::live::ViewMode>,
        Single<&crate::live::Orbit>,
    ),
) {
    t.ticks += 1;
    let limit = if t.cart.is_some() { 12500 } else { 5600 };
    assert!(t.ticks < limit, "garage stalled at stage {}", t.stage);
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    let ready = PLAN.len() + if t.canopy { 29 } else { 24 };
    if *state.get() != AppState::Playing || run.frame < ready {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    if t.canopy {
        let (x, y) = if t.ac { (4, 5) } else { (10, 9) };
        assert!(site.grid.canopy_at_charger_pad(x, y).is_some());
        assert_eq!(site.grid.protected_charger_count(), 3);
        assert_eq!(
            site.grid.total_solar_kw,
            25. + 3. * PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER
        );
        if t.stage == 1 && t.wait == 5 {
            snap(&mut t, &mut commands, None, "covered");
        }
    }
    if t.stage == 11 {
        if t.snaps == t.files && record.complete() {
            assert_eq!(site.parts_cart.stop, CartStop::Bay((6, 5)));
            assert!(!site.parts_cart.has(Spare::Cable));
            println!(
                "Verified two cable jobs, an empty bin at the second bay, locker restock, return and handback. {} frames.",
                record.frames()
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    if t.stage == 0 {
        let grid = if t.cart == Some(CartRun::Empty) {
            (6, 5)
        } else if t.ac {
            (4, 5)
        } else {
            (10, 9)
        };
        let (id, mut c) = units
            .iter_mut()
            .find(|(_, c)| c.grid_position == Some(grid))
            .unwrap();
        if t.ac {
            // The player took this bay offline before the job. Premium
            // equipment makes the normal remote enable command deterministic.
            c.is_disabled = true;
            c.tier = ChargerTier::Premium;
        }
        if !t.ac && !t.clear && c.lead_count() > 1 {
            c.mate_connector(1, 10.);
            c.connectors.heads[1].latch = 0.43;
            kilowatt_tycoon::systems::release_connector(&mut c, 0.);
            t.spare = c.connectors.heads[1];
        }
        if !t.clear {
            c.current_fault = Some(FaultType::CableDamage);
            c.fault_occurred_at = Some(8. * 3600.);
            c.connectors.damaged_head = Some(0);
            c.fault_is_detected = true;
            c.fault_discovered = true;
            commands.entity(id).insert(SeveredCable);
        }
        if t.rack {
            if let Some(kw) = t.dc {
                assert_eq!(c.rated_power_kw, kw as f32);
                assert_eq!(c.lead_count(), if kw == 100 { 1 } else { 2 });
                c.rack.filter.zones = [0.80, 0.85, 0.81];
                c.rack.filter.embedded = 0.12;
            }
            c.rack.modules[1].tripped = true;
            c.rack.modules[1].wear = 0.83;
        }
        c.connector_jam_chance = 0.;
        let target = c.id.clone();
        t.unit = Some(id);
        t.stage = if t.clear { 5 } else { 1 };
        t.ledger = game.sessions_completed as usize;
        if t.canopy {
            assert_eq!(selected.0, Some(id), "repair must follow the panel pick");
            assert_eq!(crate::live::inspect::lead(&c), c.service_head());
        } else {
            selected.0 = Some(id);
        }
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = 0.48;
        site.driver_schedule = DriverSchedule {
            drivers: vec![DriverData {
                max_charge_kw: None,
                arrival_soc: None,
                inlet: None,
                id: "First customer".into(),
                vehicle: VehicleType::Compact,
                vehicle_name: "Repaired lead".into(),
                arrival_time: 8. * 3600.
                    + if t.clear {
                        1.
                    } else if t.ac || t.cart.is_some() {
                        900.
                    } else if t.rework || t.fit || t.dc.is_some() {
                        280.
                    } else {
                        180.
                    },
                evcc_id: None,
                target_charger: Some(target),
                charge_needed_kwh: if t.clear { 30. } else { 3. },
                patience: PatienceLevel::High,
                notes: String::new(),
            }],
            ..default()
        };
        game.first_technician_fault_injected = true;
        clock.game_time = 8. * 3600.;
        clock.total_game_time = clock.game_time;
        clock.set_speed(GameSpeed::Normal);
        build.start_day();
        if t.canopy {
            // The first driver should arrive after service, even when the
            // inspector remains open for a few frames before the briefing.
            clock.pause();
        }
        if t.rack && std::env::var_os("KW_TOUR_FRAMES").is_none() {
            selected.0 = None;
            clock.pause();
        }
        return;
    }
    if t.stage == 1
        && t.rack
        && t.wait >= 4
        && flow.notice.as_ref().and_then(|n| n.primary) == t.unit.map(Choice::Open)
    {
        snap(&mut t, &mut commands, None, "alert");
    }
    if t.stage == 5 {
        if drivers
            .iter()
            .any(|(_, d)| d.assigned_charger == t.unit && d.charge_received_kwh > 0.25)
        {
            t.initial_rep = game.reputation;
            t.initial_failed = game.sessions_failed;
            selected.0 = t.unit;
            t.stage = 1;
        }
        return;
    }
    if t.defer && matches!(t.stage, 6..=8 | 10) {
        let id = t.unit.unwrap();
        let (_, c) = units.get(id).unwrap();
        assert_eq!(game.sessions_failed, t.initial_failed);
        assert!(game.reputation >= t.initial_rep && c.total_repair_opex == 0.);
        if t.stage == 6 {
            assert!(!clock.in_service() && clock.speed == GameSpeed::Normal);
            assert!(garage.active.is_none() && selected.0.is_none());
            assert!(c.connectors.after_visit.is_some() && !c.connectors.service && !c.can_book());
            if let Some(n) = &flow.notice {
                if c.is_charging {
                    t.reserved = true;
                    snap(&mut t, &mut commands, None, "held");
                }
                if n.title == "Ready for service" {
                    assert!(c.can_accept_driver() && c.connectors.engaged.is_none());
                    assert!(
                        orbit.distance > orbit.fit * 0.65,
                        "failed to leave service view at {:.1} / {:.1}",
                        orbit.distance,
                        orbit.fit
                    );
                    snap(&mut t, &mut commands, None, "ready");
                }
            }
        } else if t.stage == 8 {
            assert!(garage.active.is_none() && !c.can_book() && c.connectors.after_visit.is_some());
        } else if t.stage == 10 && t.files == t.snaps {
            assert!(t.reserved && c.can_book() && garage.active.is_none());
            assert_eq!(game.sessions_completed as usize, t.ledger + 1);
            assert!((c.total_energy_delivered_kwh - 30.).abs() < 0.001);
            let idle = c.idle.expect("booked visit reached meter close");
            let fee = idle.amount(idle.end.expect("service requires physical disconnection"));
            assert!((c.total_revenue - 14.40 - fee).abs() < 0.001);
            assert_eq!(super::idle_revenue(&game), fee);
            game.ledger.verify_cash(game.cash).unwrap();
            println!(
                "Verified hold at normal speed, full payment, physical departure, reopening from station and releasing the same bay."
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    if let Some(s) = garage.active.as_ref() {
        assert_eq!(s.unit(), t.unit.unwrap());
        if t.clear {
            let (_, c) = units.get(s.unit()).unwrap();
            assert!(c.connectors.service);
            if t.wait == 17 {
                assert!(c.is_charging);
                assert_eq!(game.reputation, t.initial_rep);
                snap(&mut t, &mut commands, None, "occupied");
            }
            if s.occupancy == BayStatus::Clearing {
                assert!(!c.is_charging);
                snap(&mut t, &mut commands, None, "departure");
            }
            if s.work().suspended && drivers.is_empty() && t.snaps == t.files {
                assert_eq!(t.files, 2);
                assert_eq!(s.work().interrupted, 1);
                assert_eq!(game.reputation, t.initial_rep + BayStatus::REPUTATION);
                assert_eq!(game.sessions_failed, t.initial_failed + 1);
                assert_eq!(game.sessions_completed as usize, t.ledger);
                assert!(!c.is_charging && c.connectors.engaged.is_none());
                assert!(c.total_revenue > 0.);
                assert!((c.total_revenue - 0.48 * c.total_energy_delivered_kwh).abs() < 0.0001);
                game.ledger.verify_cash(game.cash).unwrap();
                println!(
                    "Verified occupied Garage, one metered dismissal, unplug, drive out and unobstructed repair."
                );
                exit.write(AppExit::Success);
            }
            return;
        }
        assert!(clock.in_service());
        let w = s.work();
        if t.canopy
            && s.briefing
            && s.quote_page == QuotePage::Service
            && w.finish == 0
            && t.wait == 12
        {
            assert!(
                orbit.yaw.cos().abs() < 0.15,
                "side-on service camera at {} rad",
                orbit.yaw
            );
            snap(&mut t, &mut commands, None, "side");
        }
        if let Some(run) = t.cart {
            if !s.briefing && !w.complete() {
                // Inspect the actual scene after visibility propagation.
                let (id, pose, visible) = operators.single().unwrap();
                assert_eq!(*t.operator.get_or_insert(id), id);
                assert_eq!(*pose, s.worker_pose);
                if !w.suspended {
                    assert!(s.repair_tray().is_none(), "cases opened during setup");
                }
                let ready = !w.directory
                    && !w.door
                    && matches!(
                        s.primary(),
                        Some(ButtonAction::Do(
                            Action::Directory | Action::Check | Action::Door
                        ))
                    );
                if s.travelling() || !w.suspended || w.last == Some(Action::Suspend) || ready {
                    assert!(visible.get(), "operator vanished at {:?}", w.last);
                } else if w.remaining > 0.
                    && matches!(
                        w.last,
                        Some(Action::Check | Action::Directory | Action::Door | Action::Fit)
                    )
                {
                    assert!(!visible.get(), "operator blocking the close-up");
                }
            }
            // Count from the first actual step, excluding input dwell, the
            // drag itself and the separate operation of loading the cart.
            if s.travelling() && s.transfer().is_none() {
                if t.departure.is_none() {
                    let (name, limit) = if run == CartRun::ToLocker || !s.docked() {
                        ("Cart delivery", crate::live::cart::Haul::LIMIT)
                    } else {
                        let name = if w.walking == Some(Location::Bay) {
                            "Back to bay"
                        } else {
                            "To panel"
                        };
                        (name, crate::live::host::walk::Travel::REPAIR)
                    };
                    t.departure = Some((w.elapsed, name, limit));
                }
            } else if let Some((start, name, limit)) = t.departure.take() {
                let elapsed = w.elapsed - start;
                eprintln!("{name} in {elapsed:.2}s (limit {limit:.1}s)");
                assert!(elapsed <= limit + 0.001, "{name} took {elapsed:.2}s");
            }
            if run == CartRun::Empty
                || run == CartRun::ToLocker && site.parts_cart.stop != CartStop::Locker
            {
                assert!(
                    !site.parts_cart.has(Spare::Cable),
                    "only the locker refills the cable"
                );
                assert_eq!(w.parts, 0.);
            }
            if run == CartRun::Back && !w.slots[0].purchased {
                assert!(site.parts_cart.full());
            }
            if w.slots[0].purchased {
                assert!(s.docked() && !site.parts_cart.has(Spare::Cable));
            }
        }
        let record_this = t.cart.is_none()
            || s.briefing
            || !s.docked()
            || (t.cart == Some(CartRun::First) && !w.serviced())
            || w.complete()
            || !w.suspended
            || matches!(w.last, Some(Action::Remove | Action::Fit));
        let frame = if record_this {
            record.frame_entity(&mut commands)
        } else {
            None
        };
        let still = if t.cart == Some(CartRun::Empty) && s.docked() && t.wait >= 12 {
            Some("empty-bin")
        } else if t.cart.is_some() && s.docked() && !s.briefing && !w.suspended && t.wait >= 12 {
            Some("arrival")
        } else if t.cart == Some(CartRun::Empty) && !s.briefing && !s.travelling() && t.wait >= 12 {
            Some("next-bay")
        } else if t.cart == Some(CartRun::ToLocker)
            && site.parts_cart.stop == CartStop::Locker
            && !site.parts_cart.full()
            && s.transfer().is_some_and(|lift| {
                (0.3..1.1).contains(&lift.local.rotation.angle_between(Quat::IDENTITY))
            })
        {
            Some("locker")
        } else if t.cart == Some(CartRun::ToLocker) && site.parts_cart.full() && t.wait >= 12 {
            Some("stocked")
        } else if w.status == Status::Incident(Incident::Fatal) {
            if t.wait > 15 { Some("incident") } else { None }
        } else if w.status == Status::Warning {
            Some("warning")
        } else if let Some((a, value, ready)) = s.working_part() {
            match a {
                _ if !ready => None,
                Action::Retainer if value > 0.58 => Some("tension"),
                Action::Retainer => None,
                Action::Seat => Some("reseat"),
                _ if value.abs() < 0.12 => Some("aligned"),
                _ => Some("align"),
            }
        } else if s.scrubbing() {
            if t.dc.is_some() && t.view == 5 {
                t.pressed.filter(|p| p.at * 2 >= p.frames).map(|_| "sweep")
            } else {
                Some("pull")
            }
        } else if w.last == Some(Action::Slip) && w.remaining <= 0. {
            Some("slip")
        } else if w.last == Some(Action::FitProud) && w.remaining <= 0. {
            Some("proud")
        } else if clock.is_paused() && !w.complete() {
            Some("paused")
        } else if matches!(w.test, Test::Failed(_)) && w.remaining <= 0. {
            Some("failed")
        } else if s.briefing && t.wait >= 7 {
            match s.quote_page {
                QuotePage::Service => Some("brief"),
                QuotePage::Parts => Some("parts"),
                QuotePage::Customize => w.stock[0].then_some("kit"),
            }
        } else if t.touch && !s.briefing && s.guided && t.wait >= 10 {
            Some("hints")
        } else if s.primary() == Some(ButtonAction::BringCart) && t.wait >= 15 {
            Some("cart")
        } else if s.pushing_cart() && w.elapsed > 1.5 {
            Some("haul")
        } else if s.travelling() && w.elapsed > 2. {
            Some("route")
        } else if w.remaining > 0.
            && matches!(w.last, Some(Action::ReplaceModule(_)))
            && (0.265..=0.32).contains(&w.progress())
        {
            Some("lift")
        } else if w.last == Some(Action::Check) && w.remaining > 0. && w.progress() > 0.56 {
            assert_eq!(w.location, Location::Bay);
            assert!(!w.door);
            Some("probe")
        } else if w.remaining > 0. && (0.35..=0.62).contains(&w.progress()) {
            match w.last {
                Some(Action::Suspend) => Some("display"),
                Some(Action::KnockFilter(_)) => Some("knock"),
                Some(Action::CleanFilter) => Some("sweep"),
                Some(Action::Fit) => Some("install"),
                Some(Action::Door) if w.door => Some("latch"),
                Some(Action::Tag) => Some("tag"),
                Some(Action::Remove) => Some("transfer"),
                Some(Action::LoadTest) => Some("test"),
                Some(Action::ReplaceModule(_)) => Some("swap"),
                Some(Action::Guide) => Some("guide"),
                Some(Action::Shield) => Some("cover"),
                _ => None,
            }
        } else if t.wait >= if t.dc.is_some() && w.door { 8 } else { 4 }
            && w.remaining == 0.
            && !s.travelling()
            && !s.briefing
        {
            if t.dc.is_some() && w.door && w.power.filter_out {
                Some(if w.power.filter_replaced {
                    "new-filter"
                } else if w.power.filter_cleaned {
                    if w.power.rack.filter.dirtiest().is_some() {
                        "tapped"
                    } else {
                        "clean"
                    }
                } else {
                    "dust"
                })
            } else if t.dc.is_some() && w.door && t.view == 1 {
                Some("controller")
            } else if t.dc.is_some() && w.door && t.view == 3 {
                Some("cooling")
            } else if t.dc.is_some() && w.door && (7..=16).contains(&t.view) {
                match t.view {
                    7 => Some("hatch"),
                    8 => Some("protection"),
                    9 => Some("inlet"),
                    11 => Some("output"),
                    13 => Some("guard"),
                    14 => Some("standby"),
                    _ => None,
                }
            } else if t.dc.is_some()
                && w.door
                && t.view == 18
                && w.power.drawer.is_none()
                && !w.power.purchased[1]
            {
                Some("rack")
            } else if let Some(i) = w.power.drawer {
                Some(if w.power.purchased[i] {
                    "replaced"
                } else if w.power.rack.modules[i].tripped {
                    "tripped"
                } else {
                    "reset"
                })
            } else if w.complete() {
                Some("receipt")
            } else if w.test == Test::Loaded {
                Some("passed")
            } else if t.live && w.last == Some(Action::Door) && !w.door && w.serviced() {
                Some("startup-ready")
            } else if w.location == Location::Bay && w.last == Some(Action::Check) && w.verified {
                Some("verified")
            } else if w.location == Location::Bay
                && w.tag
                && !w.verified
                && !w.door
                && !s.travelling()
            {
                Some("socket")
            } else if w.location == Location::Panel && w.tag {
                Some("lockout")
            } else if w.location == Location::Panel && w.directory {
                Some("directory")
            } else if w.door && w.shield_out {
                if w.slots[0].assembly == kilowatt_tycoon::systems::garage::Assembly::Empty {
                    Some("empty")
                } else {
                    Some("cassette")
                }
            } else if w.door {
                Some("interior")
            } else if w.barriers && !w.off {
                Some("barricades")
            } else {
                None
            }
        } else {
            None
        };
        if let Some(name) = still {
            snap(&mut t, &mut commands, frame, name);
        }
        if w.status == Status::Incident(Incident::Fatal)
            && t.wait > 28
            && t.snaps == t.files
            && record.complete()
        {
            assert!(t.fatal && w.exposures == 1 && !w.tested());
            println!("Verified fatal exposure, frozen shift and incident report.");
            exit.write(AppExit::Success);
        }
        return;
    }
    if t.stage == 3 {
        let (_, c) = units.get(t.unit.unwrap()).unwrap();
        if t.canopy || (t.rack && std::env::var_os("KW_TOUR_FRAMES").is_none()) {
            assert!(clock.is_paused() && !clock.in_service());
            clock.resume();
        }
        assert!(selected.0.is_none());
        assert_eq!(clock.speed, GameSpeed::Normal);
        assert_eq!(c.current_fault, None);
        assert_eq!(c.connectors.revision, [1, 0]);
        assert_eq!(c.connectors.heads[1], t.spare);
        assert!(c.connectors.reinforced_guide[0] && !c.connectors.service);
        assert_eq!(c.is_disabled, t.ac);
        assert_eq!(c.connectors.finish, 1);
        if t.rack {
            assert_eq!(c.rack.modules[1].revision, 1);
            assert!(!c.rack.degraded(c.rack_spec().count));
        }
        game.ledger.verify_cash(game.cash).unwrap();
        if let Some(run) = t.cart {
            assert!(site.parts_cart.at(c.grid_position));
            assert!(!site.parts_cart.has(Spare::Cable));
            assert!(site.parts_cart.has(Spare::Kit));
            if run == CartRun::First {
                t.cart = Some(CartRun::Empty);
                t.stage = 0;
                t.wait = 0;
                t.last = 0;
                t.unit = None;
            } else {
                assert_eq!(run, CartRun::Back);
                t.stage = 11;
            }
            return;
        }
        *strategy = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1. / 30.));
        t.stage = 4;
    } else if t.stage == 4 {
        let (_, c) = units.get(t.unit.unwrap()).unwrap();
        if t.ac {
            if !t.enabled
                && flow.notice.as_ref().and_then(|n| n.primary) == t.unit.map(Choice::Enable)
            {
                assert!(c.is_disabled && !c.can_book());
                snap(&mut t, &mut commands, None, "disabled");
            }
            if t.enabled {
                assert!(!c.is_disabled);
            }
        }
        if matches!(
            flow.notice.as_ref().and_then(|n| n.primary),
            Some(Choice::Watch(..))
        ) {
            t.watch_frames += 1;
            if t.watch_frames >= 6 {
                snap(&mut t, &mut commands, None, "visitor");
            }
        }
        if t.watched.is_some() && c.is_charging {
            assert!(mode.follow.enabled && mode.follow.target == t.watched);
        }
        let frame = if c.session_count == 0 {
            record.frame_entity(&mut commands)
        } else {
            None
        };
        if c.current_power_kw > 0. {
            t.first_power += 1;
            if t.first_power >= 24 {
                snap(&mut t, &mut commands, frame, "customer");
            }
        }
        if c.session_count > 0
            && game.sessions_completed as usize > t.ledger
            && flow
                .notice
                .as_ref()
                .is_some_and(|n| n.title == "First visit complete")
            && !mode.follow.enabled
        {
            // The notice freezes at meter close. Unplugging can post an idle
            // fee to the charger and ledger while that same notice is visible.
            let receipt = c.receipt.as_ref().expect("first customer's meter receipt");
            assert!(receipt.revenue > 0. && t.watched.is_some());
            let detail = &flow.notice.as_ref().unwrap().detail;
            assert!(detail.contains(&format!("{:.1} kWh", receipt.energy_kwh)));
            assert!(detail.contains(&format!("${:.2}", receipt.revenue)));
            assert!((c.total_revenue - receipt.revenue - super::idle_revenue(&game)).abs() < 0.001);
            t.receipt_frames += 1;
            if t.receipt_frames == 10 {
                snap(&mut t, &mut commands, None, "paid");
            }
        }
    } else if t.stage == 9 && t.snaps == t.files && record.complete() {
        assert!(flow.notice.is_none());
        game.ledger.verify_cash(game.cash).unwrap();
        println!(
            "Verified {:.1} s garage repair, first driver, metered payment and receipt dismissal, {} captures, {} frames.",
            t.elapsed,
            t.files,
            record.frames()
        );
        exit.write(AppExit::Success);
    }
}
