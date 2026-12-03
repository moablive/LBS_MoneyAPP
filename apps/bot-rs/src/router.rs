//! Roteamento dos updates: mesma ordem do Telegraf (passe de vínculo → auth → cenas → comandos/botões).

use crate::api::texto;
use crate::app::{App, Ev};
use crate::format::encode_uri_component;
use crate::handlers::{dashboard, loans, reports, start, upcoming, voice};
use crate::scenes::{self, is_command, Flow, Kind};
use crate::ui::{self, cb};
use once_cell::sync::Lazy;
use regex::Regex;
use teloxide::prelude::*;
use teloxide::types::{ChatId, InlineKeyboardButton, InlineKeyboardMarkup, MessageId, ParseMode, ReplyMarkup};

static RE_PASSE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^/start\s+(\S+)").expect("regex"));
static RE_UNDO: Lazy<Regex> = Lazy::new(|| Regex::new(r"^voz:undo:(-?\d+:\d+)$").expect("regex"));
static RE_LOANS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^LOANS_(given|received)$").expect("regex"));
static RE_REL: Lazy<Regex> = Lazy::new(|| Regex::new(r"^REL_(income|expense)$").expect("regex"));
static RE_SHARE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^share_(.+)$").expect("regex"));

/// Ponto de entrada de um update (erros só vão para o log, como o `bot.catch`).
pub async fn processar(app: &App, update: Update) {
    let Some(ev) = Ev::from_update(&update) else { return };
    let lock = app.chat_lock(ev.chat_id);
    let _g = lock.lock().await;
    if let Err(e) = rotear(app, &ev).await {
        let tipo = if ev.cb.is_some() { "callback_query" } else { "message" };
        tracing::error!("[bot] erro ao processar update {tipo}: {e:#}");
    }
}

/// Texto da mensagem de quem ainda não vinculou o Telegram.
const MSG_SEM_VINCULO: &str = "🔒 <b>Este bot precisa da sua conta do MoneyAPP.</b>\n\nAbra <b>https://money.astralwavelabel.com</b> no navegador, entre na sua conta e use <b>Configurações → Vincular Telegram</b>. O link que aparecer abre esta conversa e conclui sozinho.\n\n<i>Senha e código do autenticador nunca são digitados aqui.</i>";

async fn rotear(app: &App, ev: &Ev) -> anyhow::Result<()> {
    // 1) Vínculo híbrido: `/start <passe>`, antes do auth (quem chega ainda não tem vínculo).
    if let Some(passe) = ev.text().and_then(|t| RE_PASSE.captures(t)).map(|c| c[1].to_string()) {
        return vincular(app, ev, &passe).await;
    }

    // 2) Auth: uso privado e só quem tem a conta do LoginHUB vinculada.
    if !ev.private {
        return Ok(());
    }
    if app.api.user_id_by_telegram(&ev.from_id.to_string()).await?.is_none() {
        if ev.cb.is_none() {
            app.reply(ev.chat_id, MSG_SEM_VINCULO, Some(ParseMode::Html), None).await?;
        }
        return Ok(());
    }

    // 3) Cena ativa: tudo do chat vai para ela.
    if let Some(mut cena) = app.take_scene(ev.chat_id) {
        match scenes::handle(app, ev, &mut cena).await {
            Ok(Flow::Leave) => {}
            Ok(Flow::Stay) => app.put_scene(ev.chat_id, cena),
            Err(e) => {
                app.put_scene(ev.chat_id, cena);
                return Err(e);
            }
        }
        return Ok(());
    }

    // 4) Comandos, botões do teclado e ações inline.
    if ev.cb.is_some() {
        acoes(app, ev).await
    } else {
        mensagens(app, ev).await
    }
}

