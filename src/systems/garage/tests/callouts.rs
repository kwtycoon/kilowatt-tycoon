use super::*;
use crate::resources::{
    CharacterKind, PlayerProfile, RepairRequest, RepairResolution, TechnicianRate,
};
use crate::systems::technician::reconcile_repair_requests_system;
use bevy::ecs::system::RunSystemOnce;

impl Job {
    fn offer(&mut self) -> ServiceCall {
        let profile = self
            .world
            .get_resource::<PlayerProfile>()
            .cloned()
            .unwrap_or_default();
        let mut state = SystemState::<Desk>::new(&mut self.world);
        state
            .get_mut(&mut self.world)
            .unwrap()
            .estimate(&self.order, &profile)
            .unwrap()
    }

    fn hire(&mut self, offer: ServiceCall) -> Result<RepairRequestId, &'static str> {
        let profile = self
            .world
            .get_resource::<PlayerProfile>()
            .cloned()
            .unwrap_or_default();
        let mut state = SystemState::<Desk>::new(&mut self.world);
        state
            .get_mut(&mut self.world)
            .unwrap()
            .hire(&mut self.order, &profile, offer)
    }

    fn reconcile(&mut self) {
        self.world
            .run_system_once(reconcile_repair_requests_system)
            .unwrap();
    }

    fn request(&self, request: RepairRequestId) -> &RepairRequest {
        self.world
            .resource::<RepairRequestRegistry>()
            .get(request)
            .unwrap()
    }

    fn preventive(task: ServiceTask, prepare: impl FnOnce(&mut Charger)) -> Self {
        let mut job = Self::new(false, WarrantyTier::None);
        job.play(&[Cancel]);
        prepare(&mut job.world.get_mut::<Charger>(job.other).unwrap());
        let mut state = SystemState::<Desk>::new(&mut job.world);
        job.order = state
            .get_mut(&mut job.world)
            .unwrap()
            .start(job.other, 1, false)
            .unwrap();
        job.order.work.arrive(Bay);
        job.order.work.power.task = task;
        job
    }

    fn settle(&mut self, req: RepairRequestId, labour: f32) {
        let mut call = self.request(req).service.unwrap();
        let mut state = SystemState::<Desk>::new(&mut self.world);
        let mut desk = state.get_mut(&mut self.world).unwrap();
        let mut c = desk.units.get_mut(self.order.unit).unwrap().1;
        call.finish(&mut c, &mut *desk.game, labour, false);
    }
}

#[test]
fn booking_rejects_stale_quotes_stale_faults_insufficient_funds_and_double_clicks() {
    let mut job = Job::new(false, WarrantyTier::None);
    let request = job.order.work.quote.request.unwrap();
    let first = job.offer();
    job.order.work.stock[0] = true;
    assert!(job.hire(first).is_err());
    let new = job.offer();
    assert_eq!(new.total(), first.total() + GUIDE_PRICE);
    job.world
        .resource_mut::<GameState>()
        .reset_with_cash(new.total() - 1.);
    assert!(job.hire(new).is_err());
    job.world
        .resource_mut::<GameState>()
        .reset_with_cash(new.total());
    job.world
        .get_mut::<Charger>(job.order.unit)
        .unwrap()
        .fault_occurred_at = Some(9.);
    assert!(job.hire(new).is_err());
    job.world
        .get_mut::<Charger>(job.order.unit)
        .unwrap()
        .fault_occurred_at = Some(0.);
    assert_eq!(job.game().daily_history.current_day.dispatches, 0);
    assert!(job.unit().connectors.service && job.request(request).service.is_none());
    assert_eq!(job.hire(new), Ok(request));
    assert!(job.hire(new).is_err());
    job.reconcile();
    assert_eq!(job.game().cash, new.total());
    assert_eq!(job.game().daily_history.current_day.dispatches, 1);
    assert_eq!(job.request(request).service, Some(new));
    assert!(!job.unit().can_book() && !job.unit().connectors.service);
    let mut state = SystemState::<Desk>::new(&mut job.world);
    let mut desk = state.get_mut(&mut job.world).unwrap();
    assert!(desk.start(job.order.unit, 0, false).is_err());
    let mut other = desk
        .start(job.other, 0, false)
        .expect("hero is free for a different job");
    other.work.arrive(Bay);
    let profile = PlayerProfile::default();
    let followup = desk.estimate(&other, &profile).unwrap();
    assert_eq!(followup.travel, 0.);
    assert!(
        !desk.can_cover(followup),
        "the first job has committed the available cash"
    );
    assert!(desk.hire(&mut other, &profile, followup).is_err());
    assert!(desk.units.get(job.other).unwrap().1.connectors.service);
    assert!(desk.tech.manual.is_none());
    assert_eq!(desk.tech.dispatch_queue.len(), 1);
}

