//! A drag can cross several cells between two observations. Each successful
//! refit changes the installation, so only one cell can be in flight at once.
//! Never advance a drag past a refit performed by somebody else.
use super::{Action, GameCommand, Intent, Session, Submission, feedback};
use crate::{resources::BuildTool, systems::garage::Kit};
use kwt_company::player::MAX_REQUESTS;
use kwt_server::CommandStatus;
use std::collections::{BTreeSet, VecDeque};

type Tile = (i32, i32);

#[derive(Default)]
pub(super) struct Placement {
    site: u32,
    expected: u64,
    tool: BuildTool,
    kit: Kit,
    seen: BTreeSet<Tile>,
    cells: VecDeque<Tile>,
    in_flight: Option<u32>,
}

impl Session {
    pub(crate) fn place(
        &mut self,
        site: u32,
        installation: u64,
        tool: BuildTool,
        kit: Kit,
        tile: Tile,
        continuing: bool,
    ) -> Result<(), &'static str> {
        if !self.can_operate() || self.viewed != Some(site) {
            return Err("Station or control changed. Try again.");
        }
        if !continuing {
            if self.placement.as_ref().is_some_and(|p| {
                p.in_flight.is_some() || !p.cells.is_empty() || p.expected > installation
            }) {
                return Err("Waiting for the last placement");
            }
            self.placement = Some(Placement {
                site,
                expected: installation,
                tool,
                kit,
                ..Default::default()
            });
        }
        let drag = self
            .placement
            .as_mut()
            .filter(|p| (p.site, p.tool, p.kit) == (site, tool, kit))
            .ok_or("Start a new placement")?;
        if drag.seen.contains(&tile) {
            return Ok(());
        }
        if drag.cells.len() >= MAX_REQUESTS {
            return Err("Waiting for station edits");
        }
        drag.seen.insert(tile);
        drag.cells.push_back(tile);
        Ok(())
    }

    pub(crate) fn cancel_placement_unless(&mut self, tool: BuildTool) {
        if self.placement.as_ref().is_some_and(|p| p.tool != tool) {
            self.placement = None;
        }
    }

    /// The station under a held pointer can advance between drawing a frame
    /// and reading the next cell. Only the receipt for this drag permits it.
    pub(crate) fn confirmed_refit(&self, site: u32, previous: u64, current: u64) -> bool {
        previous.checked_add(1) == Some(current)
            && self
                .placement
                .as_ref()
                .is_some_and(|p| p.site == site && p.expected == current)
    }

    pub(super) fn next_placement(&mut self) -> Option<Submission> {
        let drag = self.placement.as_ref()?;
        let tile = *drag.cells.front()?;
        if drag.in_flight.is_some() {
            return None;
        }
        let frame = self.displayed_frame()?;
        let site = frame.sites.iter().find(|s| s.id == drag.site)?;
        if site.installation < drag.expected {
            return None; // The reply arrived before the new view.
        }
        if site.installation != drag.expected {
            self.feedback.failed(
                drag.site,
                "Station layout",
                "Equipment changed. Start a new placement.",
            );
            self.placement = None;
            return None;
        }
        let action = Action::Build {
            tool: drag.tool,
            tile,
            kit: drag.kit,
        };
        let intent = Intent::Command(
            GameCommand::bind(
                frame.network_id.clone(),
                site.id,
                site.installation,
                &site.outlets,
                action,
            )
            .ok()?,
        );
        let request = feedback::Request::new(&intent, frame);
        let id = self.feedback.track(request);
        let drag = self.placement.as_mut()?;
        drag.cells.pop_front();
        drag.in_flight = Some(id);
        Some(Submission { id, intent })
    }

    pub(super) fn placement_outcome(&mut self, id: u32, status: CommandStatus) {
        let Some(drag) = self.placement.as_mut().filter(|p| p.in_flight == Some(id)) else {
            return;
        };
        drag.in_flight = None;
        match status {
            CommandStatus::Applied => drag.expected = drag.expected.saturating_add(1),
            CommandStatus::Rejected => {} // Occupied cells do not consume a revision.
            CommandStatus::Pending => self.placement = None, // No confirmed refit.
        }
    }
}