async fn vincular(app: &App, ev: &Ev, passe: &str) -> anyhow::Result<()> {
    let telegram_id = ev.from_id.to_string();
    match app.api.consumir_passe(passe, &telegram_id).await {
        Ok(r) => {
            // O passe some do chat: ele já morreu no consumo, mas deixá-lo à vista convida a reenviar.
            apagar_mensagem(app, ev).await;
            let lid = texto(r.get("loginhubId").unwrap_or(&serde_json::Value::Null));
            app.reply_html(
                ev.chat_id,
                &format!("✅ <b>Telegram vinculado!</b>\n\nSua conta do MoneyAPP (#{lid}) agora fala com este chat."),
            )
            .await?;
            start::send_main_menu(app, ev).await
        }
        Err(e) => {
            tracing::error!("[vinculo] falha ao consumir o passe: {e}");
            apagar_mensagem(app, ev).await;
            app.reply_html(
                ev.chat_id,
                "❌ <b>Este link de vínculo não vale mais.</b>\n\nEle serve uma vez só e expira em 10 minutos. Abra o MoneyAPP no navegador, entre na sua conta e gere outro em <b>Configurações → Vincular Telegram</b>.",
            )
            .await?;
            Ok(())
        }
    }
}

async fn apagar_mensagem(app: &App, ev: &Ev) {
    if let Some(m) = &ev.msg {
        let _ = app.bot.delete_message(ChatId(ev.chat_id), MessageId(m.id)).await;
    }
}

async fn mensagens(app: &App, ev: &Ev) -> anyhow::Result<()> {
    let Some(m) = &ev.msg else { return Ok(()) };
    if m.voice.is_some() {
        return voice::handle_voice(app, ev).await;
    }
    let Some(t) = m.text.as_deref() else { return Ok(()) };

    if is_command(t, "start") {
        return start::send_main_menu(app, ev).await;
    }
    if is_command(t, "registrar") {
        return scenes::enter(app, ev, Kind::Register).await;
    }
    if is_command(t, "anexar") {
        return scenes::enter(app, ev, Kind::Attach).await;
    }
    if is_command(t, "relatorios") {
        return reports::show_reports(app, ev).await;
    }

    if t == ui::btn_register() {
        scenes::enter(app, ev, Kind::Register).await
    } else if t == ui::btn_scan() {
        scenes::enter(app, ev, Kind::Scan).await
    } else if t == ui::btn_view_category() {
        scenes::enter(app, ev, Kind::View).await
    } else if t == ui::btn_change_category() {
        scenes::enter(app, ev, Kind::Change).await
    } else if t == ui::btn_voice() {
        app.reply(
            ev.chat_id,
            "🎙️ *Nova Transação por Voz*\n\nBasta me enviar um **áudio** (mensagem de voz) dizendo o que você gastou ou recebeu. Fica salvo em *Registro por voz* no app, sem mexer no saldo, e lá você categoriza e confirma.\n\n_Exemplo: \"Gastei 150 no mercado\" ou \"30 no pão e 80 na farmácia\"_",
            Some(scenes::MD),
            None,
        )
        .await?;
        Ok(())
    } else if t == ui::btn_dashboard() {
        dashboard::show_dashboard(app, ev).await
    } else if t == ui::btn_cards() {
        dashboard::show_cards(app, ev).await
    } else if t == ui::btn_balances() {
        dashboard::show_balances(app, ev).await
    } else if t == ui::btn_upcoming() {
        upcoming::show_upcoming(app, ev).await
    } else if t == ui::btn_reports() {
        reports::show_reports(app, ev).await
    } else if t == ui::btn_loans() {
        loans::show_loans(app, ev).await
    } else if t == ui::btn_general_report() {
        reports::generate_text_report(app, ev).await
    } else {
        Ok(())
    }
}

async fn acoes(app: &App, ev: &Ev) -> anyhow::Result<()> {
    let Some(dados) = ev.cb_data() else { return Ok(()) };
    if let Some(c) = RE_UNDO.captures(dados) {
        return voice::handle_voice_undo(app, ev, &c[1]).await;
    }
    if let Some(c) = RE_LOANS.captures(dados) {
        return loans::show_loan_list(app, ev, &c[1]).await;
    }
    if let Some(c) = RE_REL.captures(dados) {
        return reports::generate_report_chart(app, ev, &c[1]).await;
    }
    if dados == "TOGGLE_NOTIFY" {
        return alternar_notificacao(app, ev).await;
    }
    if let Some(c) = RE_SHARE.captures(dados) {
        return compartilhar(app, ev, &c[1]).await;
    }
    Ok(())
}

