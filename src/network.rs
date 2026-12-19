//! Connected play. The host supplies observations and takes commands.
//! Rendering, picking and input still use the ordinary game world.
use bevy::prelude::*;
use kwt_engine::headless::Plan;
use kwt_server::{
    Command, EventBatch, Layout, NetworkEvent, NetworkId, Operation, Outlet, Transition, Visit,
    operations::Calendar,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

mod company;
pub use company::{Action, Company, CompanyFrame, GameCommand, Hero, Order, Property};
mod feedback;
mod notices;
pub use feedback::Batch;
mod projection;
pub use projection::{Cabinet, Displayed, NetworkVehicle};
#[cfg(test)]
mod tests;

/// The part of Network::snapshot_for consumed by the game. No checkpoint
/// internals, credentials or transport details are needed on a client.
#[derive(Clone, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub interface_version: Option<u32>,
    pub network_id: NetworkId,
    pub clock: kwt_server::NetworkClock,
    pub event_cursor: u64,
    #[serde(default)]
    pub transitions: Option<EventBatch>,
    pub tick: u64,
    pub sites: Vec<Site>,
    pub cash_cents: i64,
    pub delivered_wh: f64,
    pub calendar: Calendar,
    #[serde(default)]
    pub company: Option<CompanyFrame>,
}

#[derive(Clone, Deserialize)]
pub struct Site {
    pub id: u32,
    pub name: String,
    pub layout: Layout,
    pub layout_revision: [u8; 32],
    #[serde(default)]
    pub installation: u64,
    #[serde(default)]
    pub lot: Option<kwt_engine::grid::SiteGrid>,
    #[serde(default)]
    pub property: Option<Property>,
    pub tick: u64,
    pub utc_offset_seconds: i32,
    pub local_seconds: f32,
    #[serde(default)]
    pub period: u32,
    pub price: f32,
    pub limit: f32,
    pub grid: kwt_engine::energy::GridImport,
    #[serde(default)]
    pub phases: kwt_engine::power::PhaseLoads,
    #[serde(default)]
    pub voltage: kwt_engine::power::VoltageState,
    pub energy: kwt_engine::energy::EnergyBalance,
    pub sessions: u64,
    pub import_limit_kw: Option<f32>,
    pub visits: BTreeMap<String, Visit>,
    pub outlets: Vec<Outlet>,
    pub incidents: Vec<Option<u64>>,
    pub technician: Technician,
    /// Optional pedestrians outside the station's vehicle simulation.
    #[serde(default)]
    pub people: BTreeMap<String, Person>,
}

#[derive(Clone, Deserialize)]
pub struct Technician {
    pub position: Option<Vec2>,
    pub state: kwt_engine::technician::TechStatus,
    pub remaining: Option<f32>,
}

#[derive(Clone, Deserialize)]
pub struct Person {
    pub position: Vec2,
    pub heading: f32,
    pub metres: f32,
    pub look: u8,
}

/// Host-provided, per-connection view of network-wide control. A new
/// revision invalidates all pending input, including an old handoff.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Control {
    pub revision: u32,
    pub owner: Option<String>,
    pub yours: bool,
    pub requested_by: Option<String>,
    #[serde(default)]
    pub waiting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlRequest {
    Request,
    Handoff,
    Release,
}

/// The bridge returns the command unchanged along with the revision it
/// was issued under. Only the host can authorize the sender.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Command(Command),
    // Both are opaque commands to the embedding page.
    #[serde(rename = "command")]
    Game(GameCommand),
    Control(ControlRequest),
}

#[derive(Resource, Default)]
pub struct Session {
    previous: Option<Snapshot>,
    latest: Option<Snapshot>,
    fraction: f32,
    viewed: Option<u32>,
    plans: Vec<(Layout, Plan)>,
    control: Option<Control>,
    pending: Vec<(Intent, feedback::Request)>,
    pub(crate) feedback: feedback::Tracker,
    notices: VecDeque<NetworkEvent>,
    dirty: bool,
    connected: bool,
    generation: u64,
    joined_through: u64,
}

impl Session {
    pub fn latest(&self) -> Option<&Snapshot> {
        self.latest.as_ref()
    }

    /// Local identity of the current subscription, including reconnects.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn control(&self) -> Option<&Control> {
        self.control.as_ref()
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn can_operate(&self) -> bool {
        self.connected && self.control.as_ref().is_some_and(|c| c.yours)
    }

