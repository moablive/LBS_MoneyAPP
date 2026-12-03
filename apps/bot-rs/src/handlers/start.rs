use crate::app::{App, Ev};
use crate::ui;
use teloxide::types::ReplyMarkup;

/// Valida o vínculo e mostra o menu principal (`/start` e saída das cenas).
pub async fn send_main_menu(app: &App, ev: &Ev) -> anyhow::Result<()> {
    if app.user_id(ev).await.is_none() {
        app.reply_plain(ev.chat_id, "Seu email não foi encontrado no banco de dados do MoneyAPP!").await?;
        return Ok(());
    }
    app.reply(
        ev.chat_id,
        "Bem-vindo ao seu MoneyAPP Bot Integrado! O que deseja fazer?",
        None,
        Some(ReplyMarkup::Keyboard(ui::main_menu(&app.cfg))),
    )
    .await?;
    Ok(())
}
