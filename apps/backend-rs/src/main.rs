mod auth;
mod config;
mod error;
mod migrate;
mod routes;
mod services;
mod state;
mod util;
mod validate;

use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{extract::DefaultBodyLimit, http::{header, HeaderValue, Method}, routing::get, Json, Router};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use tokio::sync::Mutex;
use tower_http::{cors::{Any, CorsLayer}, set_header::SetResponseHeaderLayer, trace::TraceLayer};

use crate::{config::Config, state::AppState};

async fn health(axum::extract::State(st): axum::extract::State<AppState>) -> Json<Value> {
    Json(json!({ "ok": true, "version": st.cfg.app_version, "buildDate": st.cfg.app_build_date }))
}

fn cors(cfg: &Config) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, "x-api-key".parse().unwrap(), "x-user-id".parse().unwrap()]);
    if cfg.cors_origin.is_empty() {
        base.allow_origin(Any)
    } else {
        let origens: Vec<HeaderValue> = cfg.cors_origin.iter().filter_map(|o| o.parse().ok()).collect();
        base.allow_origin(origens).allow_credentials(true)
    }
}

pub fn build_app(state: AppState) -> Router {
    let cors = cors(&state.cfg);
    Router::new()
        .route("/health", get(health))
        .nest("/api", routes::api_router())
        .layer(DefaultBodyLimit::max(30 * 1024 * 1024))
        .layer(cors)
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN")))
        .layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// `moneyapp-backend --health`: usado pelo healthcheck do Docker (a imagem não tem curl). Sai 0 se /health responde 200.
async fn checar_saude() -> anyhow::Result<()> {
    let porta = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let r = reqwest::Client::new()
        .get(format!("http://127.0.0.1:{porta}/health"))
        .timeout(Duration::from_secs(4))
        .send()
        .await?;
    anyhow::ensure!(r.status().is_success(), "health respondeu {}", r.status());
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--health") {
        return checar_saude().await.map_err(|e| {
            eprintln!("{e}");
            e
        });
    }
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let cfg = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .idle_timeout(Duration::from_secs(30))
        .connect(&cfg.database_url)
        .await?;
    if std::env::args().any(|a| a == "--migrate") {
        let pasta = std::env::var("MIGRATIONS_DIR").unwrap_or_else(|_| "/app/migrations".into());
        return migrate::rodar(&db, std::path::Path::new(&pasta)).await;
    }
    let port = cfg.port;
    let state = AppState { db, cfg: Arc::new(cfg), http: reqwest::Client::new(), piso_cache: Arc::new(Mutex::new(HashMap::new())) };
    let app = build_app(state);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!("MoneyAPP backend (Rust) ouvindo em :{port}");
    axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    }).await?;
    Ok(())
}
