# MoneyAPP Bot (Rust)

Bot de Telegram do MoneyAPP (@awl_money_bot) em Rust — porte de `apps/bot` (Node/Telegraf).
Cliente HTTP do back-end: não acessa o banco. `teloxide` + `tokio` + `reqwest` (rustls); gráfico em
SVG→PNG com `resvg` (fonte DejaVu Sans do sistema); avisos diários com `tokio-cron-scheduler`.

O que faz (igual ao Node): vínculo por `/start <passe>` (deep link do app), menu do `/start`,
registrar despesa (comprovante → categoria → descrição → valor → conta → data → hora), IA Comprovante
(Ollama visão), transação por voz (Groq/Whisper + OmniRoute, com ↩️ Desfazer), `/anexar`, ver e trocar
categoria, compartilhar categoria (link + WhatsApp), relatórios (gráficos e texto), dashboard, cartões,
saldos, próximos lançamentos (liga/desliga notificações), empréstimos e o aviso das 08:00
(vence hoje e em exatos 7 dias). Chama o back-end com `x-api-key` + `x-user-id` ou, com
`HUB_DELEGATION_KEY`, com o JWT curto que o LoginHUB delega (`Authorization: Bearer`).

## Variáveis de ambiente

| Variável | Obrigatória | Padrão / função |
|---|---|---|
| `TELEGRAM_BOT_TOKEN` | sim | token do @BotFather |
| `BOT_SERVICE_KEY` | sim (≥ 32) | chave de serviço do back-end (`/bot/*`) |
| `LOGINHUB_API_URL` | sim | API do LoginHUB (delegação de token) |
| `GROQ_API_KEY` | sim | transcrição de voz (Whisper) |
| `BACKEND_URL` | não | `http://localhost:3000` (em produção `http://moneyapp_backend:3000/api`) |
| `HUB_DELEGATION_KEY` | não | liga o JWT delegado; sem ela usa `x-user-id` |
| `OLLAMA_URL`, `OLLAMA_MODEL` | não | `http://server_ollama:11434`, `qwen2.5vl:7b` (visão) |
| `OMNIROUTE_URL`, `OMNIROUTE_API_KEY`, `OMNIROUTE_TEXT_MODEL` | não | texto do áudio (`http://172.18.0.1:20128/v1`, `local-key`, `auto/best-fast`) |
| `MOABINHOIA_GATEWAY_SECRET`, `MOABINHOIA_PORTA` | não | modo hub: sem long-polling, recebe `POST /update` (porta 8090) |
| `TZ` | não | fuso das datas e do cron (padrão `America/Sao_Paulo`) |
| `DISABLED_NOTIFICATIONS_FILE` | não | `disabled-notifications.json` no diretório de trabalho |
| `TELEGRAM_API_URL`, `GROQ_URL` | não | só para teste (servidor falso) |
| `RUST_LOG` | não | `info` |

`NODE_ENV`, `LOGINHUB_APP_ID`, `LOGINHUB_UI_URL`, `APP_LOGIN_URL` e `OLLAMA_TEXT_MODEL` (do `.env` do Node) são aceitos e ignorados.

Só **uma** instância pode fazer long-polling com o mesmo token (409 → o processo sai e o Docker reinicia).

## Build e testes

```bash
cargo build -p moneyapp-bot            # na raiz do workspace
cargo test  -p moneyapp-bot            # testes unitários (formatação, datas, cron, gráfico, hub...)
moneyapp-bot --notificar-agora         # roda uma rodada dos avisos de vencimento e sai
docker build -f apps/bot-rs/Dockerfile -t moneyapp-bot .   # contexto = raiz do repositório
```
