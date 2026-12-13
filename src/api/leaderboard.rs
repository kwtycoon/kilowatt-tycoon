//! Leaderboard API operations, served by `tools/cloudflare/leaderboard.mjs`

use serde::{Deserialize, Serialize};

use crate::api::LeaderboardService;
use crate::resources::LeaderboardEntry;

#[derive(Debug, Clone, Serialize)]
struct SubmitScoreRequest<'a> {
    player_id: Option<&'a str>,
    player_name: &'a str,
    score: i64,
}

/// The player's standing after a submission. The server keeps the best score.
#[derive(Debug, Clone, Deserialize)]
pub struct SubmitScoreResponse {
    /// Private to this player. It lets later days raise the same score.
    pub id: String,
    pub player_name: String,
    pub score: i64,
}

pub type LeaderboardResult<T> = Result<T, LeaderboardError>;

/// Errors that can occur during leaderboard operations
#[derive(Debug, Clone)]
pub enum LeaderboardError {
    Network(String),
    InvalidResponse(String),
    ServerError(u16, String),
}

impl std::fmt::Display for LeaderboardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LeaderboardError::Network(msg) => write!(f, "Network error: {}", msg),
            LeaderboardError::InvalidResponse(msg) => write!(f, "Invalid response: {}", msg),
            LeaderboardError::ServerError(code, msg) => {
                write!(f, "Server error {}: {}", code, msg)
            }
        }
    }
}

impl std::error::Error for LeaderboardError {}

async fn send<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> LeaderboardResult<T> {
    let response = request
        .send()
        .await
        .map_err(|e| LeaderboardError::Network(e.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| LeaderboardError::Network(e.to_string()))?;
    if !status.is_success() {
        return Err(LeaderboardError::ServerError(status.as_u16(), body));
    }
    serde_json::from_str(&body).map_err(|e| LeaderboardError::InvalidResponse(e.to_string()))
}

/// Fetch the best scores, highest first
pub async fn fetch_leaderboard(
    service: &LeaderboardService,
    limit: usize,
) -> LeaderboardResult<Vec<LeaderboardEntry>> {
    send(reqwest::Client::new().get(format!("{}?limit={limit}", service.url))).await
}

/// Submit a score, raising the player's earlier one when it has an ID
pub async fn submit_score(
    service: &LeaderboardService,
    player_id: Option<&str>,
    player_name: &str,
    score: i64,
) -> LeaderboardResult<SubmitScoreResponse> {
    send(
        reqwest::Client::new()
            .post(&service.url)
            .json(&SubmitScoreRequest {
                player_id,
                player_name,
                score,
            }),
    )
    .await
}
