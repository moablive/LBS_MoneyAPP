//! Configuração do bot lida do ambiente (equivale ao `config.ts` com zod).

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub telegram_bot_token: String,
    pub backend_url: String,
    pub loginhub_api_url: String,
    pub bot_service_key: String,
    pub hub_delegation_key: Option<String>,
    pub ollama_url: String,
    pub ollama_model: String,
    pub groq_api_key: String,
    /// Endpoint de transcrição (padrão: Groq; mudar só em teste).
    pub groq_url: String,
    pub omniroute_url: String,
    pub omniroute_api_key: String,
    pub omniroute_text_model: String,
    /// Modo hub (Moabinho IA): segredo do gateway; vazio = faz long-polling.
    pub gateway_secret: String,
    pub gateway_port: u16,
    /// Só para testes: aponta o bot para um servidor falso da API do Telegram.
    pub telegram_api_url: Option<String>,
    /// Arquivo das notificações desativadas (padrão `disabled-notifications.json` no cwd).
    pub disabled_notifications_file: String,
}

fn var(nome: &str) -> Option<String> {
    env::var(nome).ok().filter(|v| !v.is_empty())
}

fn url_valida(nome: &str, valor: &str) -> Result<(), String> {
    reqwest::Url::parse(valor)
        .map(|_| ())
        .map_err(|_| format!("{nome}: URL inválida"))
}

impl Config {
    /// Lê e valida o ambiente; devolve a lista de problemas (como o `safeParse` do zod).
    pub fn from_env() -> Result<Config, Vec<String>> {
        let mut erros: Vec<String> = Vec::new();
        let mut obrigatoria = |nome: &str, min: usize| -> String {
            match var(nome) {
                Some(v) if v.len() >= min => v,
                Some(_) => {
                    erros.push(format!("{nome}: precisa de pelo menos {min} caracteres"));
                    String::new()
                }
                None => {
                    erros.push(format!("{nome}: obrigatória"));
                    String::new()
                }
            }
        };
        let telegram_bot_token = obrigatoria("TELEGRAM_BOT_TOKEN", 1);
        let loginhub_api_url = obrigatoria("LOGINHUB_API_URL", 1);
        let bot_service_key = obrigatoria("BOT_SERVICE_KEY", 32);
        let groq_api_key = obrigatoria("GROQ_API_KEY", 1);

        let backend_url = var("BACKEND_URL").unwrap_or_else(|| "http://localhost:3000".into());
        let ollama_url = var("OLLAMA_URL").unwrap_or_else(|| "http://server_ollama:11434".into());
        for (n, v) in [
            ("BACKEND_URL", &backend_url),
            ("LOGINHUB_API_URL", &loginhub_api_url),
            ("OLLAMA_URL", &ollama_url),
        ] {
            if !v.is_empty() {
                if let Err(e) = url_valida(n, v) {
                    erros.push(e);
                }
            }
        }
        if !erros.is_empty() {
            return Err(erros);
        }
        Ok(Config {
            telegram_bot_token,
            backend_url: backend_url.trim_end_matches('/').to_string(),
            loginhub_api_url: loginhub_api_url.trim_end_matches('/').to_string(),
            bot_service_key,
            hub_delegation_key: var("HUB_DELEGATION_KEY"),
            ollama_url: ollama_url.trim_end_matches('/').to_string(),
            ollama_model: var("OLLAMA_MODEL").unwrap_or_else(|| "qwen2.5vl:7b".into()),
            groq_api_key,
            groq_url: var("GROQ_URL").unwrap_or_else(|| "https://api.groq.com/openai/v1/audio/transcriptions".into()),
            omniroute_url: var("OMNIROUTE_URL").unwrap_or_else(|| "http://172.18.0.1:20128/v1".into()),
            omniroute_api_key: var("OMNIROUTE_API_KEY").unwrap_or_else(|| "local-key".into()),
            omniroute_text_model: var("OMNIROUTE_TEXT_MODEL").unwrap_or_else(|| "auto/best-fast".into()),
            gateway_secret: env::var("MOABINHOIA_GATEWAY_SECRET").unwrap_or_default(),
            gateway_port: var("MOABINHOIA_PORTA").and_then(|p| p.parse().ok()).unwrap_or(8090),
            telegram_api_url: var("TELEGRAM_API_URL"),
            disabled_notifications_file: var("DISABLED_NOTIFICATIONS_FILE")
                .unwrap_or_else(|| "disabled-notifications.json".into()),
        })
    }

    /// Modo hub: o Moabinho IA entrega os updates por HTTP.
    pub fn no_moabinho_ia(&self) -> bool {
        !self.gateway_secret.is_empty()
    }
}
