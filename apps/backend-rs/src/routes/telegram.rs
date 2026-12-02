//! TODO: porta de routes/telegram.ts (ver PORTING.md).
use axum::Router;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
}

/// Rotas `/bot/*` do passe de vínculo (protegidas por `BotKey`), mescladas ao roteador de `bot`.
pub fn bot_router() -> Router<AppState> {
    Router::new()
}
