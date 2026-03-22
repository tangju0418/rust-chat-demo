use axum::Router;
use sqlx::SqlitePool;
use std::sync::Arc;

use crate::rest;

pub fn app(pool: Arc<SqlitePool>) -> Router {
    rest::router().with_state(pool)
}
