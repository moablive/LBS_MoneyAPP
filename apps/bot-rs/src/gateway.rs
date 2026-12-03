//! Modo hub (Moabinho IA): com `MOABINHOIA_GATEWAY_SECRET` o bot não faz long-polling.
//! O hub entrega os updates deste app por `POST /update` (cabeçalho `x-moabinhoia-secret`);
//! a resposta sai direto para a API do Telegram.

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::post,
    Router,
};
use subtle::ConstantTimeEq;
use teloxide::types::Update;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Clone)]
struct Estado {
    segredo: String,
    tx: UnboundedSender<Update>,
}

/// Confere o segredo em tempo constante (comprimentos diferentes já reprovam).
pub fn confere(recebido: Option<&str>, segredo: &str) -> bool {
    let a = recebido.unwrap_or("").as_bytes();
    let b = segredo.as_bytes();
    a.len() == b.len() && a.ct_eq(b).into()
}

async fn receber(State(st): State<Estado>, headers: HeaderMap, corpo: Bytes) -> StatusCode {
    let segredo = headers.get("x-moabinhoia-secret").and_then(|v| v.to_str().ok());
    if !confere(segredo, &st.segredo) {
        return StatusCode::UNAUTHORIZED;
    }
    match serde_json::from_slice::<Update>(&corpo) {
        Ok(update) => {
            // Responde já: o hub não espera o handler, que pode levar minutos (áudio, IA).
            let _ = st.tx.send(update);
            StatusCode::NO_CONTENT
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

pub fn router(segredo: String, tx: UnboundedSender<Update>) -> Router {
    Router::new()
        .route("/update", post(receber).fallback(|| async { StatusCode::NOT_FOUND }))
        .layer(DefaultBodyLimit::max(1_000_000))
        .with_state(Estado { segredo, tx })
}

/// Sobe o servidor HTTP do hub.
pub async fn servir(porta: u16, segredo: String, tx: UnboundedSender<Update>) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", porta)).await?;
    tracing::info!("🧙 recebendo do Moabinho IA na porta {porta}");
    axum::serve(listener, router(segredo, tx)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower_service::Service;

    #[test]
    fn segredo() {
        assert!(confere(Some("abc"), "abc"));
        assert!(!confere(Some("abd"), "abc"));
        assert!(!confere(Some("abcd"), "abc"));
        assert!(!confere(None, "abc"));
    }

    async fn chamar(r: &mut Router, metodo: &str, url: &str, seg: Option<&str>, corpo: &str) -> StatusCode {
        let mut req = Request::builder().method(metodo).uri(url);
        if let Some(s) = seg {
            req = req.header("x-moabinhoia-secret", s);
        }
        r.call(req.body(Body::from(corpo.to_string())).unwrap()).await.unwrap().status()
    }

    #[tokio::test]
    async fn rotas_do_hub() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = router("segredo".into(), tx);
        let upd = r#"{"update_id":1,"message":{"message_id":5,"date":1700000000,"chat":{"id":10,"type":"private","first_name":"A"},"from":{"id":10,"is_bot":false,"first_name":"A"},"text":"oi"}}"#;
        assert_eq!(chamar(&mut app, "POST", "/update", None, upd).await, StatusCode::UNAUTHORIZED);
        assert_eq!(chamar(&mut app, "POST", "/update", Some("errado"), upd).await, StatusCode::UNAUTHORIZED);
        assert_eq!(chamar(&mut app, "POST", "/update", Some("segredo"), "{lixo").await, StatusCode::BAD_REQUEST);
        assert_eq!(chamar(&mut app, "GET", "/update", Some("segredo"), "").await, StatusCode::NOT_FOUND);
        assert_eq!(chamar(&mut app, "POST", "/outra", Some("segredo"), upd).await, StatusCode::NOT_FOUND);
        assert_eq!(chamar(&mut app, "POST", "/update", Some("segredo"), upd).await, StatusCode::NO_CONTENT);
        let recebido = rx.try_recv().unwrap();
        assert_eq!(recebido.id.0, 1);
    }
}
