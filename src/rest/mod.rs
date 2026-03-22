mod echo;

use axum::Router;

pub fn router() -> Router {
    Router::new().merge(echo::router())
}
