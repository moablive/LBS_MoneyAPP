//! Porta de `routes/auth.ts`.
use axum::{extract::State, http::HeaderMap, routing::post, Json, Router};
use serde_json::{json, Value};

use crate::{
    auth::{bearer, sub_de, verify_hub_token},
    error::{AppError, AppResult},
    services::categories::ensure_default_categories,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/bootstrap", post(bootstrap))
}

/// Provisiona o usuário local do MoneyAPP para quem já autenticou no LoginHUB.
async fn bootstrap(State(st): State<AppState>, headers: HeaderMap, body: Option<Json<Value>>) -> AppResult<Json<Value>> {
    let payload = bearer(&headers).and_then(|t| verify_hub_token(&t, &st.cfg).ok()).ok_or_else(AppError::unauthorized)?;
    let id = sub_de(&payload).ok_or_else(AppError::unauthorized)?;

    let existente: Option<(Value,)> = sqlx::query_as("select settings from user_settings where loginhub_id = $1")
        .bind(id)
        .fetch_optional(&st.db)
        .await?;
    let settings = match existente {
        Some((s,)) => s,
        None => {
            let (s,): (Value,) = sqlx::query_as("insert into user_settings (loginhub_id) values ($1) returning settings")
                .bind(id)
                .fetch_one(&st.db)
                .await?;
            ensure_default_categories(&st.db, id).await?;
            s
        }
    };
    let name = body.as_ref().and_then(|b| b.get("name")).and_then(Value::as_str).unwrap_or("");
    let email = payload.get("email").and_then(Value::as_str).unwrap_or("");
    Ok(Json(json!({ "id": id, "name": name, "email": email, "settings": settings })))
}
