use std::{collections::HashMap, sync::Arc, time::Instant};

use sqlx::PgPool;
use tokio::sync::Mutex;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub cfg: Arc<Config>,
    pub http: reqwest::Client,
    /// Cache do piso de sessão do LoginHUB: sub -> (piso em segundos, expira em).
    pub piso_cache: Arc<Mutex<HashMap<String, (Option<i64>, Instant)>>>,
}
