mod infra;
mod rest;
mod schema;
mod web;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    let pool = infra::db::init().await.expect("db init");
    let app = web::app(pool);
    let addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind");
    axum::serve(listener, app).await.expect("serve");
}
