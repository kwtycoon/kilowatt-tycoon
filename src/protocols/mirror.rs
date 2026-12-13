//! Copies every OCPP message to a central system outside the game, for
//! example to analyze it there. Set `OCPP_ENDPOINT=ws://host/ocpp`, or open
//! the page with `?ocpp_endpoint=ws://host/ocpp`. Each charger connects to
//! `{endpoint}/{charger}`. Whatever comes back is ignored, because the game
//! answers its chargers itself.
//!
//! A charger without a radio link or without power has no connection.
use std::collections::HashMap;

use bevy::prelude::*;

use super::ocpp::Ocpp;

// ─────────────────────────────────────────────────────
//  Connection status (shared across platforms)
// ─────────────────────────────────────────────────────

/// Connection status for a single charger's WebSocket.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WsStatus {
    /// Not connected (never started or closed).
    #[default]
    Disconnected,
    /// Attempting to connect.
    Connecting,
    /// Connected and ready to send.
    Connected,
    /// Connection failed (will retry).
    Error,
}

#[derive(Resource, Default)]
pub struct Mirror {
    endpoint: Option<String>,
    connections: HashMap<String, ChargerConnection>,
    /// The log rows already handed to the connections.
    read: usize,
    /// Real seconds since the last flush.
    flush_timer: f32,
}

/// Connection state for a single charger.
#[derive(Default)]
pub struct ChargerConnection {
    pub status: WsStatus,
    /// Messages that still need a connection. They wait for the next one.
    pub pending: Vec<String>,
    /// Platform-specific handle. Dropping it closes the socket.
    pub handle: Option<ConnectionHandle>,
    /// Real seconds until the next attempt, after a connection failed.
    retry_in: f32,
}

impl ChargerConnection {
    fn close(&mut self, retry_in: f32) {
        self.handle = None;
        self.status = WsStatus::Disconnected;
        self.retry_in = retry_in;
    }

    /// Open the connection once there is something to send, and send it.
    fn flush(&mut self, url: String, elapsed: f32) {
        if let Some(handle) = &mut self.handle {
            self.status = handle.status().unwrap_or(self.status);
            if matches!(self.status, WsStatus::Disconnected | WsStatus::Error) {
                self.close(RETRY_INTERVAL_SECS);
            }
        } else if self.retry_in > elapsed {
            self.retry_in -= elapsed;
        } else if !self.pending.is_empty() {
            info!("OCPP: Opening WebSocket to {}", url);
            self.handle = Some(ConnectionHandle::connect(url));
            self.status = WsStatus::Connecting;
        }
        if self.status == WsStatus::Connected
            && let Some(handle) = &self.handle
        {
            let sent = self.pending.iter().take_while(|m| handle.send(m)).count();
            self.pending.drain(..sent);
        }
    }
}

// ─────────────────────────────────────────────────────
//  Native connection handle (tokio-tungstenite)
// ─────────────────────────────────────────────────────

