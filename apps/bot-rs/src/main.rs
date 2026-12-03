//! MoneyAPP bot do Telegram em Rust (porte de `apps/bot`, Node/Telegraf).
//!
//! Cliente HTTP do back-end: não acessa o banco. Long-polling com o token do bot, ou,
//! com `MOABINHOIA_GATEWAY_SECRET`, recebe os updates do hub por `POST /update`.

mod api;
mod app;
mod chart;
mod config;
mod cron;
mod format;
mod gateway;
mod handlers;
mod icons;
mod jsdate;
mod router;
mod scenes;
mod ui;
mod upcoming;
mod user_cache;

use crate::api::Api;
use crate::app::App;
use crate::config::Config;
use crate::user_cache::UserCache;
use futures::StreamExt;
use std::sync::Arc;
use teloxide::prelude::*;
use teloxide::update_listeners::{polling_default, AsUpdateStream};
use teloxide::{ApiError, RequestError};

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(erros) => {
            eprintln!("[bot] Ambiente inválido: {}", erros.join("; "));
            std::process::exit(1);
        }
    };

    let mut bot = Bot::new(&cfg.telegram_bot_token);
    if let Some(url) = &cfg.telegram_api_url {
        match reqwest::Url::parse(url) {
            Ok(u) => bot = bot.set_api_url(u),
            Err(e) => {
                eprintln!("[bot] TELEGRAM_API_URL inválida: {e}");
                std::process::exit(1);
            }
        }
    }

    let users = UserCache::new(cfg.disabled_notifications_file.clone());
    let app = Arc::new(App::new(bot.clone(), cfg.clone(), Api::new(cfg.clone()), users));

    // `--notificar-agora`: roda uma rodada de avisos de vencimento e sai (operação e testes).
    if std::env::args().any(|a| a == "--notificar-agora") {
        cron::rodar(&app).await;
        return;
    }

    // Notificações diárias (o agendador precisa continuar vivo).
    let _agendador = match cron::iniciar(app.clone()).await {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::error!("não consegui agendar as notificações: {e:#}");
            None
        }
    };

    tracing::info!("🤖 MoneyAPP Bot rodando...");
    tokio::select! {
        _ = rodar(app.clone()) => {}
        _ = tokio::signal::ctrl_c() => {}
        _ = sigterm() => {}
    }
}

async fn sigterm() {
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(mut s) => {
            s.recv().await;
        }
        Err(_) => std::future::pending::<()>().await,
    }
}

/// Entrega cada update ao roteador, em segundo plano (um chat de cada vez, em ordem).
fn despachar(app: &Arc<App>, update: Update) {
    let app = app.clone();
    tokio::spawn(async move { router::processar(&app, update).await });
}

async fn rodar(app: Arc<App>) {
    if app.cfg.no_moabinho_ia() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Update>();
        let (porta, segredo) = (app.cfg.gateway_port, app.cfg.gateway_secret.clone());
        tokio::spawn(async move {
            if let Err(e) = gateway::servir(porta, segredo, tx).await {
                tracing::error!("servidor do hub caiu: {e:#}");
                std::process::exit(1);
            }
        });
        while let Some(u) = rx.recv().await {
            despachar(&app, u);
        }
    } else {
        let mut listener = polling_default(app.bot.clone()).await;
        let mut stream = Box::pin(listener.as_stream());
        while let Some(r) = stream.next().await {
            match r {
                Ok(u) => despachar(&app, u),
                // Outra instância ativa (409): sai para o Docker reiniciar, como o Node.
                Err(RequestError::Api(ApiError::TerminatedByOtherGetUpdates)) => {
                    tracing::error!("[bot] polling encerrado por erro (outra instância ativa / 409?)");
                    std::process::exit(1);
                }
                Err(e) => tracing::error!("[bot] erro no polling: {e}"),
            }
        }
    }
}
