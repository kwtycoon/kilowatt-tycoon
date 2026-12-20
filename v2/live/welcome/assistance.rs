//! Give an occupied, trapped bay precedence over the routine shift card.
//! Buttons carry exact entity IDs, independent of selection or camera.
use super::*;
use crate::live::host::{self, Order, Patrol};
use bevy::ecs::system::SystemParam;
use bevy::ui::{AngularColorStop, BorderGradient, ConicGradient};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, ConnectorOperation, FaultType, PlugPhase},
    events::TechnicianDispatchEvent,
    network::{Action, Cabinet, Displayed},
    resources::{
        HeroAssignment, RepairRequestRegistry, SiteId, TechStatus, TechnicianRate, TechnicianState,
    },
    systems::world_input_enabled,
};

#[derive(Component, Clone, Copy)]
pub(in crate::live) enum Response {
    Watch(Entity, Entity),
    Dispatch(Entity, Entity, Option<u64>),
}

#[derive(Component)]
pub(in crate::live) struct LotPin {
    pub(super) driver: Option<Entity>,
    pub(super) zoom: f32,
    pub unit: Entity,
    pub operator: bool,
}

#[derive(Component)]
struct ReleaseMeter(Entity);

#[derive(PartialEq)]
pub(super) struct Call {
    driver: Entity,
    unit: Entity,
    unit_name: String,
    released: bool,
    status: String,
    hero: Option<&'static str>,
    dispatch: bool,
    incident: Option<u64>,
    can_act: bool,
    rate: TechnicianRate,
    overhead: bool,
    operator: bool,
}

#[derive(SystemParam)]
pub(in crate::live) struct Calls<'w, 's> {
    operations: Query<'w, 's, (Entity, &'static ConnectorOperation, &'static BelongsToSite)>,
    units: Query<'w, 's, &'static Charger>,
    cabinets: Query<'w, 's, &'static Cabinet>,
    display: Option<Res<'w, Displayed>>,
    hero: Res<'w, HeroAssignment>,
    patrol: Res<'w, Patrol>,
    profile: Res<'w, PlayerProfile>,
    tech: Res<'w, TechnicianState>,
    work: Res<'w, crate::live::handling::Handling>,
}

impl Calls<'_, '_> {
    fn ticket(&self, site: SiteId, unit: Entity) -> Option<(usize, u64)> {
        let s = &self.display.as_ref()?.0;
        let outlet = self.cabinets.get(unit).ok()?.0;
        let state = s.outlets.get(outlet)?;
        if s.id != site.0 || !state.jammed || state.active_fault != Some(FaultType::StuckConnector)
        {
            return None;
        }
        Some((outlet, (*s.incidents.get(outlet)?)?))
    }

    fn progress(
        &self,
        driver: Entity,
        session: Option<&kilowatt_tycoon::network::Session>,
    ) -> Option<f32> {
        let Some(session) = session else {
            return self.work.release_progress(driver, &self.hero, &self.tech);
        };
        let (_, op, owner) = self.operations.get(driver).ok()?;
        let (outlet, incident) = self.ticket(owner.site_id, op.charger)?;
        if self.hero.guards(owner.site_id, op.charger) && self.hero.releasing_connector() {
            return Some(self.hero.progress());
        }
        let calendar = &session.displayed_frame()?.calendar;
        let job = calendar.orders.get(calendar.active.as_ref()?)?;
        if job.site != owner.site_id.0
            || job.outlet != outlet
            || job.incident != incident
            || self.tech.status() != TechStatus::Repairing
            || job.work == 0
        {
            return None;
        }
        let seconds = job.work as f32 / kwt_server::HZ as f32;
        Some((1. - self.tech.repair_remaining()? / seconds).clamp(0., 1.))
    }

