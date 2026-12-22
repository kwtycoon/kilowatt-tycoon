//! The dispatch queue and the billable repair run without campaign,
//! presentation or protocol resources.
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kwt_engine::{
    charger::{Charger, FaultType, ServiceTask},
    grid::SiteGrid,
    handling::{ConnectorOperation, PlugPhase},
    site::{BelongsToSite, SiteId},
    technician::*,
};

const HERE: SiteId = SiteId(1);

#[derive(Resource)]
struct Lot {
    root: Entity,
    grid: SiteGrid,
    viewed: Option<SiteId>,
}
impl ServiceSites for Lot {
    fn viewed(&self) -> Option<SiteId> {
        self.viewed
    }
    fn site(&self, _: SiteId) -> Option<ServiceSite<'_>> {
        Some(ServiceSite {
            root: Some(self.root),
            offset: Vec2::ZERO,
            grid: &self.grid,
        })
    }
    fn policy(&self, _: SiteId) -> RepairPolicy {
        RepairPolicy {
            auto_dispatch: true,
            ..default()
        }
    }
    fn between(&self, _: SiteId, _: SiteId) -> f32 {
        600.
    }
}

#[derive(Resource, Default)]
struct Ledger {
    trips: usize,
    entries: Vec<(Expense, f32, f32)>,
}
impl RepairLedger for Ledger {
    fn dispatched(&mut self) {
        self.trips += 1;
    }
    fn expense(&mut self, kind: Expense, gross: f32, recovery: f32) {
        self.entries.push((kind, gross, recovery));
    }
}

fn station() -> World {
    let mut w = World::new();
    let root = w.spawn_empty().id();
    w.insert_resource(Lot {
        root,
        grid: default(),
        viewed: Some(HERE),
    });
    w.init_resource::<Ledger>();
    w.init_resource::<TechnicianState>();
    w.init_resource::<RepairRequestRegistry>();
    w
}

fn order(w: &mut World, name: &str, site: SiteId, fault: FaultType) -> Assignment {
    let mut c: Charger = Charger {
        id: name.into(),
        grid_position: Some((3, 2)),
        ..default()
    };
    c.inject_fault(fault, 1.);
    if fault == FaultType::StuckConnector {
        c.connectors.jammed = true;
        c.connectors.engaged = Some(0);
    }
    let entity = w.spawn((c.clone(), BelongsToSite::new(site))).id();
    let mut requests = w.resource_mut::<RepairRequestRegistry>();
    let id = requests
        .observe_fault(entity, site, &c, 1., RepairRequestSource::Reconciliation)
        .unwrap();
    let event = requests.get(id).unwrap().dispatch();
    w.run_system_once(move |mut service: FieldService<()>| {
        service.admit(&event, 2., |_, _| FieldQuote {
            rate: (),
            warranty: WarrantyTier::None,
        });
        service.admit(&event, 2., |_, _| {
            panic!("duplicate approval changed the rate")
        });
    })
    .unwrap();
    Assignment { id, entity, site }
}

fn dispatch(w: &mut World) {
    w.run_system_once(
        |mut s: FieldService<()>, lot: Res<Lot>, mut ledger: ResMut<Ledger>| {
            s.dispatch(&*lot, &mut *ledger, 2.);
        },
    )
    .unwrap();
}

fn recover(w: &mut World, clear: bool) {
    w.run_system_once(
        move |mut requests: ResMut<RepairRequestRegistry>,
              mut tech: ResMut<TechnicianState>,
              units: Query<(&Charger, &BelongsToSite)>| {
            requests.recover(&mut tech, &units, 6001., |_, _| clear);
        },
    )
    .unwrap();
}

