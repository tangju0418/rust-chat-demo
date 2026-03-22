use axum::Router;
use sqlx::SqlitePool;
use std::sync::Arc;
use tower_http::services::{ServeDir, ServeFile};

use crate::rest;

pub fn app(pool: Arc<SqlitePool>) -> Router {
    rest::router()
        .route_service("/", ServeFile::new("static/index.html"))
        .nest_service("/static", ServeDir::new("static"))
        .with_state(pool)
}
