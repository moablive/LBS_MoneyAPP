//! Autenticação: porta de `middleware/auth.ts`, `middleware/consumers.ts`, `middleware/rede.ts`
//! e `lib/hubAuthServer.ts`.
//!
//! Extratores prontos para as rotas:
//! - `AuthUser`      = `requireAuth` (JWT do LoginHUB, ou bot legado com `x-api-key` + `x-user-id`)
//! - `BotKey`        = `requireBotKey` (só a chave de serviço, sem usuário)
//! - `auth_or_consumer(parts, state, &["calendar.read"])` = `authOrConsumer(...)`
//! - `somente_consumidor(parts, state, &["perfil.foto"])` = `somenteConsumidor(...)`
use std::time::{Duration, Instant};

use axum::{
    extract::FromRequestParts,
    http::{request::Parts, HeaderMap, StatusCode},
    Json,
};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde_json::{json, Value};

use crate::{
    config::Config,
    error::{AppError, AppResult},
    state::AppState,
};

#[derive(Clone, Debug)]
pub struct AuthUser {
    pub loginhub_id: i32,
    pub email: String,
    /// Preenchido quando quem chamou foi um consumidor de serviço (não o usuário web).
    pub consumer: Option<ConsumerInfo>,
}

#[derive(Clone, Debug)]
pub struct ConsumerInfo {
    pub id: String,
    pub scopes: Vec<String>,
}

pub struct HubError {
    pub status: u16,
    pub code: &'static str,
    pub message: &'static str,
}

impl From<HubError> for AppError {
    fn from(e: HubError) -> Self {
        AppError::Json(
            StatusCode::from_u16(e.status).unwrap_or(StatusCode::UNAUTHORIZED),
            json!({ "error": e.code, "message": e.message }),
        )
    }
}

/// A requisição veio pela borda pública (nginx do front carimba esses headers)?
pub fn veio_da_borda_publica(h: &HeaderMap) -> bool {
    h.contains_key("x-forwarded-for") || h.contains_key("x-real-ip")
}

pub fn bearer(h: &HeaderMap) -> Option<String> {
    let v = h.get("authorization")?.to_str().ok()?;
    let t = v.strip_prefix("Bearer ")?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn header_str<'a>(h: &'a HeaderMap, nome: &str) -> Option<&'a str> {
    h.get(nome).and_then(|v| v.to_str().ok())
}

/// `verifyHubToken`: assinatura + recusa de passes de etapa única + tenant. Devolve o payload cru.
pub fn verify_hub_token(token: &str, cfg: &Config) -> Result<Value, HubError> {
    let mut v = Validation::new(Algorithm::HS256);
    v.leeway = 0;
    v.required_spec_claims.clear();
    v.validate_aud = false;
    let chave = DecodingKey::from_secret(cfg.jwt_secret.as_bytes())
        .map_err(|_| HubError { status: 500, code: "CONFIG_AUSENTE", message: "JWT_SECRET inválido neste serviço." })?;
    let payload: Value = decode::<Value>(token, &chave, &v)
        .map(|d| d.claims)
        .map_err(|e| match e.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => HubError {
                status: 401,
                code: "TOKEN_EXPIRADO",
                message: "Sessão expirada. Faça login novamente.",
            },
            _ => HubError { status: 401, code: "TOKEN_INVALIDO", message: "Token inválido." },
        })?;

    if payload.get("action").map(|a| !a.is_null() && a != &json!("") && a != &json!(false)).unwrap_or(false) {
        return Err(HubError {
            status: 401,
            code: "TOKEN_NAO_E_SESSAO",
            message: "Este token serve a uma etapa do login, não à sessão. Conclua o login.",
        });
    }
    if payload.get("sub").map(|s| s.is_null()).unwrap_or(true) {
        return Err(HubError { status: 401, code: "TOKEN_INVALIDO", message: "Token sem identificação de usuário." });
    }
    let do_token = match payload.get("app_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(o) => Some(o.to_string()),
    };
    if do_token.as_deref() != Some(cfg.loginhub_app_id.as_str()) {
        return Err(HubError { status: 403, code: "TENANT_INVALIDO", message: "Este acesso não pertence a este sistema." });
    }
    Ok(payload)
}

pub fn sub_de(payload: &Value) -> Option<i32> {
    match payload.get("sub")? {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_i64().map(|n| n as i32),
        _ => None,
    }
}