async fn alternar_notificacao(app: &App, ev: &Ev) -> anyhow::Result<()> {
    let ativada = app.users.toggle_notification(&ev.from_id.to_string());
    app.answer_cb(ev, Some(if ativada { "Notificações ativadas!" } else { "Notificações desativadas!" })).await;
    let kb = InlineKeyboardMarkup::new(vec![vec![cb(
        if ativada { "🔕 Desativar Notificações" } else { "🔔 Ativar Notificações" },
        "TOGGLE_NOTIFY",
    )]]);
    if let Some(mid) = ev.cb.as_ref().and_then(|c| c.message_id) {
        if let Err(e) = app.bot.edit_message_reply_markup(ChatId(ev.chat_id), MessageId(mid)).reply_markup(kb).await {
            tracing::error!("Erro ao atualizar botao de notificacao: {e}");
        }
    }
    Ok(())
}

/// Texto e botão do WhatsApp para o link de compartilhamento.
pub fn montar_compartilhamento(token: &str, senha: &str) -> (String, String) {
    let link = format!("https://money.astralwavelabel.com/share/{token}");
    let texto = format!("Confira as movimentações desta categoria no MoneyAPP:\n\n🔗 {link}\n🔑 Senha: {senha}");
    let wa = format!("https://api.whatsapp.com/send?text={}", encode_uri_component(&texto));
    (texto, wa)
}

async fn compartilhar(app: &App, ev: &Ev, categoria: &str) -> anyhow::Result<()> {
    let r: anyhow::Result<()> = async {
        let Some(id) = app.user_id(ev).await else { return Ok(()) };
        app.answer_cb(ev, None).await;
        let s = app.api.create_share_link(&id, categoria).await?;
        let token = texto(s.get("token").unwrap_or(&serde_json::Value::Null));
        let senha = texto(s.get("password").unwrap_or(&serde_json::Value::Null));
        let (txt, wa) = montar_compartilhamento(&token, &senha);
        let url = reqwest::Url::parse(&wa)?;
        let kb = InlineKeyboardMarkup::new(vec![vec![InlineKeyboardButton::url("🟢 Compartilhar no WhatsApp", url)]]);
        app.reply(
            ev.chat_id,
            &format!("✅ Link de compartilhamento gerado com sucesso!\n\n{txt}\n\nO link expira em 24 horas."),
            None,
            Some(ReplyMarkup::InlineKeyboard(kb)),
        )
        .await?;
        Ok(())
    }
    .await;
    if let Err(e) = r {
        tracing::error!("Erro ao gerar link de compartilhamento: {e:#}");
        app.reply_plain(ev.chat_id, "Ocorreu um erro ao gerar o link de compartilhamento.").await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_do_passe() {
        assert_eq!(&RE_PASSE.captures("/start abc_DEF-1").unwrap()[1], "abc_DEF-1");
        assert!(RE_PASSE.captures("/start").is_none());
        assert!(RE_PASSE.captures("/start   ").is_none());
    }

    #[test]
    fn regex_das_acoes() {
        assert_eq!(&RE_UNDO.captures("voz:undo:-100123:45").unwrap()[1], "-100123:45");
        assert!(RE_UNDO.captures("voz:undo:abc").is_none());
        assert_eq!(&RE_LOANS.captures("LOANS_given").unwrap()[1], "given");
        assert_eq!(&RE_REL.captures("REL_expense").unwrap()[1], "expense");
        assert_eq!(&RE_SHARE.captures("share_abc-123").unwrap()[1], "abc-123");
    }

    #[test]
    fn compartilhamento() {
        let (t, wa) = montar_compartilhamento("tok", "senha1");
        assert!(t.ends_with("🔗 https://money.astralwavelabel.com/share/tok\n🔑 Senha: senha1"));
        assert!(wa.starts_with("https://api.whatsapp.com/send?text=Confira%20as%20movimenta%C3%A7%C3%B5es"));
    }
}