    pub fn set_control(&mut self, next: Control) -> Result<(), &'static str> {
        if !self.connected {
            return Err("waiting for a full snapshot");
        }
        if next.yours && next.owner.is_none() {
            return Err("missing controller");
        }
        if let Some(old) = &self.control {
            if old == &next {
                return Ok(());
            }
            if next.revision <= old.revision {
                return Err("stale control revision");
            }
        }
        self.pending.clear();
        self.feedback.clear();
        self.control = Some(next);
        Ok(())
    }

    pub fn submit(&mut self, command: Command) -> Result<(), &'static str> {
        if !self.can_operate() {
            return Err("network control required");
        }
        let frame = self.displayed_frame().ok_or("no network snapshot")?;
        let Command::Site { site, input } = command else {
            return Err("not a player station control");
        };
        let displayed = frame
            .sites
            .iter()
            .find(|s| s.id == site)
            .ok_or("unknown station")?;
        let operation =
            Operation::bind(kwt_engine::site::SiteId(site), &displayed.outlets, &input)?;
        self.enqueue(Intent::Command(Command::Operate {
            network_id: frame.network_id.clone(),
            operation,
        }))
    }

    /// Bind the command to the installation that the player actually saw.
    pub fn act(&mut self, site: u32, action: Action) -> Result<(), &'static str> {
        if !self.can_operate() {
            return Err("network control required");
        }
        let frame = self.displayed_frame().ok_or("no network snapshot")?;
        let displayed = frame
            .sites
            .iter()
            .find(|s| s.id == site)
            .ok_or("unknown station")?;
        if displayed.property.is_none() {
            return Err("game company unavailable");
        }
        let command = GameCommand::bind(
            frame.network_id.clone(),
            site,
            displayed.installation,
            &displayed.outlets,
            action,
        )?;
        self.enqueue(Intent::Game(command))
    }

    pub fn request(&mut self, request: ControlRequest) -> Result<(), &'static str> {
        let c = self.control.as_ref().ok_or("waiting for control state")?;
        let allowed = match request {
            ControlRequest::Request => !c.yours && !c.waiting,
            ControlRequest::Handoff => c.yours && c.requested_by.is_some(),
            ControlRequest::Release => c.yours,
        };
        if !allowed {
            return Err("control request no longer available");
        }
        self.enqueue(Intent::Control(request))
    }

    fn enqueue(&mut self, intent: Intent) -> Result<(), &'static str> {
        if self.pending.len() >= 32 {
            return Err("waiting for host");
        }
        let request = feedback::Request::new(
            &intent,
            self.displayed_frame().ok_or("no network snapshot")?,
        );
        self.pending.push((intent, request));
        Ok(())
    }

    pub fn take_intents(&mut self) -> Option<(u32, Vec<Intent>)> {
        if self.pending.is_empty() {
            return None;
        }
        Some((
            self.control.as_ref()?.revision,
            self.pending.drain(..).map(|(intent, _)| intent).collect(),
        ))
    }

    /// Keep the last confirmed picture. No queued write can cross a reconnect.
    pub fn disconnect(&mut self) {
        self.control = None;
        self.connected = false;
        self.pending.clear();
        self.feedback.clear();
        self.notices.clear();
        self.previous = None;
        self.dirty = true;
    }

    /// Join, change subscriptions, or replace the interpolation window after
    /// reconnect/restore. A fresh grant is required even for the former owner.
    pub fn resync(&mut self, mut frame: Snapshot) -> Result<(), String> {
        self.validate(&frame)?;
        self.disconnect();
        // The joining snapshot is a baseline, never a notification replay.
        frame.transitions = None;
        self.joined_through = frame
            .company
            .as_ref()
            .and_then(|c| c.activity.last())
            .map_or(0, |a| a.sequence);
        self.connected = true;
        self.generation = self.generation.wrapping_add(1);
        self.viewed = frame
            .sites
            .iter()
            .find(|s| Some(s.id) == self.viewed)
            .or_else(|| frame.sites.first())
            .map(|s| s.id);
        self.latest = Some(frame);
        self.fraction = 1.;
        Ok(())
    }

    /// Present the most recent tick by default. A host can also supply a
    /// presentation tick between the two most recent observations.
    pub fn push(&mut self, mut frame: Snapshot) -> Result<(), String> {
        if !self.connected {
            return Err("resync required".into());
        }
        let old = self.latest.as_ref().ok_or("resync required")?;
        if frame.network_id != old.network_id
            || frame.clock.epoch != old.clock.epoch
            || frame.event_cursor < old.event_cursor
        {
            return Err("changed network or event history requires resync".into());
        }
        if frame.tick <= old.tick {
            return Err("out-of-order snapshot".into());
        }
        if !frame
            .sites
            .iter()
            .map(|s| (s.id, s.layout))
            .eq(old.sites.iter().map(|s| (s.id, s.layout)))
        {
            return Err("changed subscription requires resync".into());
        }
        for (a, b) in old.sites.iter().zip(&frame.sites) {
            if b.installation < a.installation
                || (a.installation == b.installation
                    && !a
                        .outlets
                        .iter()
                        .map(|o| o.charger_id)
                        .eq(b.outlets.iter().map(|o| o.charger_id)))
            {
                return Err("unexpected equipment change".into());
            }
        }
        if let Some(batch) = &frame.transitions {
            if batch.network_id != frame.network_id
                || batch.after != old.event_cursor
                || batch.through != frame.event_cursor
            {
                return Err("event stream requires resync".into());
            }
            let (mut sequence, mut tick) = (batch.after, old.tick);
            for e in &batch.events {
                // Gaps are allowed when the host filters out other locations.
                if e.sequence <= sequence
                    || e.sequence > batch.through
                    || e.tick < tick
                    || e.tick > frame.tick
                    || e.event
                        .charger()
                        .is_some_and(|id| id.location != e.location)
                    || !frame.sites.iter().any(|s| s.id == e.location.0)
                {
                    return Err("invalid transition order or location".into());
                }
                (sequence, tick) = (e.sequence, e.tick);
            }
        }
        self.validate(&frame)?;
        if let Some(batch) = frame.transitions.take() {
            // Do not retain a copy of every meter interval in each view.
            for e in batch.events {
                self.feedback.observe(e.sequence, &e.event);
                if frame.company.as_ref().is_none_or(|c| c.activity.is_empty())
                    && matches!(
                        e.event,
                        Transition::FaultDetected { .. }
                            | Transition::FaultCleared { reported: true, .. }
                    )
                {
                    if self.notices.len() == 48 {
                        self.notices.pop_front();
                    }
                    self.notices.push_back(e);
                }
            }
        }
        self.feedback.frame(&frame);
        self.previous = self.latest.replace(frame);
        self.fraction = 1.;
        self.dirty = true;
        Ok(())
    }

    pub fn present(&mut self, tick: f64) {
        if tick.is_finite()
            && let (Some(old), Some(latest)) = (&self.previous, &self.latest)
        {
            let t =
                ((tick - old.tick as f64) / (latest.tick - old.tick) as f64).clamp(0., 1.) as f32;
            if t != self.fraction {
                self.fraction = t;
                self.dirty = true;
            }
        }
    }

    pub fn select(&mut self, id: u32) -> Result<(), &'static str> {
        if !self
            .latest()
            .is_some_and(|f| f.sites.iter().any(|s| s.id == id))
        {
            return Err("unknown site");
        }
        self.viewed = Some(id);
        self.dirty = true;
        Ok(())
    }

    pub fn displayed_frame(&self) -> Option<&Snapshot> {
        self.previous
            .as_ref()
            .filter(|_| self.fraction < 1.)
            .or_else(|| self.latest())
    }

    fn sample(&self) -> Option<Site> {
        let selected = |s: &&Site| Some(s.id) == self.viewed;
        let next = self.latest()?.sites.iter().find(selected)?;
        let Some(old) = self.previous.as_ref().filter(|_| self.fraction < 1.) else {
            return Some(next.clone());
        };
        let mut shown = old.sites.iter().find(selected)?.clone();
        let t = self.fraction;
        if shown.installation != next.installation {
            return Some(shown);
        }
        let turn = |a: f32, b: f32| a + t * (b - a).sin().atan2((b - a).cos());
        if let (Some(a), Some(b)) = (&mut shown.property, &next.property) {
            let (a, b) = (&mut a.hero, &b.hero);
            a.position = a.position.lerp(b.position, t);
            a.yaw = turn(a.yaw, b.yaw);
            a.metres += t * (b.metres - a.metres);
        }
        for (id, car) in &mut shown.visits {
            if let Some(b) = next.visits.get(id) {
                car.position = Vec2::from_array(car.position)
                    .lerp(b.position.into(), t)
                    .to_array();
                car.heading = turn(car.heading, b.heading);
                if car.stage == b.stage {
                    car.stage_progress += t * (b.stage_progress - car.stage_progress);
                }
            }
        }
        for (id, person) in &mut shown.people {
            if let Some(b) = next.people.get(id) {
                person.position = person.position.lerp(b.position, t);
                person.heading = turn(person.heading, b.heading);
                person.metres += t * (b.metres - person.metres);
            }
        }
        if let (Some(at), Some(end)) = (&mut shown.technician.position, next.technician.position) {
            *at = at.lerp(end, t);
        }
        Some(shown)
    }

    fn validate(&mut self, frame: &Snapshot) -> Result<(), String> {
        if frame
            .interface_version
            .is_some_and(|v| v != Company::INTERFACE_VERSION)
        {
            return Err("incompatible game and company interface".into());
        }
        if frame.sites.is_empty() {
            return Err("no sites in snapshot".into());
        }
        if !frame.clock.is_valid_at(frame.tick) {
            return Err("inconsistent network clock".into());
        }
        if let Some(company) = &frame.company
            && (u64::from(company.day) != frame.clock.utc_day
                || company.game.ledger.current_date != frame.clock.utc.date_naive())
        {
            return Err("invalid company day".into());
        }
        notices::validate(frame)?;
        let mut ids = std::collections::BTreeSet::new();
        for s in &frame.sites {
            if !(-86_400..86_400).contains(&s.utc_offset_seconds)
                || s.local_seconds != frame.clock.local_seconds(s.utc_offset_seconds) as f32
            {
                return Err("inconsistent local time".into());
            }
            if s.tick != frame.tick
                || s.id == 0
                || !ids.insert(s.id)
                || s.property.is_some() != frame.company.is_some()
            {
                return Err("inconsistent site tick or id".into());
            }
            let plan = match self.plans.iter().find(|(layout, _)| *layout == s.layout) {
                Some((_, plan)) => plan,
                None => {
                    #[cfg(target_arch = "wasm32")]
                    let maps = "maps";
                    #[cfg(not(target_arch = "wasm32"))]
                    let maps = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/maps");
                    let index = self.plans.len();
                    self.plans.push((s.layout, s.layout.installed(maps)?));
                    &self.plans[index].1
                }
            };
            projection::validate(s, plan).map_err(|e| format!("site {}: {e}", s.id))?;
        }
        Ok(())
    }
}