/// Piso de sessão do hub (revogação). Falha ABERTA: se o hub não responder, aceita.
async fn sessao_revogada(state: &AppState, token: &str, payload: &Value) -> bool {
    let (Some(sub), Some(iat)) = (payload.get("sub").map(|s| s.to_string().trim_matches('"').to_string()), payload.get("iat").and_then(Value::as_i64)) else {
        return false;
    };
    {
        let cache = state.piso_cache.lock().await;
        if let Some((piso, expira)) = cache.get(&sub) {
            if *expira > Instant::now() {
                return piso.map(|p| iat < p).unwrap_or(false);
            }
        }
    }
    let url = format!("{}/auth/session-floor", state.cfg.loginhub_api_url.trim_end_matches('/'));
    let piso = async {
        let r = state.http.get(url).bearer_auth(token).timeout(Duration::from_secs(5)).send().await.ok()?;
        if !r.status().is_success() {
            return None;
        }
        let corpo: Value = r.json().await.ok()?;
        let s = corpo.get("piso")?.as_str()?;
        chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp())
    }
    .await;
    if piso.is_some() || true {
        // Cacheia também a resposta "sem piso"; só não cacheia quando o hub falhou (None por erro é indistinguível aqui — ok, 60 s).
        state.piso_cache.lock().await.insert(sub, (piso, Instant::now() + Duration::from_secs(60)));
    }
    piso.map(|p| iat < p).unwrap_or(false)
}

fn x_user_id(h: &HeaderMap) -> Option<i32> {
    let v = header_str(h, "x-user-id")?.trim();
    if v.is_empty() {
        return None;
    }
    v.parse::<f64>().ok().filter(|n| n.is_finite())?;
    // parseInt: a parte inteira
    v.split('.').next()?.parse().ok()
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let cfg = &state.cfg;
        let h = &parts.headers;
        // 1) Bot de confiança (legado): x-api-key + x-user-id.
        if cfg.allow_legacy_bot_delegation {
            if let Some(k) = header_str(h, "x-api-key") {
                if k == cfg.bot_service_key {
                    if veio_da_borda_publica(h) && !cfg.trust_edge_service_key {
                        return Err(AppError::unauthorized());
                    }
                    let Some(id) = x_user_id(h) else { return Err(AppError::unauthorized()) };
                    return Ok(AuthUser { loginhub_id: id, email: String::new(), consumer: None });
                }
            }
        }
        // 2) Usuário web, token do LoginHUB.
        let Some(token) = bearer(h) else { return Err(AppError::unauthorized()) };
        let payload = verify_hub_token(&token, cfg)?;
        if sessao_revogada(state, &token, &payload).await {
            return Err(AppError::Json(
                StatusCode::UNAUTHORIZED,
                json!({ "error": "SESSAO_REVOGADA", "message": "Sua sessao foi encerrada. Entre novamente." }),
            ));
        }
        let email = payload.get("email").and_then(Value::as_str).unwrap_or("");
        if email.is_empty() {
            return Err(AppError::unauthorized());
        }
        let Some(id) = sub_de(&payload) else { return Err(AppError::unauthorized()) };
        Ok(AuthUser { loginhub_id: id, email: email.to_string(), consumer: None })
    }
}

/// `requireBotKey`: só a chave de serviço (rotas `/bot/*` que não agem por um usuário só).
pub struct BotKey;

impl FromRequestParts<AppState> for BotKey {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let h = &parts.headers;
        if veio_da_borda_publica(h) && !state.cfg.trust_edge_service_key {
            return Err(AppError::unauthorized());
        }
        match header_str(h, "x-api-key") {
            Some(k) if k == state.cfg.bot_service_key => Ok(Self),
            _ => Err(AppError::unauthorized()),
        }
    }
}

// ---------------------------------------------------------------- consumidores de serviço

struct Consumer {
    id: String,
    secret: String,
    scopes: Vec<String>,
}

pub const ESCOPOS_CONSELHO_FINANCEIRO: [&str; 2] = ["financas.read", "financas.lancar-pendente"];
pub const ESCOPOS_OMEGASHELL: [&str; 1] = ["perfil.foto"];

