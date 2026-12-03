//! Cliente HTTP do back-end do MoneyAPP (equivale a `utils/api.ts` e `vendor/api-client`).
//!
//! Duas identidades nas rotas de usuário (`/transactions`, `/categories`...):
//! - fase 2 (`HUB_DELEGATION_KEY`): pede ao LoginHUB um JWT curto de usuário
//!   (`POST /auth/service/delegate`) e repassa `Authorization: Bearer`;
//! - legado: `x-api-key: BOT_SERVICE_KEY` + `x-user-id`.
//!
//! As rotas `/bot/*` usam só `x-api-key`.

use crate::config::Config;
use reqwest::{Client, Method};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Erro de uma chamada ao back-end.
#[derive(Debug)]
pub struct ApiError {
    pub status: u16,
    pub body: Value,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTTP {}: {}", self.status, self.body)
    }
}

impl std::error::Error for ApiError {}

pub type ApiResult<T> = Result<T, anyhow::Error>;

/// Número a partir de JSON (aceita número ou string numérica, como o `Number()` do JS).
pub fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    }
}

/// Texto de um campo JSON (número vira texto, como em template literal).
pub fn texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub struct Api {
    cfg: Config,
    http: Client,
    tokens: Mutex<HashMap<String, (String, Instant)>>,
}

