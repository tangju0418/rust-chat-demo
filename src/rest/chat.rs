use std::sync::Arc;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::infra::llm::{ChatMessage, LlmClient};
use crate::schema::common::ErrorResponse;

const DEFAULT_SESSION_TITLE: &str = "新对话";
const TITLE_PROMPT: &str = "根据用户第一句话生成不超过20字的列表标题，无引号、无多余标点。";

pub fn router() -> Router<Arc<SqlitePool>> {
    Router::new().route("/api/chat", post(chat))
}

async fn chat(
    State(pool): State<Arc<SqlitePool>>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> impl IntoResponse {
    let client = match LlmClient::from_env() {
        Ok(client) => client,
        Err(err) => return internal_error(format!("failed to init llm client: {err}")).into_response(),
    };

    let messages_value = match body.get("messages").and_then(|value| value.as_array()) {
        Some(messages) if !messages.is_empty() => messages,
        _ => return bad_request("messages must be a non-empty array").into_response(),
    };

    let content = match extract_last_user_content(messages_value) {
        Some(content) if !content.trim().is_empty() => content.trim().to_string(),
        _ => return bad_request("messages must contain at least one user content").into_response(),
    };

    if body.get("model").is_none() {
        body["model"] = Value::String(client.config().model.clone());
    }
    if body.get("stream").is_none() {
        body["stream"] = Value::Bool(false);
    }
    if body.get("stream").and_then(|value| value.as_bool()) == Some(true) {
        return bad_request("stream=true is not supported yet").into_response();
    }

    let session_id_from_header = headers
        .get("session_id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let now = now_ms();
    let (session_id, is_new_session) = match session_id_from_header {
        Some(session_id) if !session_id.trim().is_empty() => {
            let exists = match sqlx::query("SELECT 1 FROM sessions WHERE id = ? LIMIT 1")
                .bind(&session_id)
                .fetch_optional(pool.as_ref())
                .await
            {
                Ok(exists) => exists.is_some(),
                Err(err) => {
                    return internal_error(format!("failed to query session: {err}")).into_response()
                }
            };
            if !exists {
                return not_found(format!("session not found: {session_id}")).into_response();
            }
            (session_id, false)
        }
        _ => (Uuid::new_v4().to_string(), true),
    };

    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(err) => return internal_error(format!("failed to open transaction: {err}")).into_response(),
    };

    if is_new_session {
        if let Err(err) = sqlx::query(
            "INSERT INTO sessions (id, title, created_at, updated_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&session_id)
        .bind(DEFAULT_SESSION_TITLE)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        {
            return internal_error(format!("failed to create session: {err}")).into_response();
        }
    }

    if let Err(err) = sqlx::query(
        "INSERT INTO messages (session_id, role, content, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&session_id)
    .bind("user")
    .bind(&content)
    .bind(now)
    .execute(&mut *tx)
    .await
    {
        return internal_error(format!("failed to insert user message: {err}")).into_response();
    }

    if let Err(err) = sqlx::query("UPDATE sessions SET updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(&session_id)
        .execute(&mut *tx)
        .await
    {
        return internal_error(format!("failed to touch session: {err}")).into_response();
    }

    if let Err(err) = tx.commit().await {
        return internal_error(format!("failed to commit user message: {err}")).into_response();
    }

    let mut upstream = match client.forward_chat_completion(body).await {
        Ok(raw) => raw,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(ErrorResponse {
                    error: err.to_string(),
                }),
            )
                .into_response()
        }
    };

    let reply = match extract_assistant_content(&upstream) {
        Some(reply) if !reply.is_empty() => reply,
        _ => {
            return internal_error("missing choices[0].message.content from upstream".to_string())
                .into_response()
        }
    };

    let assistant_time = now_ms();
    if let Err(err) = sqlx::query(
        "INSERT INTO messages (session_id, role, content, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&session_id)
    .bind("assistant")
    .bind(&reply)
    .bind(assistant_time)
    .execute(pool.as_ref())
    .await
    {
        return internal_error(format!("failed to insert assistant message: {err}")).into_response();
    }

    if let Err(err) = sqlx::query("UPDATE sessions SET updated_at = ? WHERE id = ?")
        .bind(assistant_time)
        .bind(&session_id)
        .execute(pool.as_ref())
        .await
    {
        return internal_error(format!("failed to update session timestamp: {err}")).into_response();
    }

    let title = if is_new_session {
        let generated = client
            .chat_completion(vec![
                ChatMessage::system(TITLE_PROMPT),
                ChatMessage::user(content.clone()),
            ])
            .await
            .ok()
            .map(|title| title.trim().replace('\n', " "))
            .filter(|title| !title.is_empty());

        if let Some(title) = generated {
            let title = title.chars().take(50).collect::<String>();
            let _ = sqlx::query("UPDATE sessions SET title = ? WHERE id = ?")
                .bind(&title)
                .bind(&session_id)
                .execute(pool.as_ref())
                .await;
            Some(title)
        } else {
            None
        }
    } else {
        None
    };

    let Some(object) = upstream.as_object_mut() else {
        return internal_error("upstream response is not a JSON object".to_string()).into_response();
    };
    object.insert("session_id".to_string(), Value::String(session_id));
    if let Some(title) = title {
        object.insert("session_title".to_string(), Value::String(title));
    }

    (StatusCode::OK, Json(upstream)).into_response()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn bad_request(message: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::BAD_REQUEST,
        Json(ErrorResponse {
            error: message.to_string(),
        }),
    )
}

fn internal_error(message: String) -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorResponse { error: message }),
    )
}

fn not_found(message: String) -> (StatusCode, Json<ErrorResponse>) {
    (StatusCode::NOT_FOUND, Json(ErrorResponse { error: message }))
}

fn extract_last_user_content(messages: &[Value]) -> Option<String> {
    messages
        .iter()
        .rev()
        .find(|message| message.get("role").and_then(|value| value.as_str()) == Some("user"))
        .and_then(|message| message.get("content"))
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

fn extract_assistant_content(value: &Value) -> Option<String> {
    value
        .get("choices")?
        .as_array()?
        .first()?
        .get("message")?
        .get("content")?
        .as_str()
        .map(str::to_owned)
}
