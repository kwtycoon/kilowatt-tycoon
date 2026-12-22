//! One company and its protocol adapters per WASI reactor. The host owns time, I/O,
//! storage and authorization. Only the player calls belong on a game route.
#![cfg(target_os = "wasi")]

use kwt_company::{
    Company,
    player::{PlayerSessions, PollRequest},
    server::{Arrival, Command, Config, HZ, NetworkId, Operation, Scenario, ScheduledFault},
};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

#[path = "wasi_company/protocols.rs"]
mod protocols;
use protocols::{Action, Adapter, Attach, Saved};
#[path = "wasm_company/repairs.rs"]
mod repairs;
use repairs::{RepairRequest, ReturnVisitApproval};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    company: String,
    players: String,
    adapters: Vec<Saved>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Create {
        network_id: NetworkId,
        sites: Vec<Config>,
        now_ms: Option<i64>,
    },
    Restore(Checkpoint),
    VehicleCatalog,
    FaultCatalog,
    Compatibility,
    Clock,
    Step(u64),
    Wake(i64),
    Equipment,
    Operate(Operation),
    Arrive(Arrival),
    Fault(ScheduledFault),
    ActiveFaults,
    ConfigureScenario(Scenario),
    SetUtcOffset {
        site: u32,
        offset_seconds: i32,
    },
    ScheduleRepair(RepairRequest),
    ReturnVisits,
    ApproveReturnVisit(ReturnVisitApproval),
    EventCursor,
    EventsSince(u64),
    BusinessReport,
    Checkpoint,
    Join {
        token: String,
        now_ms: i64,
    },
    Poll {
        token: String,
        now_ms: i64,
        request: PollRequest,
    },
    Leave(String),
    Attach(Attach),
    Adapters,
    Adapter {
        index: usize,
        action: Action,
    },
}

struct Host {
    company: Company,
    players: PlayerSessions,
    adapters: Vec<Adapter>,
}

fn reply(value: impl Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&Ok::<_, String>(value)).map_err(|e| e.to_string())
}

impl Host {
    fn sync(&mut self) -> Result<(), String> {
        for adapter in &mut self.adapters {
            adapter.sync(self.company.network())?;
        }
        Ok(())
    }

    fn advance(&mut self, ticks: u64) -> Result<Vec<u8>, String> {
        if ticks > HZ {
            return Err("at most one simulated second per batch".into());
        }
        for _ in 0..ticks {
            self.company.step();
            self.sync()?;
        }
        reply(self.company.clock())
    }
}

