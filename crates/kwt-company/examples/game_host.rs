//! Own a live browser game in a native Rust process. The local HTTP
//! example proxies four calls over a private pipe. Replace the pipe with
//! application handlers in a Rust service. Never expose this pipe directly.
use kwt_company::{
    Company,
    player::{PlayerSessions, PollRequest},
    server::{Config, HZ, Layout, NetworkId},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{BufRead, Write},
    sync::mpsc::{RecvTimeoutError, sync_channel},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Call {
    Compatibility,
    Join { token: String },
    Poll { token: String, request: PollRequest },
    Leave { token: String },
}

fn handle(
    company: &mut Company,
    players: &mut PlayerSessions,
    line: &str,
    now: i64,
) -> Result<Value, String> {
    let call = serde_json::from_str(line).map_err(|e| e.to_string())?;
    match call {
        Call::Compatibility => Company::compatibility(),
        Call::Join { token } => {
            players.join(&token, now)?;
            Ok(Value::Null)
        }
        Call::Poll { token, request } => {
            let response = players.poll(company, &token, now, request)?;
            serde_json::to_value(response).map_err(|e| e.to_string())
        }
        Call::Leave { token } => {
            players.leave(&token);
            Ok(Value::Null)
        }
    }
}

fn unix_ms() -> Result<i64, std::time::SystemTimeError> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sites = [(23, Layout::Express), (41, Layout::Edison)].map(|(id, layout)| Config {
        seed: 42,
        random_faults: false,
        ..Config::accelerated(id, layout)
    });
    let mut company = Company::live(NetworkId::new("native")?, unix_ms()?, sites.into())?;
    let mut players = PlayerSessions::new(&company);

    // A blocking read must never pause the simulation. A bounded channel
    // applies backpressure and the main thread owns every mutation.
    let (send, receive) = sync_channel(1);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut out = std::io::stdout().lock();
    let mut wake = Instant::now();
    loop {
        if Instant::now() >= wake {
            let now = unix_ms()?;
            players.expire(now);
            for _ in 0..company.ticks_due(now).min(HZ) {
                company.step();
            }
            wake = Instant::now() + Duration::from_millis(100);
        }
        match receive.recv_timeout(wake.saturating_duration_since(Instant::now())) {
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(line) => {
                let result = handle(&mut company, &mut players, &line?, unix_ms()?);
                serde_json::to_writer(&mut out, &result)?;
                writeln!(out)?;
                out.flush()?;
            }
        }
    }
}
