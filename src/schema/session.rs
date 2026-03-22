use serde::Serialize;

#[derive(Serialize)]
pub struct SessionListItem {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize)]
pub struct SessionListResponse {
    pub items: Vec<SessionListItem>,
    pub has_more: bool,
    pub count: i64,
}