impl Api {
    pub fn new(cfg: Config) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(300))
            .build()
            .unwrap_or_else(|_| Client::new());
        Api { cfg, http, tokens: Mutex::new(HashMap::new()) }
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    // ---------------------------------------------------------------- rotas de usuário

    async fn token_delegado(&self, loginhub_id: &str) -> Option<String> {
        let chave = self.cfg.hub_delegation_key.as_ref()?;
        if let Ok(cache) = self.tokens.lock() {
            if let Some((tok, expira)) = cache.get(loginhub_id) {
                if *expira > Instant::now() + Duration::from_secs(15) {
                    return Some(tok.clone());
                }
            }
        }
        let url = format!("{}/auth/service/delegate", self.cfg.loginhub_api_url);
        let res = self
            .http
            .post(url)
            .header("x-service-key", chave)
            .json(&json!({ "userId": loginhub_id }))
            .send()
            .await;
        match res {
            Ok(r) if r.status().is_success() => {
                let dados: Value = r.json().await.ok()?;
                let tok = dados.get("token")?.as_str()?.to_string();
                let ttl = dados.get("expiresIn").map(num).filter(|n| n.is_finite()).unwrap_or(600.0);
                if let Ok(mut cache) = self.tokens.lock() {
                    cache.insert(loginhub_id.to_string(), (tok.clone(), Instant::now() + Duration::from_secs_f64(ttl)));
                }
                Some(tok)
            }
            Ok(r) => {
                tracing::error!("[bot] delegacao falhou ({}) para {loginhub_id}; usando legado", r.status().as_u16());
                None
            }
            Err(e) => {
                tracing::error!("[bot] erro ao obter token delegado; usando legado: {e}");
                None
            }
        }
    }

    async fn request(&self, method: Method, path: &str, loginhub_id: &str, body: Option<&Value>) -> ApiResult<Value> {
        let mut ja_tentou = false;
        loop {
            let token = self.token_delegado(loginhub_id).await;
            let mut rb = self.http.request(method.clone(), format!("{}{path}", self.cfg.backend_url));
            rb = match &token {
                Some(t) => rb.header("Authorization", format!("Bearer {t}")),
                None => rb.header("x-api-key", &self.cfg.bot_service_key).header("x-user-id", loginhub_id),
            };
            if let Some(b) = body {
                rb = rb.json(b);
            }
            let res = rb.send().await?;
            let status = res.status();
            // Token delegado pode ter expirado na janela: invalida e tenta uma vez.
            if status.as_u16() == 401 && token.is_some() && !ja_tentou {
                if let Ok(mut c) = self.tokens.lock() {
                    c.remove(loginhub_id);
                }
                ja_tentou = true;
                continue;
            }
            if !status.is_success() {
                let corpo: Value = res.json().await.unwrap_or(Value::Null);
                return Err(anyhow::anyhow!("HTTP {}: {}", status.as_u16(), corpo));
            }
            if status.as_u16() == 204 {
                return Ok(Value::Null);
            }
            return Ok(res.json().await?);
        }
    }

    pub async fn get(&self, path: &str, id: &str) -> ApiResult<Value> {
        self.request(Method::GET, path, id, None).await
    }
    pub async fn post(&self, path: &str, id: &str, body: &Value) -> ApiResult<Value> {
        self.request(Method::POST, path, id, Some(body)).await
    }
    pub async fn patch(&self, path: &str, id: &str, body: &Value) -> ApiResult<Value> {
        self.request(Method::PATCH, path, id, Some(body)).await
    }
    pub async fn delete(&self, path: &str, id: &str) -> ApiResult<Value> {
        self.request(Method::DELETE, path, id, None).await
    }

    // ---------------------------------------------------------------- rotas /bot/* (serviço)

    async fn bot_req(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
        let mut rb = self
            .http
            .request(method, format!("{}{path}", self.cfg.backend_url))
            .header("x-api-key", &self.cfg.bot_service_key);
        if let Some(b) = body {
            rb = rb.json(&b);
        }
        let res = rb.send().await.map_err(|e| ApiError { status: 0, body: json!({ "message": e.to_string() }) })?;
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            let corpo: Value = res.json().await.unwrap_or(Value::Null);
            return Err(ApiError { status, body: corpo });
        }
        res.json().await.map_err(|e| ApiError { status, body: json!({ "message": e.to_string() }) })
    }

    /// Troca o passe do deep link pelo vínculo `telegram_id -> loginhub_id`.
    pub async fn consumir_passe(&self, token: &str, telegram_id: &str) -> Result<Value, ApiError> {
        self.bot_req(Method::POST, "/bot/consume-link-token", Some(json!({ "token": token, "telegramId": telegram_id })))
            .await
    }

    /// `None` quando o Telegram não está vinculado (404).
    pub async fn user_id_by_telegram(&self, telegram_id: &str) -> Result<Option<String>, ApiError> {
        match self.bot_req(Method::GET, &format!("/bot/users/by-telegram/{telegram_id}"), None).await {
            Ok(v) => Ok(v.get("id").filter(|i| !i.is_null()).map(texto)),
            Err(e) if e.status == 404 => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn all_bot_users(&self) -> Result<Vec<Value>, ApiError> {
        let v = self.bot_req(Method::GET, "/bot/users/all", None).await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn summary_by_category(&self, id: &str, tipo: &str) -> Result<Vec<Value>, ApiError> {
        let v = self
            .bot_req(Method::GET, &format!("/bot/summaries/by-category?loginhubId={id}&type={tipo}"), None)
            .await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn transactions_by_category(&self, id: &str, categoria: &str) -> Result<Value, ApiError> {
        self.bot_req(Method::GET, &format!("/bot/categories/{categoria}/transactions?loginhubId={id}"), None)
            .await
    }

    pub async fn all_summaries(&self, id: &str) -> Result<Vec<Value>, ApiError> {
        let v = self.bot_req(Method::GET, &format!("/bot/summaries/all?loginhubId={id}"), None).await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn recent_without_receipt(&self, id: &str, limit: u32) -> Result<Vec<Value>, ApiError> {
        let v = self
            .bot_req(Method::GET, &format!("/bot/transactions/no-receipt?loginhubId={id}&limit={limit}"), None)
            .await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn dashboard_summary(&self, id: &str) -> Result<Value, ApiError> {
        self.bot_req(Method::GET, &format!("/bot/dashboard/summary?loginhubId={id}"), None).await
    }

    pub async fn accounts_summary(&self, id: &str) -> Result<Vec<Value>, ApiError> {
        let v = self.bot_req(Method::GET, &format!("/bot/dashboard/accounts?loginhubId={id}"), None).await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    pub async fn cards_summary(&self, id: &str) -> Result<Vec<Value>, ApiError> {
        let v = self.bot_req(Method::GET, &format!("/bot/dashboard/cards?loginhubId={id}"), None).await?;
        Ok(v.as_array().cloned().unwrap_or_default())
    }

    /// O `loginhubId` segue como o back-end o devolveu (número JSON quando numérico).
    pub async fn create_share_link(&self, id: &str, categoria: &str) -> Result<Value, ApiError> {
        let lid: Value = id.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::from(id));
        self.bot_req(Method::POST, "/bot/shares", Some(json!({ "loginhubId": lid, "categoryId": categoria })))
            .await
    }

    pub async fn loans_summary(&self, id: &str) -> Result<Value, ApiError> {
        self.bot_req(Method::GET, &format!("/bot/loans/summary?loginhubId={id}"), None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_aceita_string_e_numero() {
        assert_eq!(num(&json!("12.50")), 12.5);
        assert_eq!(num(&json!(3)), 3.0);
        assert_eq!(num(&Value::Null), 0.0);
        assert!(num(&json!("abc")).is_nan());
    }

    #[test]
    fn texto_de_numero() {
        assert_eq!(texto(&json!(12)), "12");
        assert_eq!(texto(&json!("x")), "x");
    }
}