#[cfg(not(target_arch = "wasm32"))]
pub struct ConnectionHandle {
    /// Channel to send messages to the background WebSocket thread. The
    /// thread closes the connection once this is dropped.
    sender: tokio::sync::mpsc::UnboundedSender<String>,
    /// Channel to receive status updates from the background thread.
    /// Wrapped in `Mutex` so the overall struct is `Sync` (required for Bevy `Resource`).
    status_rx: std::sync::Mutex<std::sync::mpsc::Receiver<WsStatus>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ConnectionHandle {
    /// The latest status, if it changed since the last call.
    fn status(&mut self) -> Option<WsStatus> {
        self.status_rx.get_mut().ok()?.try_iter().last()
    }

    fn send(&self, json: &str) -> bool {
        self.sender.send(json.to_string()).is_ok()
    }

    /// Spawn a background thread that connects to the given WebSocket URL
    /// and sends all messages received on the channel.
    pub fn connect(url: String) -> Self {
        let (msg_tx, mut msg_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (status_tx, status_rx) = std::sync::mpsc::channel::<WsStatus>();

        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    bevy::log::error!("OCPP: Failed to create Tokio runtime: {}", e);
                    let _ = status_tx.send(WsStatus::Error);
                    return;
                }
            };

            rt.block_on(async move {
                use tokio_tungstenite::tungstenite::client::IntoClientRequest;

                // Build request with OCPP subprotocol
                let mut request = match url.as_str().into_client_request() {
                    Ok(r) => r,
                    Err(e) => {
                        bevy::log::error!("OCPP: Invalid WebSocket URL '{}': {}", url, e);
                        let _ = status_tx.send(WsStatus::Error);
                        return;
                    }
                };
                request
                    .headers_mut()
                    .insert("Sec-WebSocket-Protocol", "ocpp1.6".parse().unwrap());

                let _ = status_tx.send(WsStatus::Connecting);

                let ws_stream = match tokio_tungstenite::connect_async(request).await {
                    Ok((stream, _response)) => {
                        bevy::log::info!("OCPP: Connected to {}", url);
                        let _ = status_tx.send(WsStatus::Connected);
                        stream
                    }
                    Err(e) => {
                        bevy::log::error!("OCPP: Connection failed to {}: {}", url, e);
                        let _ = status_tx.send(WsStatus::Error);
                        return;
                    }
                };

                use futures_util::{SinkExt, StreamExt};

                let (mut ws_sender, mut ws_receiver) = ws_stream.split();

                // Read all the time, to answer pings and to notice when the
                // Central System closes the connection.
                loop {
                    tokio::select! {
                        message = msg_rx.recv() => {
                            use tokio_tungstenite::tungstenite::Message;
                            // Closed and empty: the handle was dropped.
                            let Some(json) = message else {
                                bevy::log::info!("OCPP: Closing the connection to {}", url);
                                return;
                            };
                            if let Err(e) = ws_sender.send(Message::Text(json.into())).await {
                                bevy::log::warn!("OCPP: WebSocket send error: {}", e);
                                let _ = status_tx.send(WsStatus::Error);
                                return;
                            }
                        }
                        incoming = ws_receiver.next() => match incoming {
                            Some(Ok(_)) => {} // Ignore CallResult/CallError for now
                            Some(Err(e)) => {
                                bevy::log::warn!("OCPP: WebSocket read error: {}", e);
                                let _ = status_tx.send(WsStatus::Error);
                                return;
                            }
                            None => {
                                let _ = status_tx.send(WsStatus::Disconnected);
                                return;
                            }
                        },
                    }
                }
            });
        });

        Self {
            sender: msg_tx,
            status_rx: std::sync::Mutex::new(status_rx),
        }
    }
}

// ─────────────────────────────────────────────────────
//  WASM connection handle (web_sys::WebSocket)
// ─────────────────────────────────────────────────────

#[cfg(target_arch = "wasm32")]
pub struct ConnectionHandle {
    ws: Option<web_sys::WebSocket>,
}

// SAFETY: WASM is single-threaded; web_sys::WebSocket is !Send+!Sync but
// Bevy Resource requires both. This is safe because there is only one thread.
#[cfg(target_arch = "wasm32")]
unsafe impl Send for ConnectionHandle {}
#[cfg(target_arch = "wasm32")]
unsafe impl Sync for ConnectionHandle {}

