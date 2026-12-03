//! Teclados e botões (equivale a `ui/index.ts`).

use crate::config::Config;
use crate::icons;
use serde_json::Value;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup, KeyboardButton, KeyboardMarkup};

/// Botão que o hub (Moabinho IA) intercepta para voltar ao menu de módulos.
pub const BOTAO_CASA: &str = "🏠 Moabinho IA";

/// Rótulos do teclado principal (as mesmas strings servem de gatilho dos `hears`).
pub fn rotulo(icone: &str, texto: &str) -> String {
    format!("{icone} {texto}")
}

pub fn btn_dashboard() -> String { rotulo(icons::DASHBOARD, "Dashboard") }
pub fn btn_cards() -> String { rotulo(icons::CARDS, "Cartões") }
pub fn btn_register() -> String { rotulo(icons::NEW_RECORD, "Registrar Novo") }
pub fn btn_scan() -> String { rotulo(icons::SMART_RECEIPT, "IA Comprovante") }
pub fn btn_voice() -> String { rotulo(icons::MICROPHONE, "Transação por Voz") }
pub fn btn_view_category() -> String { rotulo(icons::CATEGORY, "Ver Categoria") }
pub fn btn_change_category() -> String { rotulo(icons::CHANGE_CATEGORY, "Trocar Categoria") }
pub fn btn_reports() -> String { rotulo(icons::REPORTS, "Ver Relatórios") }
pub fn btn_general_report() -> String { rotulo(icons::GENERAL_REPORT, "Relatório Geral") }
pub fn btn_balances() -> String { rotulo(icons::BALANCES, "Saldos das Contas") }
pub fn btn_upcoming() -> String { rotulo(icons::UPCOMING, "Próximos Lançamentos") }
pub fn btn_loans() -> String { rotulo(icons::LOANS, "Empréstimos") }

/// Teclado principal: persistente e redimensionado.
pub fn main_menu(cfg: &Config) -> KeyboardMarkup {
    let linha = |v: Vec<String>| v.into_iter().map(KeyboardButton::new).collect::<Vec<_>>();
    let mut rows = vec![
        linha(vec![btn_dashboard(), btn_cards()]),
        linha(vec![btn_register(), btn_scan()]),
        linha(vec![btn_voice()]),
        linha(vec![btn_view_category(), btn_change_category()]),
        linha(vec![btn_reports(), btn_general_report()]),
        linha(vec![btn_balances(), btn_upcoming()]),
        linha(vec![btn_loans()]),
    ];
    if cfg.no_moabinho_ia() {
        rows.push(linha(vec![BOTAO_CASA.to_string()]));
    }
    KeyboardMarkup::new(rows).resize_keyboard().persistent()
}

/// Botão de callback.
pub fn cb(texto: impl Into<String>, dados: impl Into<String>) -> InlineKeyboardButton {
    InlineKeyboardButton::callback(texto, dados)
}

/// `[❌ Cancelar]` (callback `cancel_wizard`).
pub fn cancelar() -> Vec<InlineKeyboardButton> {
    vec![cb("❌ Cancelar", "cancel_wizard")]
}

/// Teclado só com o botão de cancelar.
pub fn so_cancelar() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![cancelar()])
}

/// Linhas com 2 botões cada, callback = id (categorias e contas).
pub fn pares(itens: &[(String, String)], com_cancelar: bool) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = Vec::new();
    let mut linha: Vec<InlineKeyboardButton> = Vec::new();
    for (id, nome) in itens {
        linha.push(cb(nome.clone(), id.clone()));
        if linha.len() == 2 {
            rows.push(std::mem::take(&mut linha));
        }
    }
    if !linha.is_empty() {
        rows.push(linha);
    }
    if com_cancelar {
        rows.push(cancelar());
    }
    InlineKeyboardMarkup::new(rows)
}

/// (id, name) de uma lista JSON de categorias/contas.
pub fn id_nome(lista: &Value) -> Vec<(String, String)> {
    lista
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| {
                    (
                        crate::api::texto(c.get("id").unwrap_or(&Value::Null)),
                        crate::api::texto(c.get("name").unwrap_or(&Value::Null)),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pares_agrupa_de_dois_em_dois() {
        let itens: Vec<(String, String)> = (1..=5).map(|i| (format!("id{i}"), format!("N{i}"))).collect();
        let kb = pares(&itens, true);
        let tam: Vec<usize> = kb.inline_keyboard.iter().map(Vec::len).collect();
        assert_eq!(tam, vec![2, 2, 1, 1]);
    }

    #[test]
    fn rotulos_batem_com_o_node() {
        assert_eq!(btn_voice(), "🎙️ Transação por Voz");
        assert_eq!(btn_upcoming(), "🗓 Próximos Lançamentos");
        assert_eq!(btn_dashboard(), "🌐 Dashboard");
    }
}
