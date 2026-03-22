mod echo;
mod llm_test;

use axum::Router;

pub fn router() -> Router {
    Router::new().merge(echo::router()).merge(llm_test::router())
}
