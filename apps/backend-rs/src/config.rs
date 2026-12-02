//! Configuração lida do ambiente (porta de `packages/services/src/config/env.ts`).
use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub loginhub_app_id: String,
    pub loginhub_api_url: String,
    pub bot_service_key: String,
    pub moneyapp_consumers: Option<String>,
    pub conselho_key: Option<String>,
    pub omegashell_key: Option<String>,
    pub allow_legacy_bot_delegation: bool,
    pub enforce_consumer_consent: bool,
    pub trust_edge_service_key: bool,
    pub telegram_bot_username: Option<String>,
    pub telegram_start_prefix: String,
    pub cors_origin: Vec<String>, // vazio = "*"
    pub max_receipt_bytes: usize,
    pub vapid_public_key: Option<String>,
    pub vapid_private_key: Option<String>,
    pub vapid_subject: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub ollama_text_model: String,
    pub app_version: String,
    pub app_build_date: Option<String>,
}

fn bool_env(nome: &str, padrao: bool) -> bool {
    match env::var(nome) {
        Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        Err(_) => padrao,
    }
}

fn opt(nome: &str) -> Option<String> {
    env::var(nome).ok().filter(|v| !v.is_empty())
}

fn req(nome: &str) -> anyhow::Result<String> {
    opt(nome).ok_or_else(|| anyhow::anyhow!("variável de ambiente ausente: {nome}"))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let jwt_secret = req("JWT_SECRET")?;
        anyhow::ensure!(jwt_secret.len() >= 32, "JWT_SECRET precisa de 32+ caracteres");
        let bot_service_key = req("BOT_SERVICE_KEY")?;
        anyhow::ensure!(bot_service_key.len() >= 32, "BOT_SERVICE_KEY precisa de 32+ caracteres");
        let cors = opt("CORS_ORIGIN").unwrap_or_else(|| "*".into());
        let cors_origin = if cors == "*" {
            vec![]
        } else {
            cors.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
        };
        Ok(Self {
            port: opt("PORT").and_then(|v| v.parse().ok()).unwrap_or(3000),
            database_url: req("DATABASE_URL")?,
            jwt_secret,
            loginhub_app_id: req("LOGINHUB_APP_ID")?,
            loginhub_api_url: opt("LOGINHUB_API_URL")
                .unwrap_or_else(|| "http://server_loginhub_backend:3000/api".into()),
            bot_service_key,
            moneyapp_consumers: opt("MONEYAPP_CONSUMERS"),
            conselho_key: opt("MONEYAPP_CONSELHO_KEY").filter(|k| k.len() >= 32),
            omegashell_key: opt("MONEYAPP_OMEGASHELL_KEY").filter(|k| k.len() >= 32),
            allow_legacy_bot_delegation: bool_env("ALLOW_LEGACY_BOT_DELEGATION", true),
            enforce_consumer_consent: bool_env("ENFORCE_CONSUMER_CONSENT", false),
            trust_edge_service_key: bool_env("TRUST_EDGE_SERVICE_KEY", false),
            telegram_bot_username: opt("TELEGRAM_BOT_USERNAME"),
            telegram_start_prefix: opt("TELEGRAM_START_PREFIX").unwrap_or_default(),
            cors_origin,
            max_receipt_bytes: opt("MAX_RECEIPT_BYTES").and_then(|v| v.parse().ok()).unwrap_or(5 * 1024 * 1024),
            vapid_public_key: opt("VAPID_PUBLIC_KEY"),
            vapid_private_key: opt("VAPID_PRIVATE_KEY"),
            vapid_subject: opt("VAPID_SUBJECT").unwrap_or_else(|| "mailto:admin@moneyapp.local".into()),
            ollama_url: opt("OLLAMA_URL").unwrap_or_else(|| "http://server_ollama:11434".into()),
            ollama_model: opt("OLLAMA_MODEL").unwrap_or_else(|| "qwen2.5vl:7b".into()),
            ollama_text_model: opt("OLLAMA_TEXT_MODEL").unwrap_or_else(|| "qwen2.5vl:7b".into()),
            app_version: opt("APP_VERSION").unwrap_or_else(|| "0.0.0".into()),
            app_build_date: opt("APP_BUILD_DATE"),
        })
    }
}
