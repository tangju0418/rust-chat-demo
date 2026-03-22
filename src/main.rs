mod rest;
mod schema;
mod web;

#[tokio::main]
async fn main() {
    let app = web::app();
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000")
        .await
        .expect("bind");
    axum::serve(listener, app).await.expect("serve");
}
