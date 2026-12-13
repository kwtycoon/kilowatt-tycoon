use crate::{
    Company,
    server::{Command, CommandStatus, Config, EVENT_HISTORY, Layout, NetworkId, Operation},
};

use super::*;
use serde_json::{Value, json};

fn command() -> Value {
    json!({
        "network_id":"private", "site":23, "installation":0,
        "action":{"kind":"strategy","control":"EnergyPrice","decrease":false}
    })
}

#[test]
fn browser_and_host_share_a_round_trip() {
    let message = json!({"revision":3,"requests":[
        {"id":7,"intent":{"command":command()}},
        {"id":10,"intent":{"control":"release"}}
    ]});
    let batch: Batch = serde_json::from_str(&message.to_string()).unwrap();
    assert_eq!(serde_json::to_value(batch).unwrap(), message);
    let grant =
        json!({"revision":4,"owner":null,"yours":false,"requested_by":null,"waiting":false});
    let control: Control = serde_json::from_value(grant.clone()).unwrap();
    assert_eq!(serde_json::to_value(control).unwrap(), grant);
}

#[test]
fn fractional_limits_survive_the_json_boundary() {
    let mut player = command();
    player["action"] = json!({"kind":"operate","input":{
        "kind":"limit","outlet":0,"kw":17.25,"until":null
    }});
    let message = json!({"revision":2,"requests":[{"id":1,"intent":{"command":player}}]});
    let batch: Batch = serde_json::from_str(&message.to_string()).unwrap();
    assert_eq!(
        serde_json::to_value(batch).unwrap()["requests"][0]["intent"]["command"]["action"]["input"]
            ["kw"],
        17.25
    );
}

#[test]
fn reject_bad_batches_before_a_valid_prefix_can_run() {
    let first = json!({"id":1,"intent":{"command":command()}});
    for bad in [
        json!({"id":0,"intent":{"control":"request"}}),
        first.clone(),
        json!({"id":2,"intent":{"command":command(),"control":"handoff"}}),
        json!({"id":2,"intent":{"command":command()},"role":"owner"}),
        json!({"id":2,"intent":{"control":"grant"}}),
        json!({"id":2,"intent":{"command":{"network_id":"private","site":23,
            "operation":{"kind":"stop"}}}}),
    ] {
        let request = json!({"revision":1,"requests":[first,bad]});
        assert!(serde_json::from_value::<Batch>(request).is_err());
    }
    let mut many: Vec<_> = (1..=MAX_REQUESTS + 1)
        .map(|id| json!({"id":id,"intent":{"control":"request"}}))
        .collect();
    assert!(serde_json::from_value::<Batch>(json!({"revision":1,"requests":many})).is_err());
    many.pop();
    assert!(serde_json::from_value::<Batch>(json!({"revision":1,"requests":many})).is_ok());
}

fn host(id: &str) -> Company {
    let site = Config {
        arrivals_until: 0,
        random_faults: false,
        ..Config::accelerated(23, Layout::Express)
    };
    let mut host = Company::with_id(NetworkId::new(id).unwrap(), vec![site]).unwrap();
    host.step();
    host
}

fn poll(revision: u32, requests: Value) -> PollRequest {
    serde_json::from_value(json!({"batch":{"revision":revision, "requests":requests}})).unwrap()
}

fn price(id: u32) -> Value {
    json!({"id":id, "intent":{"command":command()}})
}

