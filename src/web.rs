use axum::Router;

use crate::rest;

pub fn app() -> Router {
    rest::router()
}
