use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;
use sqlx::SqlitePool;

use crate::infra::llm::LlmClient;
use crate::schema::llm_test::ErrorResponse;

pub fn router() -> Router<Arc<SqlitePool>> {
    Router::new().route("/llm-test", post(llm_test))
}

async fn llm_test(Json(body): Json<Value>) -> impl IntoResponse {
    let client = match LlmClient::from_env() {
        Ok(client) => client,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: format!("failed to init llm client: {err}"),
                }),
            )
                .into_response();
        }
    };

    match client.forward_chat_completion(body).await {
        Ok(raw) => (StatusCode::OK, Json(raw)).into_response(),
        Err(err) => {
            (
                StatusCode::BAD_GATEWAY,
                Json(ErrorResponse {
                    error: err.to_string(),
                }),
            )
                .into_response()
        }
    }
}
