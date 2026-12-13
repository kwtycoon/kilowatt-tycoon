//! Input for the game company's station controls. The browser can deliver
//! a new grant or a replacement site between drawing and reading a click.
//! An ordinary tick, including a new meter reading, must not cancel a click.
use crate::{
    network::{Action, Displayed, Session, Site},
    resources::{BuildState, BuildTool, SiteId},
    states::PauseMenuUI,
};
use bevy::{ecs::system::SystemParam, prelude::*};

/// Short enough for the station drawer and the purchase confirmation.
/// Reading prices and previewing locked upgrades remain local in all roles.
pub fn station_restriction(session: Option<&Session>) -> Option<&'static str> {
    let session = session?;
    if !session.connected() {
        Some("Offline")
    } else if !session.can_operate() {
        Some("View only")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    generation: u64,
    revision: u32,
    site: u32,
    installation: u64,
}

impl Target {
    fn for_site(session: &Session, site: &Site) -> Option<Self> {
        if station_restriction(Some(session)).is_some() {
            return None;
        }
        Some(Self {
            generation: session.generation(),
            revision: session.control()?.revision,
            site: site.id,
            installation: site.installation,
        })
    }
}

#[derive(Default, Resource)]
struct Presented(Option<Target>);

pub(super) fn install(app: &mut App) {
    // The Wasm adapter moves Session back to the host in Last.
    app.init_resource::<Presented>().add_systems(
        PostUpdate,
        remember
            .after(bevy::ui::UiSystems::Prepare)
            .run_if(resource_exists::<Session>),
    );
}

fn remember(
    mut session: ResMut<Session>,
    site: Option<Res<Displayed>>,
    build: Option<Res<BuildState>>,
    menu: Query<(), With<PauseMenuUI>>,
    mut last: ResMut<Presented>,
) {
    last.0 = if menu.is_empty() {
        site.and_then(|s| Target::for_site(&session, &s.0))
    } else {
        None
    };
    let tool = build
        .filter(|_| last.0.is_some())
        .map_or(BuildTool::Select, |b| b.selected_tool);
    session.cancel_placement_unless(tool);
}

/// A shared session stays shared even while disconnected. Never fall
/// through to a solo mutation after rejecting an input.
#[derive(SystemParam)]
pub struct StationInput<'w> {
    session: Option<ResMut<'w, Session>>,
    last: Option<Res<'w, Presented>>,
    shown: Option<Res<'w, Displayed>>,
}