fn tick(seconds: f32) -> ServiceTick {
    ServiceTick {
        now: 6000.,
        seconds,
        hands_on_seconds: seconds,
    }
}
fn travel(w: &mut World, seconds: f32) -> Option<WalkToJob> {
    w.run_system_once(
        move |mut s: FieldService<()>,
              access: ServiceAccess,
              lot: Res<Lot>,
              mut ledger: ResMut<Ledger>| {
            s.travel(&*lot, &mut *ledger, &access, tick(seconds))
        },
    )
    .unwrap()
}
fn repair(w: &mut World, ready: bool, roll: Option<f32>) -> Option<(RepairOutcome, NextStop)> {
    w.run_system_once(
        move |mut s: FieldService<()>,
              access: ServiceAccess,
              lot: Res<Lot>,
              mut ledger: ResMut<Ledger>| {
            s.repair(
                &*lot,
                &mut *ledger,
                &access,
                tick(1800.),
                |_| ready,
                || roll.expect("unexpected failure draw"),
            )
        },
    )
    .unwrap()
}

#[test]
fn retry_charges_labour_twice_and_parts_once() {
    let mut w = station();
    let a = order(&mut w, "bay", HERE, FaultType::GroundFault);
    dispatch(&mut w);
    assert!(travel(&mut w, 1799.).is_none());
    assert_eq!(travel(&mut w, 5.).unwrap().entity, a.entity);
    assert!(w.resource_mut::<TechnicianState>().begin_repairing());
    assert!(repair(&mut w, false, None).is_none());
    assert_eq!(w.resource::<TechnicianState>().job_time_elapsed, 1800.);
    let (report, next) = repair(&mut w, true, Some(0.)).unwrap();
    assert_eq!(report.result, Attempt::Failed { labour: 112.5 });
    assert!(matches!(next, NextStop::Exit(_)));
    assert_eq!(
        w.get::<Charger>(a.entity).unwrap().current_fault,
        Some(FaultType::GroundFault)
    );
    assert_eq!(
        w.resource::<RepairRequestRegistry>()
            .get(a.id)
            .unwrap()
            .attempt_count,
        1
    );
    w.resource_mut::<TechnicianState>().set_idle();
    // Even with automatic dispatch, a second visit waits for the player.
    recover(&mut w, true);
    dispatch(&mut w);
    assert!(travel(&mut w, 0.).is_none());
    let requests = w.resource::<RepairRequestRegistry>();
    assert_eq!(requests.awaiting_approval().count(), 1);
    // The player approves what the visit below is billed. The first visit's
    // travel is not part of it.
    let request = requests.get(a.id).unwrap();
    let quote = |request: &RepairRequest, travel| {
        request.return_visit_bill(&mut Ledger::default(), RepairPolicy::default(), travel)
    };
    assert_eq!(quote(request, 0.), Some(37.5));
    assert_eq!(quote(request, 1800.), Some(112.5));
    let covered = RepairRequest {
        field_quote: Some(FieldQuote {
            rate: (),
            warranty: WarrantyTier::Premium,
        }),
        ..request.clone()
    };
    assert_eq!(quote(&covered, 0.), Some(7.5));
    let event = requests.approve_retry(a.id).unwrap();
    w.run_system_once(move |mut service: FieldService<()>| {
        service.admit(&event, 6001., |_, _| panic!("the first quote still holds"));
    })
    .unwrap();
    dispatch(&mut w);
    assert_eq!(travel(&mut w, 0.).unwrap().entity, a.entity);
    assert!(w.resource_mut::<TechnicianState>().begin_repairing());
    let (report, _) = repair(&mut w, true, Some(0.9)).unwrap();
    assert_eq!(report.result, Attempt::Repaired { cost: 37.5 });
    assert!(w.get::<Charger>(a.entity).unwrap().current_fault.is_none());
    assert_eq!(w.get::<Charger>(a.entity).unwrap().total_repair_opex, 350.);
    let ledger = w.resource::<Ledger>();
    assert_eq!(ledger.trips, 1);
    assert_eq!(
        ledger.entries,
        vec![
            (Expense::Parts, 200., 0.),
            (Expense::Labour, 112.5, 0.),
            (Expense::Labour, 37.5, 0.)
        ]
    );
}