#[test]
fn premium_coverage_includes_the_stolen_lead_and_never_credits_labour_twice() {
    let mut job = Job::new(false, WarrantyTier::Premium);
    let before = job.game().cash;
    let spare = job.unit().connectors.heads[1];
    job.order.work.stock[0] = true;
    let quote = job.offer();
    assert_eq!(quote.parts, GUIDE_PRICE);
    assert_eq!(quote.labour(), 25.);
    let req = job.hire(quote).unwrap();
    job.world
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .service_strategy
        .warranty_tier = WarrantyTier::None;
    job.reconcile();
    assert_eq!(job.request(req).status, RepairRequestStatus::Queued);
    job.settle(req, 500.);
    let gross = job.order.work.quote.hardware;
    let game = job.game();
    let ledger = &game.ledger;
    let daily = ledger.daily_totals(ledger.current_date);
    assert_eq!(daily.repair_parts, GUIDE_PRICE);
    assert_eq!(daily.cable_theft_cost, gross + 125.);
    assert_eq!(daily.warranty_recovery, gross + 100.);
    assert_eq!(job.unit().total_repair_opex, 110.);
    assert_eq!(game.cash, before - 110.);
    assert_eq!(job.unit().connectors.heads[1], spare);
    assert_eq!(job.unit().connectors.reinforced_guide, [true, false]);
    ledger.verify_cash(game.cash).unwrap();
}

#[test]
fn an_elective_visit_survives_reconciliation_but_cannot_follow_replacement_hardware() {
    let mut job = Job::preventive(ServiceTask::Filter, |c| {
        c.rack.filter.zones = [0.8; 3];
    });
    let before = job.game().cash;
    let quote = job.offer();
    let id = job.hire(quote).unwrap();
    job.reconcile();
    assert_eq!(job.unit().connectors.callout, Some(id));
    assert_eq!(job.request(id).fault_type, None);
    assert_eq!(job.request(id).status, RepairRequestStatus::Queued);
    job.world
        .get_mut::<Charger>(job.other)
        .unwrap()
        .rack
        .filter
        .revision += 1;
    job.reconcile();
    assert_eq!(
        job.request(id).resolution,
        Some(RepairResolution::Cancelled)
    );
    assert!(job.unit().can_book() && job.unit().rack.filter_due());
    assert_eq!(job.game().cash, before);
}

#[test]
fn superseding_a_paid_booking_does_not_transfer_parts_authorization() {
    let mut job = Job::new(false, WarrantyTier::None);
    let offer = job.offer();
    let req = job.hire(offer).unwrap();
    let mut c = job.world.get_mut::<Charger>(job.order.unit).unwrap();
    c.fault_occurred_at = Some(35.);
    c.current_fault = Some(FaultType::CableDamage);
    job.reconcile();
    assert_eq!(
        job.request(req).resolution,
        Some(RepairResolution::Cancelled)
    );
    assert!(job.unit().connectors.callout.is_none());
    let fresh = job
        .world
        .resource::<RepairRequestRegistry>()
        .active_for_charger(job.order.unit)
        .unwrap();
    assert_ne!(fresh.id, req);
    assert!(fresh.service.is_none() && !fresh.dispatch_costs_recorded);
    assert_eq!(fresh.fault_type, Some(FaultType::CableDamage));
}

#[test]
fn filter_minimum_covers_only_the_visit_and_a_shared_trip_reduces_the_bill() {
    // A first trip is 30 min, but dispatching from a nearer site (or the
    // same site) must pass the travel saving on to the player.
    for (metered, charged) in [(25., 75.), (50., 100.), (100., 150.), (200., 150.)] {
        let mut job = Job::preventive(ServiceTask::Filter, |c| c.rack.filter.zones = [0.86; 3]);
        let quote = job.offer();
        assert_eq!(quote.work_seconds, 600.);
        assert_eq!(quote.parts, 0.);
        assert_eq!(quote.travel_cost(), 75.);
        assert_eq!(quote.total(), 150.);
        let before = job.game().cash;
        let id = job.hire(quote).unwrap();
        assert_eq!(job.game().cash, before);
        job.settle(id, metered);
        assert_eq!(job.unit().total_repair_opex, charged);
        let game = job.game();
        assert_eq!(game.cash, before - charged);
        let daily = game.ledger.daily_totals(game.ledger.current_date);
        assert_eq!(daily.repair_labor, charged);
        assert_eq!(daily.repair_parts, 0.);
        game.ledger.verify_cash(game.cash).unwrap();
    }
}

