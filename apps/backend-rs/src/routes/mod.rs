//! Monta o roteador `/api` (porta de `routes/index.ts`). Cada módulo exporta `router()`.
use axum::Router;

use crate::state::AppState;

pub mod accounts;
pub mod agente;
pub mod auth;
pub mod bot;
pub mod calendar;
pub mod categories;
pub mod clientes;
pub mod dashboard;
pub mod empresas;
pub mod investments;
pub mod loans;
pub mod perfil;
pub mod push;
pub mod shares;
pub mod subscriptions;
pub mod telegram;
pub mod transactions;
pub mod users;
pub mod voice_entries;

pub fn api_router() -> Router<AppState> {
    Router::new()
        .nest("/auth", auth::router())
        .nest("/users", users::router())
        .nest("/categories", categories::router())
        .nest("/accounts", accounts::router())
        .nest("/empresas", empresas::router())
        .nest("/transactions", transactions::router())
        .nest("/subscriptions", subscriptions::router())
        .nest("/investments", investments::router())
        .nest("/loans", loans::router())
        .nest("/dashboard", dashboard::router())
        .nest("/shares", shares::router())
        // `/bot` tem dois roteadores (telegram::bot_router com BotKey + bot::router): o módulo `bot` expõe os dois mesclados.
        .nest("/bot", bot::router().merge(telegram::bot_router()))
        .nest("/calendar", calendar::router())
        .nest("/push", push::router())
        .nest("/telegram", telegram::router())
        .nest("/agente", agente::router())
        .nest("/perfil", perfil::router())
        .nest("/clientes", clientes::router())
        .nest("/voice-entries", voice_entries::router())
}
