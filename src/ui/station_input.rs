//! Input for the game company's station controls. The browser can deliver
//! a new grant or a replacement site between drawing and reading a click.
//! An ordinary tick, including a new meter reading, must not cancel a click.
use crate::{
    network::{Action, Displayed, Session, Site},
    resources::SiteId,
    states::PauseMenuUI,
};
use bevy::{ecs::system::SystemParam, prelude::*};

/// Short enough for the station drawer and the purchase confirmation.
/// Reading prices and previewing locked upgrades remain local in all roles.
pub fn station_restriction(session: Option<&Session>) -> Option<&'static str> {
    let session = session?;
    if !session.connected() {
        Some("Offline")
    } else if session
        .displayed_frame()
        .is_none_or(|s| s.company.is_none())
    {
        Some("Station only")
    } else if !session.can_operate() {
        Some("View only")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    generation: u64,
    revision: u32,
    site: u32,
    installation: u64,
}

impl Target {
    fn for_site(session: &Session, site: &Site) -> Option<Self> {
        if station_restriction(Some(session)).is_some() || site.property.is_none() {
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
    session: Res<Session>,
    site: Option<Res<Displayed>>,
    menu: Query<(), With<PauseMenuUI>>,
    mut last: ResMut<Presented>,
) {
    last.0 = if menu.is_empty() {
        site.and_then(|s| Target::for_site(&session, &s.0))
    } else {
        None
    };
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

    pub fn act(&mut self, site: SiteId, action: Action) -> Result<(), &'static str> {
        let label = crate::network::action_label(&action);
        let result = self.submit(site, action);
        if let Err(reason) = result
            && let Some(session) = self.session.as_deref_mut()
        {
            session.feedback.failed(site.0, label, reason);
        }
        result
    }

    fn submit(&mut self, site: SiteId, action: Action) -> Result<(), &'static str> {
        let session = self.session.as_deref_mut().ok_or("No shared game")?;
        if let Some(reason) = station_restriction(Some(session)) {
            return Err(reason);
        }
        let target = self
            .last
            .as_ref()
            .and_then(|l| l.0)
            .ok_or("Network control required")?;
        let current = session
            .displayed_frame()
            .and_then(|frame| frame.sites.iter().find(|s| s.id == site.0))
            .and_then(|s| Target::for_site(session, s));
        if current != Some(target)
            || self
                .shown
                .as_ref()
                .is_none_or(|s| (s.0.id, s.0.installation) != (target.site, target.installation))
        {
            return Err("Station or control changed. Try again.");
        }
        session.act(site.0, action)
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
        let batch = app.world_mut().resource_mut::<Session>().take_intents();
        if outcome.is_ok() {
            let (_, intents) = batch.unwrap();
            assert!(matches!(intents.as_slice(), [Intent::Game(command)] if command.site == site));
        } else {
            assert!(batch.is_none());
        }
        outcome.is_ok()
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
