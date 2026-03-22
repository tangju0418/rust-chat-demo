use std::sync::Arc;
use std::collections::HashMap;

use axum::extract::Query;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use sqlx::SqlitePool;

use crate::schema::echo::EchoResponse;

pub fn router() -> Router<Arc<SqlitePool>> {
    Router::new().route("/echo", get(echo))
}

async fn echo(Query(params): Query<HashMap<String, String>>) -> Json<EchoResponse> {
    let echo = params.get("msg").cloned().unwrap_or_default();
    Json(EchoResponse {
        echo,
        time: Utc::now(),
    })
}
