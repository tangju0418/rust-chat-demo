use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use sqlx::{Row, SqlitePool};

use crate::schema::common::ErrorResponse;
use crate::schema::message::MessageItem;
use crate::schema::session::SessionListItem;

pub fn router() -> Router<Arc<SqlitePool>> {
    Router::new()
        .route("/api/sessions", get(list_sessions))
        .route(
            "/api/sessions/{id}/messages",
            get(get_session_messages),
        )
        .route("/api/sessions/{id}", delete(delete_session))
}

#[derive(Deserialize, Default)]
struct ListSessionsQuery {
    keyword: Option<String>,
}

async fn list_sessions(
    State(pool): State<Arc<SqlitePool>>,
    Query(query): Query<ListSessionsQuery>,
) -> impl IntoResponse {
    let keyword = query
        .keyword
        .unwrap_or_default()
        .trim()
        .to_string();

    let rows = match if keyword.is_empty() {
        sqlx::query(
            "SELECT id, title, created_at, updated_at
             FROM sessions
             ORDER BY updated_at DESC
             LIMIT 20",
        )
        .fetch_all(pool.as_ref())
        .await
    } else {
        let pattern = format!("%{keyword}%");
        sqlx::query(
            "SELECT id, title, created_at, updated_at
             FROM sessions
             WHERE title LIKE ? COLLATE NOCASE
             ORDER BY updated_at DESC
             LIMIT 20",
        )
        .bind(pattern)
        .fetch_all(pool.as_ref())
        .await
    } {
        Ok(rows) => rows,
        Err(err) => return internal_error(format!("failed to list sessions: {err}")).into_response(),
    };

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let item = match map_session_row(&row) {
            Ok(item) => item,
            Err(err) => return internal_error(format!("failed to decode session row: {err}")).into_response(),
        };
        items.push(item);
    }

    (StatusCode::OK, Json(items)).into_response()
}

async fn get_session_messages(
    State(pool): State<Arc<SqlitePool>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let exists = match sqlx::query("SELECT 1 FROM sessions WHERE id = ? LIMIT 1")
        .bind(&id)
        .fetch_optional(pool.as_ref())
        .await
    {
        Ok(exists) => exists.is_some(),
        Err(err) => {
            return internal_error(format!("failed to query session: {err}")).into_response()
        }
    };

    if !exists {
        return not_found(format!("session not found: {id}")).into_response();
    }

    let rows = match sqlx::query(
        "SELECT id, session_id, role, content, created_at
         FROM (
             SELECT id, session_id, role, content, created_at
             FROM messages
             WHERE session_id = ?
             ORDER BY created_at DESC, id DESC
             LIMIT 10
         ) latest
         ORDER BY created_at ASC, id ASC",
    )
    .bind(&id)
    .fetch_all(pool.as_ref())
    .await
    {
        Ok(rows) => rows,
        Err(err) => return internal_error(format!("failed to list messages: {err}")).into_response(),
    };

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let item = match map_message_row(&row) {
            Ok(item) => item,
            Err(err) => return internal_error(format!("failed to decode message row: {err}")).into_response(),
        };
        items.push(item);
    }

    (StatusCode::OK, Json(items)).into_response()
}

async fn delete_session(
    State(pool): State<Arc<SqlitePool>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = match sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind(&id)
        .execute(pool.as_ref())
        .await
    {
        Ok(result) => result,
        Err(err) => {
            return internal_error(format!("failed to delete session: {err}")).into_response()
        }
    };

    if result.rows_affected() == 0 {
        return not_found(format!("session not found: {id}")).into_response();
    }

    StatusCode::NO_CONTENT.into_response()
}

fn map_session_row(row: &sqlx::sqlite::SqliteRow) -> Result<SessionListItem, sqlx::Error> {
    Ok(SessionListItem {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

fn map_message_row(row: &sqlx::sqlite::SqliteRow) -> Result<MessageItem, sqlx::Error> {
    Ok(MessageItem {
        id: row.try_get("id")?,
        session_id: row.try_get("session_id")?,
        role: row.try_get("role")?,
        content: row.try_get("content")?,
        created_at: row.try_get("created_at")?,
    })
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