/// The station reconciles requests with equipment on every tick, also while
/// the technician walks out. A detected fault must not hide the failure.
#[test]
fn a_failed_repair_of_a_detected_fault_still_needs_a_retry() {
    let mut w = station();
    let a = order(&mut w, "bay", HERE, FaultType::GroundFault);
    {
        let mut c = w.get_mut::<Charger>(a.entity).unwrap();
        c.fault_is_detected = true;
        c.fault_discovered = true;
        c.fault_detected_at = Some(2.);
    }
    let reconcile = |w: &mut World| {
        w.run_system_once(
            |mut requests: ResMut<RepairRequestRegistry>,
             mut units: Query<(Entity, &mut Charger, &BelongsToSite)>| {
                for (id, c, owner) in &mut units {
                    requests.reconcile(id, c, owner.site_id, 6000.);
                }
            },
        )
        .unwrap();
    };
    let status = |w: &World| {
        let requests = w.resource::<RepairRequestRegistry>();
        requests.get(a.id).unwrap().status
    };
    dispatch(&mut w);
    travel(&mut w, 1800.).unwrap();
    assert!(w.resource_mut::<TechnicianState>().begin_repairing());
    let (report, _) = repair(&mut w, true, Some(0.)).unwrap();
    assert!(matches!(report.result, Attempt::Failed { .. }));
    for _ in 0..3 {
        reconcile(&mut w);
        assert_eq!(status(&w), RepairRequestStatus::NeedsRetry);
    }

    // The host can send the same job again, and the second attempt closes it.
    w.resource_mut::<TechnicianState>().set_idle();
    let event = w
        .resource::<RepairRequestRegistry>()
        .get(a.id)
        .unwrap()
        .dispatch();
    w.run_system_once(move |mut service: FieldService<()>| {
        service.admit(&event, 6001., |_, _| FieldQuote {
            rate: (),
            warranty: WarrantyTier::None,
        });
    })
    .unwrap();
    dispatch(&mut w);
    travel(&mut w, 0.).unwrap();
    assert!(w.resource_mut::<TechnicianState>().begin_repairing());
    let (report, _) = repair(&mut w, true, Some(0.9)).unwrap();
    assert!(matches!(report.result, Attempt::Repaired { .. }));
    reconcile(&mut w);
    assert_eq!(status(&w), RepairRequestStatus::Resolved);
    let entries = &w.resource::<Ledger>().entries;
    let count = |kind| entries.iter().filter(|e| e.0 == kind).count();
    assert_eq!((count(Expense::Parts), count(Expense::Labour)), (1, 2));
}

#[test]
fn a_dispatch_saved_before_coverage_was_quoted_still_opens() {
    let mut w = station();
    let job = order(&mut w, "CHG-1", HERE, FaultType::CableDamage);
    dispatch(&mut w);
    let registry = w.resource::<RepairRequestRegistry>();
    let mut saved = serde_json::to_value(registry.get(job.id).unwrap()).unwrap();
    let fields = saved.as_object_mut().unwrap();
    assert!(fields.remove("field_quote").is_some());
    fields.insert("field_rate".into(), serde_json::Value::Null);
    let request: RepairRequest = serde_json::from_value(saved).unwrap();
    assert_eq!(request.id, job.id);
    assert!(request.field_quote.is_none());
}

#[test]
fn replacement_occurrence_cannot_inherit_the_old_approval() {
    let mut w = station();
    let a = order(&mut w, "bay", HERE, FaultType::GroundFault);
    dispatch(&mut w);
    let mut c = w.get_mut::<Charger>(a.entity).unwrap();
    c.inject_fault(FaultType::GroundFault, 3.);
    let c = c.clone();
    let mut registry = w.resource_mut::<RepairRequestRegistry>();
    let new = registry
        .observe_fault(a.entity, HERE, &c, 3., RepairRequestSource::Reconciliation)
        .unwrap();
    assert_ne!(a.id, new);
    assert!(travel(&mut w, 3600.).is_none());
    assert!(w.resource::<TechnicianState>().is_available());
    let requests = w.resource::<RepairRequestRegistry>();
    assert_eq!(
        requests.get(a.id).unwrap().status,
        RepairRequestStatus::Cancelled
    );
    assert_eq!(
        requests.get(new).unwrap().status,
        RepairRequestStatus::OpenUndiscovered
    );
    assert!(!requests.dispatch_costs_recorded(new));
}

