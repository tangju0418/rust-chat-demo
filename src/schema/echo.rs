use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct EchoResponse {
    pub echo: String,
    pub time: DateTime<Utc>,
}