#[test]
fn faster_filter_work_preserves_the_minimum_with_rate_and_coverage_applied_once() {
    let mut job = Job::preventive(ServiceTask::Filter, |c| c.rack.filter.zones = [0.86; 3]);
    job.world.resource_mut::<TechnicianState>().current_site_id = Some(SITE);
    job.world.insert_resource(PlayerProfile {
        character: Some(CharacterKind::Ant),
        ..default()
    });
    job.world
        .resource_mut::<HeroAssignment>()
        .assign(SITE, job.order.unit);
    job.order.work.quote.warranty = WarrantyTier::Premium;
    let quote = job.offer();
    assert_eq!(quote.work_seconds, 420.);
    assert_eq!(quote.travel_cost(), 0.);
    assert_eq!(quote.rate.hourly(), 225.);
    assert_eq!(quote.total(), 22.5);
    let id = job.hire(quote).unwrap();
    job.settle(id, 17.5);
    assert_eq!(job.unit().total_repair_opex, quote.total());
    let game = job.game();
    let daily = game.ledger.daily_totals(game.ledger.current_date);
    assert_eq!(daily.repair_labor, 112.5);
    assert_eq!(daily.warranty_recovery, 90.);
    game.ledger.verify_cash(game.cash).unwrap();
}

#[test]
fn signed_filter_visits_keep_the_price_from_the_save() {
    let mut job = Job::preventive(ServiceTask::Filter, |c| c.rack.filter.zones = [0.86; 3]);
    job.world.resource_mut::<TechnicianState>().current_site_id = Some(SITE);
    let quote = job.offer();
    assert_eq!(quote.total(), 75.);
    job.world.resource_mut::<GameState>().reset_with_cash(74.);
    assert!(job.hire(quote).is_err());
    job.world.resource_mut::<GameState>().reset_with_cash(75.);
    let id = job.hire(quote).unwrap();
    let mut save = serde_json::to_value(job.request(id).service).unwrap();
    let new: ServiceCall = serde_json::from_value(save.clone()).unwrap();
    assert_eq!(new.total(), 75.);
    save.as_object_mut().unwrap().remove("minimum_work_minutes");
    let old: ServiceCall = serde_json::from_value(save).unwrap();
    assert_eq!(old.total(), 25.);
    job.world
        .resource_mut::<RepairRequestRegistry>()
        .get_mut(id)
        .unwrap()
        .service = Some(old);
    job.settle(id, 25.);
    assert_eq!(job.unit().total_repair_opex, 25.);
    assert_eq!(job.game().cash, 50.);
}

#[test]
fn rack_filter_and_twin_leads_have_distinct_hardware_and_parts_bills() {
    for task in [ServiceTask::Power, ServiceTask::Filter, ServiceTask::Cable] {
        let mut job = Job::preventive(task, |c| {
            c.rack.filter.zones = [0.86; 3];
            c.rack.filter.embedded = 0.7;
            c.rack.modules[0].wear = 0.81;
            c.rack.modules[1].isolated = true;
            c.connectors.heads[1].flex = 0.5;
        });
        let quote = job.offer();
        let price = match task {
            ServiceTask::Power => job.unit().rack_spec().module_price(),
            ServiceTask::Filter => job.unit().rack_spec().filter_price(),
            ServiceTask::Cable => job.unit().connector_price() as f32,
        };
        assert_eq!(quote.parts, price);
        let before = job.game().cash;
        let id = job.hire(quote).unwrap();
        job.reconcile();
        job.settle(id, 10.);
        let c = job.unit();
        let labour = if task == ServiceTask::Filter {
            75.
        } else {
            10.
        };
        assert_eq!(c.total_repair_opex, price + labour);
        assert_eq!(job.game().cash, before - price - labour);
        assert_eq!(
            c.rack.filter.revision,
            u32::from(task == ServiceTask::Filter)
        );
        assert_eq!(c.rack.filter_due(), task != ServiceTask::Filter);
        assert_eq!(
            c.rack.modules[0].revision,
            u32::from(task == ServiceTask::Power)
        );
        assert_eq!(c.rack.modules[1].isolated, task != ServiceTask::Power);
        assert_eq!(
            c.connectors.revision,
            [0, u32::from(task == ServiceTask::Cable)]
        );
        assert_eq!(c.connectors.heads[1].flex == 0., task == ServiceTask::Cable);
    }
}

