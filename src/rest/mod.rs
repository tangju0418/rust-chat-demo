mod chat;
mod echo;
mod llm_test;
mod session;

use axum::Router;
use sqlx::SqlitePool;
use std::sync::Arc;

pub fn router() -> Router<Arc<SqlitePool>> {
    Router::new()
        .merge(chat::router())
        .merge(echo::router())
        .merge(llm_test::router())
        .merge(session::router())
}