#[test]
fn trapped_driver_has_priority_and_requires_the_matching_handoff() {
    let mut w = station();
    let ordinary = order(&mut w, "local", HERE, FaultType::GroundFault);
    let a = order(&mut w, "rescue", SiteId(2), FaultType::StuckConnector);
    w.init_resource::<TechnicianApproach>();
    dispatch(&mut w);
    assert_eq!(travel(&mut w, 1800.).unwrap().entity, a.entity);
    w.resource_mut::<TechnicianState>().begin_repairing();
    let customer = w
        .spawn(ConnectorOperation {
            charger: a.entity,
            phase: PlugPhase::Seated,
        })
        .id();
    assert!(repair(&mut w, true, None).is_none());
    w.get_mut::<ConnectorOperation>(customer).unwrap().phase = PlugPhase::Stuck;
    w.insert_resource(ServiceContact {
        viewed: Some(a.site),
        technician: Some((a.entity, Entity::PLACEHOLDER)),
        ..default()
    });
    assert!(repair(&mut w, true, None).is_none());
    w.resource_mut::<ServiceContact>().technician = Some((a.entity, customer));
    w.resource_mut::<TechnicianApproach>().0 = Some(a.entity);
    assert!(repair(&mut w, true, None).is_none());
    w.resource_mut::<TechnicianApproach>().0 = None;
    let (report, next) = repair(&mut w, true, None).unwrap();
    assert_eq!(report.assignment, a);
    assert!(matches!(report.result, Attempt::Repaired { .. }));
    assert_eq!(next, NextStop::Offscreen);
    assert_eq!(
        w.resource::<TechnicianState>().dispatch_queue[0].request_id,
        ordinary.id
    );
    assert!(!w.get::<Charger>(a.entity).unwrap().connectors.jammed);
}

fn filter_estimate(c: &Charger) -> ServiceCall {
    ServiceCall::quote(
        c,
        Estimate {
            task: ServiceTask::Filter,
            head: 0,
            add_guide: false,
            guide_price: 0.,
            cable_parts: 0.,
            warranty: WarrantyTier::Premium,
            rate: (),
            travel: 0.,
        },
        |s| s,
    )
}

#[test]
fn occupied_bay_holds_the_booking_across_closing_until_the_customer_leaves() {
    let mut w = station();
    let mut c: Charger = Charger {
        grid_position: Some((3, 2)),
        ..default()
    };
    c.rack.filter.embedded = 0.9;
    let estimate = filter_estimate(&c);
    let entity = w.spawn((c, BelongsToSite::new(HERE))).id();
    let id = w
        .run_system_once(
            move |mut requests: ResMut<RepairRequestRegistry>,
                  mut tech: ResMut<TechnicianState>,
                  mut units: Query<&mut Charger>| {
                requests
                    .book(
                        &mut tech,
                        &mut units.get_mut(entity).unwrap(),
                        Booking {
                            entity,
                            site: HERE,
                            request: None,
                            estimate,
                            occupied: true,
                        },
                        1.,
                    )
                    .unwrap()
            },
        )
        .unwrap();
    w.resource_mut::<RepairRequestRegistry>()
        .reset_for_new_day();
    w.resource_mut::<TechnicianState>().reset_for_new_day();
    recover(&mut w, false);
    dispatch(&mut w);
    assert!(w.resource::<TechnicianState>().is_available());
    let requests = w.resource::<RepairRequestRegistry>();
    assert_eq!(
        requests.get(id).unwrap().status,
        RepairRequestStatus::WaitingForBay
    );
    assert_eq!(requests.committed_cost(), estimate.total());
    assert!(w.resource::<Ledger>().entries.is_empty());

    recover(&mut w, true);
    dispatch(&mut w);
    assert_eq!(travel(&mut w, 1800.).unwrap().entity, entity);
    assert!(w.resource_mut::<TechnicianState>().begin_repairing());
    let (report, _) = repair(&mut w, true, None).unwrap();
    assert_eq!(report.assignment.id, id);
    assert_eq!(
        report.result,
        Attempt::Serviced {
            cost: estimate.total()
        }
    );
    assert_eq!(w.resource::<RepairRequestRegistry>().committed_cost(), 0.);
    let c = w.get::<Charger>(entity).unwrap();
    assert_eq!(c.rack.filter.revision, 1);
    assert_eq!(c.connectors.callout, None);
}