impl StationInput<'_> {
    pub fn shared(&self) -> bool {
        self.session.is_some()
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_deref()
    }

    /// A pointer gesture can span several snapshots. Bind it to the original grant.
    pub(crate) fn gesture_target(&self) -> Option<Target> {
        let target = self.last.as_ref()?.0?;
        let current = Target::for_site(self.session()?, &self.shown.as_ref()?.0)?;
        (target == current).then_some(current)
    }

    pub fn act(&mut self, site: SiteId, action: Action) -> Result<(), &'static str> {
        self.send(site, action, false)
    }

    pub(crate) fn place(
        &mut self,
        site: SiteId,
        tool: BuildTool,
        tile: (i32, i32),
        kit: crate::systems::garage::Kit,
        continuing: bool,
    ) -> Result<(), &'static str> {
        self.send(site, Action::Build { tool, tile, kit }, continuing)
    }

    fn send(&mut self, site: SiteId, action: Action, continuing: bool) -> Result<(), &'static str> {
        let label = crate::network::action_label(&action);
        let result = self.submit(site, action, continuing);
        if let Err(reason) = result
            && let Some(session) = self.session.as_deref_mut()
        {
            session.feedback.failed(site.0, label, reason);
        }
        result
    }

    fn submit(
        &mut self,
        site: SiteId,
        action: Action,
        continuing: bool,
    ) -> Result<(), &'static str> {
        let session = self.session.as_deref_mut().ok_or("No shared game")?;
        if let Some(reason) = station_restriction(Some(session)) {
            return Err(reason);
        }
        let mut target = self
            .last
            .as_ref()
            .and_then(|l| l.0)
            .ok_or("Network control required")?;
        let current = session
            .displayed_frame()
            .and_then(|frame| frame.sites.iter().find(|s| s.id == site.0))
            .and_then(|s| Target::for_site(session, s));
        if continuing
            && let Some(now) = current
            && session.confirmed_refit(site.0, target.installation, now.installation)
        {
            target.installation = now.installation;
        }
        if current != Some(target)
            || self
                .shown
                .as_ref()
                .is_none_or(|s| (s.0.id, s.0.installation) != (target.site, target.installation))
        {
            return Err("Station or control changed. Try again.");
        }
        if let Action::Build { tool, tile, kit } = action {
            session.place(site.0, target.installation, tool, kit, tile, continuing)
        } else {
            session.act(site.0, action)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{Company, Control, Intent, Snapshot};
    use bevy::ecs::system::RunSystemOnce;
    use kwt_server::{Config, Layout};

    fn grant(revision: u32, yours: bool) -> Control {
        Control {
            revision,
            owner: Some("Player".into()),
            yours,
            requested_by: None,
            waiting: false,
        }
    }

    fn click(app: &mut App, site: u32) -> bool {
        let outcome = app
            .world_mut()
            .run_system_once(move |mut input: StationInput| {
                assert!(input.shared());
                input.act(SiteId(site), Action::Traffic)
            })
            .unwrap();
        let batch = app.world_mut().resource_mut::<Session>().take_batch();
        if outcome.is_ok() {
            let batch = batch.unwrap();
            assert_eq!(batch.requests.len(), 1);
            assert!(
                matches!(&batch.requests[0].intent, Intent::Command(command) if command.site == site)
            );
        } else {
            assert!(batch.is_none());
        }
        outcome.is_ok()
    }

    #[test]
    fn a_drag_waits_for_its_own_refits_and_rechecks_each_distinct_cell() {
        use crate::{resources::BuildTool, systems::garage::Kit};
        use kwt_server::CommandStatus;

        let mut company = Company::new(vec![Config::accelerated(1, Layout::Express)]).unwrap();
        company.step();
        let mut session = Session::default();
        let frame: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
        session.resync(frame.clone()).unwrap();
        session.set_control(grant(1, true)).unwrap();
        let mut app = App::new();
        install(&mut app);
        let tool = BuildTool::RfBooster;
        app.insert_resource(session)
            .insert_resource(BuildState {
                selected_tool: tool,
                ..default()
            })
            .insert_resource(Displayed(frame.sites[0].clone()));
        app.update();

        let grid = &company.network().sites[&1].site().grid;
        let tiles = grid
            .iter_tiles()
            .map(|(tile, _)| tile)
            .filter(|&(x, y)| {
                crate::systems::build_input::validate_placement(&tool, grid, company.game(), x, y)
            })
            .take(3)
            .collect::<Vec<_>>();
        let before = company.network().accounts.cash_cents;
        let occupied = frame.sites[0].outlets[0].pad;
        for (i, tile) in [tiles[0], occupied, tiles[0], tiles[1]]
            .into_iter()
            .enumerate()
        {
            app.world_mut()
                .run_system_once(move |mut input: StationInput| {
                    input.place(SiteId(1), tool, tile, Kit::default(), i > 0)
                })
                .unwrap()
                .unwrap();
        }
        for (tile, installation, status) in [
            (tiles[0], 0, CommandStatus::Applied),
            (occupied, 1, CommandStatus::Rejected),
            (tiles[1], 1, CommandStatus::Applied),
            (tiles[2], 2, CommandStatus::Applied),
        ] {
            let mut session = app.world_mut().resource_mut::<Session>();
            let batch = session.take_batch().unwrap();
            assert_eq!(batch.requests.len(), 1);
            let request = &batch.requests[0];
            let Intent::Command(command) = &request.intent else {
                panic!()
            };
            assert_eq!(command.installation, installation);
            assert!(matches!(command.action, Action::Build {tile: at, ..} if at == tile));
            assert!(session.take_batch().is_none());
            let outcome = company.execute_game(command);
            assert_eq!(outcome.status, status);
            assert!(session.outcome(request.id, outcome.clone()));
            assert!(!session.outcome(request.id, outcome));
            if status == CommandStatus::Applied {
                assert!(
                    session.take_batch().is_none(),
                    "wait for the updated station"
                );
                company.step();
                let next: Snapshot =
                    serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
                session.push(next.clone()).unwrap();
                app.insert_resource(Displayed(next.sites[0].clone()));
                if installation == 0 {
                    // The host published our first refit between drawing the
                    // previous cell and sampling the next one in this drag.
                    let last = tiles[2];
                    app.world_mut()
                        .run_system_once(move |mut input: StationInput| {
                            input.place(SiteId(1), tool, last, Kit::default(), true)
                        })
                        .unwrap()
                        .unwrap();
                }
                app.update();
            }
        }
        let mut session = app.world_mut().resource_mut::<Session>();
        assert!(session.take_batch().is_none());
        let frame = session.latest().unwrap();
        assert_eq!(frame.sites[0].installation, 3);
        assert_eq!(frame.cash_cents, before - 3 * i64::from(tool.cost()) * 100);
    }

    #[test]
    fn queued_cells_do_not_cross_an_unrelated_refit_or_a_change_of_control() {
        use crate::systems::garage::Kit;

        let mut company = Company::new(vec![
            Config::accelerated(1, Layout::Express),
            Config::accelerated(2, Layout::FirstStreet),
        ])
        .unwrap();
        company.step();
        let frame: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
        let kit = Kit::default();
        let first = frame.sites[0].outlets[0].pad;
        let second = frame.sites[0].outlets[1].pad;
        let drag = || {
            let mut session = Session::default();
            session.resync(frame.clone()).unwrap();
            session.set_control(grant(1, true)).unwrap();
            session
                .place(1, 0, BuildTool::Sell, kit, first, false)
                .unwrap();
            session
                .place(1, 0, BuildTool::Sell, kit, second, true)
                .unwrap();
            session
        };
        let mut switched = drag();
        switched.select(2).unwrap();
        switched.select(1).unwrap();
        assert!(switched.take_batch().is_none());
        let mut cancelled = drag();
        cancelled.cancel_placement_unless(BuildTool::Select);
        assert!(cancelled.take_batch().is_none());
        let mut transfer = drag();
        transfer.take_batch().unwrap();
        transfer.set_control(grant(2, false)).unwrap();
        transfer.set_control(grant(3, true)).unwrap();
        assert!(transfer.take_batch().is_none());
        assert!(
            transfer
                .place(1, 0, BuildTool::Sell, kit, second, true)
                .is_err()
        );

        let mut session = drag();
        let batch = session.take_batch().unwrap();
        let request = &batch.requests[0];
        let Intent::Command(command) = &request.intent else {
            panic!()
        };
        let receipt = company.execute_game(command);
        assert_eq!(receipt.status, kwt_server::CommandStatus::Applied);
        let mut other_edit = command.clone();
        other_edit.installation += 1;
        other_edit.action = Action::Build {
            tool: BuildTool::ChargerDCFC50,
            tile: first,
            kit,
        };
        company.play(&other_edit).unwrap();
        company.step();
        session
            .push(serde_json::from_value(company.snapshot_for(|_| true)).unwrap())
            .unwrap();
        assert!(
            session.take_batch().is_none(),
            "the snapshot alone is not a receipt"
        );
        assert!(session.outcome(request.id, receipt));
        assert!(
            session.take_batch().is_none(),
            "the second refit was not ours"
        );
        assert!(
            session
                .place(1, 2, BuildTool::Sell, kit, second, true)
                .is_err()
        );
    }

    #[test]
    fn station_clicks_follow_the_displayed_grant_and_equipment_across_ticks() {
        let mut company = Company::new(vec![
            Config::accelerated(1, Layout::Express),
            Config::accelerated(2, Layout::FirstStreet),
        ])
        .unwrap();
        company.step();
        let frame: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
        let mut session = Session::default();
        session.resync(frame.clone()).unwrap();
        session.set_control(grant(1, false)).unwrap();
        let mut app = App::new();
        install(&mut app);
        app.insert_resource(session)
            .insert_resource(Displayed(frame.sites[0].clone()));
        app.update();
        assert!(!click(&mut app, 1));

        // A new controller may act only after seeing the new grant.
        app.world_mut()
            .resource_mut::<Session>()
            .set_control(grant(2, true))
            .unwrap();
        assert!(!click(&mut app, 1));
        app.update();
        assert!(click(&mut app, 1));
        company.step();
        let next: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
        app.world_mut()
            .resource_mut::<Session>()
            .push(next.clone())
            .unwrap();
        app.insert_resource(Displayed(next.sites[0].clone()));
        assert!(click(&mut app, 1));
        app.world_mut().resource_mut::<Displayed>().0.installation += 1;
        assert!(!click(&mut app, 1));

        app.world_mut().resource_mut::<Session>().select(2).unwrap();
        app.insert_resource(Displayed(next.sites[1].clone()));
        assert!(!click(&mut app, 1));
        assert!(!click(&mut app, 2));
        app.update();
        assert!(click(&mut app, 2));

        // Even if the host reuses the revision, a new subscription must
        // invalidate the old presentation. A disconnect can never go solo.
        let mut session = app.world_mut().resource_mut::<Session>();
        session.resync(next).unwrap();
        session.set_control(grant(2, true)).unwrap();
        assert!(!click(&mut app, 2));
        app.update();
        assert!(click(&mut app, 2));
        app.world_mut().resource_mut::<Session>().disconnect();
        assert!(!click(&mut app, 2));
    }
}