fn consumidores(cfg: &Config) -> Vec<Consumer> {
    let mut lista: Vec<Consumer> = match cfg.moneyapp_consumers.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => vec![Consumer {
            id: "internal".into(),
            secret: cfg.bot_service_key.clone(),
            scopes: vec!["calendar.read".into(), "receipt.read".into(), "perfil.foto".into()],
        }],
        Some(bruto) => bruto
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|seg| {
                let mut p = seg.splitn(3, ':');
                let id = p.next()?.trim().to_string();
                let secret = p.next().unwrap_or("").trim().to_string();
                let scopes = p.next().unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                (!id.is_empty() && !secret.is_empty()).then_some(Consumer { id, secret, scopes })
            })
            .collect(),
    };
    if let Some(k) = &cfg.conselho_key {
        lista.push(Consumer {
            id: "conselho-financeiro".into(),
            secret: k.clone(),
            scopes: ESCOPOS_CONSELHO_FINANCEIRO.iter().map(|s| s.to_string()).collect(),
        });
    }
    if let Some(k) = &cfg.omegashell_key {
        lista.push(Consumer {
            id: "omegashell".into(),
            secret: k.clone(),
            scopes: ESCOPOS_OMEGASHELL.iter().map(|s| s.to_string()).collect(),
        });
    }
    lista
}

/// A conta consente ser lida pelo consumidor? (`user_settings.settings.leitoresExternos`)
async fn conta_consente(state: &AppState, loginhub_id: i32, consumer_id: &str) -> AppResult<bool> {
    let row: Option<(Value,)> = sqlx::query_as("select settings from user_settings where loginhub_id = $1")
        .bind(loginhub_id)
        .fetch_optional(&state.db)
        .await?;
    Ok(row
        .and_then(|(s,)| s.get("leitoresExternos").and_then(Value::as_array).map(|a| a.iter().any(|x| x == consumer_id)))
        .unwrap_or(false))
}

async fn resolver_consumidor(parts: &Parts, state: &AppState, escopos: &[&str]) -> AppResult<(Consumer, i32)> {
    let h = &parts.headers;
    let Some(api_key) = header_str(h, "x-api-key").filter(|k| !k.is_empty()) else { return Err(AppError::unauthorized()) };
    if veio_da_borda_publica(h) && !state.cfg.trust_edge_service_key {
        return Err(AppError::unauthorized());
    }
    let Some(consumer) = consumidores(&state.cfg).into_iter().find(|c| c.secret == api_key) else {
        return Err(AppError::unauthorized());
    };
    if !escopos.iter().all(|s| consumer.scopes.iter().any(|c| c == s)) {
        return Err(AppError::forbidden("forbidden_scope"));
    }
    let Some(id) = x_user_id(h) else { return Err(AppError::unauthorized()) };
    Ok((consumer, id))
}

/// `authOrConsumer(...escopos)`: sem `x-api-key` cai no `AuthUser`; com ela exige consumidor conhecido + escopo.
pub async fn auth_or_consumer(parts: &mut Parts, state: &AppState, escopos: &[&str]) -> AppResult<AuthUser> {
    if header_str(&parts.headers, "x-api-key").map(|k| k.is_empty()).unwrap_or(true) {
        return AuthUser::from_request_parts(parts, state).await;
    }
    let (consumer, id) = resolver_consumidor(parts, state, escopos).await?;
    if !conta_consente(state, id, &consumer.id).await? {
        if !state.cfg.enforce_consumer_consent {
            tracing::warn!(
                "[consumers] leitura cross-app sem consentimento: consumer={} loginhubId={id} (permitida; ENFORCE_CONSUMER_CONSENT desligado)",
                consumer.id
            );
        } else {
            return Err(AppError::forbidden("forbidden"));
        }
    }
    Ok(AuthUser { loginhub_id: id, email: String::new(), consumer: Some(ConsumerInfo { id: consumer.id, scopes: consumer.scopes }) })
}

/// `somenteConsumidor(...escopos)`: nunca cai para sessão de usuário; sempre exige consentimento.
pub async fn somente_consumidor(parts: &mut Parts, state: &AppState, escopos: &[&str]) -> AppResult<AuthUser> {
    let (consumer, id) = resolver_consumidor(parts, state, escopos).await?;
    if !conta_consente(state, id, &consumer.id).await? {
        return Err(AppError::forbidden("sem_consentimento"));
    }
    Ok(AuthUser { loginhub_id: id, email: String::new(), consumer: Some(ConsumerInfo { id: consumer.id, scopes: consumer.scopes }) })
}

/// Resposta JSON simples de status (atalho usado em rotas).
pub fn json_status(status: StatusCode, v: Value) -> (StatusCode, Json<Value>) {
    (status, Json(v))
}
