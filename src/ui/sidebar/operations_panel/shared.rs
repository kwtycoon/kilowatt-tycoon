//! Other lots have no local charger entities. Carry physical identity until
//! the selected lot is installed, then open exactly the same inspector.
use super::{Fault, Target, UnitInspected};
use crate::ui::input::Interaction;
use crate::{
    network::{Cabinet, Displayed, Session, Site, Snapshot, StationLink},
    resources::{SelectedChargerEntity, SiteId},
};
use bevy::prelude::*;
use kwt_server::{ChargerId, operations::Status};

#[derive(Component, Clone, Copy)]
pub(super) struct FaultLink {
    generation: u64,
    installation: u64,
    pub(super) id: ChargerId,
    incident: Option<u64>,
    pub(super) queued: bool,
    pub(super) active: bool,
}

fn issue(site: &Site, i: usize) -> bool {
    let outlet = &site.outlets[i];
    (outlet.fault_reported && outlet.active_fault.is_some())
        || site
            .property
            .cabinets
            .get(i)
            .is_some_and(|c| c.rack_degraded())
}

impl FaultLink {
    fn index(self, site: &Site) -> Option<usize> {
        if site.id != self.id.location.0 || site.installation != self.installation {
            return None;
        }
        let index = site.outlets.iter().position(|o| o.charger_id == self.id)?;
        (issue(site, index) && site.incidents.get(index).copied().flatten() == self.incident)
            .then_some(index)
    }

    fn current(self, session: &Session) -> bool {
        let matches = |frame: &Snapshot| frame.sites.iter().any(|s| self.index(s).is_some());
        session.connected()
            && self.generation == session.generation()
            && session.displayed_frame().is_some_and(matches)
            && session.latest().is_some_and(matches)
    }
}

pub(super) fn other_faults<'a>(
    session: &'a Session,
    viewed: Option<SiteId>,
    rows: &mut Vec<Fault<'a>>,
) {
    let Some(frame) = session.displayed_frame() else {
        return;
    };
    for site in frame.sites.iter().filter(|s| Some(SiteId(s.id)) != viewed) {
        let property = &site.property;
        for (i, c) in property.cabinets.iter().enumerate() {
            if !issue(site, i) {
                continue;
            }
            let incident = site.incidents.get(i).copied().flatten();
            let order = frame.calendar.orders.values().find(|job| {
                job.site == site.id
                    && job.outlet == i
                    && Some(job.incident) == incident
                    && matches!(
                        job.status,
                        Status::Approved | Status::Travelling | Status::OnSite
                    )
            });
            let link = FaultLink {
                generation: session.generation(),
                installation: site.installation,
                id: site.outlets[i].charger_id,
                incident,
                queued: order.is_some_and(|job| job.status == Status::Approved),
                active: order.is_some_and(|job| frame.calendar.active.as_ref() == Some(&job.id)),
            };
            rows.push((Target::Other(link), c, Some(site.name.as_str())));
        }
    }
}

pub(super) fn follow(
    rows: Query<(&Interaction, &FaultLink), Changed<Interaction>>,
    mut pending: Local<Option<FaultLink>>,
    mut session: ResMut<Session>,
    displayed: Option<Res<Displayed>>,
    cabinets: Query<(Entity, &Cabinet)>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut inspected: MessageWriter<UnitInspected>,
) {
    if let Some(link) = pending.take()
        && link.current(&session)
        && let Some(index) = displayed.and_then(|d| link.index(&d.0))
        && let Some((entity, _)) = cabinets.iter().find(|(_, c)| c.0 == index)
    {
        selected.0 = Some(entity);
        inspected.write(UnitInspected(entity));
    }
    for (interaction, link) in &rows {
        if *interaction == Interaction::Pressed
            && link.current(&session)
            && session.select(link.id.location.0).is_ok()
        {
            *pending = Some(*link);
            break;
        }
    }
}

/// Cards apply only to the station being viewed. Check both ends of the
/// interpolation interval before opening a replacement projection.
pub(super) fn follow_notice(
    rows: Query<(&Interaction, &StationLink), Changed<Interaction>>,
    session: Res<Session>,
    displayed: Option<Res<Displayed>>,
    cabinets: Query<(Entity, &Cabinet)>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut inspected: MessageWriter<UnitInspected>,
) {
    for (interaction, link) in &rows {
        if *interaction == Interaction::Pressed
            && session.connected()
            && session.latest().is_some_and(|frame| link.current(frame))
            && let Some(index) = displayed.as_ref().and_then(|d| link.index(&d.0))
            && let Some((entity, _)) = cabinets.iter().find(|(_, c)| c.0 == index)
        {
            selected.0 = Some(entity);
            inspected.write(UnitInspected(entity));
        }
    }
}
