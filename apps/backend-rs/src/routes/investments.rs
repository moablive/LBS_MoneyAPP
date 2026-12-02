//! TODO: porta de routes/investments.ts (ver PORTING.md).
use axum::Router;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
}