    pub(super) fn current(
        &self,
        site: SiteId,
        mode: &ViewMode,
        closing: bool,
        can_act: bool,
    ) -> Option<Call> {
        let visiting = |id| self.patrol.walking_to(id) || self.hero.guards(site, id);
        let (driver, id, c) = self
            .operations
            .iter()
            .filter_map(|(driver, op, owner)| {
                if owner.site_id != site
                    || op.phase != PlugPhase::Stuck
                    || (mode.follow.enabled && mode.follow.target != Some(driver))
                {
                    return None;
                }
                let c = self.units.get(op.charger).ok()?;
                Some((driver, op.charger, c))
            })
            .min_by(|a, b| {
                let served = |id| visiting(id) || self.tech.is_charger_queued(id);
                b.2.connectors
                    .jammed
                    .cmp(&a.2.connectors.jammed)
                    .then_with(|| served(a.1).cmp(&served(b.1)))
                    .then_with(|| {
                        a.2.fault_occurred_at
                            .unwrap_or_default()
                            .total_cmp(&b.2.fault_occurred_at.unwrap_or_default())
                    })
                    .then(a.0.cmp(&b.0))
            })?;
        let name = self
            .profile
            .character
            .map(host::call_sign)
            .filter(|_| !mode.flat);
        let queued = self.tech.is_charger_queued(id);
        let released = !c.connectors.jammed;
        let incident = self.ticket(site, id).map(|(_, incident)| incident);
        let ready = can_act
            && (!mode.connected || incident.is_some())
            && !released
            && !closing
            && !queued
            && !visiting(id);
        let at_plug = self.work.get(driver).and_then(|p| p.rescue);
        let status = if let Some(r) = at_plug.filter(|r| !r.clear()) {
            let who = match r.helper {
                crate::live::handling::Helper::Technician(_) => "Technician",
                crate::live::handling::Helper::Operator => name.unwrap_or("Hero"),
            };
            if released {
                format!("{who} freed the plug")
            } else if r.pressure() > 0. {
                format!("{who} pressing the latch")
            } else {
                format!("{who} taking the handle")
            }
        } else if released {
            "Driver taking the handle".into()
        } else if self.tech.active_charger() == Some(id) {
            match self.tech.status() {
                TechStatus::Repairing => "Technician at the plug",
                TechStatus::WalkingOnSite => "Technician walking to plug",
                _ => "Technician on the way",
            }
            .into()
        } else if queued {
            "Technician queued".into()
        } else if closing && !visiting(id) {
            "Calling the closing crew".into()
        } else if self.hero.guards(site, id) && self.hero.releasing_connector() {
            format!("{} freeing the plug", name.unwrap_or("Hero"))
        } else if visiting(id) {
            format!("{} walking to plug", name.unwrap_or("Hero"))
        } else if !can_act {
            "Driver needs help · View only".into()
        } else {
            "Driver needs help".into()
        };
        Some(Call {
            driver,
            unit: id,
            released,
            unit_name: c
                .id
                .strip_prefix("chg_")
                .map_or_else(|| c.name.clone(), |id| format!("Charger {id}")),
            status,
            hero: name.filter(|_| ready),
            dispatch: ready,
            incident,
            can_act,
            rate: TechnicianRate::quote(c, self.profile.character, self.hero.guards(site, id)),
            overhead: !mode.flat && !mode.follow.enabled,
            operator: !queued && visiting(id),
        })
    }
}

fn control(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    title: &str,
    tag: impl Bundle,
    primary: bool,
) {
    parent
        .spawn((
            Button,
            tag,
            Name::new(title.to_owned()),
            FocusPolicy::Block,
            if primary {
                Control::Primary
            } else {
                Control::Secondary
            },
            Node {
                border_radius: BorderRadius::all(px(8.)),
                height: px(42),
                padding: UiRect::horizontal(px(12)),
                border: UiRect::all(px(1)),
                justify_content: JustifyContent::Center,
                ..row(6.)
            },
            surface(if primary { MINT } else { RAISED }),
        ))
        .with_child(label(face, title, 15., if primary { INK } else { PAPER }));
}

impl LotPin {
    pub(super) fn spawn(
        self,
        commands: &mut Commands,
        assets: &AssetServer,
        tag: impl Component,
        glyph: &str,
        color: Color,
    ) -> Entity {
        let zoom = self.zoom;
        let mut pin = commands.spawn((
            tag,
            self,
            GlobalZIndex(12),
            Node {
                border_radius: BorderRadius::MAX,
                display: Display::None,
                position_type: PositionType::Absolute,
                width: px(40. * zoom),
                height: px(40. * zoom),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(3. * zoom)),
                ..default()
            },
            BackgroundColor(NAVY),
            BorderColor::all(color),
        ));
        pin.with_children(|p| {
            p.spawn(icon(assets, glyph, 21. * zoom, color));
            for (top, w, h) in [(37., 2., 24.), (57., 7., 7.)] {
                p.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        position_type: PositionType::Absolute,
                        top: px(top * zoom),
                        width: px(w * zoom),
                        height: px(h * zoom),
                        ..default()
                    },
                    BackgroundColor(color),
                    Pickable::IGNORE,
                ));
            }
        });
        pin.id()
    }
}

