//! Porta de `routes/push.ts`: assinaturas de Web Push (VAPID).
//! Comportamento seguro: o Node derruba o processo na subida se `VAPID_SUBJECT` não for URL/`mailto:`; aqui
//! um VAPID inválido deixa o push "não configurado" (503 `push_not_configured`) e o resto da API segue de pé.
use std::time::Duration;

use axum::{body::Bytes, extract::State, http::StatusCode, routing::{get, post}, Json, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use web_push::{ContentEncoding, IsahcWebPushClient, SubscriptionInfo, VapidSignatureBuilder, WebPushClient, WebPushMessageBuilder};

use crate::{
    auth::AuthUser,
    config::Config,
    error::{AppError, AppResult},
    services::corpo::valor_ou_vazio,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/public-key", get(chave_publica)).route("/subscribe", post(assinar)).route("/unsubscribe", post(cancelar))
}

struct Vapid<'a> {
    publica: &'a str,
    privada: &'a str,
    subject: &'a str,
}

/// VAPID completo e válido (chaves base64url de 65/32 bytes, subject `mailto:` ou URL), senão `None`.
fn vapid(cfg: &Config) -> Option<Vapid<'_>> {
    let (publica, privada) = (cfg.vapid_public_key.as_deref()?, cfg.vapid_private_key.as_deref()?);
    let tamanho = |s: &str| URL_SAFE_NO_PAD.decode(s).map(|b| b.len()).unwrap_or(0);
    let subject = cfg.vapid_subject.as_str();
    let subject_ok = subject.starts_with("mailto:") || reqwest::Url::parse(subject).is_ok();
    if tamanho(publica) != 65 || tamanho(privada) != 32 || !subject_ok {
        tracing::error!("push: VAPID inválido (chaves ou VAPID_SUBJECT); push desligado");
        return None;
    }
    Some(Vapid { publica, privada, subject })
}

fn exigir_configurado(cfg: &Config) -> AppResult<Vapid<'_>> {
    vapid(cfg).ok_or_else(|| AppError::code(StatusCode::SERVICE_UNAVAILABLE, "push_not_configured"))
}

async fn chave_publica(State(st): State<AppState>, _user: AuthUser) -> AppResult<Json<Value>> {
    let v = exigir_configurado(&st.cfg)?;
    Ok(Json(json!({ "publicKey": v.publica })))
}

/// `z.string().url()` aproximado: precisa parsear como URL absoluta.
fn url_valida(s: &str) -> bool {
    reqwest::Url::parse(s).is_ok()
}

fn texto<'a>(v: &'a Value, caminho: &[&str]) -> Option<&'a str> {
    caminho.iter().try_fold(v, |acc, k| acc.get(k))?.as_str()
}

async fn enviar_confirmacao(v: &Vapid<'_>, endpoint: &str, p256dh: &str, auth: &str) -> anyhow::Result<()> {
    let info = SubscriptionInfo::new(endpoint, p256dh, auth);
    let mut assinatura = VapidSignatureBuilder::from_base64(v.privada, &info)?;
    assinatura.add_claim("sub", v.subject);
    let payload = json!({ "title": "MoneyAPP", "body": "🔔 Notificações ativadas neste aparelho!", "url": "/" }).to_string();
    let mut msg = WebPushMessageBuilder::new(&info);
    msg.set_payload(ContentEncoding::Aes128Gcm, payload.as_bytes());
    msg.set_vapid_signature(assinatura.build()?);
    let cliente = IsahcWebPushClient::new()?;
    tokio::time::timeout(Duration::from_secs(15), cliente.send(msg.build()?)).await??;
    Ok(())
}

async fn assinar(State(st): State<AppState>, user: AuthUser, body: Bytes) -> AppResult<(StatusCode, Json<Value>)> {
    let v = exigir_configurado(&st.cfg)?;
    let corpo = valor_ou_vazio(&body)?;
    let (Some(endpoint), Some(p256dh), Some(auth)) =
        (texto(&corpo, &["endpoint"]).filter(|e| url_valida(e)), texto(&corpo, &["keys", "p256dh"]), texto(&corpo, &["keys", "auth"]))
    else {
        return Err(AppError::validation("endpoint (URL) e keys.p256dh/keys.auth são obrigatórios"));
    };
    let id: String = uuid::Uuid::new_v4().to_string().chars().take(8).collect();
    sqlx::query(
        "insert into push_subscriptions (id, loginhub_id, endpoint, p256dh, auth) values ($1, $2, $3, $4, $5)
         on conflict (endpoint) do update set loginhub_id = excluded.loginhub_id, p256dh = excluded.p256dh, auth = excluded.auth",
    )
    .bind(id)
    .bind(user.loginhub_id)
    .bind(endpoint)
    .bind(p256dh)
    .bind(auth)
    .execute(&st.db)
    .await?;

    // Push de confirmação: falha só vai para o log (a assinatura já foi gravada).
    if let Err(e) = enviar_confirmacao(&v, endpoint, p256dh, auth).await {
        tracing::error!("Falha ao enviar push de confirmação: {e:#}");
    }
    Ok((StatusCode::CREATED, Json(json!({ "ok": true }))))
}

async fn cancelar(State(st): State<AppState>, user: AuthUser, body: Bytes) -> AppResult<StatusCode> {
    exigir_configurado(&st.cfg)?;
    let corpo = valor_ou_vazio(&body)?;
    let Some(endpoint) = texto(&corpo, &["endpoint"]).filter(|e| url_valida(e)) else {
        return Err(AppError::validation("endpoint (URL) é obrigatório"));
    };
    sqlx::query("delete from push_subscriptions where endpoint = $1 and loginhub_id = $2")
        .bind(endpoint)
        .bind(user.loginhub_id)
        .execute(&st.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