/// Physical service events can occur between any two presented frames.
/// Feed them into the same station activity log as the rest of the game.
fn post_notices(
    mut commands: Commands,
    mut session: ResMut<Session>,
    container: Single<Entity, With<crate::ui::ToastContainer>>,
) {
    use crate::ui::{NoticeKind, ToastNotification};
    if session.notices.is_empty() {
        return;
    }
    while let Some(event) = session.notices.pop_front() {
        let (charger, fault, state) = match event.event {
            Transition::FaultDetected { charger, fault } => (charger, fault, "offline"),
            Transition::FaultCleared { charger, fault, .. } => (charger, fault, "fault cleared"),
            _ => continue,
        };
        let label = session
            .latest()
            .and_then(|frame| frame.sites.iter().find(|s| s.id == charger.location.0))
            .and_then(|site| {
                let index = site.outlets.iter().position(|o| o.charger_id == charger)?;
                Some(site.property.as_ref()?.cabinets.get(index)?.name.as_str())
            });
        let title = match label {
            Some(name) => format!("{name} {state}"),
            None => format!("Charger {} {state}", charger.serial),
        };
        ToastNotification::new(NoticeKind::Fault, title, fault.display_name())
            .at(event.location)
            .post(&mut commands, *container);
    }
}

pub(crate) fn install(app: &mut App) {
    #[cfg(target_arch = "wasm32")]
    crate::systems::test_bridge::install(app);
    // The campaign normally dismisses the initial construction tool when a
    // site opens. Here the first observation is already an operating site.
    app.world_mut()
        .resource_mut::<crate::resources::BuildState>()
        .cancel_placement();
    app.world_mut()
        .resource_mut::<crate::resources::PlayerProfile>()
        .character = Some(crate::resources::CharacterKind::Ant);
    crate::systems::connected_controls(app);
    app.init_resource::<crate::weekly::Weekly>()
        .init_resource::<crate::weekly::WeeklyRecords>()
        .init_resource::<crate::returns::ReturnVisits>()
        .add_message::<crate::returns::RecoveryFocus>()
        .init_resource::<crate::ui::PlacementGuide>()
        .add_systems(Startup, crate::systems::setup_camera)
        .add_systems(
            Update,
            (projection::sync, post_notices, notices::post_activity)
                .chain()
                .before(crate::systems::GameSystemSet::Input)
                .before(crate::systems::GameSystemSet::BuildInput)
                .before(crate::systems::GameSystemSet::UiUpdate)
                .run_if(in_state(crate::states::AppState::Playing)),
        );
}