fn handle(state: &mut Option<Host>, input: &[u8]) -> Result<Vec<u8>, String> {
    // As in Command::from_json, preserve decimals inside tagged operations.
    let request = serde_json::from_slice(input)
        .and_then(serde_json::from_value)
        .map_err(|e| e.to_string())?;
    // The catalogs describe the build and need no company.
    match request {
        Request::VehicleCatalog => return reply(kwt_company::server::vehicle_catalog()),
        Request::FaultCatalog => return reply(kwt_ocpp::faults::catalog()),
        _ => {}
    }
    let Some(host) = state else {
        let (company, players, adapters) = match request {
            Request::Create {
                network_id,
                sites,
                now_ms,
            } => {
                let company = match now_ms {
                    Some(now) => Company::live(network_id, now, sites)?,
                    None => Company::with_id(network_id, sites)?,
                };
                let players = PlayerSessions::new(&company);
                (company, players, Vec::new())
            }
            Request::Restore(save) => {
                let company = Company::restore(&save.company)?;
                let players = PlayerSessions::restore(&company, &save.players)?;
                let mut adapters = Vec::new();
                for saved in save.adapters {
                    Adapter::restore(company.network(), saved)?.insert(&mut adapters)?;
                }
                (company, players, adapters)
            }
            _ => return Err("create or restore a company first".into()),
        };
        let result = reply(company.network().id())?;
        *state = Some(Host {
            company,
            players,
            adapters,
        });
        return Ok(result);
    };

    let Host {
        company,
        players,
        adapters,
    } = host;
    let cursor = company.network().event_cursor();
    let result = match request {
        Request::Create { .. } | Request::Restore(_) => Err("company already open".into()),
        Request::VehicleCatalog | Request::FaultCatalog => unreachable!("answered above"),
        Request::Compatibility => reply(Company::compatibility()?),
        Request::Clock => reply(company.clock()),
        Request::Step(ticks) => return host.advance(ticks),
        Request::Wake(now) => {
            players.expire(now);
            let ticks = company.ticks_due(now).min(HZ);
            return host.advance(ticks);
        }
        Request::Equipment => reply(company.network().equipment().collect::<Vec<_>>()),
        Request::Operate(operation) => reply(company.execute(&Command::Operate {
            network_id: company.network().id().clone(),
            operation,
        })),
        Request::Arrive(arrival) => reply(company.execute(&Command::Arrive { arrival })),
        Request::Fault(fault) => reply(company.execute(&Command::Fault { fault })),
        Request::ActiveFaults => reply(company.network().faults().collect::<Vec<_>>()),
        Request::ConfigureScenario(plan) => reply(company.configure_scenario(plan)?),
        Request::SetUtcOffset {
            site,
            offset_seconds,
        } => reply(company.set_utc_offset(site, offset_seconds)?),
        Request::ScheduleRepair(repair) => reply(repair.schedule(company)),
        Request::ReturnVisits => reply(
            company
                .return_visits()
                .map(|(charger, visit)| ReturnVisitApproval {
                    charger,
                    visit,
                    window: None,
                })
                .collect::<Vec<_>>(),
        ),
        Request::ApproveReturnVisit(approval) => reply(approval.approve(company)),
        Request::EventCursor => reply(cursor),
        Request::EventsSince(after) => {
            serde_json::to_vec(&company.network().events_since(after)).map_err(|e| e.to_string())
        }
        Request::BusinessReport => reply(company.business_report()),
        Request::Checkpoint => reply(Checkpoint {
            company: company.checkpoint()?,
            players: players.checkpoint(company)?,
            adapters: adapters
                .iter()
                .map(|a| a.checkpoint(company.network()))
                .collect::<Result<_, _>>()?,
        }),
        Request::Join { token, now_ms } => {
            players.join(&token, now_ms)?;
            reply(())
        }
        Request::Poll {
            token,
            now_ms,
            request,
        } => reply(players.poll(company, &token, now_ms, request)?),
        Request::Leave(token) => {
            players.leave(&token);
            reply(())
        }
        Request::Attach(config) => {
            reply(Adapter::attach(company.network(), config)?.insert(adapters)?)
        }
        Request::Adapters => reply(adapters.iter().map(Adapter::identity).collect::<Vec<_>>()),
        Request::Adapter { index, action } => adapters
            .get_mut(index)
            .ok_or("unknown protocol adapter")?
            .handle(company, action),
    };
    // Reflect commands and player actions immediately, including at tick zero.
    if company.network().event_cursor() != cursor {
        host.sync()?;
    }
    result
}

// The reactor owns the buffers, so a caller cannot free the wrong allocation.
// Writes and reads must complete before the next export on this instance.
thread_local! {
    static STATE: RefCell<Option<Host>> = const { RefCell::new(None) };
    static MESSAGE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn kwt_input_v1(size: u32) -> *mut u8 {
    MESSAGE.with_borrow_mut(|bytes| {
        bytes.clear();
        bytes.resize(size as usize, 0);
        bytes.as_mut_ptr()
    })
}

/// UTF-8 JSON in and out. High word is the address, low word the byte count.
#[unsafe(no_mangle)]
pub extern "C" fn kwt_call_v1() -> u64 {
    MESSAGE.with_borrow_mut(|bytes| {
        *bytes = STATE
            .with_borrow_mut(|state| handle(state, bytes))
            .unwrap_or_else(|error| serde_json::to_vec(&Err::<(), _>(error)).unwrap());
        ((bytes.as_ptr() as u64) << 32) | bytes.len() as u64
    })
}