#[test]
fn handoff_and_retries_share_one_record_with_the_company() {
    let mut company = host("private");
    let mut players = PlayerSessions::new(&company);
    players.join("a", 10).unwrap();
    players.join("b", 10).unwrap();
    let first = poll(1, json!([price(1)]));
    let applied = players.poll(&mut company, "a", 11, first.clone()).unwrap();
    let denied = players.poll(&mut company, "b", 11, first.clone()).unwrap();
    assert_eq!(applied.replies[0].outcome.status, CommandStatus::Applied);
    assert_eq!(denied.replies[0].outcome.status, CommandStatus::Rejected);
    let request = poll(1, json!([{"id":2,"intent":{"control":"request"}}]));
    let transfer = poll(
        2,
        json!([
            {"id":2,"intent":{"control":"handoff"}}, price(3)
        ]),
    );
    assert!(
        players
            .poll(&mut company, "b", 12, request)
            .unwrap()
            .control
            .waiting
    );
    let sent = players
        .poll(&mut company, "a", 12, transfer.clone())
        .unwrap();
    assert_eq!(sent.control.owner.as_deref(), Some("Player 2"));
    assert_eq!(sent.replies[0].request, 3);
    assert_eq!(sent.replies[0].outcome.status, CommandStatus::Rejected);
    let saved = players.checkpoint(&company).unwrap();
    let mut company = Company::restore(&company.checkpoint().unwrap()).unwrap();
    let mut players = PlayerSessions::restore(&company, &saved).unwrap();
    let duplicate = players.poll(&mut company, "a", 13, transfer).unwrap();
    assert_eq!(sent.replies, duplicate.replies);
    assert_eq!(sent.control, duplicate.control);
    let received = players.poll(&mut company, "a", 13, first).unwrap();
    assert_eq!(received.replies, applied.replies);
    assert!(!received.control.yours);
    let view = serde_json::from_str::<Value>(&received.snapshot.unwrap()).unwrap();
    assert_eq!(view["sites"][0]["price"].as_f64(), Some(0.5));
    assert_eq!(company.tick(), 1);
    let mut other = host("other");
    assert!(
        players
            .poll(&mut other, "a", 13, PollRequest::default())
            .is_err()
    );
    assert!(players.checkpoint(&other).is_err());
    assert!(PlayerSessions::restore(&other, &saved).is_err());
    company.step();
    assert!(PlayerSessions::restore(&company, &saved).is_err());
}

#[test]
fn lost_purchase_reply_survives_a_handoff_and_does_not_sell_the_replacement() {
    use crate::{Action, Snapshot, resources::BuildTool, systems::garage::Kit};

    let mut company = host("private");
    let mut players = PlayerSessions::new(&company);
    players.join("a", 10).unwrap();
    players.join("b", 10).unwrap();
    let tile = (2, 1);
    let kit = Kit::default();
    let edit = |id: u32, installation: u64, tool: BuildTool| {
        let mut cmd = command();
        cmd["installation"] = json!(installation);
        cmd["action"] = json!(Action::Build { tool, tile, kit });
        json!({"id":id, "intent":{"command":cmd}})
    };
    let sale = poll(1, json!([edit(1, 0, BuildTool::Sell)]));
    let denied = players.poll(&mut company, "b", 11, sale.clone()).unwrap();
    assert_eq!(denied.replies[0].outcome.status, CommandStatus::Rejected);
    let sold = players.poll(&mut company, "a", 11, sale).unwrap();
    assert_eq!(sold.replies[0].outcome.status, CommandStatus::Applied);

    let tool = BuildTool::ChargerDCFC50;
    let before = company.network().accounts.cash_cents;
    let order = poll(1, json!([edit(2, 1, tool)]));
    let lost = players.poll(&mut company, "a", 12, order.clone()).unwrap();
    assert_eq!(lost.replies[0].outcome.status, CommandStatus::Applied);
    let request = poll(1, json!([{"id":2,"intent":{"control":"request"}}]));
    let give = poll(2, json!([{"id":3,"intent":{"control":"handoff"}}]));
    players.poll(&mut company, "b", 13, request).unwrap();
    players.poll(&mut company, "a", 14, give).unwrap();

    let saved = players.checkpoint(&company).unwrap();
    let mut company = Company::restore(&company.checkpoint().unwrap()).unwrap();
    let mut players = PlayerSessions::restore(&company, &saved).unwrap();
    let retry = players.poll(&mut company, "a", 15, order).unwrap();
    assert!(!retry.control.yours);
    assert_eq!(retry.replies, lost.replies);
    // A new controller's click on the old installation is still stale,
    // even when there is once again a sellable cabinet on the same pad.
    let stale = poll(retry.control.revision, json!([edit(3, 0, BuildTool::Sell)]));
    let refused = players.poll(&mut company, "b", 16, stale).unwrap();
    assert!(refused.control.yours);
    assert_eq!(refused.replies[0].outcome.status, CommandStatus::Rejected);
    for response in [retry, refused] {
        let view: Snapshot = serde_json::from_str(&response.snapshot.unwrap()).unwrap();
        assert_eq!(view.cash_cents, before - i64::from(kit.price(tool)) * 100);
        assert_eq!(view.sites[0].installation, 2);
        assert!(
            view.sites[0]
                .outlets
                .iter()
                .any(|o| o.pad == tile && o.rating == 50.)
        );
    }
}