#[test]
fn cleared_and_repeated_detections_cannot_turn_a_booking_into_another_repair() {
    use crate::resources::RepairRequestSource;
    let mut job = Job::new(false, WarrantyTier::None);
    let offer = job.offer();
    let id = job.hire(offer).unwrap();
    let mut registry = job.world.resource_mut::<RepairRequestRegistry>();
    let mut detected = |fault, time| {
        registry.create_or_update_for_fault(
            job.order.unit,
            "chg_04".into(),
            SITE,
            fault,
            time,
            RepairRequestSource::OemDetection,
        )
    };
    assert_eq!(detected(FaultType::CableTheft, 0.), id);
    let newer = detected(FaultType::CableDamage, 20.);
    assert_ne!(newer, id);
    assert_eq!(
        registry.get(id).unwrap().resolution,
        Some(RepairResolution::Cancelled)
    );
    let new = registry.get(newer).unwrap();
    assert!(new.service.is_none() && !new.dispatch_costs_recorded);
    assert_eq!(
        registry.active_request_id_for_charger(job.order.unit),
        Some(newer)
    );
}

#[test]
fn old_fault_requests_round_trip_without_service_fields() {
    let job = Job::new(false, WarrantyTier::None);
    let original = job.request(job.order.work.quote.request.unwrap());
    let json = serde_json::to_value(original).unwrap();
    assert_eq!(json["fault_type"], "cable_theft");
    assert!(json.get("service").is_none());
    let restored: RepairRequest = serde_json::from_value(json).unwrap();
    assert_eq!(restored.fault_type, Some(FaultType::CableTheft));
    assert!(restored.service.is_none());
}

#[test]
fn watch_rate_is_local_and_locked_at_booking_for_each_hero() {
    for kind in CharacterKind::all() {
        let mut job = Job::new(false, WarrantyTier::None);
        let id = job.order.unit;
        job.world.insert_resource(PlayerProfile {
            character: Some(kind),
            ..default()
        });
        let regular = job.offer();
        job.world
            .resource_mut::<HeroAssignment>()
            .assign(SITE, job.other);
        assert_eq!(job.offer(), regular);
        job.world.resource_mut::<HeroAssignment>().assign(SITE, id);
        let watching = job.offer();
        assert_eq!(watching.parts, regular.parts);
        assert_eq!(watching.rate, TechnicianRate::Watching(kind));
        assert_eq!(
            watching.rate.reason().unwrap(),
            format!("{} is watching", kind.call_sign())
        );
        assert_eq!(watching.labour(), regular.labour() * 1.5);
        assert_eq!(watching.rate.hourly(), 225.);
        // A click on the old price is not consent to the new one.
        assert!(job.hire(regular).is_err());
        assert_eq!(job.game().daily_history.current_day.dispatches, 0);
        let before = job.game().cash;
        let request = job.hire(watching).unwrap();
        job.world.resource_mut::<HeroAssignment>().clear();
        job.reconcile();
        job.settle(request, 125.);
        assert_eq!(job.unit().total_repair_opex, watching.total());
        assert_eq!(job.game().cash, before - watching.total());
        assert_eq!(job.unit().last_hero_service, None);
        job.game().ledger.verify_cash(job.game().cash).unwrap();
    }
}

#[test]
fn only_hands_on_work_marks_the_charger_and_replaces_the_watch_rate() {
    for kind in CharacterKind::all() {
        let mut job = Job::new(false, WarrantyTier::None);
        let id = job.order.unit;
        job.world.insert_resource(PlayerProfile {
            character: Some(kind),
            ..default()
        });
        job.play(SECURE);
        job.play(VERIFY);
        job.play(&[Door, Shield]);
        assert_eq!(job.unit().last_hero_service, None);
        assert!(job.try_action(Remove, no_risk).is_err());
        assert_eq!(job.unit().last_hero_service, None);
        job.play(&[Retainer, Guide, Remove, Fit]);
        job.play(CLOSE);
        job.play(RESTORE);
        job.play(&[LoadTest, Barriers, HandBack]);
        assert_eq!(job.unit().last_hero_service, Some(kind));
        assert_eq!(
            job.world
                .get::<Charger>(job.other)
                .unwrap()
                .last_hero_service,
            None
        );
        job.world.resource_mut::<HeroAssignment>().assign(SITE, id);
        let mut state = SystemState::<Desk>::new(&mut job.world);
        job.order = state
            .get_mut(&mut job.world)
            .unwrap()
            .start(id, 0, false)
            .unwrap();
        job.order.work.arrive(Bay);
        let offer = job.offer();
        assert_eq!(offer.rate, TechnicianRate::PriorWork(kind));
        assert_eq!(
            offer.rate.reason().unwrap(),
            format!("{} worked here", kind.call_sign())
        );
        let labour = if kind == CharacterKind::Ant {
            220.
        } else {
            250.
        };
        assert_eq!(offer.labour(), labour);
        assert_eq!(offer.rate.hourly(), 300.);
        let before = job.game().cash;
        let req = job.hire(offer).unwrap();
        job.settle(req, 125.);
        assert_eq!(job.game().cash, before - offer.parts - labour);
        job.game().ledger.verify_cash(job.game().cash).unwrap();
    }
}

