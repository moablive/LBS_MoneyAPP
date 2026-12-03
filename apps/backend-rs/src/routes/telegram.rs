//! Porta de `routes/telegram.ts`: vínculo do Telegram por passe de uso único (login híbrido).
//! `router()` = rotas do usuário autenticado (`/telegram`); `bot_router()` = consumo do passe pelo bot (`/bot`, `BotKey`).
use axum::{
    body::Bytes,
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{Duration, SecondsFormat, Utc};
use rand::RngExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    auth::{AuthUser, BotKey},
    error::{AppError, AppResult},
    services::corpo::valor_ou_vazio,
    state::AppState,
};

/// Janela curta de propósito: o passe atravessa um canal que guarda histórico.
const TTL_MINUTOS: i64 = 10;

pub fn router() -> Router<AppState> {
    Router::new().route("/link", get(ver_vinculo).delete(desvincular)).route("/link-token", post(emitir_passe))
}

/// Rotas `/bot/*` do passe de vínculo (protegidas por `BotKey`), mescladas ao roteador de `bot`.
pub fn bot_router() -> Router<AppState> {
    Router::new().route("/consume-link-token", post(consumir_passe))
}

fn hash(t: &str) -> String {
    hex::encode(Sha256::digest(t.as_bytes()))
}

/// `@` opcional no env — o deep link não aceita a arroba.
fn usuario_do_bot(st: &AppState) -> String {
    st.cfg.telegram_bot_username.as_deref().unwrap_or("").trim_start_matches('@').to_string()
}

/// Já existe Telegram vinculado a esta conta?
async fn ver_vinculo(State(st): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("select telegram_id from user_settings where loginhub_id = $1").bind(user.loginhub_id).fetch_optional(&st.db).await?;
    let bot = usuario_do_bot(&st);
    Ok(Json(json!({ "telegramId": row.and_then(|r| r.0), "bot": (!bot.is_empty()).then_some(bot) })))
}

/// Emite o passe e devolve o deep link pronto. Passes anteriores ainda não usados da conta são apagados.
async fn emitir_passe(State(st): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    let bot = usuario_do_bot(&st);
    if bot.is_empty() {
        return Err(AppError::Json(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "error": "CONFIG_AUSENTE", "message": "TELEGRAM_BOT_USERNAME nao esta configurado neste servico." }),
        ));
    }
    sqlx::query("delete from telegram_link_tokens where loginhub_id = $1 and usado_em is null").bind(user.loginhub_id).execute(&st.db).await?;

    // 32 bytes do CSPRNG em base64url (o payload do /start só aceita [A-Za-z0-9_-], até 64 caracteres).
    let bytes: [u8; 32] = rand::rng().random();
    let passe = URL_SAFE_NO_PAD.encode(bytes);
    let expira = Utc::now() + Duration::minutes(TTL_MINUTOS);
    sqlx::query("insert into telegram_link_tokens (token_hash, loginhub_id, expira_em) values ($1, $2, $3)")
        .bind(hash(&passe))
        .bind(user.loginhub_id)
        .bind(expira)
        .execute(&st.db)
        .await?;

    Ok(Json(json!({
        "deepLink": format!("https://t.me/{bot}?start={}{passe}", st.cfg.telegram_start_prefix),
        "bot": bot,
        "expiresIn": TTL_MINUTOS * 60,
        "expiraEm": expira.to_rfc3339_opts(SecondsFormat::Millis, true),
    })))
}

/// Desfaz o vínculo. O bot volta a não reconhecer aquele Telegram.
async fn desvincular(State(st): State<AppState>, user: AuthUser) -> AppResult<Json<Value>> {
    sqlx::query("update user_settings set telegram_id = null where loginhub_id = $1").bind(user.loginhub_id).execute(&st.db).await?;
    Ok(Json(json!({ "telegramId": null })))
}

fn passe_invalido() -> AppError {
    AppError::Json(
        StatusCode::UNAUTHORIZED,
        json!({ "error": "PASSE_INVALIDO", "message": "Este link de vinculo nao vale mais. Gere outro no app." }),
    )
}

/// Consumo do passe — chamado pelo BOT, com a chave de serviço.
async fn consumir_passe(State(st): State<AppState>, _chave: BotKey, body: Bytes) -> AppResult<Json<Value>> {
    let corpo = valor_ou_vazio(&body)?;
    let texto = |k: &str| corpo.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    let (Some(token), Some(telegram_id)) = (texto("token"), texto("telegramId")) else {
        return Err(AppError::Json(
            StatusCode::BAD_REQUEST,
            json!({ "error": "DADOS_INCOMPLETOS", "message": "token e telegramId sao obrigatorios." }),
        ));
    };
    let agora = Utc::now();

    // Limpeza oportunista: passe vencido não serve para nada.
    sqlx::query("delete from telegram_link_tokens where expira_em < $1").bind(agora).execute(&st.db).await?;

    let linha: Option<(String, i32)> = sqlx::query_as(
        "select token_hash, loginhub_id from telegram_link_tokens where token_hash = $1 and usado_em is null and expira_em > $2",
    )
    .bind(hash(&token))
    .bind(agora)
    .fetch_optional(&st.db)
    .await?;
    // Uma mensagem só para inexistente, expirado e já usado.
    let Some((token_hash, loginhub_id)) = linha else { return Err(passe_invalido()) };

    // Marca ANTES de vincular; zero linhas = outra requisição consumiu no meio (uso único).
    let marcado = sqlx::query("update telegram_link_tokens set usado_em = $2 where token_hash = $1 and usado_em is null")
        .bind(&token_hash)
        .bind(agora)
        .execute(&st.db)
        .await?;
    if marcado.rows_affected() == 0 {
        return Err(passe_invalido());
    }

    // `telegram_id` tem UNIQUE próprio: solta o vínculo antigo deste Telegram antes de gravar o novo.
    sqlx::query("delete from user_settings where telegram_id = $1 and loginhub_id <> $2").bind(&telegram_id).bind(loginhub_id).execute(&st.db).await?;
    sqlx::query(
        "insert into user_settings (loginhub_id, telegram_id) values ($1, $2)
         on conflict (loginhub_id) do update set telegram_id = excluded.telegram_id",
    )
    .bind(loginhub_id)
    .bind(&telegram_id)
    .execute(&st.db)
    .await?;

    Ok(Json(json!({ "loginhubId": loginhub_id, "telegramId": telegram_id })))
}