impl Call {
    /// In the overhead view the inlet can occupy less than one pixel.
    /// A single watch target terminates on the actual trapped handle.
    pub(super) fn pin(&self, commands: &mut Commands, assets: &AssetServer, tag: impl Component) {
        let target = LotPin {
            driver: Some(self.driver),
            zoom: 1.,
            unit: self.unit,
            operator: self.operator,
        };
        let (glyph, color) = if self.released {
            ("check", MINT)
        } else {
            ("lock", AMBER)
        };
        let id = target.spawn(commands, assets, tag, glyph, color);
        let mut pin = commands.entity(id);
        pin.insert((
            Name::new("Locate stuck plug"),
            ReleaseMeter(self.driver),
            BorderGradient::default(),
        ));
        if self.released {
            pin.insert(Pickable::IGNORE);
        } else {
            pin.insert((
                Button,
                FocusPolicy::Block,
                Response::Watch(self.driver, self.unit),
            ));
        }
    }

    pub fn draw(&self, p: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer) {
        p.spawn(Node {
            padding: UiRect::axes(px(8), px(5)),
            ..row(12.)
        })
        .with_children(|p| {
            let (symbol, title, tint) = if self.released {
                ("check", "Latch released", MINT)
            } else {
                ("lock", "Connector stuck", AMBER)
            };
            if self.overhead {
                p.spawn(icon(assets, symbol, 24., tint));
            } else {
                // In Follow keep the same feedback beside the caption.
                // Drawing it over the handle would hide the thumb.
                p.spawn((
                    ReleaseMeter(self.driver),
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: px(38),
                        height: px(38),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border: UiRect::all(px(3)),
                        ..default()
                    },
                    BorderColor::all(if self.released { MINT } else { LINE }),
                    BorderGradient::default(),
                ))
                .with_child(icon(assets, symbol, 21., tint));
            }
            p.spawn(column(3.)).with_children(|p| {
                p.spawn(label(
                    face,
                    title,
                    18.,
                    if self.released { MINT } else { PAPER },
                ));
                p.spawn(label(
                    face,
                    format!("{}  ·  {}", self.unit_name, self.status),
                    14.,
                    BODY,
                ));
            });
            if self.overhead && !self.released {
                control(
                    p,
                    face,
                    "Watch",
                    Response::Watch(self.driver, self.unit),
                    false,
                );
                if self.operator && self.can_act {
                    control(p, face, "Recall", Order::Recall, false);
                }
            }
        });
        if self.dispatch {
            p.spawn(Node {
                padding: UiRect::top(px(5)),
                ..row(6.)
            })
            .with_children(|p| {
                if let Some(name) = self.hero {
                    control(
                        p,
                        face,
                        &format!("Send {name}  ·  Free   [H]"),
                        Order::Help(self.driver, self.unit),
                        true,
                    );
                }
                control(
                    p,
                    face,
                    &format!("Call tech   ${:.0}/h", self.rate.hourly()),
                    Response::Dispatch(self.driver, self.unit, self.incident),
                    self.hero.is_none(),
                );
            });
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, release_meters);
    app.add_systems(
        Update,
        respond
            .run_if(in_state(AppState::Playing))
            .run_if(world_input_enabled),
    );
}