/// A browser keeps an open socket alive without any reference to it.
#[cfg(target_arch = "wasm32")]
impl Drop for ConnectionHandle {
    fn drop(&mut self) {
        if let Some(ws) = &self.ws {
            let _ = ws.close();
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl ConnectionHandle {
    pub fn connect(url: String) -> Self {
        let ws = web_sys::WebSocket::new_with_str(&url, "ocpp1.6")
            .inspect_err(|e| bevy::log::error!("OCPP: Failed to create WebSocket: {:?}", e));
        Self { ws: ws.ok() }
    }

    fn status(&mut self) -> Option<WsStatus> {
        Some(match self.ws.as_ref().map(|ws| ws.ready_state()) {
            Some(web_sys::WebSocket::CONNECTING) => WsStatus::Connecting,
            Some(web_sys::WebSocket::OPEN) => WsStatus::Connected,
            Some(_) => WsStatus::Disconnected,
            None => WsStatus::Error,
        })
    }

    fn send(&self, json: &str) -> bool {
        self.ws
            .as_ref()
            .is_some_and(|ws| ws.send_with_str(json).is_ok())
    }
}

/// Batch flush interval in real seconds.
const FLUSH_INTERVAL_SECS: f32 = 0.1;

/// Real seconds before a failed connection is opened again.
const RETRY_INTERVAL_SECS: f32 = 5.0;

pub(super) fn configure(mut mirror: ResMut<Mirror>) {
    #[cfg(not(target_arch = "wasm32"))]
    let endpoint = std::env::var("OCPP_ENDPOINT").ok();
    #[cfg(target_arch = "wasm32")]
    let endpoint = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|query| {
            let mut pairs = query.trim_start_matches('?').split('&');
            pairs.find_map(|pair| Some(pair.strip_prefix("ocpp_endpoint=")?.to_string()))
        });
    mirror.endpoint = endpoint
        .map(|url| url.trim_end_matches('/').to_string())
        .filter(|url| !url.is_empty());
    if let Some(url) = &mirror.endpoint {
        info!("OCPP: copying all messages to {url}");
    }
}

/// A new game can have chargers with the same names.
pub(super) fn reset(mut mirror: ResMut<Mirror>) {
    mirror.connections.clear();
}

/// Open a connection on demand. Close it as soon as its charger can't hold
/// one, or once a sold charger is done.
pub fn mirror_system(ocpp: Res<Ocpp>, mut mirror: ResMut<Mirror>, time: Res<Time>) {
    let mirror = &mut *mirror;
    let Some(endpoint) = &mirror.endpoint else {
        return;
    };
    for (charger, conn) in &mut mirror.connections {
        if conn.handle.is_some() && ocpp.reachable(charger) == Some(false) {
            info!("OCPP: {charger} is cut off, closing its WebSocket");
            conn.close(0.0);
        }
    }
    for row in ocpp.log.since(&mut mirror.read) {
        let conn = mirror.connections.entry(row.charge_point_id.clone());
        conn.or_default().pending.push(row.msg.clone());
    }

    mirror.flush_timer += time.delta_secs();
    if mirror.flush_timer < FLUSH_INTERVAL_SECS {
        return;
    }
    let elapsed = std::mem::take(&mut mirror.flush_timer);
    mirror.connections.retain(|charger, conn| {
        let reachable = ocpp.reachable(charger);
        if reachable != Some(false) {
            conn.flush(format!("{endpoint}/{charger}"), elapsed);
        }
        !conn.pending.is_empty() || reachable.is_some()
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::super::tests::{build, charger, game, run_to};
    use super::*;
    use crate::resources::SiteId;
    use kwt_engine::rf::LinkState;
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use tokio_tungstenite::tungstenite::{WebSocket, accept_hdr, handshake::server};

    /// Accept a charger's connection, and log its path.
    #[allow(clippy::result_large_err)] // The handshake callback's own type.
    fn accept(stream: TcpStream, log: &mpsc::Sender<String>) -> WebSocket<TcpStream> {
        let hello = |request: &server::Request, mut response: server::Response| {
            let _ = log.send(format!("open {}", request.uri().path()));
            let protocol = request.headers()["Sec-WebSocket-Protocol"].clone();
            response
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", protocol);
            Ok(response)
        };
        accept_hdr(stream, hello).unwrap()
    }

    /// A central system that serves one connection at a time. It reports the
    /// path of each one, its messages, and when it closes.
    fn central_system() -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/ocpp", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut socket = accept(stream.unwrap(), &tx);
                while let Ok(message) = socket.read() {
                    let _ = tx.send(message.into_text().unwrap().to_string());
                }
                let _ = tx.send("closed".into());
            }
        });
        (url, rx)
    }