#[test]
fn paid_filter_visit_is_capped_and_replaying_the_receipt_is_free() {
    let mut c: Charger = default();
    c.rack.filter.embedded = 0.9;
    let mut quote = filter_estimate(&c);
    let mut ledger = Ledger::default();
    let paid = quote.finish(&mut c, &mut ledger, 1000., false);
    assert_eq!(paid, quote.total());
    assert_eq!(quote.labour(), 15.);
    let count = ledger.entries.len();
    assert_eq!(quote.finish(&mut c, &mut ledger, 1000., false), paid);
    assert_eq!(ledger.entries.len(), count);
    assert_eq!(c.rack.filter.revision, 1);
    assert_eq!(c.total_repair_opex, paid);
}

#[test]
fn reconciliation_only_marks_chargers_changed_when_clearing_a_stale_callout() {
    let mut w = station();
    let good = w.spawn(Charger::<()>::default()).id();
    let mut stale = Charger::<()>::default();
    stale.connectors.callout = Some(RepairRequestId(42));
    let stale = w.spawn(stale).id();
    w.clear_trackers();
    w.run_system_once(
        |mut registry: ResMut<RepairRequestRegistry>, mut units: Query<(Entity, &mut Charger)>| {
            for (id, c) in &mut units {
                registry.reconcile(id, c, HERE, 1.);
            }
        },
    )
    .unwrap();
    assert!(!w.entity(good).get_ref::<Charger>().unwrap().is_changed());
    let c = w.entity(stale).get_ref::<Charger>().unwrap();
    assert!(c.is_changed());
    assert_eq!(c.connectors.callout, None);
}

#[cfg(feature = "northstar")]
#[test]
fn worker_must_be_working_at_the_assigned_site_and_bay() {
    use bevy_northstar::prelude::AgentPos;
    let mut w = station();
    let a = order(&mut w, "bay", HERE, FaultType::GroundFault);
    let worker = w
        .spawn((
            Technician {
                target_charger: a.entity,
                phase: TechnicianPhase::Working,
                work_timer: 0.,
                target_bay: Some((3, 2)),
            },
            TechnicianMovement::default(),
            BelongsToSite::new(HERE),
            AgentPos(UVec3::new(2, 2, 0)),
        ))
        .id();
    let ready = |w: &mut World, job| {
        w.run_system_once(move |crew: Crew| crew.ready(job))
            .unwrap()
    };
    assert!(!ready(&mut w, a));
    w.get_mut::<TechnicianMovement>(worker).unwrap().phase = TechnicianPhase::Working;
    assert!(!ready(&mut w, a));
    w.get_mut::<AgentPos>(worker).unwrap().0.x = 3;
    assert!(!ready(
        &mut w,
        Assignment {
            site: SiteId(2),
            ..a
        }
    ));
    assert!(!ready(
        &mut w,
        Assignment {
            entity: worker,
            ..a
        }
    ));
    assert!(ready(&mut w, a));
}
