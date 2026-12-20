//! OCPP WebSocket connection manager.
//!
//! Manages per-charger WebSocket connections to a Central System (CSMS).
//! A charger that loses its radio link loses its connection too.
//!
//! - **Native**: Uses `tokio-tungstenite` in a background thread with its own
//!   Tokio runtime. Messages reach it through a channel.
//! - **WASM**: Uses the `web_sys::WebSocket` API with a polling Bevy system.

use std::collections::HashMap;

use bevy::prelude::*;

use super::queue::OcppMessageQueue;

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

// ─────────────────────────────────────────────────────
//  OcppConnectionManager (Resource)
// ─────────────────────────────────────────────────────

/// Manages all active WebSocket connections.
///
/// Each charger gets its own connection to `{endpoint_url}/{charger_id}`.
#[derive(Resource)]
pub struct OcppConnectionManager {
    /// Per-charger connection handles.
    pub connections: HashMap<String, ChargerConnection>,

    /// Last endpoint URL we used (to detect config changes).
    pub last_endpoint_url: String,

    /// Real-time timer for batch flushing (seconds).
    pub flush_timer: f32,
}

impl Default for OcppConnectionManager {
    fn default() -> Self {
        Self {
            connections: HashMap::new(),
            last_endpoint_url: String::new(),
            flush_timer: 0.0,
        }
    }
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

// ─────────────────────────────────────────────────────
//  Bevy system: ocpp_send_system
// ─────────────────────────────────────────────────────

/// Batch flush interval in real seconds.
const FLUSH_INTERVAL_SECS: f32 = 0.1;

/// Real seconds before a failed connection is opened again.
const RETRY_INTERVAL_SECS: f32 = 5.0;

/// Drain the [`OcppMessageQueue`] and send messages over their respective
/// WebSocket connections. Creates new connections on-demand, and closes one
/// as soon as its charger goes offline, or once a sold charger is done.
pub fn ocpp_send_system(
    mut queue: ResMut<OcppMessageQueue>,
    mut conn_mgr: ResMut<OcppConnectionManager>,
    time: Res<Time>,
) {
    if !queue.has_endpoint() {
        return;
    }

    let offline = |queue: &OcppMessageQueue, id: &str| queue.charger(id).is_some_and(|s| s.offline);
    let conn_mgr = &mut *conn_mgr;
    for (charger_id, conn) in &mut conn_mgr.connections {
        if conn.handle.is_some() && offline(&queue, charger_id) {
            info!("OCPP: {} is offline, closing its WebSocket", charger_id);
            conn.close(0.0);
        }
    }

    // Batch-flush on a real-time interval to avoid overwhelming the wire
    conn_mgr.flush_timer += time.delta_secs();
    if conn_mgr.flush_timer < FLUSH_INTERVAL_SECS {
        return;
    }
    let elapsed = std::mem::take(&mut conn_mgr.flush_timer);

    // If the endpoint URL changed, close all connections
    if conn_mgr.last_endpoint_url != queue.endpoint_url {
        conn_mgr.connections.clear();
        conn_mgr.last_endpoint_url = queue.endpoint_url.clone();
    }

    // Hand each message to its charger's connection
    for (charger_id, json) in queue.drain_all() {
        let conn = conn_mgr.connections.entry(charger_id).or_default();
        conn.pending.push(json);
    }

    let base_url = queue.endpoint_url.trim_end_matches('/');
    conn_mgr.connections.retain(|charger_id, conn| {
        if !offline(&queue, charger_id) {
            conn.flush(format!("{}/{}", base_url, charger_id), elapsed);
        }
        !conn.pending.is_empty() || queue.charger(charger_id).is_some()
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::super::{
        message_gen::*, ocpp_new_game_system, ports_registry::PortsRegistry, types::Action,
    };
    use super::*;
    use crate::{components::charger::Charger, resources::GameClock};
    use bevy::ecs::system::RunSystemOnce;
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
        let (endpoint_url, log) = central_system();
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<GameClock>()
            .init_resource::<PortsRegistry>()
            .init_resource::<OcppConnectionManager>()
            .init_resource::<OcppMessageQueue>()
            .add_systems(
                Update,
                (ocpp_boot_system, ocpp_status_system, ocpp_send_system).chain(),
            );
        let mut queue = app.world_mut().resource_mut::<OcppMessageQueue>();
        queue.endpoint_url = endpoint_url;
        queue.enabled = true;
        let build = |app: &mut App| {
            let id = "chg_01".into();
            app.world_mut().spawn(Charger { id, ..default() }).id()
        };
        let charger = build(&mut app);
        let until = |app: &mut App, text: &str| {
            let started = Instant::now();
            let mut seen = Vec::new();
            while started.elapsed() < Duration::from_secs(20) {
                let mut time = app.world_mut().resource_mut::<Time>();
                time.advance_by(Duration::from_millis(100));
                app.update();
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
        let quiet = |app: &mut App| {
            for _ in 0..20 {
                let mut time = app.world_mut().resource_mut::<Time>();
                time.advance_by(Duration::from_secs(1));
                app.update();
            }
            assert!(log.recv_timeout(Duration::from_millis(200)).is_err());
        };
        let link = |app: &mut App, charger, state| {
            app.world_mut().get_mut::<Charger>(charger).unwrap().link = state;
        };
        let call = |app: &mut App, action, id: &str| {
            let mut queue = app.world_mut().resource_mut::<OcppMessageQueue>();
            queue.call("chg_01".into(), String::new(), action, id, &());
        };

        let first = until(&mut app, "StatusNotification");
        assert_eq!(first[0], "open /ocpp/chg_01");
        assert!(first[1].contains("BootNotification"));

        link(&mut app, charger, LinkState::Offline);
        assert_eq!(until(&mut app, "closed"), ["closed"]);
        call(&mut app, Action::Heartbeat, "beat");
        call(&mut app, Action::StopTransaction, "stop");
        quiet(&mut app);
        let sockets = &app.world().resource::<OcppConnectionManager>().connections;
        assert!(sockets["chg_01"].handle.is_none());

        link(&mut app, charger, LinkState::Weak);
        let second = until(&mut app, "StatusNotification");
        assert_eq!(second.len(), 3, "{second:?}");
        assert_eq!(second[0], "open /ocpp/chg_01");
        assert!(second[1].contains(r#""stop","StopTransaction""#));

        // Another game begins while this charger is offline. No generator
        // runs as it goes. A charger in the new game can have the same ID.
        link(&mut app, charger, LinkState::Offline);
        until(&mut app, "closed");
        let world = app.world_mut();
        world.run_system_once(ocpp_new_game_system).unwrap();
        world.despawn(charger);
        world.clear_trackers();
        world.clear_trackers();
        let charger = build(&mut app);
        let third = until(&mut app, "StatusNotification");
        assert_eq!(third[0], "open /ocpp/chg_01");
        assert!(third[1].contains("BootNotification"));

        // Sold while offline, it sends what it stored and is gone for good.
        link(&mut app, charger, LinkState::Offline);
        until(&mut app, "closed");
        call(&mut app, Action::StopTransaction, "last");
        app.world_mut().despawn(charger);
        let last = until(&mut app, "closed");
        assert_eq!(last.len(), 3, "{last:?}");
        assert!(last[1].contains(r#""last","StopTransaction""#));
        quiet(&mut app);
        let sockets = app.world().resource::<OcppConnectionManager>();
        assert!(sockets.connections.is_empty());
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