    #[test]
    fn an_offline_charger_loses_its_socket_and_sends_the_rest_over_a_new_one() {
        let (endpoint, log) = central_system();
        let mut app = game();
        app.init_resource::<Time>()
            .insert_resource(Mirror {
                endpoint: Some(endpoint),
                ..default()
            })
            .add_systems(PostUpdate, mirror_system);
        let unit = build(&mut app, SiteId(1), "chg_01");
        let mut now = 0.;
        let mut step = |app: &mut App| {
            now += 1.;
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(Duration::from_secs(1));
            run_to(app, now);
        };
        let mut until = |app: &mut App, text: &str| {
            let started = Instant::now();
            let mut seen = Vec::new();
            while started.elapsed() < Duration::from_secs(20) {
                step(app);
                while let Ok(line) = log.recv_timeout(Duration::from_millis(10)) {
                    let found = line.contains(text);
                    seen.push(line);
                    if found {
                        return seen;
                    }
                }
            }
            panic!("no {text} in {seen:?}");
        };
        let first = until(&mut app, "StatusNotification");
        assert_eq!(first[0], "open /ocpp/chg_01");
        assert!(first[1].contains("BootNotification"));

        charger(&mut app, unit).link = LinkState::Offline;
        until(&mut app, "closed");
        let sockets = &app.world().resource::<Mirror>().connections;
        assert!(sockets["chg_01"].handle.is_none());

        charger(&mut app, unit).link = LinkState::Weak;
        let second = until(&mut app, "StatusNotification");
        assert_eq!(second[0], "open /ocpp/chg_01");

        // No power, no connection. It boots when the power is back.
        charger(&mut app, unit).isolated = true;
        until(&mut app, "closed");
        charger(&mut app, unit).isolated = false;
        let third = until(&mut app, "StatusNotification");
        assert_eq!(third[0], "open /ocpp/chg_01");
        assert!(third[1].contains("BootNotification"), "{third:?}");

        app.world_mut().despawn(unit);
        until(&mut app, "closed");
        assert!(app.world().resource::<Mirror>().connections.is_empty());
    }

    #[test]
    fn messages_wait_for_the_next_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/chg_01", listener.local_addr().unwrap());
        let (tx, log) = mpsc::channel();
        std::thread::spawn(move || {
            // Turn down the first attempt. Hang up after each message.
            drop(listener.accept());
            for stream in listener.incoming() {
                let mut socket = accept(stream.unwrap(), &tx);
                let _ = tx.send(socket.read().unwrap().into_text().unwrap().to_string());
                let _ = socket.close(None);
                while socket.read().is_ok() {}
            }
        });
        let mut conn = ChargerConnection::default();
        // No time passes for the next attempt until the connection is lost.
        let until_lost = |conn: &mut ChargerConnection| {
            let started = Instant::now();
            while conn.retry_in != RETRY_INTERVAL_SECS {
                assert!(started.elapsed() < Duration::from_secs(20));
                conn.flush(url.clone(), 0.);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(conn.handle.is_none());
        };
        conn.pending.push("first".into());
        until_lost(&mut conn);
        for next in ["second", "third"] {
            conn.flush(url.clone(), 1.);
            assert!(conn.handle.is_none(), "it waits before the next attempt");
            conn.pending.push(next.into());
            conn.flush(url.clone(), RETRY_INTERVAL_SECS);
            assert!(conn.handle.is_some());
            conn.retry_in = 0.;
            until_lost(&mut conn);
        }
        assert_eq!(
            log.try_iter().collect::<Vec<_>>(),
            ["open /chg_01", "first", "open /chg_01", "third"]
        );
    }
}