#[test]
fn prior_service_keeps_the_original_name_even_when_another_hero_watches_under_warranty() {
    let mut job = Job::new(false, WarrantyTier::Premium);
    let id = job.order.unit;
    job.world.insert_resource(PlayerProfile {
        character: Some(CharacterKind::Ant),
        ..default()
    });
    job.world.resource_mut::<HeroAssignment>().assign(SITE, id);
    assert_eq!(
        job.offer().rate,
        TechnicianRate::Watching(CharacterKind::Ant)
    );
    job.world.get_mut::<Charger>(id).unwrap().last_hero_service = Some(CharacterKind::Mallard);
    job.order.work.stock[0] = true;
    let offer = job.offer();
    assert_eq!(
        offer.rate,
        TechnicianRate::PriorWork(CharacterKind::Mallard)
    );
    assert_eq!(offer.parts, GUIDE_PRICE);
    // Ant shortens the work to 14 minutes. With 30 minutes of travel,
    // the doubled rate yields $220 gross, $44 after premium coverage.
    assert_eq!(offer.labour(), 44.);
    let req = job.hire(offer).unwrap();
    job.settle(req, 500.);
    let ledger = &job.game().ledger;
    let daily = ledger.daily_totals(ledger.current_date);
    assert_eq!(daily.repair_parts, GUIDE_PRICE);
    assert_eq!(daily.cable_theft_cost, job.order.work.quote.hardware + 220.);
    assert_eq!(
        daily.warranty_recovery,
        job.order.work.quote.hardware + 176.
    );
    assert_eq!(job.unit().total_repair_opex, GUIDE_PRICE + 44.);
    ledger.verify_cash(job.game().cash).unwrap();
}

#[test]
fn a_free_filter_fix_by_any_hero_changes_the_next_rate() {
    for operator in CharacterKind::all() {
        let mut job = Job::new(false, WarrantyTier::None);
        job.world.insert_resource(PlayerProfile {
            character: Some(operator),
            ..default()
        });
        job.world
            .get_mut::<Charger>(job.order.unit)
            .unwrap()
            .rack
            .filter
            .zones = [0.91; 3];
        job.play(SECURE);
        job.play(VERIFY);
        job.play(&[Door, Filter]);
        assert_eq!(job.unit().last_hero_service, None);
        let cash = job.game().cash;
        job.play(&[KnockFilter(0)]);
        assert_eq!(job.unit().last_hero_service, Some(operator));
        assert_eq!(cash, job.game().cash);
    }
}

#[test]
fn old_chargers_and_estimates_have_the_normal_technician_rate() {
    let mut job = Job::new(false, WarrantyTier::None);
    let mut value = serde_json::to_value(job.unit()).unwrap();
    value.as_object_mut().unwrap().remove("last_hero_service");
    assert_eq!(
        serde_json::from_value::<Charger>(value.clone())
            .unwrap()
            .last_hero_service,
        None
    );
    for flag in [true, false] {
        value["doc_worked_here"] = flag.into();
        assert_eq!(
            serde_json::from_value::<Charger>(value.clone())
                .unwrap()
                .last_hero_service,
            flag.then_some(CharacterKind::Raccoon)
        );
    }
    for (name, rate) in [
        (
            "DocWatching",
            TechnicianRate::Watching(CharacterKind::Raccoon),
        ),
        (
            "AfterDoc",
            TechnicianRate::PriorWork(CharacterKind::Raccoon),
        ),
    ] {
        assert_eq!(
            serde_json::from_value::<TechnicianRate>(name.into()).unwrap(),
            rate
        );
    }
    assert_eq!(
        serde_json::from_value::<crate::resources::HeroActivity>("Assisting".into()).unwrap(),
        crate::resources::HeroActivity::Guarding
    );
    let call = job.offer();
    let mut old_call = serde_json::to_value(call).unwrap();
    old_call.as_object_mut().unwrap().remove("rate");
    let restored: ServiceCall = serde_json::from_value(old_call).unwrap();
    assert_eq!(restored.rate, TechnicianRate::Standard);
    assert_eq!(restored.total(), call.total());
}