#[test]
fn a_malformed_native_batch_or_conflicting_retry_cannot_apply_a_valid_command() {
    let mut company = host("private");
    let mut players = PlayerSessions::new(&company);
    players.join("a", 0).unwrap();
    let first = poll(1, json!([price(1)]));
    let mut bad = first.clone();
    let entries = &mut bad.batch.as_mut().unwrap().requests;
    entries.push(entries[0].clone());
    assert!(players.poll(&mut company, "a", 0, bad).is_err());
    let applied = players.poll(&mut company, "a", 0, first).unwrap();
    let wrong = poll(
        1,
        json!([{"id":1, "intent":{"control":"release"}},price(2)]),
    );
    assert!(players.poll(&mut company, "a", 0, wrong).is_err());
    let wrong_grant = poll(2, json!([price(1), price(2)]));
    assert!(players.poll(&mut company, "a", 0, wrong_grant).is_err());
    let after = players
        .poll(&mut company, "a", 0, PollRequest::default())
        .unwrap();
    assert_eq!(after.control, applied.control);
    assert_eq!(after.snapshot, applied.snapshot);
    let view = serde_json::from_str::<Value>(&after.snapshot.unwrap()).unwrap();
    assert_eq!(view["sites"][0]["price"].as_f64(), Some(0.5));
}

#[test]
fn expiry_and_rejoin_do_not_restore_old_authority() {
    let mut company = host("private");
    let mut players = PlayerSessions::new(&company);
    assert!(players.is_new());
    assert!(players.join("", 0).is_err());
    players.join("a", 0).unwrap();
    assert!(players.join("a", 1).is_err());
    players.join("b", 1).unwrap();
    let ask = poll(1, json!([{"id":1,"intent":{"control":"request"}}]));
    players.poll(&mut company, "b", 10_000, ask).unwrap();
    let status = players
        .poll(&mut company, "a", 0, PollRequest::default())
        .unwrap();
    assert_eq!(status.control.requested_by.as_deref(), Some("Player 2"));
    players.expire(120_001);
    assert!(
        players
            .poll(&mut company, "a", 120_001, PollRequest::default())
            .is_err()
    );
    let status = players
        .poll(&mut company, "b", 120_001, PollRequest::default())
        .unwrap();
    assert_eq!(status.control.owner, None);
    assert!(!status.control.waiting);
    players.leave("b");
    assert!(!players.is_new());
    players.join("c", 120_005).unwrap();
    let stale = players
        .poll(&mut company, "c", 120_006, poll(1, json!([price(1)])))
        .unwrap();
    assert!(stale.control.yours);
    assert_eq!(stale.replies[0].outcome.status, CommandStatus::Rejected);
}

#[test]
fn a_real_journal_gap_requires_a_new_view_before_applying_commands() {
    let mut company = host("private");
    let mut players = PlayerSessions::new(&company);
    players.join("a", 0).unwrap();
    let tick = company.tick();
    let cursor = company.network().event_cursor();
    // A busy protocol peer can exhaust the journal between two polls,
    // even when both halves of the exchange still have the same tick.
    let charger = company.network().equipment().next().unwrap().id;
    for i in 0..=EVENT_HISTORY {
        let limit = Command::Operate {
            network_id: company.network().id().clone(),
            operation: Operation::Limit {
                charger,
                kw: Some((i % 2 + 1) as f32),
                until: None,
            },
        };
        assert_eq!(company.execute(&limit).status, CommandStatus::Applied);
    }
    assert!(company.network().oldest_cursor() > cursor);
    let mut request = poll(1, json!([price(1)]));
    request.tick = Some(tick);
    request.cursor = Some(cursor);
    let stale = players.poll(&mut company, "a", 1, request.clone()).unwrap();
    assert_eq!(stale.resync, Some(true));
    assert_eq!(
        stale.replies[0].outcome.reason.as_deref(),
        Some("Station view expired")
    );
    request.tick = Some(company.tick());
    request.cursor = Some(company.network().event_cursor());
    let retry = players.poll(&mut company, "a", 2, request.clone()).unwrap();
    assert_eq!(retry.replies, stale.replies);
    assert!(retry.snapshot.is_none());
    request.batch = poll(1, json!([price(2)])).batch;
    let fresh = players.poll(&mut company, "a", 3, request).unwrap();
    assert_eq!(fresh.replies[0].outcome.status, CommandStatus::Applied);
}
