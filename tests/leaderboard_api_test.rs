//! Leaderboard client against a mocked server. The real server's rules are
//! tested in tools/cloudflare/test.mjs.
#![cfg(all(feature = "graphics", not(target_arch = "wasm32")))]

use kilowatt_tycoon::api::{LeaderboardService, fetch_leaderboard, submit_score};
use serde_json::{Value, json};
use std::time::Duration;
use tiny_http::{Header, Method, Response, Server};
use tokio::task::{JoinHandle, spawn_blocking};

struct Received {
    method: Method,
    url: String,
    body: String,
}

// Accept one request on a private loopback port. Each test joins the worker
// and checks what the client actually sent.
fn server(status: u16, reply: impl Into<Value>) -> (LeaderboardService, JoinHandle<Received>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/leaderboard", server.server_addr());
    let response = match reply.into() {
        Value::String(text) => Response::from_string(text),
        json => Response::from_data(serde_json::to_vec(&json).unwrap())
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap()),
    }
    .with_status_code(status);
    let worker = spawn_blocking(move || {
        let mut request = server
            .recv_timeout(Duration::from_secs(30))
            .unwrap()
            .expect("missing leaderboard request");
        let mut body = String::new();
        request.as_reader().read_to_string(&mut body).unwrap();
        let received = Received {
            method: request.method().clone(),
            url: request.url().to_owned(),
            body,
        };
        request.respond(response).unwrap();
        received
    });
    (LeaderboardService::new(url), worker)
}

#[tokio::test]
async fn fetches_the_requested_number_of_scores_in_order() {
    let (service, request) = server(
        200,
        json!([
            { "player_name": "Alice", "score": 100000 },
            { "player_name": "Bob", "score": -50 },
        ]),
    );
    let entries = fetch_leaderboard(&service, 10).await.unwrap();
    let request = request.await.unwrap();
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.url, "/api/leaderboard?limit=10");
    let rows: Vec<_> = entries
        .iter()
        .map(|e| (e.player_name.as_str(), e.score))
        .collect();
    assert_eq!(rows, [("Alice", 100000), ("Bob", -50)]);
}

#[tokio::test]
async fn a_first_score_has_no_id_and_later_scores_send_it() {
    for (id, status) in [(None, 201), (Some("mine"), 200)] {
        let (service, request) = server(
            status,
            json!({ "id": "mine", "player_name": "Joule", "score": 900 }),
        );
        let kept = submit_score(&service, id, "Joule", 500).await.unwrap();
        let request = request.await.unwrap();
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.url, "/api/leaderboard");
        assert_eq!(
            serde_json::from_str::<Value>(&request.body).unwrap(),
            json!({ "player_id": id, "player_name": "Joule", "score": 500 }),
        );
        assert_eq!((kept.id.as_str(), kept.score), ("mine", 900));
    }
}

#[tokio::test]
async fn failures_are_reported() {
    for (status, body, expected) in [
        (429, "slow down", "Server error 429: slow down"),
        (200, "<html>", "Invalid response"),
    ] {
        let (service, request) = server(status, body);
        let error = fetch_leaderboard(&service, 10)
            .await
            .unwrap_err()
            .to_string();
        let request = request.await.unwrap();
        assert_eq!(request.method, Method::Get);
        assert_eq!(request.url, "/api/leaderboard?limit=10");
        assert!(error.contains(expected), "{error}");
    }
}
