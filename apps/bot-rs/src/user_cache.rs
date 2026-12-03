//! Cache telegram_id -> loginhub_id e notificações desativadas (equivale a `utils/user-cache.ts`).

use crate::api::Api;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct UserCache {
    ids: Mutex<HashMap<String, String>>,
    arquivo: PathBuf,
    /// Serializa leitura-modifica-grava do arquivo.
    arquivo_lock: Mutex<()>,
}

impl UserCache {
    pub fn new(arquivo: impl Into<PathBuf>) -> Self {
        UserCache { ids: Mutex::new(HashMap::new()), arquivo: arquivo.into(), arquivo_lock: Mutex::new(()) }
    }

    /// loginhub_id do chat (cacheado; `None` sem vínculo).
    pub async fn db_user_id(&self, api: &Api, telegram_id: Option<i64>) -> Option<String> {
        let tid = telegram_id?.to_string();
        if let Some(id) = self.ids.lock().ok().and_then(|m| m.get(&tid).cloned()) {
            return Some(id);
        }
        match api.user_id_by_telegram(&tid).await {
            Ok(Some(id)) => {
                if let Ok(mut m) = self.ids.lock() {
                    m.insert(tid, id.clone());
                }
                Some(id)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::error!("erro ao consultar vínculo: {e}");
                None
            }
        }
    }

    fn ler(&self) -> BTreeSet<String> {
        std::fs::read_to_string(&self.arquivo)
            .ok()
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .map(|v| v.into_iter().collect())
            .unwrap_or_default()
    }

    /// Alterna a notificação; devolve `true` se ficou ativada.
    pub fn toggle_notification(&self, telegram_id: &str) -> bool {
        let _g = self.arquivo_lock.lock();
        let mut off = self.ler();
        let ativada = if off.contains(telegram_id) {
            off.remove(telegram_id);
            true
        } else {
            off.insert(telegram_id.to_string());
            false
        };
        let lista: Vec<&String> = off.iter().collect();
        if let Err(e) = std::fs::write(&self.arquivo, serde_json::to_string(&lista).unwrap_or_else(|_| "[]".into())) {
            tracing::error!("não consegui gravar {}: {e}", self.arquivo.display());
        }
        ativada
    }

    pub fn is_notification_enabled(&self, telegram_id: &str) -> bool {
        let _g = self.arquivo_lock.lock();
        !self.ler().contains(telegram_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alterna_e_persiste() {
        let p = std::env::temp_dir().join(format!("dn-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let c = UserCache::new(&p);
        assert!(c.is_notification_enabled("1"));
        assert!(!c.toggle_notification("1"));
        assert!(!c.is_notification_enabled("1"));
        assert!(!UserCache::new(&p).is_notification_enabled("1"));
        assert!(c.toggle_notification("1"));
        assert!(c.is_notification_enabled("1"));
        let _ = std::fs::remove_file(&p);
    }
}
