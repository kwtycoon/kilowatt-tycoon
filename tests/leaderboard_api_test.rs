//! Leaderboard client against a mocked server. The real server's rules are
//! tested in tools/cloudflare/test.mjs.
#![cfg(not(target_arch = "wasm32"))]

use kilowatt_tycoon::api::{LeaderboardService, fetch_leaderboard, submit_score};
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn server(
    mock: wiremock::MockBuilder,
    reply: ResponseTemplate,
) -> (MockServer, LeaderboardService) {
    let server = MockServer::start().await;
    mock.and(path("/api/leaderboard"))
        .respond_with(reply)
        .expect(1)
        .mount(&server)
        .await;
    let service = LeaderboardService::new(format!("{}/api/leaderboard", server.uri()));
    (server, service)
}

#[tokio::test]
async fn fetches_the_requested_number_of_scores_in_order() {
    let (_server, service) = server(
        Mock::given(method("GET")).and(query_param("limit", "10")),
        ResponseTemplate::new(200).set_body_json(json!([
            { "player_name": "Alice", "score": 100000 },
            { "player_name": "Bob", "score": -50 },
        ])),
    )
    .await;
    let entries = fetch_leaderboard(&service, 10).await.unwrap();
    let rows: Vec<_> = entries
        .iter()
        .map(|e| (e.player_name.as_str(), e.score))
        .collect();
    assert_eq!(rows, [("Alice", 100000), ("Bob", -50)]);
}

#[tokio::test]
async fn a_first_score_has_no_id_and_later_scores_send_it() {
    for (id, status) in [(None, 201), (Some("mine"), 200)] {
        let (_server, service) = server(
            Mock::given(method("POST")).and(body_json(
                json!({ "player_id": id, "player_name": "Joule", "score": 500 }),
            )),
            ResponseTemplate::new(status)
                .set_body_json(json!({ "id": "mine", "player_name": "Joule", "score": 900 })),
        )
        .await;
        let kept = submit_score(&service, id, "Joule", 500).await.unwrap();
        assert_eq!((kept.id.as_str(), kept.score), ("mine", 900));
    }
}

#[tokio::test]
async fn failures_are_reported() {
    for (reply, expected) in [
        (
            ResponseTemplate::new(429).set_body_string("slow down"),
            "Server error 429: slow down",
        ),
        (
            ResponseTemplate::new(200).set_body_string("<html>"),
            "Invalid response",
        ),
    ] {
        let (_server, service) = server(Mock::given(method("GET")), reply).await;
        let error = fetch_leaderboard(&service, 10)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}