#[allow(clippy::type_complexity)]
pub(in crate::live) fn track_pin(
    mut pins: Query<(
        &LotPin,
        &mut Node,
        &mut BackgroundColor,
        Option<&Interaction>,
    )>,
    camera: kilowatt_tycoon::helpers::WorldProjection,
    work: Res<crate::live::handling::Handling>,
    units: Query<(&Charger, &BelongsToSite)>,
    sites: Res<MultiSiteManager>,
) {
    for (pin, mut node, mut bg, interaction) in &mut pins {
        let screen = camera.active().and_then(|view| {
            if let Some(driver) = pin.driver {
                let f = work.get(driver)?;
                let p = f
                    .plug
                    .transform_point(crate::live::charger::release_pad(f.action.model, f.latch));
                view.overlay(view.site?.world(p).extend(0.), 0., p.y)
            } else {
                let (c, owner) = units.get(pin.unit).ok()?;
                let site = sites.active_site().filter(|s| s.id == owner.site_id)?;
                let (x, y) = c.grid_position?;
                let world =
                    site.world_offset() + kilowatt_tycoon::resources::SiteGrid::grid_to_world(x, y);
                let height = if site.grid.canopy_covering_tile(x, y).is_some() {
                    5.5
                } else {
                    crate::live::bay::DECK
                        + crate::live::charger::size(crate::live::equipment::model_for(c)).height
                };
                view.overlay(world.extend(0.), 0., height)
            }
        });
        let Some(point) = screen else {
            node.display = Display::None;
            continue;
        };
        node.display = Display::Flex;
        node.left = px(point.x - 20. * pin.zoom);
        node.top = px(point.y - 62. * pin.zoom);
        bg.0 = if interaction.is_some_and(|i| *i != Interaction::None) {
            HOVER
        } else {
            NAVY
        };
    }
}

fn release_meters(
    mut meters: Query<(&ReleaseMeter, &mut BorderGradient)>,
    calls: Calls,
    session: Option<Res<kilowatt_tycoon::network::Session>>,
) {
    use std::f32::consts::TAU;
    for (meter, mut ring) in &mut meters {
        if let Some(fraction) = calls.progress(meter.0, session.as_deref()) {
            let angle = fraction * TAU;
            *ring = ConicGradient::new(
                default(),
                vec![
                    AngularColorStop::new(MINT, 0.),
                    AngularColorStop::new(MINT, angle),
                    AngularColorStop::new(LINE, (angle + 0.025).min(TAU)),
                    AngularColorStop::new(LINE, TAU),
                ],
            )
            .into();
        } else if !ring.0.is_empty() {
            ring.0.clear();
        }
    }
}

pub(in crate::live) fn respond(
    buttons: Query<(&Response, &Interaction), Changed<Interaction>>,
    calls: Calls,
    mut station: ui::StationInput,
    sites: Res<MultiSiteManager>,
    registry: Res<RepairRequestRegistry>,
    mut orders: MessageWriter<TechnicianDispatchEvent>,
    mut mode: ResMut<ViewMode>,
) {
    for (&response, press) in &buttons {
        if *press != Interaction::Pressed {
            continue;
        }
        let (driver, unit) = match response {
            Response::Watch(driver, unit) | Response::Dispatch(driver, unit, _) => (driver, unit),
        };
        let Ok((_, op, owner)) = calls.operations.get(driver) else {
            continue;
        };
        if Some(owner.site_id) != sites.viewed_site_id
            || op.charger != unit
            || op.phase != PlugPhase::Stuck
            || !calls.units.get(unit).is_ok_and(|c| c.connectors.jammed)
        {
            continue;
        }
        match response {
            Response::Watch(..) => {
                mode.follow.enabled = true;
                mode.follow.target = Some(driver);
                mode.follow.next = false;
                mode.follow.manual = false;
                mode.follow.person = false;
                mode.detail = None;
            }
            Response::Dispatch(_, _, shown) => {
                if calls.tech.is_charger_queued(unit)
                    || calls.patrol.walking_to(unit)
                    || calls.hero.guards(owner.site_id, unit)
                {
                    continue;
                }
                if station.shared() {
                    if let Some((outlet, incident)) = calls.ticket(owner.site_id, unit)
                        && shown == Some(incident)
                    {
                        let _ = station.act(owner.site_id, Action::Dispatch { outlet, incident });
                    }
                } else if let Some(r) = registry.active_for_charger(unit)
                    && r.fault_type == Some(FaultType::StuckConnector)
                {
                    orders.write(TechnicianDispatchEvent {
                        charger_entity: unit,
                        charger_id: r.charger_id.clone(),
                        request_id: r.id,
                    });
                }
            }
        }
    }
}
