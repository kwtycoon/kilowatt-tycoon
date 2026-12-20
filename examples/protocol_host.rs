//! A private Rust host for one supervised visit. The small CSMS and callback
//! below are local fixtures. Production hosts authenticate the WebSocket and
//! HTTP peer, check the command's scope and persist outcomes before replying.
use kwt_company::player::{Batch, Intent, PlayerSessions, PollRequest, Submission};
use kwt_company::server::{CommandStatus, Config, HZ, Input, Layout, NetworkId};
use kwt_company::{Action, Company, GameCommand};
use kwt_ocpi::{
    CommandKind, Cpo, Request, status,
    types::{CommandResponseType, CommandResultType},
};
use kwt_ocpp::{CommandSource, Frame, Station, Version, v201::Action as OcppAction};
use serde_json::json;

const OPERATOR_LIMIT_KW: f32 = 17.25;

// Replace this exchange with a WebSocket negotiated as ocpp2.0.1.
// The peer remembers its transaction while the station restarts.
fn exchange(
    company: &mut Company,
    station: &mut Station,
    transaction: &mut Option<String>,
) -> Result<(), String> {
    loop {
        station.sync(company.network())?;
        station.dispatch(|command| company.execute(command))?;
        let frames = station.take_outbound();
        if frames.is_empty() {
            return Ok(());
        }
        for frame in frames {
            let Frame::Call {
                id,
                action,
                payload,
            } = frame
            else {
                return Err("unexpected station response".into());
            };
            let payload = match action.parse::<OcppAction>()? {
                OcppAction::BootNotification => json!({
                    "status": "Accepted", "interval": 30, "currentTime": company.clock().utc
                }),
                OcppAction::Heartbeat => json!({"currentTime": company.clock().utc}),
                OcppAction::Authorize => json!({"idTokenInfo": {"status": "Accepted"}}),
                OcppAction::StatusNotification => json!({}),
                OcppAction::NotifyChargingLimit => {
                    // The player applied the cap. The CSMS sees it in watts.
                    let schedule = &payload["chargingSchedule"][0];
                    assert_eq!(payload["chargingLimit"]["chargingLimitSource"], "Other");
                    assert_eq!(schedule["chargingRateUnit"], "W");
                    let period = &schedule["chargingSchedulePeriod"][0];
                    assert_eq!(
                        period["limit"].as_f64(),
                        Some(f64::from(OPERATOR_LIMIT_KW) * 1000.)
                    );
                    json!({})
                }
                OcppAction::TransactionEvent => {
                    let id = payload["transactionInfo"]["transactionId"]
                        .as_str()
                        .ok_or("missing transaction")?;
                    if payload["eventType"] == "Started" {
                        assert!(transaction.replace(id.to_owned()).is_none());
                    }
                    assert_eq!(transaction.as_deref(), Some(id));
                    if payload["eventType"] == "Ended" {
                        assert_eq!(payload["triggerReason"], "RemoteStop");
                        transaction.take();
                    }
                    json!({})
                }
                _ => return Err(format!("unexpected station call {action}")),
            };
            station.receive_frame(Frame::Result { id, payload })?;
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let site = Config {
        supervised: true,
        admission_timeout_ticks: Some((30 * HZ) as u32),
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Edison)
    };
    let mut company = Company::with_epoch(
        NetworkId::new("example")?,
        "2027-04-01T12:00:00Z".parse()?,
        vec![site],
    )?;
    let network = company.network();
    let charger = network.equipment().next().ok_or("missing cabinet")?.id;
    let mut station = Station::new(network, charger, Version::V201, network.epoch())?;
    let config = kwt_ocpi::Config {
        push: false,
        ..Default::default()
    };
    let mut cpo = Cpo::new(network, config, network.epoch())?;
    let mut transaction = None;
    // A real host opens the charger's WebSocket here, and closes it whenever
    // reachable() turns false after a sync.
    assert!(station.reachable());
    station.connected();

    // One clock. A poll or a protocol callback never adds simulation time.
    for _ in 0..35 * HZ {
        company.step();
        exchange(&mut company, &mut station, &mut transaction)?;
        cpo.sync(company.network())?;
    }
    let active = cpo.sessions().next().ok_or("no active session")?;
    assert!(active.kwh > 0.0 && transaction.is_some());
    let session = active.id.clone();

    // Give each authenticated connection a unique opaque ID. The host
    // checks the game's networkCompatibility() against Company::compatibility()
    // before joining. Both connections here can see the entire company.
    let now = company.network().epoch().timestamp_millis() + 35_000;
    let mut players = PlayerSessions::new(&company);
    players.join("controller", now)?;
    players.join("observer", now)?;
    let opening = players.poll(&mut company, "controller", now, PollRequest::default())?;
    assert!(opening.control.yours && opening.resync == Some(true));
    let observer = players.poll(&mut company, "observer", now, PollRequest::default())?;
    assert!(!observer.control.yours);
    // The page reports its last cursor alongside networkTakeIntents().
    let poll = PollRequest {
        tick: Some(company.tick()),
        cursor: Some(company.network().event_cursor()),
        batch: Some(Batch {
            revision: opening.control.revision,
            requests: vec![Submission {
                id: 1,
                intent: Intent::Command(GameCommand {
                    network_id: company.network().id().clone(),
                    site: 1,
                    installation: 0,
                    charger_id: Some(charger),
                    action: Action::Operate {
                        input: Input::Limit {
                            outlet: 0,
                            kw: Some(OPERATOR_LIMIT_KW),
                            until: None,
                        },
                    },
                }),
            }],
        }),
    };
    let refused = players.poll(&mut company, "observer", now, poll.clone())?;
    assert_eq!(refused.replies[0].outcome.status, CommandStatus::Rejected);
    let applied = players.poll(&mut company, "controller", now, poll.clone())?;
    assert_eq!(applied.replies[0].outcome.status, CommandStatus::Applied);

    // Commit all four private records together before acknowledging the
    // command. The controller loses its reply and retries after restart.
    // An asynchronous host must also persist outstanding peer requests.
    station.sync(company.network())?;
    cpo.sync(company.network())?;
    station.disconnected();
    let device = station.checkpoint(company.network())?;
    let roaming = cpo.checkpoint(company.network())?;
    let connections = players.checkpoint(&company)?;
    company = Company::restore(&company.checkpoint()?)?;
    station = Station::restore(company.network(), &device)?;
    cpo = Cpo::restore(company.network(), &roaming)?;
    players = PlayerSessions::restore(&company, &connections)?;
    station.connected();
    let retry = players.poll(&mut company, "controller", now, poll)?;
    assert_eq!(retry.replies, applied.replies);
    assert_eq!(retry.control, opening.control);
    assert_eq!(company.tick(), 35 * HZ);
    company.step();
    exchange(&mut company, &mut station, &mut transaction)?;
    cpo.sync(company.network())?;
    assert_eq!(
        company.network().outlet(charger).unwrap().kw,
        OPERATOR_LIMIT_KW
    );

    // An accepted command still needs an authoritative decision and a
    // physical stop. A real host resolves the URL against its partner list.
    let callback = "https://example.invalid/stop";
    let stop = Request::command(
        CommandKind::StopSession,
        "request-1",
        json!({
            "session_id": session, "response_url": callback
        }),
    );
    assert_eq!(
        cpo.handle_request(&stop).body.data["result"],
        json!(CommandResponseType::Accepted)
    );
    cpo.dispatch(|command| company.execute(command))?;
    company.step();
    exchange(&mut company, &mut station, &mut transaction)?;
    cpo.sync(company.network())?;
    let responses = cpo.take_outbound();
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0].path, callback);
    assert_eq!(
        responses[0].body["result"],
        json!(CommandResultType::Accepted)
    );
    cpo.receive_response(responses[0].id, &json!({"status_code": status::SUCCESS}))?;

    let cdr = cpo.cdrs().next().ok_or("missing charge detail record")?;
    let report = company.business_report();
    let audit = &report.locations[0].chargers[0];
    assert!(transaction.is_none());
    assert_eq!(cdr.session_id.as_ref(), Some(&session));
    assert_eq!(cdr.total_energy, audit.energy_wh / 1000.);
    assert_eq!(
        cdr.total_cost.before_taxes,
        audit.charging_revenue_cents as f64 / 100.
    );
    let frame = company.snapshot_for(|_| true);
    assert_eq!(frame["sites"][0]["outlets"][0]["receipts"], 1);
    println!(
        "One restarted visit, {:.3} kWh, {} cents",
        cdr.total_energy, audit.charging_revenue_cents
    );
    Ok(())
}
