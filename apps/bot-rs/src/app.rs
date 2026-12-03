//! Estado compartilhado do bot, evento normalizado e helpers de envio ao Telegram.
//!
//! O Telegraf entrega `ctx` com `message`/`callbackQuery`; aqui `Ev` faz o mesmo papel
//! e `Tg` concentra `reply`/`editMessageText`/`answerCbQuery`.

use crate::api::Api;
use crate::config::Config;
use crate::scenes::Scene;
use crate::user_cache::UserCache;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use teloxide::net::Download;
use teloxide::prelude::*;
use teloxide::types::{
    CallbackQueryId, FileId, InlineKeyboardMarkup, InputFile, MessageId, ParseMode, ReplyMarkup,
};

/// Mensagem recebida, só com o que o bot lê.
#[derive(Debug, Clone, Default)]
pub struct Msg {
    pub id: i32,
    pub text: Option<String>,
    /// file_id da maior foto.
    pub photo: Option<String>,
    /// (file_id, mime_type)
    pub document: Option<(String, Option<String>)>,
    pub voice: Option<String>,
}

/// Callback de botão inline.
#[derive(Debug, Clone)]
pub struct Cb {
    pub id: String,
    pub data: String,
    /// Mensagem em que o botão estava (para `editMessageText`).
    pub message_id: Option<i32>,
    pub message_text: Option<String>,
}

/// Update normalizado (um dos dois campos é `Some`).
#[derive(Debug, Clone)]
pub struct Ev {
    pub chat_id: i64,
    pub from_id: i64,
    pub private: bool,
    pub msg: Option<Msg>,
    pub cb: Option<Cb>,
}

impl Ev {
    pub fn from_update(u: &Update) -> Option<Ev> {
        match &u.kind {
            teloxide::types::UpdateKind::Message(m) => {
                let from = m.from.as_ref()?;
                Some(Ev {
                    chat_id: m.chat.id.0,
                    from_id: from.id.0 as i64,
                    private: m.chat.is_private(),
                    msg: Some(Msg {
                        id: m.id.0,
                        text: m.text().map(String::from),
                        photo: m.photo().and_then(|p| p.last()).map(|p| p.file.id.0.clone()),
                        document: m.document().map(|d| (d.file.id.0.clone(), d.mime_type.as_ref().map(|t| t.to_string()))),
                        voice: m.voice().map(|v| v.file.id.0.clone()),
                    }),
                    cb: None,
                })
            }
            teloxide::types::UpdateKind::CallbackQuery(q) => {
                let m = q.message.as_ref();
                let chat = m.map(|m| m.chat())?;
                Some(Ev {
                    chat_id: chat.id.0,
                    from_id: q.from.id.0 as i64,
                    private: chat.is_private(),
                    msg: None,
                    cb: Some(Cb {
                        id: q.id.0.clone(),
                        data: q.data.clone()?,
                        message_id: m.map(|m| m.id().0),
                        message_text: m.and_then(|m| m.regular_message()).and_then(|m| m.text()).map(String::from),
                    }),
                })
            }
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        self.msg.as_ref().and_then(|m| m.text.as_deref())
    }

    pub fn cb_data(&self) -> Option<&str> {
        self.cb.as_ref().map(|c| c.data.as_str())
    }
}

/// Estado global do processo.
pub struct App {
    pub bot: Bot,
    pub cfg: Config,
    pub api: Api,
    pub users: UserCache,
    /// Sessão por chat (cena ativa). Só é tocada sem `await` segurando o lock.
    pub scenes: Mutex<HashMap<i64, Scene>>,
    /// Um lock por chat: os updates de um mesmo chat são tratados em ordem.
    chat_locks: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
}

impl App {
    pub fn new(bot: Bot, cfg: Config, api: Api, users: UserCache) -> Self {
        App { bot, cfg, api, users, scenes: Mutex::new(HashMap::new()), chat_locks: Mutex::new(HashMap::new()) }
    }

