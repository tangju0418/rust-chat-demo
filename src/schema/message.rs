use serde::Serialize;

#[derive(Serialize)]
pub struct MessageItem {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Serialize)]
pub struct MessageListResponse {
    pub items: Vec<MessageItem>,
    pub has_more: bool,
    pub count: i64,
}