    pub fn chat_lock(&self, chat: i64) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.chat_locks.lock().unwrap_or_else(|e| e.into_inner());
        m.entry(chat).or_default().clone()
    }

    pub fn take_scene(&self, chat: i64) -> Option<Scene> {
        self.scenes.lock().unwrap_or_else(|e| e.into_inner()).remove(&chat)
    }

    pub fn put_scene(&self, chat: i64, s: Scene) {
        self.scenes.lock().unwrap_or_else(|e| e.into_inner()).insert(chat, s);
    }

    // ------------------------------------------------------------------ envio

    /// `ctx.reply`.
    pub async fn reply(&self, chat: i64, texto: &str, parse: Option<ParseMode>, markup: Option<ReplyMarkup>) -> anyhow::Result<i32> {
        let mut r = self.bot.send_message(ChatId(chat), texto);
        if let Some(p) = parse {
            r = r.parse_mode(p);
        }
        if let Some(m) = markup {
            r = r.reply_markup(m);
        }
        Ok(r.await?.id.0)
    }

    pub async fn reply_plain(&self, chat: i64, texto: &str) -> anyhow::Result<i32> {
        self.reply(chat, texto, None, None).await
    }

    pub async fn reply_html(&self, chat: i64, texto: &str) -> anyhow::Result<i32> {
        self.reply(chat, texto, Some(ParseMode::Html), None).await
    }

    /// `ctx.editMessageText` (sem teclado, a menos que `kb` venha).
    pub async fn edit(&self, chat: i64, mid: i32, texto: &str, parse: Option<ParseMode>, kb: Option<InlineKeyboardMarkup>) -> anyhow::Result<()> {
        let mut r = self.bot.edit_message_text(ChatId(chat), MessageId(mid), texto);
        if let Some(p) = parse {
            r = r.parse_mode(p);
        }
        if let Some(k) = kb {
            r = r.reply_markup(k);
        }
        r.await?;
        Ok(())
    }

    /// Edita a mensagem do botão clicado.
    pub async fn edit_cb(&self, ev: &Ev, texto: &str, parse: Option<ParseMode>, kb: Option<InlineKeyboardMarkup>) -> anyhow::Result<()> {
        let mid = ev.cb.as_ref().and_then(|c| c.message_id).ok_or_else(|| anyhow::anyhow!("sem mensagem para editar"))?;
        self.edit(ev.chat_id, mid, texto, parse, kb).await
    }

    /// `ctx.answerCbQuery(texto?)`.
    pub async fn answer_cb(&self, ev: &Ev, texto: Option<&str>) {
        if let Some(c) = &ev.cb {
            let mut r = self.bot.answer_callback_query(CallbackQueryId(c.id.clone()));
            if let Some(t) = texto {
                r = r.text(t);
            }
            if let Err(e) = r.await {
                tracing::warn!("answerCbQuery falhou: {e}");
            }
        }
    }

    pub async fn delete_message(&self, chat: i64, mid: i32) -> anyhow::Result<()> {
        self.bot.delete_message(ChatId(chat), MessageId(mid)).await?;
        Ok(())
    }

    pub async fn send_photo(&self, chat: i64, png: Vec<u8>, legenda: &str) -> anyhow::Result<()> {
        self.bot
            .send_photo(ChatId(chat), InputFile::memory(png).file_name("grafico.png"))
            .caption(legenda)
            .await?;
        Ok(())
    }

    /// Baixa um arquivo do Telegram (`getFile` + download).
    pub async fn download(&self, file_id: &str) -> anyhow::Result<Vec<u8>> {
        let f = self.bot.get_file(FileId(file_id.to_string())).await?;
        let mut buf: Vec<u8> = Vec::new();
        self.bot.download_file(&f.path, &mut buf).await?;
        Ok(buf)
    }

    /// loginhub_id do usuário deste evento.
    pub async fn user_id(&self, ev: &Ev) -> Option<String> {
        self.users.db_user_id(&self.api, Some(ev.from_id)).await
    }
}
